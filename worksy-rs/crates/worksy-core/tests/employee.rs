//! Employees through the core facade, on a copy of the fixture. Expectations come from
//! `backend/src/employee` and `oracle/golden/employee` (replayed in `golden.rs`).

use std::path::Path;

use worksy_core::models::{AttendanceRecord, Date, Employee, LeaveTransaction, User};
use worksy_core::{Db, EmployeeInput, Error, PHOTO_MAX_BYTES};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn fixture_db(dir: &Path) -> Db {
    let report = worksy_core::migrate(Path::new(FIXTURE), dir, false).unwrap();
    Db::open(&report.target).unwrap()
}

fn refusal<T: std::fmt::Debug>(r: worksy_core::Result<T>) -> String {
    match r {
        Err(Error::Refused(m)) => m,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn input(name: &str, email: &str, agency_id: i64) -> EmployeeInput {
    EmployeeInput {
        full_name: name.into(),
        email: email.into(),
        phone: "9876543210".into(),
        agency_id: Some(agency_id),
        date_of_joining: "2026-11-02".into(),
        ..EmployeeInput::default()
    }
}

fn names(db: &Db, q: &str, agency: Option<i64>) -> Vec<String> {
    db.employees(q, agency)
        .unwrap()
        .into_iter()
        .map(|l| l.employee.full_name)
        .collect()
}

#[test]
fn lists_active_employees_searched_and_filtered_by_agency() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let all = db.employees("", None).unwrap();
    assert_eq!(
        all.len(),
        19,
        "inactive employees 1, 2, 19 and 20 are hidden"
    );
    assert_eq!(all[0].employee.full_name, "Employee 10", "by name");
    assert_eq!(all[0].agency_name, "Agency 6");
    assert_eq!(all[0].username.as_deref(), Some("user11"));

    assert_eq!(names(&db, "", Some(3)), ["Employee 22", "Employee 23"]);
    assert_eq!(
        names(&db, "  EMPLOYEE 2", Some(3)),
        ["Employee 22", "Employee 23"]
    );
    assert_eq!(names(&db, "employee24@", None), ["Employee 24"], "email");
    assert_eq!(names(&db, "9000000013", None), ["Employee 13"], "phone");
    assert_eq!(names(&db, "Employee 22", Some(9)), Vec::<String>::new());
    assert_eq!(
        names(&db, "Employee 19", None),
        Vec::<String>::new(),
        "inactive"
    );
    assert_eq!(
        names(&db, "%", None),
        Vec::<String>::new(),
        "no LIKE wildcards"
    );
}

#[test]
fn create_makes_the_employee_and_their_login() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let mut new = input("  Asha Rao ", " Asha.Rao@Example.com ", 9);
    new.phone = " 9123456780 ".into();
    let created = db.create_employee(&new).unwrap();
    assert_eq!(created.username, "asharao");
    let e = &created.employee;
    assert_eq!(
        (
            e.full_name.as_str(),
            e.email.as_str(),
            e.phone.as_str(),
            e.agency_id,
            e.date_of_joining.to_string().as_str(),
            e.profile_photo.as_deref(),
            e.active
        ),
        (
            "Asha Rao",
            "asha.rao@example.com",
            "9123456780",
            9,
            "2026-11-02",
            None,
            true
        )
    );
    let user = db
        .select::<User>("employee_id = ?1", [e.id])
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(user.username, "asharao");
    assert!(user.must_change_password && user.active);
    assert!(bcrypt::verify("9123456780", &user.password_hash).unwrap());
    // Employee logins stay out of the desktop app.
    assert!(db.login("asharao", "9123456780").is_err());
    assert_eq!(names(&db, "asha", Some(9)), ["Asha Rao"]);
}

#[test]
fn usernames_skip_taken_ones_by_the_old_rules() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let make =
        |name: &str, email: &str| db.create_employee(&input(name, email, 3)).unwrap().username;
    // user2 (inactive) and user21 are taken, so the counter goes on to 2.
    assert_eq!(make("User 2", "u2@example.com"), "user22");
    assert_eq!(make("Admin", "admin@example.com"), "admin1");
    assert_eq!(make("Asha Rao", "a1@example.com"), "asharao");
    assert_eq!(make("asha rao", "a2@example.com"), "asharao1");
    assert_eq!(make("ASHA RAO", "a3@example.com"), "asharao2");
}

