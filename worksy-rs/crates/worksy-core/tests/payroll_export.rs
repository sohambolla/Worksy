//! The payroll attendance export (#69) through the core facade, on a temporary copy of
//! `oracle/fixture.sqlite`: the workbook is read back with calamine and compared cell by cell
//! by position, against the monthly report.

use std::io::Cursor;

use calamine::{Data, Reader, Xlsx};
use worksy_core::models::{AttendanceStatus as S, Date, HolidayKind};
use worksy_core::{
    CODE_LEGEND, DAY_COLUMNS, DETAIL_LABELS, Db, EmployeeInput, Mark, ReportRow, SUMMARY_COLUMNS,
    Scope, WEEKLY_OFF_RULE,
};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

/// The fixture, migrated into a temp dir, today 2026-10-28.
fn fixture() -> (tempfile::TempDir, Db) {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), tmp.path(), false).unwrap();
    let db = Db::open(&report.target).unwrap();
    db.set_today(Some(d("2026-10-28")));
    (tmp, db)
}

/// A sheet's cells as text, by absolute (row, column).
struct Sheet {
    name: String,
    range: calamine::Range<Data>,
}

impl Sheet {
    fn at(&self, row: u32, col: u32) -> String {
        match self.range.get_value((row, col)) {
            None | Some(Data::Empty) => String::new(),
            Some(Data::Float(f)) => format!("{f}"),
            Some(other) => other.to_string(),
        }
    }

    fn row(&self, row: u32, cols: u32) -> Vec<String> {
        (0..cols).map(|c| self.at(row, c)).collect()
    }
}

fn sheets(xlsx: &[u8]) -> Vec<Sheet> {
    let mut wb = Xlsx::new(Cursor::new(xlsx)).unwrap();
    wb.sheet_names()
        .into_iter()
        .map(|name| Sheet {
            range: wb.worksheet_range(&name).unwrap(),
            name,
        })
        .collect()
}

fn summary(r: &ReportRow) -> Vec<String> {
    let c = &r.count;
    [
        r.total_days,
        c.present,
        c.half_day,
        c.weekly_off,
        c.paid_leave,
        c.holiday,
        c.absent,
        r.payable_days(),
    ]
    .iter()
    .map(|v| format!("{v}"))
    .collect()
}

fn mark(db: &Db, id: i64, date: &str, status: S, remarks: Option<&str>) {
    let m = Mark {
        employee_id: id,
        status,
        attendance_type: None,
        remarks: remarks.map(String::from),
    };
    db.mark_attendance(d(date), &[m], "admin").unwrap();
}

/// A new employee with the payroll details in the fixture's first agency.
fn employee(db: &Db, name: &str, email: &str) -> i64 {
    let agency = db.agencies("").unwrap()[0].id;
    db.create_employee(&EmployeeInput {
        full_name: name.into(),
        email: email.into(),
        phone: "9876543210".into(),
        agency_id: Some(agency),
        date_of_joining: "2026-01-01".into(),
        employee_code: "88001234".into(),
        department: "TLS".into(),
        designation: "SDE1".into(),
        project_code: String::new(),
        ..EmployeeInput::default()
    })
    .unwrap()
    .employee
    .id
}

