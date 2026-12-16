//! The opening-balance template, preview and import (#19) through the core facade: on a
//! temporary copy of `oracle/fixture.sqlite`, and on fresh databases for how the paid-leave
//! reconciliation and the carry-forward rules start from the imported balance.

use calamine::{Data, Reader, Xlsx};
use worksy_core::models::{AttendanceRecord, AttendanceStatus as S, Date, LeaveTransaction};
use worksy_core::{AgencyInput, Db, EmployeeInput, Error, Mark, PolicyInput};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

fn refusal<T: std::fmt::Debug>(r: worksy_core::Result<T>) -> String {
    match r {
        Err(Error::Refused(m)) => m,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The fixture, migrated into a temp dir, today 2026-12-02.
fn fixture() -> (tempfile::TempDir, Db) {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), tmp.path(), false).unwrap();
    let db = Db::open(&report.target).unwrap();
    db.set_today(Some(d("2026-12-02")));
    (tmp, db)
}

/// A workbook with one sheet of rows; a cell that parses as a number is written as one.
fn workbook(sheet: &str, rows: &[&[&str]]) -> Vec<u8> {
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet().set_name(sheet).unwrap();
    for (r, row) in (0u32..).zip(rows) {
        for (c, cell) in (0u16..).zip(row.iter()) {
            match cell.parse::<f64>() {
                Ok(n) => ws.write_number(r, c, n).map(|_| ()),
                Err(_) if cell.is_empty() => Ok(()),
                Err(_) => ws.write_string(r, c, *cell).map(|_| ()),
            }
            .unwrap();
        }
    }
    wb.save_to_buffer().unwrap()
}

fn ledger(db: &Db) -> Vec<LeaveTransaction> {
    db.all::<LeaveTransaction>().unwrap()
}

#[test]
fn template_lists_active_employees_and_reads_back_as_rows_to_fill() {
    let (_t, db) = fixture();
    let xlsx = db.opening_balance_template().unwrap();
    let mut wb: Xlsx<_> = Xlsx::new(std::io::Cursor::new(&xlsx)).unwrap();
    assert_eq!(wb.sheet_names(), ["Balances", "Instructions"]);
    let rows: Vec<Vec<String>> = wb
        .worksheet_range("Balances")
        .unwrap()
        .rows()
        .map(|r| r.iter().map(Data::to_string).collect())
        .collect();
    assert_eq!(rows[0], ["Full Name", "Leave Balance (Days)"]);
    let names: Vec<&str> = rows[1..].iter().map(|r| r[0].as_str()).collect();
    let active = db.employees("", None).unwrap();
    assert_eq!(names.len(), 19);
    assert_eq!(
        names,
        active
            .iter()
            .map(|e| e.employee.full_name.as_str())
            .collect::<Vec<_>>()
    );
    let help = wb.worksheet_range("Instructions").unwrap();
    assert_eq!(
        help.get_value((0, 0)).unwrap().to_string(),
        "Existing leave balance import"
    );

    // Untouched, every row still needs its balance.
    let p = db.preview_opening_balances(&xlsx, "2026-12-02").unwrap();
    assert_eq!((p.rows.len(), p.valid_rows(), p.error_count()), (19, 0, 19));
    assert!(p.rows.iter().all(|r| r.error.as_deref()
        == Some("Leave Balance must be from 0 to 10,000 days with up to two decimal places.")));
}

