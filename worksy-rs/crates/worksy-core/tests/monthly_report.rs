//! The monthly report (#15) through the core facade: the golden pay cases of spec #1
//! (Total / Absent / Payable), the calendar fallback for days with no record, joining and
//! leaving, scopes, and a query count that doesn't grow with the month or the staff.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rusqlite::trace::{TraceEvent, TraceEventCodes};
use worksy_core::models::{AttendanceStatus as S, Date, HolidayKind};
use worksy_core::{
    AgencyInput, Db, EmployeeInput, Mark, PolicyInput, ReportDay, ReportRow, Scope, is_weekly_off,
};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

/// A fresh database, today pinned to 2026-12-02, with one agency accruing 1 day a month.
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
            leaves_per_month: 1.0,
            ..PolicyInput::default()
        },
    )
    .unwrap();
    (tmp, db, agency.id)
}

fn employee(db: &Db, agency: i64, n: usize, joined: &str) -> i64 {
    db.create_employee(&EmployeeInput {
        full_name: format!("Employee {n:02}"),
        email: format!("e{n}@example.com"),
        phone: "9876543210".into(),
        agency_id: Some(agency),
        date_of_joining: joined.into(),
        ..EmployeeInput::default()
    })
    .unwrap()
    .employee
    .id
}

fn mark(db: &Db, id: i64, date: &str, status: S) {
    let m = Mark {
        employee_id: id,
        status,
        attendance_type: None,
        remarks: None,
    };
    db.mark_attendance(d(date), &[m], "admin").unwrap();
}

/// Marks every working day of November 2026 present (it has no standard holiday).
fn present_all_november(db: &Db, id: i64) {
    for day in 1..=30 {
        let date = format!("2026-11-{day:02}");
        if !is_weekly_off(d(&date)) {
            mark(db, id, &date, S::Present);
        }
    }
}

fn november(db: &Db, id: i64) -> ReportRow {
    let mut r = db
        .monthly_report(2026, 11, &Scope::Employees(vec![id]))
        .unwrap();
    assert_eq!(r.rows.len(), 1);
    r.rows.remove(0)
}

/// Total, Present, Half Day, Weekly Off, Paid Leave, Comp Off, Holiday, Absent, Payable.
fn columns(r: &ReportRow) -> [f64; 9] {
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
}

/// A November joiner: 1 day of paid leave for the month, a full month of present days, then
/// `marks` on top.
fn joiner_in_november(marks: &[(&str, S)]) -> (tempfile::TempDir, Db, ReportRow) {
    let (tmp, db, agency) = setup();
    let e = employee(&db, agency, 1, "2026-11-01");
    present_all_november(&db, e);
    for &(date, status) in marks {
        mark(&db, e, date, status);
    }
    let row = november(&db, e);
    (tmp, db, row)
}

#[test]
fn a_month_all_present() {
    let (_t, _db, r) = joiner_in_november(&[]);
    // 23 working days, Sundays and the 2nd and 4th Saturdays (14th, 28th) off.
    assert_eq!(columns(&r), [30., 23., 0., 7., 0., 0., 0., 0., 30.]);
    assert_eq!(r.unmarked(), 0);
}

#[test]
fn full_pl_cover() {
    let (_t, _db, r) = joiner_in_november(&[("2026-11-10", S::PaidLeave)]);
    assert_eq!(columns(&r), [30., 22., 0., 7., 1., 0., 0., 0., 30.]);
}

#[test]
fn two_pl_over_balance() {
    let pl = S::PaidLeave;
    let (_t, _db, r) =
        joiner_in_november(&[("2026-11-10", pl), ("2026-11-11", pl), ("2026-11-12", pl)]);
    // One day covered; the two past the balance are loss of pay, not Paid Leave.
    assert_eq!(columns(&r), [30., 20., 0., 7., 1., 0., 0., 2., 28.]);
}

#[test]
fn one_uncovered_half_day() {
    let (_t, _db, r) = joiner_in_november(&[("2026-11-10", S::HalfDay)]);
    assert_eq!(columns(&r), [30., 22.5, 1., 7., 0., 0., 0., 0.5, 29.5]);
}

#[test]
fn hdpl_with_balance() {
    let (_t, _db, r) = joiner_in_november(&[("2026-11-10", S::HalfDayPl)]);
    assert_eq!(columns(&r), [30., 22.5, 0., 7., 0.5, 0., 0., 0., 30.]);
}