#[test]
fn every_label_header_summary_and_kind_of_day() {
    let (_t, db) = fixture();
    if db.day_kind(d("2026-10-02")).unwrap() == worksy_core::DayKind::Working {
        db.add_holiday(d("2026-10-02"), "Gandhi Jayanti", HolidayKind::Standard)
            .unwrap();
    }
    let e = employee(&db, "Payroll Person", "payroll.person@example.com");
    mark(&db, e, "2026-10-01", S::Present, Some("Gate 2"));
    mark(&db, e, "2026-10-05", S::OnSite, None);
    mark(&db, e, "2026-10-06", S::HalfDay, None);
    mark(&db, e, "2026-10-07", S::PaidLeave, None);
    mark(&db, e, "2026-10-08", S::Absent, None);
    mark(&db, e, "2026-10-09", S::PaidLeave, None);
    mark(&db, e, "2026-10-12", S::HalfDayPl, None);
    mark(&db, e, "2026-10-13", S::CompOff, None);
    mark(&db, e, "2026-10-15", S::HalfDayCo, None);
    // 10-14 stays unmarked; 10-29 onward is after today.

    let x = db
        .attendance_export(2026, 10, &Scope::Employees(vec![e]))
        .unwrap();
    assert_eq!(x.file_name, "attendance_2026-10_payroll-person.xlsx");
    let report = db
        .monthly_report(2026, 10, &Scope::Employees(vec![e]))
        .unwrap();
    let r = &report.rows[0];
    let s = sheets(&x.xlsx);
    assert_eq!(
        s.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["Summary", "Payroll Person"]
    );

    // Summary: one row per employee.
    let mut head = vec!["Emp ID", "Name", "Agency"];
    head.extend(SUMMARY_COLUMNS);
    assert_eq!(s[0].row(0, 11), head);
    let mut want = vec![
        "88001234".to_string(),
        r.name.clone(),
        r.agency_name.clone(),
    ];
    want.extend(summary(r));
    assert_eq!(s[0].row(1, 11), want);
    assert_eq!(s[0].at(2, 0), "");

    let p = &s[1];
    // Rows 1-8: the details.
    let values = [
        "88001234",
        "Payroll Person",
        &r.agency_name,
        "TLS",
        "SDE1",
        "",
        "Sunday, 2nd Saturday, 4th Saturday",
        "2026-10",
    ];
    assert_eq!(WEEKLY_OFF_RULE, values[6]);
    for (row, (label, value)) in (0..).zip(DETAIL_LABELS.iter().zip(values)) {
        assert_eq!(
            (p.at(row, 0), p.at(row, 1)),
            (label.to_string(), value.to_string())
        );
    }
    assert_eq!(
        DETAIL_LABELS,
        [
            "Emp ID",
            "Name",
            "Agency",
            "Department",
            "Designation",
            "Project Code",
            "Weekly Off",
            "Month"
        ]
    );
    assert_eq!(p.row(8, 2), ["", ""]);
    // Rows 10-12: the summary, equal to the monthly report.
    assert_eq!(p.at(9, 0), "Monthly Summary");
    assert_eq!(
        p.row(10, 8),
        [
            "Total Days",
            "Present",
            "Half Day",
            "WO",
            "Paid Leave",
            "Bank Holiday",
            "Absent",
            "Total Payable"
        ]
    );
    assert_eq!(p.row(11, 8), summary(r));
    // Row 14: the legend.
    assert_eq!(
        (p.at(13, 0), p.at(13, 1)),
        ("Code Legend".into(), CODE_LEGEND.into())
    );
    assert!(CODE_LEGEND.starts_with(
        "P=Present, A=Absent, HD=Half Day, WO=Weekly Off, BH=Bank Holiday, PL=Paid Leave"
    ));
    for extra in ["HDPL=", "CO=", "HDCO="] {
        assert!(CODE_LEGEND.contains(extra), "{extra}");
    }
    // Row 16 and a row per day from 17.
    assert_eq!(p.row(15, 6), DAY_COLUMNS);
    assert_eq!(
        DAY_COLUMNS,
        ["Date", "Status", "Code", "In Time", "Out Time", "Remark"]
    );
    let day = |n: u32| p.row(15 + n, 6);
    let lop = |date: &str| {
        let i = d(date).0.format("%d").to_string().parse::<usize>().unwrap() - 1;
        match &r.days[i] {
            worksy_core::ReportDay::Record(rec) => rec.loss_of_pay,
            other => panic!("{date}: {other:?}"),
        }
    };
    let with_lop = |date: &str, remark: &str| {
        let l = lop(date);
        let tag = match l {
            0.0 => String::new(),
            1.0 => "LOP".into(),
            l => format!("{l} LOP"),
        };
        [remark.to_string(), tag]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("; ")
    };
    let want = |date: &str, status: &str, code: &str, remark: &str| {
        vec![
            date.into(),
            status.into(),
            code.into(),
            String::new(),
            String::new(),
            remark.into(),
        ]
    };
    assert_eq!(day(1), want("2026-10-01", "PRESENT", "P", "Gate 2"));
    assert_eq!(
        day(2),
        want("2026-10-02", "BANK_HOLIDAY", "BH", "Gandhi Jayanti")
    );
    assert_eq!(day(3), want("2026-10-03", "ABSENT", "A", "Not marked"));
    assert_eq!(
        day(4),
        want("2026-10-04", "WO", "WO", "Weekly Off (Sunday)")
    );
    assert_eq!(day(5), want("2026-10-05", "PRESENT", "P", "On site"));
    assert_eq!(day(6), want("2026-10-06", "HALF_DAY", "HD", ""));
    assert_eq!(
        day(7),
        want(
            "2026-10-07",
            "PAID_LEAVE",
            "PL",
            &with_lop("2026-10-07", "")
        )
    );
    assert_eq!(day(8), want("2026-10-08", "ABSENT", "A", ""));
    assert_eq!(
        day(10),
        want("2026-10-10", "WO", "WO", "Weekly Off (2nd Saturday)")
    );
    assert_eq!(
        day(12),
        want(
            "2026-10-12",
            "HALF_DAY_PAID_LEAVE",
            "HDPL",
            &with_lop("2026-10-12", "")
        )
    );
    assert_eq!(
        day(13),
        want("2026-10-13", "COMP_OFF", "CO", &with_lop("2026-10-13", ""))
    );
    assert_eq!(day(14), want("2026-10-14", "ABSENT", "A", "Not marked"));
    assert_eq!(
        day(15),
        want(
            "2026-10-15",
            "HALF_DAY_COMP_OFF",
            "HDCO",
            &with_lop("2026-10-15", "")
        )
    );
    assert_eq!(day(17), want("2026-10-17", "ABSENT", "A", "Not marked"));
    assert_eq!(
        day(24),
        want("2026-10-24", "WO", "WO", "Weekly Off (4th Saturday)")
    );
    assert_eq!(
        day(25),
        want("2026-10-25", "WO", "WO", "Weekly Off (Sunday)")
    );
    // After today: blank.
    assert_eq!(day(29), want("2026-10-29", "", "", ""));
    assert_eq!(day(31), want("2026-10-31", "", "", ""));
    assert_eq!(p.at(15 + 32, 0), "");
    // Some leave went past the balance: its LOP is in the remark.
    assert!(
        [
            "2026-10-07",
            "2026-10-09",
            "2026-10-12",
            "2026-10-13",
            "2026-10-15"
        ]
        .iter()
        .any(|d| lop(d) > 0.0),
        "a leave day with LOP"
    );
    assert!(r.count.comp_off > 0.0 || r.count.absent > 0.0);
}