#[test]
fn preview_checks_every_row_in_the_old_order_and_writes_nothing() {
    let (_t, db) = fixture();
    let before = ledger(&db);
    let xlsx = workbook(
        "Balances",
        &[
            &["Employee Name", "Opening Balance"],
            &["  employee   3 ", "4.25"],
            &["Employee 4", "1,234.5"],
            &["", "2"],
            &["", ""],
            &["Nobody", "2"],
            &["Employee 3", "1"],
            &["Employee 5", "-1"],
            &["Employee 6", "1.005"],
            &["Employee 7", "lots"],
            &["Employee 8", "3"],
            &["Employee 4", "x"],
        ],
    );
    let p = db.preview_opening_balances(&xlsx, "2026-11-30").unwrap();
    assert_eq!(ledger(&db), before, "a preview writes nothing");
    let got: Vec<(u32, Option<&str>)> =
        p.rows.iter().map(|r| (r.row, r.error.as_deref())).collect();
    let bad = "Leave Balance must be from 0 to 10,000 days with up to two decimal places.";
    assert_eq!(
        got,
        [
            (2, None),
            (3, None),
            (4, Some("Full Name is required.")),
            (
                6,
                Some(
                    "No active employee matches this full name. Check the spelling against the Worksy employee record."
                )
            ),
            (
                7,
                Some("This employee appears more than once in the workbook.")
            ),
            (8, Some(bad)),
            (9, Some(bad)),
            (10, Some(bad)),
            (
                11,
                Some("A balance migration has already been applied to this employee.")
            ),
            // A second listing with a bad balance reports the balance.
            (12, Some(bad)),
        ]
    );
    let first = &p.rows[0];
    assert_eq!(first.employee_id, Some(3));
    assert_eq!(first.employee_name.as_deref(), Some("Employee 3"));
    assert_eq!(first.opening_balance, Some(4.25));
    let ledger_3: f64 = before
        .iter()
        .filter(|t| t.employee_id == 3 && t.year == 2026 && t.date <= d("2026-11-30"))
        .map(|t| t.amount)
        .sum();
    assert!((first.current_ledger_balance.unwrap() - ledger_3).abs() < 0.005);
    assert!((first.adjustment.unwrap() - (4.25 - ledger_3)).abs() < 0.005);
    assert_eq!(p.rows[1].opening_balance, Some(1234.5));
    assert_eq!(p.inputs(), [(3, 4.25), (4, 1234.5)]);
}

#[test]
fn preview_refuses_unreadable_or_incomplete_workbooks_whole() {
    let (_t, db) = fixture();
    let ok = workbook(
        "Balances",
        &[&["Full Name", "Balance"], &["Employee 3", "1"]],
    );
    let cases = [
        (
            b"not a workbook".to_vec(),
            "2026-12-02",
            "Could not read this Excel file. Please upload a valid .xlsx workbook.",
        ),
        (
            workbook("Balances", &[&["Full Name"], &["Employee 3"]]),
            "2026-12-02",
            "Missing the Leave Balance (Days) column. Download the Worksy balance template for the expected format.",
        ),
        (
            workbook("Balances", &[&["Who", "Balance"], &["Employee 3", "1"]]),
            "2026-12-02",
            "Missing the Full Name column. Worksy matches each balance to an employee by full name.",
        ),
        (
            workbook("Balances", &[&["Full Name", "Balance"]]),
            "2026-12-02",
            "The workbook does not contain any employee balance rows.",
        ),
        (
            workbook("Balances", &[]),
            "2026-12-02",
            "The workbook needs a Balances sheet with a header row.",
        ),
        (
            ok.clone(),
            "02/12/2026",
            "Choose a valid balance date in YYYY-MM-DD format.",
        ),
        (ok.clone(), "2026-02-30", "Choose a valid balance date."),
        (
            ok,
            "2026-12-03",
            "The balance as-of date cannot be in the future.",
        ),
    ];
    for (xlsx, as_of, want) in cases {
        assert_eq!(refusal(db.preview_opening_balances(&xlsx, as_of)), want);
    }
    // Over 5,000 rows.
    let mut rows: Vec<&[&str]> = vec![&["Full Name", "Balance"]];
    rows.extend(std::iter::repeat_n(&["Employee 3", "1"][..], 5001));
    assert_eq!(
        refusal(db.preview_opening_balances(&workbook("Balances", &rows), "2026-12-02")),
        "The balance workbook can contain at most 5,000 employee rows."
    );
    // Not called Balances: the first sheet is read.
    let other = workbook(
        "Sheet1",
        &[&["Name", "Leaves Balance"], &["Employee 3", "2"]],
    );
    assert_eq!(
        db.preview_opening_balances(&other, "2026-12-02")
            .unwrap()
            .valid_rows(),
        1
    );
}