#[test]
fn hdpl_without_balance() {
    // The PL on the 10th takes the month's one day; the HDPL after it has nothing left.
    let (_t, _db, r) =
        joiner_in_november(&[("2026-11-10", S::PaidLeave), ("2026-11-11", S::HalfDayPl)]);
    assert_eq!(columns(&r), [30., 21.5, 0., 7., 1., 0., 0., 0.5, 29.5]);
}

#[test]
fn comp_off_with_and_without_balance() {
    let (_t, db, agency) = setup();
    let e = employee(&db, agency, 1, "2026-11-01");
    present_all_november(&db, e);
    db.credit_comp_off(e, d("2026-11-01"), 1.5, "Worked a Sunday", "admin")
        .unwrap();
    mark(&db, e, "2026-11-10", S::CompOff);
    assert_eq!(
        columns(&november(&db, e)),
        [30., 22., 0., 7., 0., 1., 0., 0., 30.]
    );
    // 0.5 left: the HDCO takes it, so the next comp off is all loss of pay.
    mark(&db, e, "2026-11-11", S::HalfDayCo);
    mark(&db, e, "2026-11-12", S::CompOff);
    assert_eq!(
        columns(&november(&db, e)),
        [30., 20.5, 0., 7., 0., 1.5, 0., 1., 29.]
    );
}

#[test]
fn weekly_off_saturdays_in_months_with_four_and_five() {
    let (_t, db, agency) = setup();
    let e = employee(&db, agency, 1, "2026-01-01");
    let report = |month| {
        db.monthly_report(2026, month, &Scope::All)
            .unwrap()
            .rows
            .remove(0)
    };
    // November: Saturdays 7, 14, 21, 28; the 14th and 28th are off, with 5 Sundays.
    let nov = report(11);
    assert_eq!(columns(&nov), [30., 0., 0., 7., 0., 0., 0., 23., 7.]);
    for (day, off) in [(7, false), (14, true), (21, false), (28, true)] {
        let want = if off {
            ReportDay::Calendar(worksy_core::DayKind::WeeklyOff)
        } else {
            ReportDay::Unmarked
        };
        assert_eq!(nov.days[day - 1], want, "November {day}");
    }
    // August: Saturdays 1, 8, 15, 22, 29; only the 8th and 22nd are off, with 5 Sundays.
    // The 15th, a working 3rd Saturday, is Independence Day.
    let aug = report(8);
    assert_eq!(columns(&aug), [31., 0., 0., 7., 0., 0., 1., 23., 8.]);
    assert_eq!(aug.unmarked(), 23);
    for day in [1, 29] {
        assert_eq!(aug.days[day - 1], ReportDay::Unmarked, "August {day}");
    }
    assert_eq!(aug.employee_id, e);
}

#[test]
fn a_holiday_on_a_weekly_off_counts_as_holiday() {
    let (_t, db, agency) = setup();
    let e = employee(&db, agency, 1, "2026-01-01");
    db.add_holiday(d("2026-11-08"), "Sunday holiday", HolidayKind::Standard)
        .unwrap();
    // An optional holiday stays a working day.
    db.add_holiday(d("2026-11-12"), "Optional", HolidayKind::Optional)
        .unwrap();
    let r = november(&db, e);
    assert_eq!(columns(&r), [30., 0., 0., 6., 0., 0., 1., 23., 7.]);
    assert!(matches!(
        &r.days[7],
        ReportDay::Calendar(worksy_core::DayKind::Holiday(name)) if name == "Sunday holiday"
    ));
}

#[test]
fn a_record_overrides_the_calendar() {
    let (_t, db, agency) = setup();
    let e = employee(&db, agency, 1, "2026-11-01");
    present_all_november(&db, e);
    db.add_holiday(d("2026-11-20"), "Holiday", HolidayKind::Standard)
        .unwrap();
    // Worked a Sunday, and worked the holiday: both Present, not Weekly Off or Holiday.
    mark(&db, e, "2026-11-01", S::Present);
    let r = november(&db, e);
    assert_eq!(columns(&r), [30., 24., 0., 6., 0., 0., 0., 0., 30.]);
    // A weekly off marked absent is absent.
    mark(&db, e, "2026-11-08", S::Absent);
    assert_eq!(
        columns(&november(&db, e)),
        [30., 24., 0., 5., 0., 0., 0., 1., 29.]
    );
}

