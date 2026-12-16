//! Paid leave and comp off marked on a weekly off or a holiday (#140, review M5). The owner
//! decided there is no sandwich-rule check: an admin may mark PL, HDPL, CO or HDCO on any
//! off day. The day then counts as the marked status (with its ledger deduction and any loss
//! of pay), not as Weekly Off or Holiday, and deleting the mark gives the calendar day back.

use std::io::Cursor;

use calamine::{Data, Reader, Xlsx};
use worksy_core::models::{
    AttendanceRecord, AttendanceStatus as S, Date, HolidayKind, LeaveTransaction, LedgerKind,
};
use worksy_core::{
    AgencyInput, DayKind, Db, EmployeeInput, Mark, PolicyInput, ReportDay, ReportRow, Scope,
};

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

/// A fresh database, today pinned to 2026-12-02, with one employee (joined 2026-01-01) whose
/// agency accrues 2 days of paid leave a month, so January's balance is exactly 2.
fn setup() -> (tempfile::TempDir, Db, i64) {
    let tmp = tempfile::tempdir().unwrap();
    let db = Db::create(&tmp.path().join("worksy.sqlite")).unwrap();
    db.set_today(Some(d("2026-12-02")));
    let agency = db
        .create_agency(&AgencyInput {
            name: "Agency".into(),
            agency_number: String::new(),
        })
        .unwrap();
    db.create_leave_policy(
        agency.id,
        &PolicyInput {
            leaves_per_month: 2.0,
            leave_year_start_month: 1,
            leave_year_end_month: 12,
            carry_forward: false,
            max_carry_forward: 0.0,
            ..PolicyInput::default()
        },
    )
    .unwrap();
    let e = db
        .create_employee(&EmployeeInput {
            full_name: "Asha Rao".into(),
            email: "asha@example.com".into(),
            phone: "9876543210".into(),
            agency_id: Some(agency.id),
            agency_name: "Agency".into(),
            date_of_joining: "2026-01-01".into(),
            ..EmployeeInput::default()
        })
        .unwrap()
        .employee
        .id;
    (tmp, db, e)
}

fn mark(db: &Db, e: i64, date: &str, status: S) {
    let m = Mark {
        employee_id: e,
        status,
        attendance_type: None,
        remarks: None,
    };
    db.mark_attendance(d(date), &[m], "admin").unwrap();
}

fn record(db: &Db, e: i64, date: &str) -> AttendanceRecord {
    db.select::<AttendanceRecord>("employee_id = ?1 AND date = ?2", (e, date))
        .unwrap()
        .pop()
        .unwrap()
}

/// (loss of pay, net ledger amount in `ledger`) of the record on `date`.
fn state(db: &Db, e: i64, date: &str, ledger: LedgerKind) -> (f64, f64) {
    let r = record(db, e, date);
    let net = db
        .select::<LeaveTransaction>("attendance_record_id = ?1", [r.id])
        .unwrap()
        .iter()
        .filter(|t| t.ledger_kind == ledger)
        .map(|t| t.amount)
        .sum();
    (r.loss_of_pay, net)
}

fn january(db: &Db, e: i64) -> ReportRow {
    db.monthly_report(2026, 1, &Scope::Employees(vec![e]))
        .unwrap()
        .rows
        .remove(0)
}

fn day(row: &ReportRow, n: usize) -> &ReportDay {
    &row.days[n - 1]
}

/// The employee's one row of January's attendance grid: day cells, then the nine pay columns.
fn grid(db: &Db) -> Vec<String> {
    let x = db.attendance_grid_export(2026, 1, &Scope::All).unwrap();
    let mut wb = Xlsx::new(Cursor::new(x.xlsx)).unwrap();
    let name = wb.sheet_names().remove(0);
    wb.worksheet_range(&name)
        .unwrap()
        .rows()
        .nth(1)
        .unwrap()
        .iter()
        .map(|c| match c {
            Data::Float(f) => format!("{f}"),
            Data::Int(i) => format!("{i}"),
            Data::Empty => String::new(),
            other => other.to_string(),
        })
        .collect()
}

/// The export's day cell for January `n` and its nine pay columns.
fn cell(row: &[String], n: usize) -> &str {
    &row[3 + n - 1]
}

fn pay_columns(row: &[String]) -> Vec<String> {
    row[row.len() - 9..].to_vec()
}