#[test]
fn summary_sheet_then_employees_by_name_per_scope() {
    let (_t, db) = fixture();
    let report = db.monthly_report(2026, 10, &Scope::All).unwrap();
    assert!(report.rows.len() > 2);
    let x = db.attendance_export(2026, 10, &Scope::All).unwrap();
    assert_eq!(x.file_name, "attendance_2026-10_all.xlsx");
    let s = sheets(&x.xlsx);
    assert_eq!(s.len(), report.rows.len() + 1);
    assert_eq!(s[0].name, "Summary");
    let names = worksy_core::sheet_names(report.rows.iter().map(|r| r.name.as_str()));
    for (i, r) in report.rows.iter().enumerate() {
        assert_eq!(s[i + 1].name, names[i]);
        assert_eq!(s[0].at(i as u32 + 1, 1), r.name);
        assert_eq!(
            s[0].row(i as u32 + 1, 11)[3..],
            summary(r)[..],
            "{}",
            r.name
        );
        assert_eq!(s[i + 1].row(11, 8), summary(r), "{}", r.name);
        // Fixture employees have no details: blank, not "null".
        assert_eq!(s[i + 1].at(0, 1), "");
    }

    let agency = report.rows[0].agency_id;
    let x = db
        .attendance_export(2026, 10, &Scope::Agencies(vec![agency]))
        .unwrap();
    let want: Vec<&str> = report
        .rows
        .iter()
        .filter(|r| r.agency_id == agency)
        .map(|r| r.name.as_str())
        .collect();
    let s = sheets(&x.xlsx);
    assert_eq!(s.len(), want.len() + 1);
    for (i, name) in want.iter().enumerate() {
        assert_eq!(s[0].at(i as u32 + 1, 1), *name);
    }
}

#[test]
fn forbidden_characters_and_a_duplicate_name_make_valid_unique_sheets() {
    let (_t, db) = fixture();
    let a = employee(&db, "Ravi: Kumar [Sr]/*?\\", "ravi1@example.com");
    let b = employee(&db, "Ravi Kumar Sr", "ravi2@example.com");
    let long = "Venkata Subramanian Lakshminarayanan Iyer";
    let c = employee(&db, long, "v1@example.com");
    let e = employee(&db, long, "v2@example.com");
    let x = db
        .attendance_export(2026, 10, &Scope::Employees(vec![a, b, c, e]))
        .unwrap();
    let s = sheets(&x.xlsx);
    let names: Vec<&str> = s.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names.len(), 5);
    let mut lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    lower.sort();
    lower.dedup();
    assert_eq!(lower.len(), 5, "unique: {names:?}");
    for n in &names {
        assert!(n.chars().count() <= 31, "{n}");
        assert!(!n.contains(['[', ']', ':', '*', '?', '/', '\\']), "{n}");
        assert!(!n.starts_with('\'') && !n.ends_with('\''), "{n}");
    }
    // The employees are by name; the full name stays in the details block.
    assert!(names.contains(&"Ravi Kumar Sr") && names.contains(&"Ravi Kumar Sr (2)"));
    assert!(
        names
            .iter()
            .any(|n| n.ends_with(" (2)") && n.starts_with("Venkata"))
    );
    let full: Vec<String> = s[1..].iter().map(|s| s.at(1, 1)).collect();
    assert!(full.contains(&"Ravi: Kumar [Sr]/*?\\".to_string()));
    assert_eq!(full.iter().filter(|n| *n == long).count(), 2);
}