#[test]
fn import_is_all_or_nothing() {
    let (_t, db) = fixture();
    let before = ledger(&db);
    let cases: [(&[(i64, f64)], &str); 6] = [
        (
            &[(3, 5.0), (8, 2.0)],
            "A balance migration has already been applied to Employee 8.",
        ),
        (&[(3, 5.0), (1, 2.0)], "Employee #1 is no longer active."),
        (
            &[(3, 5.0), (3, 2.0)],
            "Each employee must have a unique, valid Employee ID. Preview the workbook again before importing.",
        ),
        (
            &[(3, 5.0), (4, 0.125)],
            "Employee #4 has an invalid balance. Use 0 to 10,000 days with up to two decimal places.",
        ),
        (
            &[(3, 5.0), (4, f64::NAN)],
            "Employee #4 has an invalid balance. Use 0 to 10,000 days with up to two decimal places.",
        ),
        (
            &[],
            "Provide between 1 and 5,000 employee balances to import.",
        ),
    ];
    for (inputs, want) in cases {
        assert_eq!(
            refusal(db.import_opening_balances("2026-11-30", inputs, "admin")),
            want
        );
        assert_eq!(ledger(&db), before, "{want}: nothing written");
    }

    let done = db
        .import_opening_balances("2026-11-30", &[(3, 5.0), (4, 0.0)], "admin")
        .unwrap();
    assert_eq!(done.len(), 2);
    let added: Vec<_> = ledger(&db)
        .into_iter()
        .filter(|t| !before.contains(t))
        .collect();
    let openings: Vec<_> = added
        .iter()
        .filter(|t| t.kind.as_str() == "OPENING_BALANCE")
        .collect();
    assert_eq!(openings.len(), 2);
    for (o, imported) in openings.iter().zip(&done) {
        assert_eq!(
            (o.employee_id, o.amount, o.date),
            (imported.employee_id, imported.adjustment, d("2026-11-30"))
        );
        assert_eq!(o.created_by.as_deref(), Some("admin"));
    }
    // The balance on the day is the imported one.
    let on = |id| {
        db.paid_leave_balance(id, d("2026-11-30"))
            .unwrap()
            .unwrap()
            .balance
    };
    assert_eq!((on(3), on(4)), (5.0, 0.0));
    assert_eq!(
        refusal(db.import_opening_balances("2026-11-30", &[(3, 5.0)], "admin")),
        "A balance migration has already been applied to Employee 3."
    );
}

/// A fresh database, today 2026-03-10, one agency on `policy`, one employee who joined
/// `joined`.
fn fresh(policy: PolicyInput, joined: &str) -> (tempfile::TempDir, Db, i64) {
    let tmp = tempfile::tempdir().unwrap();
    let db = Db::create(&tmp.path().join("worksy.sqlite")).unwrap();
    db.set_today(Some(d("2026-03-10")));
    let agency = db
        .create_agency(&AgencyInput {
            name: "Agency".into(),
            agency_number: String::new(),
        })
        .unwrap();
    db.create_leave_policy(agency.id, &policy).unwrap();
    let e = db
        .create_employee(&EmployeeInput {
            full_name: "Asha Rao".into(),
            email: "asha@example.com".into(),
            phone: "9876543210".into(),
            agency_id: Some(agency.id),
            date_of_joining: joined.into(),
            ..EmployeeInput::default()
        })
        .unwrap()
        .employee
        .id;
    (tmp, db, e)
}

fn rules(month_carry: bool, year_carry: bool) -> PolicyInput {
    PolicyInput {
        leaves_per_month: 1.0,
        leave_year_start_month: 1,
        leave_year_end_month: 12,
        carry_forward: year_carry,
        max_carry_forward: 0.0,
        month_carry_forward: month_carry,
        max_month_carry_forward: 0.0,
    }
}