#[test]
fn create_refuses_bad_input_and_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let before = (
        db.all::<Employee>().unwrap(),
        db.all::<User>().unwrap(),
        db.all::<worksy_core::models::Agency>().unwrap(),
    );
    let cases: Vec<(EmployeeInput, &str)> = vec![
        (
            input(" ", "a@example.com", 3),
            "full_name should not be empty",
        ),
        (
            input("A", "a@example", 3),
            "email must be a valid email address",
        ),
        (
            EmployeeInput {
                phone: "12345a7890".into(),
                ..input("A", "a@example.com", 3)
            },
            "phone must contain exactly 10 digits (numbers only)",
        ),
        (
            EmployeeInput {
                date_of_joining: "2026-02-30".into(),
                ..input("A", "a@example.com", 3)
            },
            "date_of_joining must be a real date written YYYY-MM-DD",
        ),
        (
            input("A", "EMPLOYEE3@example.invalid", 3),
            "An employee with this email already exists",
        ),
        (
            input("A", "employee1@example.invalid", 3),
            "An employee with this email already exists",
        ),
        (input("A", "a@example.com", 1), "Agency not found"),
        (input("A", "a@example.com", 99), "Agency not found"),
        (
            EmployeeInput {
                agency_id: None,
                ..input("A", "a@example.com", 3)
            },
            "Select an existing agency or enter a new agency name",
        ),
        (
            EmployeeInput {
                agency_id: None,
                agency_name: "Fresh agency".into(),
                profile_photo: "http://example.com/a.jpg".into(),
                ..input("A", "a@example.com", 3)
            },
            "Profile Photo URL must use HTTPS.",
        ),
    ];
    for (bad, want) in cases {
        assert_eq!(refusal(db.create_employee(&bad)), want, "{bad:?}");
    }
    let after = (
        db.all::<Employee>().unwrap(),
        db.all::<User>().unwrap(),
        db.all::<worksy_core::models::Agency>().unwrap(),
    );
    assert_eq!(
        after, before,
        "a refused create leaves no agency, employee or user"
    );
}

#[test]
fn create_by_agency_name_reuses_an_agency_in_any_case() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let by_name = |name: &str, email: &str| EmployeeInput {
        agency_id: None,
        agency_name: name.into(),
        ..input("A", email, 0)
    };
    let e = db
        .create_employee(&by_name(" agency 9 ", "a@example.com"))
        .unwrap();
    assert_eq!(e.employee.agency_id, 9);
    assert_eq!(
        refusal(db.create_employee(&by_name("AGENCY 1", "b@example.com"))),
        "Agency not found",
        "an inactive agency is not revived"
    );
}

#[test]
fn update_changes_details_but_not_the_login() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let users_before = db.all::<User>().unwrap();
    let mut edit = input("Employee 3 Renamed", "New3@Example.com", 9);
    edit.phone = "9000000099".into();
    edit.profile_photo = "https://example.com/e3.png".into();
    let e = db.update_employee(3, &edit).unwrap();
    assert_eq!(
        (
            e.full_name.as_str(),
            e.email.as_str(),
            e.phone.as_str(),
            e.agency_id,
            e.profile_photo.as_deref()
        ),
        (
            "Employee 3 Renamed",
            "new3@example.com",
            "9000000099",
            9,
            Some("https://example.com/e3.png")
        )
    );
    assert_eq!(
        db.all::<User>().unwrap(),
        users_before,
        "username and password kept"
    );

    // Its own email is fine; another employee's is not.
    edit.email = "new3@example.com".into();
    db.update_employee(3, &edit).unwrap();
    edit.email = "employee4@example.invalid".into();
    assert_eq!(
        refusal(db.update_employee(3, &edit)),
        "An employee with this email already exists"
    );
    // Clearing the photo stores none.
    edit.email = "new3@example.com".into();
    edit.profile_photo = "  ".into();
    assert_eq!(db.update_employee(3, &edit).unwrap().profile_photo, None);
    assert_eq!(
        refusal(db.update_employee(999, &edit)),
        "Employee not found"
    );
}

