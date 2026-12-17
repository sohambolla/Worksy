//! The employee, leave, comp-off and flag exports (#21) through the facade, on a copy of the
//! fixture. Workbooks are read back with calamine and compared cell by cell with what the
//! other queries return, never as bytes (the files carry real timestamps).

use std::io::Cursor;

use calamine::{Data, Reader, Xlsx};
use worksy_core::models::Date;
use worksy_core::{
    COMP_OFF_COLUMNS, Db, EMPLOYEE_COLUMNS, FLAG_COLUMNS, LEAVE_COLUMNS, LEDGER_COLUMNS, Scope,
};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn fixture() -> (tempfile::TempDir, Db) {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), tmp.path(), false).unwrap();
    let db = Db::open(&report.target).unwrap();
    db.set_today(Some("2026-12-02".parse::<Date>().unwrap()));
    (tmp, db)
}

type Sheet = (String, Vec<Vec<String>>);

/// Every sheet's name and cells, as text.
fn sheets(xlsx: &[u8]) -> Vec<Sheet> {
    let mut wb = Xlsx::new(Cursor::new(xlsx)).unwrap();
    wb.sheet_names()
        .into_iter()
        .map(|name| {
            let range = wb.worksheet_range(&name).unwrap();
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
            (name, rows)
        })
        .collect()
}

fn titles(cols: &[(&str, f64)]) -> Vec<String> {
    cols.iter().map(|(t, _)| t.to_string()).collect()
}

fn ids(rows: &[Vec<String>]) -> Vec<i64> {
    rows[1..].iter().map(|r| r[0].parse().unwrap()).collect()
}

/// An agency with at least two active employees, and those employees' ids by name.
fn agency_with_staff(db: &Db) -> (i64, String, Vec<i64>) {
    for a in db.agencies("").unwrap() {
        let staff: Vec<i64> = db
            .employees("", Some(a.id))
            .unwrap()
            .iter()
            .map(|l| l.employee.id)
            .collect();
        if staff.len() >= 2 && staff.len() < db.employees("", None).unwrap().len() {
            return (a.id, a.name, staff);
        }
    }
    panic!("the fixture has an agency with staff")
}

#[test]
fn employee_export_has_the_old_columns_per_scope() {
    let (_tmp, db) = fixture();
    // An inactive employee is in the master data, as the old export had it.
    let gone = db.employees("", None).unwrap().pop().unwrap().employee;
    db.conn()
        .execute(
            "UPDATE employees SET active = 0, employee_code = '88001234', department = 'TLS', \
             designation = 'SDE1' WHERE id = ?1",
            [gone.id],
        )
        .unwrap();

    let e = db.employee_export(&Scope::All).unwrap();
    assert_eq!(e.file_name, "employee_master_data_all.xlsx");
    let s = sheets(&e.xlsx);
    assert_eq!(s.len(), 1);
    let (name, rows) = &s[0];
    assert_eq!(name, "Employee Master Data");
    assert_eq!(rows[0], titles(&EMPLOYEE_COLUMNS));
    let all = db.all::<worksy_core::models::Employee>().unwrap();
    assert_eq!(rows.len() - 1, all.len());
    let row = rows.iter().find(|r| r[0] == gone.id.to_string()).unwrap();
    assert_eq!(row[1], gone.full_name);
    assert_eq!(row[2], gone.email);
    assert_eq!(row[3], gone.phone);
    assert_eq!(row[6], gone.date_of_joining.to_string());
    assert_eq!(row[7], "Inactive");
    // The payroll details (#69), blank when not set.
    assert_eq!(row[8..12], ["88001234", "TLS", "SDE1", ""]);
    assert!(
        rows[1..]
            .iter()
            .filter(|r| r[0] != gone.id.to_string())
            .all(|r| r[8..12] == ["", "", "", ""])
    );
    let agency = db
        .all::<worksy_core::models::Agency>()
        .unwrap()
        .into_iter()
        .find(|a| a.id == gone.agency_id)
        .unwrap();
    assert_eq!(row[4], agency.name);
    assert_eq!(row[5], agency.agency_number.unwrap_or_default());
    let names: Vec<_> = rows[1..].iter().map(|r| r[1].clone()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "by name");

    let (agency, agency_name, staff) = agency_with_staff(&db);
    let e = db.employee_export(&Scope::Agencies(vec![agency])).unwrap();
    let rows = &sheets(&e.xlsx)[0].1;
    assert!(rows[1..].iter().all(|r| r[4] == agency_name));
    for id in &staff {
        assert!(ids(rows).contains(id));
    }
    assert!(e.file_name.starts_with("employee_master_data_"));

    // One employee: the file is named after them.
    let one = db
        .employee_export(&Scope::Employees(vec![staff[0]]))
        .unwrap();
    assert_eq!(ids(&sheets(&one.xlsx)[0].1), vec![staff[0]]);
    let two = db
        .employee_export(&Scope::Employees(staff[..2].to_vec()))
        .unwrap();
    assert_eq!(two.file_name, "employee_master_data_2-employees.xlsx");
}