fn report_pay(r: &ReportRow) -> Vec<String> {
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
fn pl_over_a_weekend_with_balance_2_deducts_sunday_and_makes_monday_lop() {
    // Fri 9, Sat 10 (2nd Saturday, a weekly off), Sun 11, Mon 12 January 2026.
    let (_t, db, e) = setup();
    let before = january(&db, e);
    assert_eq!(*day(&before, 11), ReportDay::Calendar(DayKind::WeeklyOff));

    mark(&db, e, "2026-01-09", S::PaidLeave);
    mark(&db, e, "2026-01-12", S::PaidLeave);
    // Marked after Monday, but earlier in time: Sunday takes Monday's balance.
    mark(&db, e, "2026-01-11", S::PaidLeave);

    let pl = LedgerKind::PaidLeave;
    assert_eq!(state(&db, e, "2026-01-09", pl), (0.0, -1.0));
    assert_eq!(state(&db, e, "2026-01-11", pl), (0.0, -1.0));
    assert_eq!(
        state(&db, e, "2026-01-12", pl),
        (1.0, 0.0),
        "Monday is LOP 1"
    );

    let after = january(&db, e);
    assert!(matches!(day(&after, 11), ReportDay::Record(r) if r.status == S::PaidLeave));
    assert_eq!(after.count.weekly_off, before.count.weekly_off - 1.0);
    assert_eq!(after.count.paid_leave, 2.0);
    // Fri and Mon were unmarked (absent) days; now only Monday's LOP is.
    assert_eq!(after.count.absent, before.count.absent - 1.0);
    assert_eq!(after.total_days, before.total_days);

    let x = grid(&db);
    assert_eq!(cell(&x, 11), S::PaidLeave.short_code());
    assert_eq!(pay_columns(&x), report_pay(&after));

    // Deleting Sunday's mark refunds it, hands Monday the balance and restores Weekly Off.
    db.delete_attendance(record(&db, e, "2026-01-11").id, "admin")
        .unwrap();
    let pl_net = |date| state(&db, e, date, pl);
    assert_eq!(pl_net("2026-01-12"), (0.0, -1.0));
    let restored = january(&db, e);
    assert_eq!(*day(&restored, 11), ReportDay::Calendar(DayKind::WeeklyOff));
    assert_eq!(restored.count.weekly_off, before.count.weekly_off);
    assert_eq!(restored.count.paid_leave, 2.0, "Fri and Mon");
    assert_eq!(cell(&grid(&db), 11), S::WeeklyOff.short_code());
}

#[test]
fn hdpl_and_hdco_on_a_weekly_off_count_as_marked_not_weekly_off() {
    let (_t, db, e) = setup();
    db.credit_comp_off(e, d("2026-01-05"), 1.0, "Worked", "admin")
        .unwrap();
    let before = january(&db, e);
    mark(&db, e, "2026-01-04", S::HalfDayPl); // Sunday
    mark(&db, e, "2026-01-25", S::HalfDayCo); // Sunday
    assert_eq!(
        state(&db, e, "2026-01-04", LedgerKind::PaidLeave),
        (0.0, -0.5)
    );
    assert_eq!(
        state(&db, e, "2026-01-25", LedgerKind::CompOff),
        (0.0, -0.5)
    );
    let after = january(&db, e);
    assert_eq!(after.count.weekly_off, before.count.weekly_off - 2.0);
    assert_eq!(
        (
            after.count.paid_leave,
            after.count.comp_off,
            after.count.present
        ),
        (0.5, 0.5, 1.0)
    );
}

#[test]
fn pl_on_holidays_deducts_then_is_lop_when_short_and_deleting_restores_the_holiday() {
    let (_t, db, e) = setup();
    for date in ["2026-01-20", "2026-01-21", "2026-01-22"] {
        db.add_holiday(d(date), "Holiday", HolidayKind::Standard)
            .unwrap();
    }
    let before = january(&db, e);
    let pl = LedgerKind::PaidLeave;
    for date in ["2026-01-20", "2026-01-21", "2026-01-22"] {
        mark(&db, e, date, S::PaidLeave);
    }
    assert_eq!(state(&db, e, "2026-01-20", pl), (0.0, -1.0));
    assert_eq!(state(&db, e, "2026-01-21", pl), (0.0, -1.0));
    assert_eq!(
        state(&db, e, "2026-01-22", pl),
        (1.0, 0.0),
        "balance spent: LOP"
    );

    let after = january(&db, e);
    assert_eq!(
        after.count.holiday,
        before.count.holiday - 3.0,
        "no double count"
    );
    assert_eq!(after.count.paid_leave, 2.0);
    assert_eq!(after.count.absent, before.count.absent + 1.0);
    let x = grid(&db);
    assert_eq!(cell(&x, 21), S::PaidLeave.short_code());
    assert_eq!(pay_columns(&x), report_pay(&after));

    for date in ["2026-01-20", "2026-01-21", "2026-01-22"] {
        db.delete_attendance(record(&db, e, date).id, "admin")
            .unwrap();
    }
    let restored = january(&db, e);
    assert!(matches!(
        day(&restored, 21),
        ReportDay::Calendar(DayKind::Holiday(_))
    ));
    assert_eq!(restored.count, before.count);
    assert_eq!(cell(&grid(&db), 21), S::Holiday.short_code());
    // Every deduction was refunded.
    let bal = db.paid_leave_balance(e, d("2026-01-31")).unwrap().unwrap();
    assert_eq!(bal.balance, 2.0);
}

#[test]
fn co_on_holidays_deducts_comp_off_then_is_lop_when_short_and_deleting_restores() {
    let (_t, db, e) = setup();
    db.credit_comp_off(e, d("2026-01-05"), 1.5, "Worked", "admin")
        .unwrap();
    for date in ["2026-01-20", "2026-01-21"] {
        db.add_holiday(d(date), "Holiday", HolidayKind::Standard)
            .unwrap();
    }
    let before = january(&db, e);
    let co = LedgerKind::CompOff;
    mark(&db, e, "2026-01-20", S::CompOff);
    mark(&db, e, "2026-01-21", S::CompOff);
    assert_eq!(state(&db, e, "2026-01-20", co), (0.0, -1.0));
    assert_eq!(state(&db, e, "2026-01-21", co), (0.5, -0.5), "half covered");

    let after = january(&db, e);
    assert_eq!(after.count.holiday, before.count.holiday - 2.0);
    assert_eq!(after.count.comp_off, 1.5);
    assert_eq!(after.count.absent, before.count.absent + 0.5);
    let x = grid(&db);
    assert_eq!(cell(&x, 20), S::CompOff.short_code());
    assert_eq!(pay_columns(&x), report_pay(&after));

    for date in ["2026-01-20", "2026-01-21"] {
        db.delete_attendance(record(&db, e, date).id, "admin")
            .unwrap();
    }
    assert_eq!(january(&db, e).count, before.count);
    assert_eq!(db.comp_off_balance(e, d("2026-01-31")).unwrap(), 1.5);
}
