//! The employee Excel import and template through the core facade, on a copy of the fixture.
//! Rules from `backend/src/employee/employee.service.ts` (`importEmployeesFromExcel`); the
//! golden cases `employee/07`-`10` are replayed in `golden.rs`.

use std::io::Cursor;
use std::path::Path;

use base64::Engine;
use calamine::{Data, Reader, Xlsx};
use rust_xlsxwriter::{Format, Image, Workbook, Worksheet};
use worksy_core::models::{Agency, Employee, User};
use worksy_core::{Db, Error, ImportReport};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);
const TEMPLATE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../Employee-Import-Template.xlsx"
);
/// A 1x1 PNG.
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/bT8AAAAASUVORK5CYII=";

fn fixture_db(dir: &Path) -> Db {
    let report = worksy_core::migrate(Path::new(FIXTURE), dir, false).unwrap();
    Db::open(&report.target).unwrap()
}

/// A one-sheet workbook of text cells; `extra` adds the rest.
fn book(rows: &[&[&str]], extra: impl FnOnce(&mut Worksheet)) -> Vec<u8> {
    let mut wb = Workbook::new();
    let sheet = wb.add_worksheet().set_name("Employees").unwrap();
    for (r, row) in (0u32..).zip(rows) {
        for (c, v) in (0u16..).zip(row.iter()) {
            if !v.is_empty() {
                sheet.write_string(r, c, *v).unwrap();
            }
        }
    }
    extra(sheet);
    wb.save_to_buffer().unwrap()
}

/// Every sheet's cells as text, by sheet name.
fn sheets(xlsx: &[u8]) -> Vec<(String, Vec<Vec<String>>)> {
    let mut wb = Xlsx::new(Cursor::new(xlsx)).unwrap();
    wb.sheet_names()
        .into_iter()
        .map(|name| {
            let range = wb.worksheet_range(&name).unwrap();
            let rows = range
                .rows()
                .map(|r| r.iter().map(Data::to_string).collect())
                .collect();
            (name, rows)
        })
        .collect()
}

fn outcomes(report: &ImportReport) -> Vec<(u32, Result<&str, &str>)> {
    report
        .rows
        .iter()
        .map(|r| (r.row, r.outcome.as_deref().map_err(String::as_str)))
        .collect()
}

fn counts(db: &Db) -> (usize, usize, usize) {
    (
        db.all::<Employee>().unwrap().len(),
        db.all::<User>().unwrap().len(),
        db.all::<Agency>().unwrap().len(),
    )
}