#[test]
fn delete_hides_the_employee_and_their_login_and_keeps_history() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let attendance = db.all::<AttendanceRecord>().unwrap();
    let ledger = db.all::<LeaveTransaction>().unwrap();
    let exit_date: Date = "2026-11-20".parse().unwrap();
    db.delete_employee(5, exit_date).unwrap();

    assert!(names(&db, "Employee 5", None).is_empty());
    let e = db.select::<Employee>("id = 5", []).unwrap().pop().unwrap();
    assert!(!e.active, "the row stays, inactive");
    assert_eq!(e.exit_date, Some(exit_date));
    let u = db
        .select::<User>("employee_id = 5", [])
        .unwrap()
        .pop()
        .unwrap();
    assert!(!u.active, "the login is deactivated");
    assert_eq!(db.all::<AttendanceRecord>().unwrap(), attendance);
    assert_eq!(db.all::<LeaveTransaction>().unwrap(), ledger);

    assert_eq!(
        refusal(db.delete_employee(5, exit_date)),
        "Employee not found"
    );
    assert_eq!(
        refusal(db.delete_employee(999, exit_date)),
        "Employee not found"
    );
    // Refuses an exit date before date_of_joining.
    assert_eq!(
        refusal(db.delete_employee(3, "2025-08-31".parse().unwrap())),
        "Exit date cannot be before date of joining (2025-09-01)"
    );
    // The email stays taken, as in the old app (the column is unique).
    assert_eq!(
        refusal(db.create_employee(&input("A", "employee5@example.invalid", 3))),
        "An employee with this email already exists"
    );
}

#[test]
fn update_keeps_exit_date_and_reactivate_clears_it() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let exit_date: Date = "2026-11-10".parse().unwrap();
    db.delete_employee(5, exit_date).unwrap();

    let inactive = db
        .employees_filtered("Employee 5", None, Some(false))
        .unwrap();
    assert_eq!(inactive.len(), 1);
    assert_eq!(inactive[0].employee.exit_date, Some(exit_date));
    assert!(
        db.employees_filtered("Employee 5", None, None)
            .unwrap()
            .len()
            == 1
    );

    // Updating an inactive employee preserves exit_date.
    let updated = db
        .update_employee(
            5,
            &EmployeeInput {
                full_name: "Employee 5 Edited".into(),
                email: "employee5@example.invalid".into(),
                phone: "9000000005".into(),
                agency_id: Some(inactive[0].employee.agency_id),
                date_of_joining: inactive[0].employee.date_of_joining.to_string(),
                ..EmployeeInput::default()
            },
        )
        .unwrap();
    assert!(!updated.active);
    assert_eq!(updated.exit_date, Some(exit_date));

    // Reactivating clears exit_date and turns the login back on.
    let reactivated = db.reactivate_employee(5).unwrap();
    assert!(reactivated.active);
    assert_eq!(reactivated.exit_date, None);
    let u = db
        .select::<User>("employee_id = 5", [])
        .unwrap()
        .pop()
        .unwrap();
    assert!(u.active);
    assert!(!names(&db, "Employee 5 Edited", None).is_empty());

    assert_eq!(
        refusal(db.reactivate_employee(5)),
        "Employee is already active"
    );
    assert_eq!(refusal(db.reactivate_employee(999)), "Employee not found");

    // Refuses reactivating an employee whose agency is inactive (Employee 1's Agency 4).
    db.delete_agency(4).unwrap();
    assert_eq!(
        refusal(db.reactivate_employee(1)),
        "Cannot reactivate an employee whose agency is inactive"
    );
}

/// A JPEG, PNG or WebP header padded to `len` bytes.
fn image(header: &[u8], len: usize) -> Vec<u8> {
    let mut b = header.to_vec();
    b.resize(len, 0);
    b
}

