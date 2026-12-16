//! The attendance grid export (#20, `Grid (internal)` since #69) through the core facade, on a temporary copy of
//! `oracle/fixture.sqlite`: the workbook is read back with calamine and compared cell by cell
//! with a golden file, with the monthly report, and per scope.

use std::io::Cursor;

use calamine::{Data, Reader, Xlsx};
use worksy_core::models::Date;
use worksy_core::{Db, PAY_COLUMNS, ReportRow, Scope};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);
const GOLDEN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/attendance_export_2026_11.txt"
);

/// The fixture, migrated into a temp dir, today 2026-12-02.
fn fixture() -> (tempfile::TempDir, Db) {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), tmp.path(), false).unwrap();
    let db = Db::open(&report.target).unwrap();
    db.set_today(Some("2026-12-02".parse::<Date>().unwrap()));
    (tmp, db)
}

/// The one sheet's name and cells, as text.
fn sheet(xlsx: &[u8]) -> (String, Vec<Vec<String>>) {
    let mut wb = Xlsx::new(Cursor::new(xlsx)).unwrap();
    let names = wb.sheet_names();
    assert_eq!(names.len(), 1);
    let range = wb.worksheet_range(&names[0]).unwrap();
    let rows = range
        .rows()
        .map(|r| {
            r.iter()
                .map(|c| match c {
                    Data::Float(f) => format!("{f}"),
                    Data::Int(i) => format!("{i}"),
                    Data::Empty => String::new(),
                    other => other.to_string(),
                })
                .collect()
        })
        .collect();
    (names[0].clone(), rows)
}

fn export(db: &Db, scope: &Scope) -> (String, Vec<Vec<String>>) {
    let e = db.attendance_grid_export(2026, 11, scope).unwrap();
    let (_, rows) = sheet(&e.xlsx);
    (e.file_name, rows)
}

fn names(rows: &[Vec<String>]) -> Vec<String> {
    rows[1..].iter().map(|r| r[1].clone()).collect()
}

fn pay(r: &ReportRow) -> Vec<String> {
    let c = &r.count;
    [
        r.total_days,
        c.present,
        c.half_day,
        c.weekly_off,
        c.paid_leave,
        c.comp_off,
        c.holiday,
        c.absent,
        r.payable_days(),
    ]
    .iter()
    .map(|v| format!("{v}"))
    .collect()
}

#[test]
fn every_cell_matches_the_golden_file() {
    let (_t, db) = fixture();
    let e = db.attendance_grid_export(2026, 11, &Scope::All).unwrap();
    assert_eq!(e.file_name, "attendance_2026-11_all.xlsx");
    let (name, rows) = sheet(&e.xlsx);
    let got: String = std::iter::once(name)
        .chain(rows.iter().map(|r| r.join("\t")))
        .map(|l| l + "\n")
        .collect();
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(GOLDEN, &got).unwrap();
    }
    assert_eq!(got, std::fs::read_to_string(GOLDEN).unwrap());
}

#[test]
fn header_is_the_name_columns_the_days_and_the_pay_columns() {
    let (_t, db) = fixture();
    let (_, rows) = export(&db, &Scope::All);
    let mut want: Vec<String> = ["#", "Employee Name", "Agency"].map(String::from).to_vec();
    want.extend((1..=30).map(|d| d.to_string()));
    want.extend(PAY_COLUMNS.map(String::from));
    assert_eq!(rows[0], want);
    // February has 28 days.
    let feb = db.attendance_grid_export(2026, 2, &Scope::All).unwrap();
    assert_eq!(sheet(&feb.xlsx).1[0].len(), 3 + 28 + 9);
}

#[test]
fn totals_equal_the_monthly_report() {
    let (_t, db) = fixture();
    let report = db.monthly_report(2026, 11, &Scope::All).unwrap();
    let (_, rows) = export(&db, &Scope::All);
    assert_eq!(rows.len() - 1, report.rows.len());
    for (i, (row, r)) in rows[1..].iter().zip(&report.rows).enumerate() {
        assert_eq!(row[0], (i + 1).to_string());
        assert_eq!((&row[1], &row[2]), (&r.name, &r.agency_name));
        assert_eq!(row[3 + 30..], pay(r)[..], "{}", r.name);
    }
}