#[test]
fn paid_leave_after_the_opening_date_is_reconciled_against_it() {
    let (_t, db, e) = fresh(rules(true, false), "2026-01-01");
    let mark = |date: &str| {
        let m = Mark {
            employee_id: e,
            status: S::PaidLeave,
            attendance_type: None,
            remarks: None,
        };
        db.mark_attendance(d(date), &[m], "admin").unwrap();
    };
    mark("2026-03-05");
    let lop = || {
        db.select::<AttendanceRecord>("employee_id = ?1 AND date = '2026-03-05'", [e])
            .unwrap()[0]
            .loss_of_pay
    };
    assert_eq!(lop(), 0.0, "three accruals cover it");
    // The old system says nothing was left on 1 March.
    db.import_opening_balances("2026-03-01", &[(e, 0.0)], "admin")
        .unwrap();
    assert_eq!(lop(), 1.0, "now loss of pay");
    assert_eq!(
        db.paid_leave_balance(e, d("2026-03-10"))
            .unwrap()
            .unwrap()
            .balance,
        0.0
    );
    // Paid leave on or before the opening date is part of the imported balance.
    let m = Mark {
        employee_id: e,
        status: S::PaidLeave,
        attendance_type: None,
        remarks: None,
    };
    assert_eq!(
        refusal(db.mark_attendance(d("2026-02-20"), &[m], "admin")),
        "Paid Leave on or before 2026-03-01 is already included in Asha Rao's imported balance"
    );
}

#[test]
fn lapses_start_after_the_opening_balance() {
    // Unused leave lapses each month.
    let (_t, db, e) = fresh(rules(false, false), "2026-01-01");
    db.add_adjustment(e, 2.0, d("2026-01-10"), "Old credit", "admin")
        .unwrap();
    db.import_opening_balances("2026-02-15", &[(e, 2.5)], "admin")
        .unwrap();
    let on = |date: &str| db.paid_leave_balance(e, d(date)).unwrap().unwrap();
    // January's lapse is inside the snapshot; February's is from it.
    assert_eq!(on("2026-02-15").balance, 2.5);
    assert_eq!(
        on("2026-02-28").balance,
        2.5,
        "a lapse counts from the next day"
    );
    assert_eq!(
        (on("2026-03-10").balance, on("2026-03-10").lapsed),
        (1.0, 2.5)
    );
    // A balance read writes what is due.
    assert_eq!(db.leave_balance(e, 2026).unwrap().lapsed, 2.5);
    let lapses: Vec<(String, f64)> = db
        .select::<LeaveTransaction>("employee_id = ?1 AND type = 'LAPSE'", [e])
        .unwrap()
        .iter()
        .map(|t| (t.date.to_string(), t.amount))
        .collect();
    assert_eq!(lapses, [("2026-02-28".to_owned(), -2.5)]);
}

#[test]
fn year_carry_starts_after_the_opening_balance() {
    let (_t, db, e) = fresh(rules(true, true), "2025-01-01");
    db.add_adjustment(e, 3.0, d("2025-06-01"), "Old credit", "admin")
        .unwrap();
    // A snapshot on New Year's Day already holds what carried from 2025.
    db.import_opening_balances("2026-01-01", &[(e, 5.0)], "admin")
        .unwrap();
    let on = |date: &str| db.paid_leave_balance(e, d(date)).unwrap().unwrap().balance;
    assert_eq!(on("2026-01-01"), 5.0);
    assert_eq!(on("2026-03-10"), 7.0, "plus February and March");
    assert!(
        db.select::<LeaveTransaction>("employee_id = ?1 AND type = 'CARRY_FORWARD'", [e])
            .unwrap()
            .is_empty()
    );
    let b = db.leave_balance(e, 2026).unwrap();
    assert_eq!((b.carry_forward, b.available), (0.0, 7.0));
}