fn refusal<T: std::fmt::Debug>(r: worksy_core::Result<T>) -> String {
    match r {
        Err(Error::Refused(m)) => m,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn the_repo_template_parses_unchanged_and_imports_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let before = counts(&db);
    let xlsx = std::fs::read(TEMPLATE).unwrap();
    assert_eq!(
        db.preview_employee_import(&xlsx).unwrap(),
        ImportReport::default()
    );
    assert_eq!(db.import_employees(&xlsx).unwrap(), ImportReport::default());
    assert_eq!(counts(&db), before);
}

/// The repo template is the old app's; #69 adds the payroll details after its columns and
/// a line about them after the required columns.
#[test]
fn the_written_template_is_the_repo_template_plus_the_payroll_details_and_parses_back() {
    let written = worksy_core::employee_import_template().unwrap();
    let mut repo = sheets(&std::fs::read(TEMPLATE).unwrap());
    repo[0].1[0].extend(["Emp ID", "Department", "Designation", "Project Code"].map(String::from));
    repo[1].1.insert(
        3,
        vec![
            "Optional: Emp ID, Department, Designation and Project Code, shown in the payroll \
             attendance export."
                .into(),
        ],
    );
    assert_eq!(sheets(&written), repo);
    let header = &sheets(&written)[0].1[0];
    assert_eq!(header[6], "Profile Photo URL or Inserted Image (Optional)");

    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    assert_eq!(
        db.import_employees(&written).unwrap(),
        ImportReport::default()
    );
}

#[test]
fn bad_rows_are_skipped_and_listed_and_good_rows_import() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let header: &[&str] = &[
        "Full Name",
        "Email",
        "Phone",
        "Agency Name",
        "Agency ID",
        "Date of Joining",
    ];
    let xlsx = book(
        &[
            header,
            &[
                "Asha Rao",
                "Asha@Example.com",
                "98765 43210",
                "Agency 3",
                "",
                "2026-11-02",
            ],
            &[
                "",
                "nobody@example.com",
                "9876543210",
                "Agency 3",
                "",
                "2026-11-02",
            ],
            &[
                "Ravi Kumar",
                "ravi@example.com",
                "9876543211",
                "",
                "999",
                "2026-11-02",
            ],
            &[
                "Asha Again",
                "asha@example.com",
                "9876543212",
                "Agency 3",
                "",
                "2026-11-02",
            ],
            &[
                "Old Hand",
                "employee3@example.invalid",
                "9876543213",
                "Agency 3",
                "",
                "2026-11-02",
            ],
            &[
                "Late Joiner",
                "late@example.com",
                "9876543214",
                "Agency 3",
                "",
                "31/02/2026",
            ],
            &[],
            &[
                "New Agency Person",
                "nap@example.com",
                "9876543215",
                "Brand New Agency",
                "",
                "05/11/2026",
            ],
            &[
                "Dormant",
                "dormant@example.com",
                "9876543216",
                "Agency 1",
                "",
                "2026-11-02",
            ],
            &["Date Cell", "dc@example.com", "", "agency 4", "", ""],
            &[
                "Bad Phone",
                "bp@example.com",
                "12345",
                "Agency 3",
                "",
                "2026-11-02",
            ],
            &[
                "Bad Id",
                "bid@example.com",
                "9876543217",
                "",
                "abc",
                "2026-11-02",
            ],
            &[
                "No Email",
                "not-an-email",
                "9876543218",
                "Agency 3",
                "",
                "2026-11-02",
            ],
        ],
        |sheet| {
            // Row 11: the phone as a number and the date as a real Excel date.
            sheet.write_number(10, 2, 9876543219.0).unwrap();
            let date = Format::new().set_num_format("dd/mm/yyyy");
            sheet
                .write_number_with_format(10, 5, 46328.0, &date)
                .unwrap();
        },
    );
    let want = vec![
        (2, Ok("asharao")),
        (3, Err("Full Name is required.")),
        (4, Err("Agency not found")),
        (5, Err("This email appears more than once in the workbook.")),
        (6, Err("An employee with this email already exists")),
        (7, Err("Date of Joining is invalid or missing.")),
        (9, Ok("newagencyperson")),
        (10, Err("Agency not found")),
        (11, Ok("datecell")),
        (12, Err("Phone must contain exactly 10 digits.")),
        (13, Err("Agency ID must be a positive whole number.")),
        (14, Err("Enter a valid email address.")),
    ];

    let before = counts(&db);
    let preview = db.preview_employee_import(&xlsx).unwrap();
    assert_eq!(outcomes(&preview), want);
    assert_eq!(counts(&db), before, "a preview saves nothing");
    let first = &preview.rows[0].input;
    assert_eq!(first.email, "asha@example.com");
    assert_eq!(first.phone, "9876543210");
    assert_eq!(preview.rows[8].input.date_of_joining, "2026-11-02");

    let report = db.import_employees(&xlsx).unwrap();
    assert_eq!(outcomes(&report), want);
    assert_eq!((report.created(), report.errors().len()), (3, 9));
    let (e, u, a) = before;
    assert_eq!(counts(&db), (e + 3, u + 3, a + 1), "one new agency");

    let made = db.employees("", None).unwrap();
    let find = |name: &str| made.iter().find(|l| l.employee.full_name == name).unwrap();
    let asha = find("Asha Rao");
    assert_eq!(
        (asha.employee.agency_id, asha.employee.phone.as_str()),
        (3, "9876543210")
    );
    assert_eq!(asha.employee.date_of_joining.to_string(), "2026-11-02");
    let nap = find("New Agency Person");
    assert_eq!(nap.agency_name, "Brand New Agency");
    assert_eq!(nap.employee.date_of_joining.to_string(), "2026-11-05");
    let dc = find("Date Cell");
    assert_eq!(dc.employee.agency_id, 4, "agency names match in any case");
    assert_eq!(dc.employee.phone, "9876543219");
    assert_eq!(dc.employee.date_of_joining.to_string(), "2026-11-02");

    let user = db
        .select::<User>("username = 'asharao'", [])
        .unwrap()
        .pop()
        .unwrap();
    assert!(user.must_change_password);
    assert!(bcrypt::verify("9876543210", &user.password_hash).unwrap());
}

#[test]
fn inserted_images_become_photos_with_the_old_checks() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let png = base64::engine::general_purpose::STANDARD
        .decode(PNG)
        .unwrap();
    let mut big = png.clone();
    big.resize(worksy_core::PHOTO_MAX_BYTES, 0);
    let header: &[&str] = &[
        "Full Name",
        "Email",
        "Phone",
        "Agency",
        "DOJ",
        "Profile Photo",
    ];
    let row = |n: &'static str, email: &'static str, url: &'static str| -> [&'static str; 6] {
        [n, email, "9876543210", "Agency 3", "2026-11-02", url]
    };
    let xlsx = book(
        &[
            header,
            &row("Pic One", "one@example.com", ""),
            &row("Pic Two", "two@example.com", "https://example.com/two.jpg"),
            &row("Pic Three", "three@example.com", ""),
            &row(
                "Pic Four",
                "four@example.com",
                "https://example.com/four.jpg",
            ),
            &row("Pic Five", "five@example.com", ""),
        ],
        |sheet| {
            let small = Image::new_from_buffer(&png).unwrap();
            sheet.insert_image(1, 5, &small).unwrap();
            sheet.insert_image(2, 5, &small).unwrap();
            sheet
                .insert_image(3, 5, &Image::new_from_buffer(&big).unwrap())
                .unwrap();
            // Two images in one row (rust_xlsxwriter keeps one per cell, so the second is
            // pushed down from the row above); an image in another column is ignored.
            sheet.insert_image(5, 5, &small).unwrap();
            sheet.insert_image_with_offset(4, 5, &small, 4, 24).unwrap();
            sheet.insert_image(4, 0, &small).unwrap();
        },
    );
    let report = db.import_employees(&xlsx).unwrap();
    assert_eq!(
        outcomes(&report),
        [
            (2, Ok("picone")),
            (
                3,
                Err("Use either a Profile Photo URL or an inserted image, not both.")
            ),
            (
                4,
                Err("Inserted profile image must be smaller than 100 KB.")
            ),
            (5, Ok("picfour")),
            (6, Err("Insert only one profile image per employee.")),
        ]
    );
    let made = db.employees("Pic", None).unwrap();
    let photo = |name: &str| {
        made.iter()
            .find(|l| l.employee.full_name == name)
            .and_then(|l| l.employee.profile_photo.clone())
    };
    assert_eq!(
        photo("Pic One"),
        Some(format!("data:image/png;base64,{PNG}"))
    );
    assert_eq!(
        photo("Pic Four").as_deref(),
        Some("https://example.com/four.jpg")
    );
}