#[test]
fn unmarked_working_days_are_absent() {
    let (_t, db, agency) = setup();
    let e = employee(&db, agency, 1, "2026-11-01");
    present_all_november(&db, e);
    let id = db
        .select::<worksy_core::models::AttendanceRecord>(
            "employee_id = ?1 AND date = '2026-11-10'",
            [e],
        )
        .unwrap()[0]
        .id;
    db.delete_attendance(id, "admin").unwrap();
    let r = november(&db, e);
    assert_eq!(columns(&r), [30., 22., 0., 7., 0., 0., 0., 1., 29.]);
    assert_eq!(r.unmarked(), 1);
    assert_eq!(r.days[9], ReportDay::Unmarked);
}

#[test]
fn days_before_joining_and_after_leaving_are_not_counted() {
    let (_t, db, agency) = setup();
    let joiner = employee(&db, agency, 1, "2026-11-16");
    let leaver = employee(&db, agency, 2, "2026-01-01");
    let gone = employee(&db, agency, 3, "2026-01-01");
    let future = employee(&db, agency, 4, "2026-12-01");
    // Deactivated on the 20th; `gone` in October.
    db.delete_employee(leaver, d("2026-11-20")).unwrap();
    db.delete_employee(gone, d("2026-10-31")).unwrap();
    let report = db.monthly_report(2026, 11, &Scope::All).unwrap();
    let ids: Vec<i64> = report.rows.iter().map(|r| r.employee_id).collect();
    assert_eq!(
        ids,
        [joiner, leaver],
        "{future} has not joined, {gone} left"
    );
    // 16th to 30th: Sundays 22, 29 and the 4th Saturday 28 are off; 12 unmarked days.
    assert_eq!(
        columns(&report.rows[0]),
        [15., 0., 0., 3., 0., 0., 0., 12., 3.]
    );
    assert_eq!(report.rows[0].days[15], ReportDay::Unmarked);
    assert_eq!(report.rows[0].days[14], ReportDay::NotEmployed);
    assert_eq!(report.rows[0].days[0], ReportDay::NotEmployed);
    // 1st to 20th: Sundays 1, 8, 15 and the 2nd Saturday 14 are off.
    assert_eq!(
        columns(&report.rows[1]),
        [20., 0., 0., 4., 0., 0., 0., 16., 4.]
    );
    assert_eq!(report.rows[1].days[20], ReportDay::NotEmployed);
}

#[test]
fn exit_date_drives_report_and_survives_later_updates() {
    let (_t, db, agency) = setup();
    db.set_today(Some(d("2026-12-03")));
    let id = employee(&db, agency, 1, "2026-01-01");
    db.delete_employee(id, d("2026-11-10")).unwrap();

    let nov = db
        .monthly_report(2026, 11, &Scope::Employees(vec![id]))
        .unwrap();
    assert_eq!(nov.rows.len(), 1);
    assert_eq!(nov.rows[0].total_days, 10.0);
    assert!(
        db.monthly_report(2026, 12, &Scope::Employees(vec![id]))
            .unwrap()
            .rows
            .is_empty(),
        "employee left in November, so December excludes them even though deactivated in December"
    );

    // Editing the inactive employee later updates updated_at without changing exit_date or
    // rewriting November's report.
    db.update_employee(
        id,
        &EmployeeInput {
            full_name: "Employee 01 Updated".into(),
            email: "e1@example.invalid".into(),
            phone: "9000000001".into(),
            agency_id: Some(agency),
            date_of_joining: "2026-01-01".into(),
            ..EmployeeInput::default()
        },
    )
    .unwrap();
    db.conn()
        .execute(
            "UPDATE employees SET updated_at = '2026-12-15 00:10:00' WHERE id = ?1",
            [id],
        )
        .unwrap();

    let e = db
        .select::<worksy_core::models::Employee>("id = ?1", [id])
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(e.exit_date, Some(d("2026-11-10")));
    let nov_after = db
        .monthly_report(2026, 11, &Scope::Employees(vec![id]))
        .unwrap();
    assert_eq!(nov_after.rows[0].total_days, 10.0);
    assert!(
        db.monthly_report(2026, 12, &Scope::Employees(vec![id]))
            .unwrap()
            .rows
            .is_empty()
    );

    // Reactivating clears exit_date.
    let reactivated = db.reactivate_employee(id).unwrap();
    assert!(reactivated.active);
    assert_eq!(reactivated.exit_date, None);
    let nov_reactivated = db
        .monthly_report(2026, 11, &Scope::Employees(vec![id]))
        .unwrap();
    assert_eq!(nov_reactivated.rows[0].total_days, 30.0);
}