#[test]
fn april_march_leave_year_across_new_year() {
    let mut policy = rules(true, true);
    (
        policy.leave_year_start_month,
        policy.leave_year_end_month,
        policy.max_carry_forward,
    ) = (4, 3, 3.0);
    let (_t, db, e) = fresh(policy, "2025-04-01");
    db.set_today(Some(d("2026-02-15")));

    // Materialize the 11 monthly accruals from 2025-04-01 through 2026-02-01.
    let initial = db.leave_balance(e, 2026).unwrap();
    assert_eq!(initial.available, 11.0);
    assert_eq!(initial.eligible_months, Some(12));
    assert_eq!(
        db.paid_leave_balance(e, d("2026-02-15"))
            .unwrap()
            .unwrap()
            .balance,
        11.0
    );

    // Without an opening balance, check_available sees all 11.0 days across New Year.
    assert_eq!(
        refusal(db.deduct_leave(e, 11.5, d("2026-02-15"), "Too much", "admin")),
        "Insufficient leave balance: 11.00 available, 11.50 required"
    );

    // Preview and import an opening balance of 4.0 as of 2026-02-15 (ledger is 11.0 -> -7.0).
    let xlsx = workbook(
        "Balances",
        &[&["Full Name", "Leave Balance (Days)"], &["Asha Rao", "4"]],
    );
    let preview = db.preview_opening_balances(&xlsx, "2026-02-15").unwrap();
    assert_eq!(preview.rows[0].current_ledger_balance, Some(11.0));
    assert_eq!(preview.rows[0].adjustment, Some(-7.0));

    let imported = db
        .import_opening_balances("2026-02-15", &[(e, 4.0)], "admin")
        .unwrap();
    assert_eq!(imported[0].adjustment, -7.0);

    // Next day (2026-02-16): paid_leave_balance, leave_balances, ledger, check_available, and
    // reconciliation all agree at 4.0.
    db.set_today(Some(d("2026-02-16")));
    assert_eq!(
        db.paid_leave_balance(e, d("2026-02-16"))
            .unwrap()
            .unwrap()
            .balance,
        4.0
    );
    let list = db.leave_balances(2026, "", None).unwrap();
    assert_eq!(list.len(), 1);
    let b = &list[0];
    assert_eq!((b.accrued, b.adjustments, b.available), (11.0, -7.0, 4.0));
    assert_eq!((b.eligible_months, b.projected_year_end), (Some(12), 3.0));

    let ledger = db.leave_ledger(e, 2026).unwrap();
    let ledger_sum: f64 = ledger.iter().map(|t| t.amount).sum();
    assert!((ledger_sum - 4.0).abs() < 1e-9, "{ledger:?}");

    assert_eq!(
        refusal(db.deduct_leave(e, 4.5, d("2026-02-16"), "Too much", "admin")),
        "Insufficient leave balance: 4.00 available, 4.50 required"
    );
    assert_eq!(
        refusal(db.add_adjustment(e, -4.5, d("2026-02-16"), "Too much", "admin")),
        "Insufficient leave balance: 4.00 available, 4.50 required"
    );
    db.deduct_leave(e, 4.0, d("2026-02-16"), "Encashed", "admin")
        .unwrap();
    assert_eq!(
        db.paid_leave_balance(e, d("2026-02-16"))
            .unwrap()
            .unwrap()
            .balance,
        0.0
    );
    assert_eq!(db.leave_balance(e, 2026).unwrap().available, 0.0);

    // Next leave year (2026-04-01..2027-03-31): March accrues 1.0, carries 1.0 into 2026-04-01.
    db.set_today(Some(d("2026-05-15")));
    let y26 = db.leave_balance(e, 2026).unwrap();
    assert_eq!(
        (y26.carry_forward, y26.accrued, y26.lapsed, y26.available),
        (1.0, 2.0, 0.0, 3.0)
    );
    assert_eq!(
        db.paid_leave_balance(e, d("2026-05-15"))
            .unwrap()
            .unwrap()
            .balance,
        3.0
    );
    let y25 = db.leave_balance(e, 2025).unwrap();
    assert_eq!(
        (y25.accrued, y25.deducted, y25.adjustments, y25.available),
        (12.0, 4.0, -7.0, 1.0)
    );

    // Separate employee: 5 PL days after importing 4.0 cover 4 days and leave 1.0 LOP.
    let agency = db.agencies("").unwrap()[0].id;
    let e2 = db
        .create_employee(&EmployeeInput {
            full_name: "Ravi Kumar".into(),
            email: "ravi@example.com".into(),
            phone: "9876543211".into(),
            agency_id: Some(agency),
            date_of_joining: "2025-04-01".into(),
            ..EmployeeInput::default()
        })
        .unwrap()
        .employee
        .id;
    db.set_today(Some(d("2026-02-15")));
    assert_eq!(db.leave_balance(e2, 2026).unwrap().available, 11.0);
    db.import_opening_balances("2026-02-15", &[(e2, 4.0)], "admin")
        .unwrap();
    db.set_today(Some(d("2026-02-20")));
    for (day, want_lop) in [
        ("2026-02-16", 0.0),
        ("2026-02-17", 0.0),
        ("2026-02-18", 0.0),
        ("2026-02-19", 0.0),
        ("2026-02-20", 1.0),
    ] {
        let m = Mark {
            employee_id: e2,
            status: S::PaidLeave,
            attendance_type: None,
            remarks: None,
        };
        let rec = db
            .mark_attendance(d(day), &[m], "admin")
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(rec.loss_of_pay, want_lop, "{day}");
    }
    assert_eq!(
        db.paid_leave_balance(e2, d("2026-02-20"))
            .unwrap()
            .unwrap()
            .balance,
        0.0
    );
}