#[test]
fn photos_from_files() {
    let jpeg = image(&[0xFF, 0xD8, 0xFF, 0xE0], 2000);
    let png = image(b"\x89PNG\r\n\x1a\n", PHOTO_MAX_BYTES - 1);
    let webp = image(b"RIFF\0\0\0\0WEBPVP8 ", 500);
    for (bytes, kind) in [(&jpeg, "jpeg"), (&png, "png"), (&webp, "webp")] {
        let url = worksy_core::photo_from_file(bytes).unwrap();
        assert!(
            url.starts_with(&format!("data:image/{kind};base64,")),
            "{kind}"
        );
        assert_eq!(
            worksy_core::photo_bytes(&url).as_ref(),
            Some(bytes),
            "{kind}"
        );
        assert_eq!(
            worksy_core::check_photo(&url).unwrap(),
            Some(url.clone()),
            "{kind}"
        );
    }
    // As the old import: 100 KB is refused, one byte less is not (golden employee/09, /10).
    assert_eq!(
        refusal(worksy_core::photo_from_file(&image(
            b"\x89PNG\r\n\x1a\n",
            PHOTO_MAX_BYTES
        ))),
        "Profile images must be smaller than 100 KB."
    );
    for not_image in [&b"GIF89a......"[..], b"hello", b""] {
        assert_eq!(
            refusal(worksy_core::photo_from_file(not_image)),
            "Profile photos must be JPEG, PNG or WebP images."
        );
    }
}

#[test]
fn photo_text_is_checked_as_the_old_backend_did() {
    use base64::Engine;
    let data = |kind: &str, n: usize| {
        format!(
            "data:image/{kind};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(vec![7u8; n])
        )
    };
    let check = worksy_core::check_photo;
    assert_eq!(check("").unwrap(), None);
    assert_eq!(check("   ").unwrap(), None);
    assert_eq!(
        check(" https://example.com/soham.jpg ").unwrap().as_deref(),
        Some("https://example.com/soham.jpg")
    );
    assert!(check(&data("png", PHOTO_MAX_BYTES - 1)).is_ok());
    assert!(
        check(&data("WEBP", 10)).is_ok(),
        "any case, as the old regex"
    );
    let refused = [
        (
            data("png", PHOTO_MAX_BYTES),
            "Profile images must be smaller than 100 KB.",
        ),
        (
            data("jpeg", 120_000),
            "Profile photo data must be smaller than 100 KB.",
        ),
        (
            data("gif", 10),
            "Profile photos must be JPEG, PNG or WebP images.",
        ),
        (
            "data:image/png;base64,not base64!".into(),
            "Profile photos must be JPEG, PNG or WebP images.",
        ),
        (
            "http://example.com/a.jpg".into(),
            "Profile Photo URL must use HTTPS.",
        ),
        (
            "ftp://example.com/a.jpg".into(),
            "Profile Photo URL must use HTTPS.",
        ),
        (
            "example.com/a.jpg".into(),
            "Profile Photo URL must be a valid HTTPS image URL.",
        ),
        (
            "https:///a.jpg".into(),
            "Profile Photo URL must be a valid HTTPS image URL.",
        ),
        (
            "https://exa mple.com/a.jpg".into(),
            "Profile Photo URL must be a valid HTTPS image URL.",
        ),
    ];
    for (photo, want) in refused {
        assert_eq!(
            refusal(check(&photo)),
            want,
            "{}",
            &photo[..photo.len().min(40)]
        );
    }
}

#[test]
fn the_payroll_details_are_saved_trimmed_and_cleared_when_blank() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let agency = db.agencies("").unwrap()[0].id;
    let mut with = input("Detail Person", "detail.person@example.com", agency);
    with.employee_code = " 88001234 ".into();
    with.department = "TLS".into();
    with.designation = "SDE1".into();
    with.project_code = "P-7".into();
    let e = db.create_employee(&with).unwrap().employee;
    let details = |e: &worksy_core::models::Employee| {
        (
            e.employee_code.clone(),
            e.department.clone(),
            e.designation.clone(),
            e.project_code.clone(),
        )
    };
    let some = |s: &str| Some(s.to_string());
    assert_eq!(
        details(&e),
        (some("88001234"), some("TLS"), some("SDE1"), some("P-7"))
    );
    with.department = "Ops".into();
    with.project_code = "  ".into();
    let e = db.update_employee(e.id, &with).unwrap();
    assert_eq!(
        details(&e),
        (some("88001234"), some("Ops"), some("SDE1"), None)
    );

    // A detail past the cap is refused before anything is written.
    with.designation = "x".repeat(worksy_core::DETAIL_MAX_CHARS + 1);
    assert_eq!(
        refusal(db.update_employee(e.id, &with)),
        format!(
            "Designation must be at most {} characters",
            worksy_core::DETAIL_MAX_CHARS
        )
    );
    let stored = db.all::<worksy_core::models::Employee>().unwrap();
    let stored = stored.iter().find(|x| x.id == e.id).unwrap();
    assert_eq!(stored.designation.as_deref(), Some("SDE1"));
}