#[test]
fn scopes() {
    let (_t, db, agency) = setup();
    let other = db
        .create_agency(&AgencyInput {
            name: "Other".into(),
            agency_number: String::new(),
        })
        .unwrap()
        .id;
    let a = employee(&db, agency, 1, "2026-01-01");
    let b = employee(&db, other, 2, "2026-01-01");
    let c = employee(&db, other, 3, "2026-01-01");
    let ids = |scope: Scope| {
        db.monthly_report(2026, 11, &scope)
            .unwrap()
            .rows
            .iter()
            .map(|r| r.employee_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(Scope::All), [a, b, c]);
    assert_eq!(ids(Scope::Agencies(vec![other])), [b, c]);
    assert_eq!(ids(Scope::Employees(vec![c, a])), [a, c]);
    assert_eq!(ids(Scope::Employees(vec![b])), [b]);
    assert_eq!(ids(Scope::Agencies(vec![])), Vec::<i64>::new());
    let r = db.monthly_report(2026, 11, &Scope::All).unwrap();
    assert_eq!(r.rows[1].agency_name, "Other");
    assert_eq!(r.calendar.len(), 30);
}

/// Statements a report runs: the same for a 28-, 30- and 31-day month, and the same for the
/// fixture's staff as for one employee.
#[test]
fn the_query_count_does_not_grow_with_the_days() {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), tmp.path(), false).unwrap();
    let mut db = Db::open(&report.target).unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let seen = count.clone();
    db.conn_mut()
        .trace_v2(
            TraceEventCodes::SQLITE_TRACE_STMT,
            Some(move |e: TraceEvent<'_>| {
                if let TraceEvent::Stmt(..) = e {
                    seen.fetch_add(1, Ordering::Relaxed);
                }
            }),
        )
        .unwrap();
    let queries = |month: u32, scope: Scope| {
        count.store(0, Ordering::Relaxed);
        let r = db.monthly_report(2026, month, &scope).unwrap();
        (count.load(Ordering::Relaxed), r.rows.len())
    };
    let (feb, staff) = queries(2, Scope::All);
    assert!(staff > 10, "the fixture's staff: {staff}");
    assert_eq!(queries(11, Scope::All).0, feb);
    assert_eq!(queries(12, Scope::All).0, feb);
    assert_eq!(queries(11, Scope::Employees(vec![3])).0, feb);
    assert!(feb <= 4, "{feb} statements");
}

/// A month for every employee on the fixture loads in under 100 ms in a release build
/// (`cargo test --release`); debug builds only report the time.
#[test]
fn a_month_loads_fast() {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), tmp.path(), false).unwrap();
    let db = Db::open(&report.target).unwrap();
    let start = std::time::Instant::now();
    let r = db.monthly_report(2026, 11, &Scope::All).unwrap();
    let took = start.elapsed();
    assert!(!r.rows.is_empty());
    eprintln!("November 2026, {} employees: {took:?}", r.rows.len());
    if !cfg!(debug_assertions) {
        assert!(took.as_millis() < 100, "{took:?}");
    }
}

/// With today pinned to Wednesday 18 November, the unmarked days after it count toward
/// nothing (not Absent, not in Total), even weekly offs; a recorded future day, planned
/// paid leave on the 25th, counts as usual. Today itself and the days before still count.
#[test]
fn unmarked_future_days_count_toward_nothing() {
    let (_t, db, agency) = setup();
    db.set_today(Some(d("2026-11-18")));
    let e = employee(&db, agency, 1, "2026-11-01");
    for day in 1..=18 {
        let date = format!("2026-11-{day:02}");
        if day != 17 && !is_weekly_off(d(&date)) {
            mark(&db, e, &date, S::Present);
        }
    }
    mark(&db, e, "2026-11-25", S::PaidLeave);
    let r = november(&db, e);
    // 1st–18th: Sundays 1, 8, 15 and the 2nd Saturday 14 off, the 17th unmarked; plus the
    // 25th's paid leave.
    assert_eq!(columns(&r), [19., 13., 0., 4., 1., 0., 0., 1., 18.]);
    assert_eq!(r.unmarked(), 1);
    assert_eq!(r.days[16], ReportDay::Unmarked, "the 17th is past");
    assert!(matches!(r.days[17], ReportDay::Record(_)), "today counts");
    assert_eq!(r.days[18], ReportDay::Future, "the 19th");
    assert_eq!(
        r.days[21],
        ReportDay::Future,
        "Sunday the 22nd: not Weekly Off yet"
    );
    assert!(matches!(r.days[24], ReportDay::Record(_)), "planned leave");
    // Today unmarked is still a working day gone by.
    db.set_today(Some(d("2026-11-17")));
    assert_eq!(november(&db, e).days[16], ReportDay::Unmarked);
}