#[test]
fn leave_export_matches_the_balances_and_ledger() {
    let (_tmp, db) = fixture();
    let (agency, _, staff) = agency_with_staff(&db);
    db.credit_comp_off(
        staff[0],
        "2026-11-20".parse().unwrap(),
        1.5,
        "Sunday",
        "admin",
    )
    .unwrap();
    let e = db
        .leave_export(2026, &Scope::Agencies(vec![agency]))
        .unwrap();
    assert!(e.file_name.starts_with("leave_report_2026_"));
    let s = sheets(&e.xlsx);
    assert_eq!(s.len(), 2);
    let (name, rows) = &s[0];
    assert_eq!(name, "Leave Balances 2026");
    assert_eq!(rows[0], titles(&LEAVE_COLUMNS));
    // Legacy export.service.ts order: columns A-I unchanged, "Available Balance" in I.
    assert_eq!(
        rows[0][..9],
        [
            "ID",
            "Employee Name",
            "Agency",
            "Date of Joining",
            "Accrued",
            "Deducted",
            "Adjustments",
            "Carry Forward",
            "Available Balance"
        ]
    );
    assert_eq!(rows[0][9..], ["Lapsed", "Comp-Off Balance"]);
    assert_eq!(ids(rows), staff);
    for (r, id) in rows[1..].iter().zip(&staff) {
        let b = db.leave_balance(*id, 2026).unwrap();
        let want: Vec<String> = [
            b.accrued,
            b.deducted,
            b.adjustments,
            b.carry_forward,
            b.available,
            b.lapsed,
        ]
        .iter()
        .map(|v| format!("{v}"))
        .collect();
        assert_eq!(r[1], b.employee_name);
        assert_eq!(r[2], b.agency_name);
        assert_eq!(r[3], b.date_of_joining.to_string());
        assert_eq!(r[4..10], want[..]); // E-J: accrued .. available, lapsed
        let co = db.comp_off_balance(*id, db.today()).unwrap();
        assert_eq!(r[10], format!("{co}"));
    }
    assert_eq!(rows[1][10], "1.5");

    let (name, ledger) = &s[1];
    assert_eq!(name, "Leave Ledger 2026");
    assert_eq!(ledger[0], titles(&LEDGER_COLUMNS));
    let want: usize = staff
        .iter()
        .map(|id| db.leave_ledger(*id, 2026).unwrap().len())
        .sum();
    assert_eq!(ledger.len() - 1, want);
    let first = &db.leave_ledger(staff[0], 2026).unwrap()[0];
    assert_eq!(ledger[1][0], staff[0].to_string());
    assert_eq!(ledger[1][2], first.date.to_string());
    assert_eq!(ledger[1][3], first.kind.as_str());
    assert_eq!(ledger[1][4], format!("{}", first.amount));

    // Lapsed shows up: monthly leave lapses under the agency's policy since January.
    db.conn()
        .execute(
            "UPDATE agency_leave_policies SET month_carry_forward = 0, \
             carry_rules_from = '2026-01-01' WHERE agency_id = ?1 AND active = 1",
            [agency],
        )
        .unwrap();
    let e = db
        .leave_export(2026, &Scope::Employees(vec![staff[1]]))
        .unwrap();
    let rows = &sheets(&e.xlsx)[0].1;
    let b = db.leave_balance(staff[1], 2026).unwrap();
    assert!(b.lapsed > 0.0, "{b:?}");
    assert_eq!(rows[1][9], format!("{}", b.lapsed));
}