#[test]
fn a_file_without_the_columns_or_not_xlsx_is_refused_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let before = counts(&db);
    let xlsx = book(&[&["Name", "Phone"], &["Asha Rao", "9876543210"]], |_| {});
    assert_eq!(
        refusal(db.import_employees(&xlsx)),
        "Missing required columns: email, date of joining, agency name. Download the template for the expected format."
    );
    assert_eq!(
        refusal(db.preview_employee_import(b"not a workbook")),
        "Could not read this Excel file. Please upload a valid .xlsx workbook."
    );
    let empty = book(&[], |_| {});
    assert_eq!(
        refusal(db.import_employees(&empty)),
        "The workbook does not contain an Employees sheet with a header row."
    );
    assert_eq!(counts(&db), before);
}

/// The template is the same bytes whenever it is written: no creation time to the second.
#[test]
fn template_bytes_do_not_depend_on_the_clock() {
    let first = worksy_core::employee_import_template().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    assert_eq!(worksy_core::employee_import_template().unwrap(), first);
}

#[test]
fn the_payroll_details_import_when_given_and_stay_null_when_blank() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let xlsx = book(
        &[
            &[
                "Full Name",
                "Email",
                "Phone",
                "Agency Name",
                "Date of Joining",
                "Emp ID",
                "Department",
                "Designation",
                "Project Code",
            ],
            &[
                "Asha Rao",
                "asha.details@example.com",
                "9876543210",
                "Payroll Agency",
                "2026-01-05",
                "88001234",
                " TLS ",
                "SDE1",
                "",
            ],
            &[
                "Bina Das",
                "bina.details@example.com",
                "9876543211",
                "Payroll Agency",
                "2026-01-05",
            ],
            &[
                "Long Code",
                "long.code@example.com",
                "9876543212",
                "Payroll Agency",
                "2026-01-05",
                &"8".repeat(101),
            ],
        ],
        |_| {},
    );
    let report = db.import_employees(&xlsx).unwrap();
    assert_eq!(report.created(), 2, "{:?}", report.errors());
    assert_eq!(
        report.errors(),
        [(4, "Emp ID must be at most 100 characters.")]
    );
    let by_email = |email: &str| {
        db.all::<Employee>()
            .unwrap()
            .into_iter()
            .find(|e| e.email == email)
            .unwrap()
    };
    let asha = by_email("asha.details@example.com");
    assert_eq!(
        (
            asha.employee_code.as_deref(),
            asha.department.as_deref(),
            asha.designation.as_deref(),
            asha.project_code.as_deref()
        ),
        (Some("88001234"), Some("TLS"), Some("SDE1"), None)
    );
    let bina = by_email("bina.details@example.com");
    assert_eq!(
        (
            bina.employee_code,
            bina.department,
            bina.designation,
            bina.project_code
        ),
        (None, None, None, None)
    );
}

/// A tiny workbook whose only cell sits at `CV1000000`: calamine would densify 100M cells.
fn bomb(row: u32) -> Vec<u8> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.write_string(0, 0, "x").unwrap();
    ws.write_string(row, 99, "x").unwrap();
    wb.save_to_buffer().unwrap()
}

#[test]
fn a_sparse_bomb_is_refused_fast_and_a_file_over_the_cap_is_refused_unread() {
    let dir = tempfile::tempdir().unwrap();
    let db = fixture_db(dir.path());
    // CV1000000 (the review's probe), and 40M cells, under calamine's own 100M cap.
    for row in [999_999, 399_999] {
        let xlsx = bomb(row);
        assert!(xlsx.len() < 20_000);
        let t = std::time::Instant::now();
        refusal(db.preview_employee_import(&xlsx));
        refusal(db.import_employees(&xlsx));
        assert!(t.elapsed().as_secs() < 1, "{:?}", t.elapsed());
    }
    let huge = vec![0u8; worksy_core::XLSX_MAX_BYTES + 1];
    assert!(refusal(db.preview_employee_import(&huge)).contains("too large"));
}