#[test]
fn mid_month_transfer_splits_agency_scoped_reports() {
    let (_t, db, agency_a) = setup();
    let agency_b = db
        .create_agency(&AgencyInput {
            name: "Agency B".into(),
            agency_number: String::new(),
        })
        .unwrap()
        .id;
    db.create_leave_policy(
        agency_b,
        &PolicyInput {
            leaves_per_month: 2.0,
            ..PolicyInput::default()
        },
    )
    .unwrap();

    let e = employee(&db, agency_a, 1, "2026-01-01");
    present_all_november(&db, e);
    // Absent on Nov 10 (under A) and Absent on Nov 20 (under B).
    mark(&db, e, "2026-11-10", S::Absent);
    mark(&db, e, "2026-11-20", S::Absent);
    db.transfer_employee(
        e,
        agency_b,
        d("2026-11-16"),
        worksy_core::models::TransferMode::CarryOver,
        "admin",
    )
    .unwrap();

    // Nov 1..=15: 15 total days. Sundays 1, 8, 15 and 2nd Saturday 14 = 4 weekly offs;
    // 11 working days (10 Present, 1 Absent on Nov 10). Payable = 14.
    let rep_a = db
        .monthly_report(2026, 11, &Scope::Agencies(vec![agency_a]))
        .unwrap();
    assert_eq!(rep_a.rows.len(), 1);
    let row_a = &rep_a.rows[0];
    assert_eq!(row_a.agency_id, agency_a);
    assert_eq!(row_a.agency_name, "Agency");
    assert_eq!(columns(row_a), [15., 10., 0., 4., 0., 0., 0., 1., 14.]);
    assert!(matches!(row_a.days[12], ReportDay::Record(_))); // Nov 13 (Fri)
    assert_eq!(
        row_a.days[14],
        ReportDay::Calendar(worksy_core::DayKind::WeeklyOff) // Nov 15 (Sun)
    );
    assert_eq!(row_a.days[15], ReportDay::NotEmployed);
    assert_eq!(row_a.days[29], ReportDay::NotEmployed);

    // Nov 16..=30: 15 total days. Sundays 22, 29 and 4th Saturday 28 = 3 weekly offs;
    // 12 working days (11 Present, 1 Absent on Nov 20). Payable = 14.
    let rep_b = db
        .monthly_report(2026, 11, &Scope::Agencies(vec![agency_b]))
        .unwrap();
    assert_eq!(rep_b.rows.len(), 1);
    let row_b = &rep_b.rows[0];
    assert_eq!(row_b.agency_id, agency_b);
    assert_eq!(row_b.agency_name, "Agency B");
    assert_eq!(columns(row_b), [15., 11., 0., 3., 0., 0., 0., 1., 14.]);
    assert_eq!(row_b.days[0], ReportDay::NotEmployed);
    assert_eq!(row_b.days[14], ReportDay::NotEmployed);
    assert!(matches!(row_b.days[15], ReportDay::Record(_)));

    // Combined scope [A, B] or All shows one 30-day row with the latest agency in the month.
    let rep_ab = db
        .monthly_report(2026, 11, &Scope::Agencies(vec![agency_a, agency_b]))
        .unwrap();
    assert_eq!(rep_ab.rows.len(), 1);
    assert_eq!(rep_ab.rows[0].agency_id, agency_b);
    assert_eq!(
        columns(&rep_ab.rows[0]),
        [30., 21., 0., 7., 0., 0., 0., 2., 28.]
    );

    // October belongs wholly to A; December belongs wholly to B.
    let oct_a = db
        .monthly_report(2026, 10, &Scope::Agencies(vec![agency_a]))
        .unwrap();
    assert_eq!(oct_a.rows[0].total_days, 31.0);
    assert!(
        db.monthly_report(2026, 10, &Scope::Agencies(vec![agency_b]))
            .unwrap()
            .rows
            .is_empty()
    );
    assert!(
        db.monthly_report(2026, 12, &Scope::Agencies(vec![agency_a]))
            .unwrap()
            .rows
            .is_empty()
    );
    let dec_b = db
        .monthly_report(2026, 12, &Scope::Agencies(vec![agency_b]))
        .unwrap();
    assert_eq!(dec_b.rows[0].total_days, 2.0); // today is 2026-12-02
}