#[test]
fn transfer_employee_records_history_and_validates() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let agencies = db.agencies("").unwrap();
    let (a, b) = (agencies[0].id, agencies[1].id);
    let e = db
        .create_employee(&input("Transfer Person", "transfer@example.com", a))
        .unwrap()
        .employee;
    assert_eq!(db.agency_history(e.id).unwrap().len(), 1);

    let nov_16: Date = "2026-11-16".parse().unwrap();
    let nov_15: Date = "2026-11-15".parse().unwrap();
    let nov_02: Date = "2026-11-02".parse().unwrap();

    // Validation refusals leave history untouched.
    assert_eq!(
        refusal(db.transfer_employee(
            e.id,
            a,
            nov_16,
            worksy_core::models::TransferMode::CarryOver,
            "admin"
        )),
        "Employee is already in this agency"
    );
    assert_eq!(
        refusal(db.transfer_employee(
            e.id,
            b,
            "2026-11-01".parse().unwrap(),
            worksy_core::models::TransferMode::CarryOver,
            "admin"
        )),
        "Transfer date cannot be before date of joining (2026-11-02)"
    );
    assert_eq!(
        refusal(db.transfer_employee(
            e.id,
            b,
            nov_02,
            worksy_core::models::TransferMode::CarryOver,
            "admin"
        )),
        "Transfer date must be after the current agency start date (2026-11-02)"
    );
    assert_eq!(
        refusal(db.transfer_employee(
            e.id,
            1,
            nov_16,
            worksy_core::models::TransferMode::CarryOver,
            "admin"
        )),
        "Agency not found"
    );

    let transferred = db
        .transfer_employee(
            e.id,
            b,
            nov_16,
            worksy_core::models::TransferMode::CarryOver,
            "admin",
        )
        .unwrap();
    assert_eq!(transferred.agency_id, b);
    let history = db.agency_history(e.id).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(
        (
            history[0].agency_id,
            history[0].effective_from,
            history[0].effective_to
        ),
        (a, nov_02, Some(nov_15))
    );
    assert_eq!(
        (
            history[1].agency_id,
            history[1].effective_from,
            history[1].effective_to
        ),
        (b, nov_16, None)
    );

    // Once transferred, update_employee cannot silently change agency_id or move joining past transfer.
    let mut direct_change = input("Transfer Person", "transfer@example.com", a);
    assert_eq!(
        refusal(db.update_employee(e.id, &direct_change)),
        "Use the transfer flow to change an employee's agency"
    );
    direct_change.agency_id = Some(b);
    direct_change.date_of_joining = "2026-11-17".into();
    assert_eq!(
        refusal(db.update_employee(e.id, &direct_change)),
        "Date of joining cannot be after the first transfer date (2026-11-16)"
    );

    // Atomic update + transfer back to A on Nov 25.
    let mut edit = input("Transfer Person Renamed", "transfer@example.com", b);
    edit.department = "Ops".into();
    let updated = db
        .update_and_transfer_employee(
            e.id,
            &edit,
            a,
            "2026-11-25".parse().unwrap(),
            worksy_core::models::TransferMode::CarryOver,
            "admin",
        )
        .unwrap();
    assert_eq!(updated.full_name, "Transfer Person Renamed");
    assert_eq!(updated.department.as_deref(), Some("Ops"));
    assert_eq!(updated.agency_id, a);
    assert_eq!(db.agency_history(e.id).unwrap().len(), 3);

    // Inactive employees cannot be transferred.
    db.delete_employee(e.id, "2026-11-30".parse().unwrap())
        .unwrap();
    assert_eq!(
        refusal(db.transfer_employee(
            e.id,
            b,
            "2026-12-01".parse().unwrap(),
            worksy_core::models::TransferMode::CarryOver,
            "admin"
        )),
        "Cannot transfer an inactive employee"
    );
}