#[test]
fn each_scope_has_only_its_rows() {
    let (_t, db) = fixture();
    let all = db.monthly_report(2026, 11, &Scope::All).unwrap().rows;
    assert!(all.len() > 3);
    let agency = all[0].agency_id;
    let agency_name = all[0].agency_name.clone();
    let of_agency: Vec<String> = all
        .iter()
        .filter(|r| r.agency_id == agency)
        .map(|r| r.name.clone())
        .collect();
    assert!(
        of_agency.len() < all.len(),
        "the fixture has another agency"
    );

    let (file, rows) = export(&db, &Scope::All);
    assert_eq!(file, "attendance_2026-11_all.xlsx");
    assert_eq!(
        names(&rows),
        all.iter().map(|r| r.name.clone()).collect::<Vec<_>>()
    );

    let (file, rows) = export(&db, &Scope::Agencies(vec![agency]));
    assert_eq!(
        file,
        format!(
            "attendance_2026-11_{}.xlsx",
            agency_name.to_lowercase().replace(' ', "-")
        )
    );
    assert_eq!(names(&rows), of_agency);
    assert!(rows[1..].iter().all(|r| r[2] == agency_name));

    let other = all
        .iter()
        .find(|r| r.agency_id != agency)
        .unwrap()
        .agency_id;
    let (file, rows) = export(&db, &Scope::Agencies(vec![agency, other]));
    assert_eq!(file, "attendance_2026-11_2-agencies.xlsx");
    let want: Vec<String> = all
        .iter()
        .filter(|r| r.agency_id == agency || r.agency_id == other)
        .map(|r| r.name.clone())
        .collect();
    assert_eq!(names(&rows), want);

    let picked = [all[2].employee_id, all[0].employee_id];
    let (file, rows) = export(&db, &Scope::Employees(picked.to_vec()));
    assert_eq!(file, "attendance_2026-11_2-employees.xlsx");
    assert_eq!(names(&rows), [all[0].name.clone(), all[2].name.clone()]);

    let one = &all[1];
    let (file, rows) = export(&db, &Scope::Employees(vec![one.employee_id]));
    assert_eq!(
        file,
        format!(
            "attendance_2026-11_{}.xlsx",
            one.name.to_lowercase().replace(' ', "-")
        )
    );
    assert_eq!(names(&rows), std::slice::from_ref(&one.name));
    assert_eq!(rows[1][3 + 30..], pay(one)[..]);
}

#[test]
fn mid_month_transfer_splits_attendance_grid_export() {
    let (_t, db) = fixture();
    let agencies = db.agencies("").unwrap();
    let (a, b) = (agencies[0].id, agencies[1].id);
    let e = db
        .create_employee(&worksy_core::EmployeeInput {
            full_name: "Split Grid".into(),
            email: "split.grid@example.com".into(),
            phone: "9876543210".into(),
            agency_id: Some(a),
            date_of_joining: "2026-01-01".into(),
            ..Default::default()
        })
        .unwrap()
        .employee
        .id;
    for day in 1..=30 {
        let date: Date = format!("2026-11-{day:02}").parse().unwrap();
        if !worksy_core::is_weekly_off(date) {
            db.mark_attendance(
                date,
                &[worksy_core::Mark {
                    employee_id: e,
                    status: worksy_core::models::AttendanceStatus::Present,
                    attendance_type: None,
                    remarks: None,
                }],
                "admin",
            )
            .unwrap();
        }
    }
    db.transfer_employee(
        e,
        b,
        "2026-11-16".parse().unwrap(),
        worksy_core::models::TransferMode::CarryOver,
        "admin",
    )
    .unwrap();

    let (_, rows_a) = export(&db, &Scope::Agencies(vec![a]));
    let row_a = rows_a.iter().find(|r| r[1] == "Split Grid").unwrap();
    assert_eq!(row_a[2], agencies[0].name);
    assert_eq!(row_a[3 + 12], "P"); // Nov 13
    assert_eq!(row_a[3 + 15], ""); // Nov 16 blank
    assert_eq!(row_a[3 + 30], "15"); // Total Days = 15
    assert_eq!(row_a[3 + 30 + 8], "15"); // Payable = 15

    let (_, rows_b) = export(&db, &Scope::Agencies(vec![b]));
    let row_b = rows_b.iter().find(|r| r[1] == "Split Grid").unwrap();
    assert_eq!(row_b[2], agencies[1].name);
    assert_eq!(row_b[3 + 12], ""); // Nov 13 blank
    assert_eq!(row_b[3 + 15], "P"); // Nov 16
    assert_eq!(row_b[3 + 30], "15"); // Total Days = 15
    assert_eq!(row_b[3 + 30 + 8], "15"); // Payable = 15
}