#[test]
fn a_sparse_bomb_is_refused_fast_and_a_file_over_the_cap_is_refused_unread() {
    let (_tmp, db) = fixture();
    // CV1000000 (the review's probe), and 40M cells, under calamine's own 100M cap.
    for row in [999_999, 399_999] {
        let mut wb = rust_xlsxwriter::Workbook::new();
        let ws = wb.add_worksheet();
        ws.write_string(0, 0, "x").unwrap();
        ws.write_string(row, 99, "x").unwrap();
        let xlsx = wb.save_to_buffer().unwrap();
        let t = std::time::Instant::now();
        refusal(db.preview_opening_balances(&xlsx, "2026-12-02"));
        assert!(t.elapsed().as_secs() < 1, "{:?}", t.elapsed());
    }
    let huge = vec![0u8; worksy_core::XLSX_MAX_BYTES + 1];
    assert!(refusal(db.preview_opening_balances(&huge, "2026-12-02")).contains("too large"));
}

/// `book` with its sheet XML cut off mid-cell, so reading the cells fails part-way.
fn truncated_sheet(book: &[u8]) -> Vec<u8> {
    use std::io::{Cursor, Read, Write};
    let mut zin = zip::ZipArchive::new(Cursor::new(book)).unwrap();
    let mut zout = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).unwrap();
        let mut data = Vec::new();
        f.read_to_end(&mut data).unwrap();
        let name = f.name().unwrap().into_owned();
        if name == "xl/worksheets/sheet1.xml" {
            let cut = data.windows(4).position(|w| w == b"<c r").unwrap() + 6;
            data.truncate(cut);
        }
        zout.start_file(&name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zout.write_all(&data).unwrap();
    }
    zout.finish().unwrap().into_inner()
}

#[test]
fn a_sheet_that_cannot_be_read_to_the_end_is_refused_as_unreadable() {
    let (_tmp, db) = fixture();
    let xlsx = truncated_sheet(&workbook(
        "Balances",
        &[&["Full Name", "Balance"], &["A", "1"]],
    ));
    assert_eq!(
        refusal(db.preview_opening_balances(&xlsx, "2026-12-02")),
        "Could not read this Excel file. Please upload a valid .xlsx workbook."
    );
}