#[test]
fn the_grid_stays_as_the_internal_option() {
    let (_t, db) = fixture();
    let grid = db.attendance_grid_export(2026, 10, &Scope::All).unwrap();
    assert_eq!(grid.file_name, "attendance_2026-10_all.xlsx");
    let s = sheets(&grid.xlsx);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].name, "Attendance 2026-10");
}

#[test]
fn the_migration_adds_four_null_details() {
    let (_t, db) = fixture();
    let cols: Vec<String> = db
        .conn()
        .prepare("SELECT name FROM pragma_table_info('employees')")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(cols.windows(4).any(|w| w
        == [
            "employee_code".to_string(),
            "department".to_string(),
            "designation".to_string(),
            "project_code".to_string(),
        ]));
    let set: i64 = db
        .conn()
        .query_row(
            "SELECT count(*) FROM employees WHERE employee_code IS NOT NULL \
             OR department IS NOT NULL OR designation IS NOT NULL OR project_code IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(set, 0);
    assert!(
        !db.all::<worksy_core::models::Employee>()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn mid_month_transfer_splits_payroll_export() {
    let (_t, db) = fixture();
    db.set_today(Some(d("2026-12-02")));
    let agencies = db.agencies("").unwrap();
    let (a, b) = (agencies[0].id, agencies[1].id);
    let e = db
        .create_employee(&EmployeeInput {
            full_name: "Split Payroll".into(),
            email: "split.payroll@example.com".into(),
            phone: "9876543210".into(),
            agency_id: Some(a),
            date_of_joining: "2026-01-01".into(),
            employee_code: "99001122".into(),
            ..EmployeeInput::default()
        })
        .unwrap()
        .employee
        .id;
    for day in 1..=30 {
        let ds = format!("2026-11-{day:02}");
        if !worksy_core::is_weekly_off(d(&ds)) {
            mark(&db, e, &ds, S::Present, None);
        }
    }
    db.transfer_employee(
        e,
        b,
        d("2026-11-16"),
        worksy_core::models::TransferMode::CarryOver,
        "admin",
    )
    .unwrap();

    let exp_a = db
        .attendance_export(2026, 11, &Scope::Agencies(vec![a]))
        .unwrap();
    let s_a = sheets(&exp_a.xlsx);
    let sum_a = &s_a[0];
    let emp_row_a = (1..)
        .find(|&r| sum_a.at(r, 1) == "Split Payroll")
        .expect("employee in A summary");
    assert_eq!(sum_a.at(emp_row_a, 2), agencies[0].name);
    assert_eq!(sum_a.at(emp_row_a, 3), "15"); // Total Days = 15
    assert_eq!(sum_a.at(emp_row_a, 10), "15"); // Total Payable = 15
    let sheet_a = s_a.iter().find(|s| s.name == "Split Payroll").unwrap();
    assert_eq!(sheet_a.at(2, 1), agencies[0].name);
    assert_eq!(sheet_a.at(15 + 13, 2), "P"); // Nov 13 (Friday -> P)
    assert_eq!(sheet_a.at(15 + 15, 2), "WO"); // Nov 15 (Sunday -> WO)
    assert_eq!(sheet_a.at(15 + 16, 2), ""); // Nov 16 -> not in A
    assert_eq!(sheet_a.at(15 + 16, 5), "Not employed");

    let exp_b = db
        .attendance_export(2026, 11, &Scope::Agencies(vec![b]))
        .unwrap();
    let s_b = sheets(&exp_b.xlsx);
    let sum_b = &s_b[0];
    let emp_row_b = (1..)
        .find(|&r| sum_b.at(r, 1) == "Split Payroll")
        .expect("employee in B summary");
    assert_eq!(sum_b.at(emp_row_b, 2), agencies[1].name);
    assert_eq!(sum_b.at(emp_row_b, 3), "15"); // Total Days = 15
    assert_eq!(sum_b.at(emp_row_b, 10), "15"); // Total Payable = 15
    let sheet_b = s_b.iter().find(|s| s.name == "Split Payroll").unwrap();
    assert_eq!(sheet_b.at(2, 1), agencies[1].name);
    assert_eq!(sheet_b.at(15 + 13, 2), ""); // Nov 13 -> not in B
    assert_eq!(sheet_b.at(15 + 13, 5), "Not employed");
    assert_eq!(sheet_b.at(15 + 16, 2), "P"); // Nov 16 -> P in B
}