#[test]
fn comp_off_export_has_balances_and_history() {
    let (_tmp, db) = fixture();
    let (_, _, staff) = agency_with_staff(&db);
    db.credit_comp_off(
        staff[0],
        "2026-11-20".parse().unwrap(),
        2.0,
        "Sunday",
        "admin",
    )
    .unwrap();
    db.adjust_comp_off(
        staff[0],
        "2026-11-25".parse().unwrap(),
        -0.5,
        "Fix",
        "admin",
    )
    .unwrap();
    let e = db
        .comp_off_export(&Scope::Employees(staff.clone()))
        .unwrap();
    assert_eq!(
        e.file_name,
        format!("comp_off_2026-12-02_{}-employees.xlsx", staff.len())
    );
    let s = sheets(&e.xlsx);
    assert_eq!(s[0].0, "Comp-Off Balances");
    assert_eq!(s[0].1[0], titles(&COMP_OFF_COLUMNS));
    let row = s[0]
        .1
        .iter()
        .find(|r| r[0] == staff[0].to_string())
        .unwrap();
    assert_eq!(row[3], "1.5");
    assert_eq!(s[1].0, "Comp-Off History");
    assert_eq!(s[1].1[0], titles(&LEDGER_COLUMNS));
    let history: Vec<_> = s[1].1[1..]
        .iter()
        .map(|r| (r[2].clone(), r[4].clone(), r[5].clone()))
        .collect();
    assert_eq!(
        history,
        vec![
            ("2026-11-20".into(), "2".into(), "Sunday".into()),
            ("2026-11-25".into(), "-0.5".into(), "Fix".into()),
        ]
    );
}

#[test]
fn flag_export_has_the_old_columns_per_scope() {
    let (_tmp, db) = fixture();
    let (agency, agency_name, staff) = agency_with_staff(&db);
    let other = db
        .employees("", None)
        .unwrap()
        .into_iter()
        .find(|l| l.employee.agency_id != agency)
        .unwrap()
        .employee;
    for (id, at) in [
        (staff[0], "2026-12-01 09:00:00"),
        (other.id, "2026-12-01 10:00:00"),
    ] {
        db.conn()
            .execute(
                "INSERT INTO attendance_flags (employee_id, date, reason, created_at, \
                 updated_at) VALUES (?1, '2026-11-30', 'Left early', ?2, ?2)",
                rusqlite::params![id, at],
            )
            .unwrap();
    }
    let e = db.flag_export(&Scope::All).unwrap();
    assert_eq!(e.file_name, "attendance_flags_all.xlsx");
    let s = sheets(&e.xlsx);
    assert_eq!(s[0].0, "Attendance Flags");
    let rows = &s[0].1;
    assert_eq!(rows[0], titles(&FLAG_COLUMNS));
    assert_eq!(rows.len() - 1, db.flag_counts().unwrap().total);
    // Newest first, as the old export.
    assert_eq!(rows[1][1], other.full_name);
    assert_eq!(rows[1][3], "2026-11-30");
    assert_eq!(rows[1][4], "Left early");
    assert_eq!(rows[1][5], "OPEN");
    assert_eq!(rows[1][8], "2026-12-01T10:00:00.000Z");

    let e = db.flag_export(&Scope::Agencies(vec![agency])).unwrap();
    let rows = &sheets(&e.xlsx)[0].1;
    assert!(rows.len() > 1);
    assert!(rows[1..].iter().all(|r| r[2] == agency_name));
    let e = db.flag_export(&Scope::Employees(vec![other.id])).unwrap();
    let rows = &sheets(&e.xlsx)[0].1;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1][1], other.full_name);
}
