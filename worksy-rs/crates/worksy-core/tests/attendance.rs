//! Attendance by date (#11) through the core facade, on a temp copy of `oracle/fixture.sqlite`.

use worksy_core::models::{
    AttendanceHistory, AttendanceRecord, AttendanceStatus as S, AttendanceType, Date, HistoryAction,
};
use worksy_core::{DayKind, Db, Mark};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn fixture() -> (tempfile::TempDir, Db) {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), &tmp.path().join("data"), false).unwrap();
    let db = Db::open(&report.target).unwrap();
    (tmp, db)
}

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

fn mark(employee_id: i64, status: S) -> Mark {
    Mark {
        employee_id,
        status,
        attendance_type: None,
        remarks: None,
    }
}

/// History rows as (before, after, action, changed_by, remarks).
type Change = (
    Option<S>,
    Option<S>,
    HistoryAction,
    Option<String>,
    Option<String>,
);

fn changes(h: &[AttendanceHistory]) -> Vec<Change> {
    h.iter()
        .map(|h| {
            (
                h.status_before,
                h.status_after,
                h.action,
                h.changed_by.clone(),
                h.remarks.clone(),
            )
        })
        .collect()
}

#[test]
fn day_lists_every_active_employee_by_name_with_their_record() {
    let (_t, db) = fixture();
    let day = db.attendance_by_date(d("2026-11-11")).unwrap();
    assert_eq!(day.default, DayKind::Working);
    assert_eq!(
        day.rows.len(),
        19,
        "inactive employees 1 and 2 are left out"
    );
    assert!(day.rows.iter().all(|r| r.employee_id > 2));
    let names: Vec<_> = day.rows.iter().map(|r| r.name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
    let row = |id| day.rows.iter().find(|r| r.employee_id == id).unwrap();
    assert_eq!(row(23).record.as_ref().unwrap().status, S::HalfDay);
    assert_eq!(row(3).agency_name, "Agency 6");
    assert!(
        day.rows.iter().all(|r| r.record.is_some()),
        "all marked that day"
    );
    let next = db.attendance_by_date(d("2026-12-03")).unwrap();
    assert!(next.rows.iter().all(|r| r.record.is_none()));
}

#[test]
fn unmarked_day_shows_the_calendar_default() {
    let (_t, db) = fixture();
    // 2nd Sunday of November; Gandhi Jayanti.
    assert_eq!(
        db.attendance_by_date(d("2026-11-08")).unwrap().default,
        DayKind::WeeklyOff
    );
    assert_eq!(
        db.attendance_by_date(d("2026-10-02")).unwrap().default,
        DayKind::Holiday("Gandhi Jayanti".into())
    );
}

#[test]
fn mark_change_delete_write_history_like_the_old_backend() {
    let (_t, db) = fixture();
    let date = d("2026-11-08"); // a weekly off: the record overrides it.
    let saved = db
        .mark_attendance(
            date,
            &[Mark {
                attendance_type: Some(AttendanceType::ClientSite),
                remarks: Some("  worked the Sunday ".into()),
                ..mark(3, S::Present)
            }],
            "admin",
        )
        .unwrap();
    let r = &saved[0];
    assert_eq!(
        (r.employee_id, r.date, r.status, r.attendance_type),
        (3, date, S::Present, Some(AttendanceType::ClientSite))
    );
    assert_eq!(r.marked_by.as_deref(), Some("admin"));
    assert_eq!(r.remarks.as_deref(), Some("worked the Sunday"));
    let day = db.attendance_by_date(date).unwrap();
    assert_eq!(day.default, DayKind::WeeklyOff);
    let row = day.rows.iter().find(|r| r.employee_id == 3).unwrap();
    assert_eq!(row.record.as_ref().unwrap().status, S::Present);

    // Changing keeps the id; blank remarks are none.
    let changed = db
        .mark_attendance(
            date,
            &[Mark {
                remarks: Some(" ".into()),
                ..mark(3, S::WeeklyOff)
            }],
            "boss",
        )
        .unwrap();
    assert_eq!(changed[0].id, r.id);
    assert_eq!(changed[0].remarks, None);
    assert_eq!(changed[0].attendance_type, None);

    db.delete_attendance(r.id, "admin").unwrap();
    assert!(
        db.select::<AttendanceRecord>("id = ?1", [r.id])
            .unwrap()
            .is_empty()
    );

    let history = db.attendance_history(3, date).unwrap();
    assert!(history.iter().all(|h| h.attendance_record_id == Some(r.id)));
    let s = |x: &str| Some(x.to_owned());
    assert_eq!(
        changes(&history),
        [
            (
                None,
                Some(S::Present),
                HistoryAction::Marked,
                s("admin"),
                s("worked the Sunday")
            ),
            (
                Some(S::Present),
                Some(S::WeeklyOff),
                HistoryAction::Updated,
                s("boss"),
                None
            ),
            (
                Some(S::WeeklyOff),
                None,
                HistoryAction::Deleted,
                s("admin"),
                None
            ),
        ]
    );
}

#[test]
fn a_batch_saves_all_or_nothing() {
    let (_t, db) = fixture();
    let date = d("2026-12-03");
    let err = db
        .mark_attendance(date, &[mark(3, S::Present), mark(999, S::Present)], "admin")
        .unwrap_err();
    assert_eq!(err.to_string(), "Employee 999 not found");
    assert!(
        db.attendance_by_date(date)
            .unwrap()
            .rows
            .iter()
            .all(|r| r.record.is_none())
    );
    assert!(db.attendance_history(3, date).unwrap().is_empty());

    let saved = db
        .mark_attendance(date, &[mark(3, S::Absent), mark(4, S::OnSite)], "admin")
        .unwrap();
    assert_eq!(saved.len(), 2);
}

/// Comp off moves the comp-off ledger; until its reconciliation (#14) it is neither marked nor
/// touched. Paid leave reconciles (#12): changing the fixture's PL day refunds it.
#[test]
fn comp_off_is_left_alone_and_paid_leave_reconciles() {
    use worksy_core::models::{LeaveTransaction, LeaveTransactionType};
    let (_t, db) = fixture();
    let date = d("2026-11-11");
    let refusal = "Comp off can't be marked, changed or deleted here yet";
    let err = db.mark_attendance(date, &[mark(3, S::CompOff)], "admin");
    assert_eq!(err.unwrap_err().to_string(), refusal);

    // Employee 24's record 21 is paid leave with its -1 deduction (ledger row 309).
    db.mark_attendance(date, &[mark(24, S::Present)], "admin")
        .unwrap();
    let linked = db
        .select::<LeaveTransaction>("attendance_record_id = 21", [])
        .unwrap();
    let net: f64 = linked.iter().map(|t| t.amount).sum();
    assert_eq!(net, 0.0, "refunded");
    let refund = linked.last().unwrap();
    assert_eq!(
        (refund.kind, refund.amount, refund.remarks.as_deref()),
        (
            LeaveTransactionType::Adjustment,
            1.0,
            Some("Paid Leave correction/refund for attendance record 21")
        )
    );
    let h = db.attendance_history(24, date).unwrap();
    assert_eq!(h.last().unwrap().status_after, Some(S::Present));
}

/// The old backend lists history by `created_at`, then id; the fixture's clock went back once.
#[test]
fn history_is_in_time_order() {
    let (_t, db) = fixture();
    let h = db.attendance_history(24, d("2026-11-11")).unwrap();
    let ids: Vec<_> = h.iter().map(|h| h.id).collect();
    assert_eq!(ids, [21, 1105, 895, 1010, 1048, 1409, 1523]);
    assert_eq!(h.last().unwrap().status_after, Some(S::PaidLeave));
}

#[test]
fn deleting_a_missing_record_is_refused() {
    let (_t, db) = fixture();
    assert_eq!(
        db.delete_attendance(99_999, "admin")
            .unwrap_err()
            .to_string(),
        "Attendance record not found"
    );
}
