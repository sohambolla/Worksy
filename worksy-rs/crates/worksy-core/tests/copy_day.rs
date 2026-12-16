//! Copying the previous working day's marks (#72), on a temp copy of `oracle/fixture.sqlite`.
//!
//! Fri 2026-11-27 has every active employee marked (Present, On site, one paid leave); Sat 28
//! is the 4th Saturday and Sun 29 a Sunday, so Mon 30 copies from Fri 27. The tests clear Mon
//! 30's marks first.

use worksy_core::models::{AttendanceHistory, AttendanceStatus as S, Date, HistoryAction};
use worksy_core::{CopySkip, Db, Mark};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

/// The fixture with Mon 30 Nov cleared and today pinned after it.
fn fixture() -> (tempfile::TempDir, Db) {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), &tmp.path().join("data"), false).unwrap();
    let db = Db::open(&report.target).unwrap();
    db.conn()
        .execute(
            "DELETE FROM attendance_records WHERE date = '2026-11-30'",
            [],
        )
        .unwrap();
    db.set_today(Some(d("2026-12-31")));
    (tmp, db)
}

fn status_on(db: &Db, employee_id: i64, date: &str) -> Option<S> {
    db.attendance_by_date(d(date))
        .unwrap()
        .rows
        .into_iter()
        .find(|r| r.employee_id == employee_id)
        .and_then(|r| r.record)
        .map(|r| r.status)
}

fn marked_on(db: &Db, date: &str) -> usize {
    db.attendance_by_date(d(date))
        .unwrap()
        .rows
        .iter()
        .filter(|r| r.record.is_some())
        .count()
}

#[test]
fn monday_copies_from_the_last_working_day() {
    let (_t, db) = fixture();
    assert_eq!(
        db.previous_working_day(d("2026-11-30")).unwrap(),
        Some(d("2026-11-27")),
        "the 4th Saturday and the Sunday are skipped"
    );
    assert_eq!(
        db.previous_working_day(d("2026-12-07")).unwrap(),
        Some(d("2026-12-05")),
        "the 1st Saturday is a working day"
    );
    let preview = db.copy_preview(d("2026-11-30"), None).unwrap();
    assert_eq!(preview.source, d("2026-11-27"));
    assert_eq!(preview.rows.len(), 19);
    let ids: Vec<i64> = preview.rows.iter().map(|r| r.employee_id).collect();
    let report = db
        .copy_previous_day(d("2026-11-30"), None, &ids, "admin")
        .unwrap();
    assert_eq!(report.source, d("2026-11-27"));
    let copyable = preview.rows.iter().filter(|r| r.skip.is_none()).count();
    assert_eq!(report.copied.len(), copyable);
    for r in preview.rows.iter().filter(|r| r.skip.is_none()) {
        let rec = report
            .copied
            .iter()
            .find(|c| c.employee_id == r.employee_id)
            .unwrap();
        // The same path as a normal mark: no type takes the status's default (#74).
        let kind = worksy_core::resolve_type(r.status, None, r.attendance_type);
        assert_eq!(
            (rec.status, rec.attendance_type, &rec.remarks),
            (r.status, kind, &r.remarks)
        );
        assert_eq!(rec.marked_by.as_deref(), Some("admin"));
        let h: Vec<AttendanceHistory> = db
            .attendance_history(r.employee_id, d("2026-11-30"))
            .unwrap();
        let last = h.last().unwrap();
        assert_eq!(
            (last.action, last.status_after, last.changed_by.as_deref()),
            (HistoryAction::Marked, Some(r.status), Some("admin"))
        );
    }
}

#[test]
fn present_and_on_site_are_ticked_half_day_and_absent_not() {
    let (_t, db) = fixture();
    // Fri 27: make 3 Half day and 4 Absent.
    for (id, st) in [(3, S::HalfDay), (4, S::Absent)] {
        db.mark_attendance(
            d("2026-11-27"),
            &[Mark {
                employee_id: id,
                status: st,
                attendance_type: None,
                remarks: Some("note".into()),
            }],
            "admin",
        )
        .unwrap();
    }
    let preview = db.copy_preview(d("2026-11-30"), None).unwrap();
    let row = |id| preview.rows.iter().find(|r| r.employee_id == id).unwrap();
    assert!(!row(3).ticked() && row(3).skip.is_none());
    assert!(!row(4).ticked() && row(4).skip.is_none());
    assert_eq!(row(3).remarks.as_deref(), Some("note"));
    assert!(
        preview
            .rows
            .iter()
            .filter(|r| matches!(r.status, S::Present | S::OnSite))
            .all(|r| r.ticked())
    );
    // Ticked by hand, they copy with their remarks.
    db.copy_previous_day(d("2026-11-30"), None, &[3, 4], "admin")
        .unwrap();
    assert_eq!(status_on(&db, 3, "2026-11-30"), Some(S::HalfDay));
    assert_eq!(status_on(&db, 4, "2026-11-30"), Some(S::Absent));
}

#[test]
fn existing_marks_are_never_overwritten() {
    let (_t, db) = fixture();
    let m = Mark {
        employee_id: 5,
        status: S::Absent,
        attendance_type: None,
        remarks: Some("sick".into()),
    };
    db.mark_attendance(d("2026-11-30"), &[m], "clerk").unwrap();
    let changes = db.attendance_history(5, d("2026-11-30")).unwrap().len();
    let preview = db.copy_preview(d("2026-11-30"), None).unwrap();
    let five = preview.rows.iter().find(|r| r.employee_id == 5).unwrap();
    assert_eq!(five.skip, Some(CopySkip::AlreadyMarked));
    assert!(!five.ticked());
    let all: Vec<i64> = preview.rows.iter().map(|r| r.employee_id).collect();
    let report = db
        .copy_previous_day(d("2026-11-30"), None, &all, "admin")
        .unwrap();
    assert!(report.copied.iter().all(|r| r.employee_id != 5));
    let day = db.attendance_by_date(d("2026-11-30")).unwrap();
    let rec = day
        .rows
        .iter()
        .find(|r| r.employee_id == 5)
        .unwrap()
        .record
        .clone()
        .unwrap();
    assert_eq!(
        (rec.status, rec.remarks.as_deref(), rec.marked_by.as_deref()),
        (S::Absent, Some("sick"), Some("clerk"))
    );
    assert_eq!(
        db.attendance_history(5, d("2026-11-30")).unwrap().len(),
        changes,
        "no history row either"
    );
}

#[test]
fn leave_is_never_copied() {
    let (_t, db) = fixture();
    // Fri 27: one each of PL, HDPL, CO, HDCO, plus the fixture's own paid leave.
    let leave = [
        (6, S::PaidLeave),
        (7, S::HalfDayPl),
        (8, S::CompOff),
        (9, S::HalfDayCo),
    ];
    let marks: Vec<Mark> = leave
        .iter()
        .map(|&(id, st)| Mark {
            employee_id: id,
            status: st,
            attendance_type: None,
            remarks: None,
        })
        .collect();
    db.mark_attendance(d("2026-11-27"), &marks, "admin")
        .unwrap();
    let preview = db.copy_preview(d("2026-11-30"), None).unwrap();
    let on_leave: Vec<_> = preview
        .rows
        .iter()
        .filter(|r| r.status.takes_leave())
        .collect();
    assert!(on_leave.len() >= 4);
    assert!(
        on_leave
            .iter()
            .all(|r| r.skip == Some(CopySkip::Leave) && !r.ticked())
    );
    let all: Vec<i64> = preview.rows.iter().map(|r| r.employee_id).collect();
    db.copy_previous_day(d("2026-11-30"), None, &all, "admin")
        .unwrap();
    for r in on_leave {
        assert_eq!(status_on(&db, r.employee_id, "2026-11-30"), None);
    }
}

#[test]
fn the_agency_filter_limits_the_copy() {
    let (_t, db) = fixture();
    // Agency 3 is employees 22 and 23 among the active ones.
    let preview = db.copy_preview(d("2026-11-30"), Some(3)).unwrap();
    let ids: Vec<i64> = preview.rows.iter().map(|r| r.employee_id).collect();
    assert_eq!(ids, [22, 23]);
    let everyone: Vec<i64> = (1..=24).collect();
    let report = db
        .copy_previous_day(d("2026-11-30"), Some(3), &everyone, "admin")
        .unwrap();
    let copied: Vec<i64> = report.copied.iter().map(|r| r.employee_id).collect();
    assert_eq!(copied, [22, 23]);
    assert_eq!(marked_on(&db, "2026-11-30"), 2);
}

#[test]
fn an_employee_who_joined_after_the_source_day_is_skipped() {
    let (_t, db) = fixture();
    db.conn()
        .execute(
            "UPDATE employees SET date_of_joining = '2026-11-28' WHERE id = 10",
            [],
        )
        .unwrap();
    let preview = db.copy_preview(d("2026-11-30"), None).unwrap();
    let ten = preview.rows.iter().find(|r| r.employee_id == 10).unwrap();
    assert_eq!(ten.skip, Some(CopySkip::JoinedLater));
    db.copy_previous_day(d("2026-11-30"), None, &[10, 11], "admin")
        .unwrap();
    assert_eq!(status_on(&db, 10, "2026-11-30"), None);
    assert!(status_on(&db, 11, "2026-11-30").is_some());
}

#[test]
fn inactive_employees_are_skipped() {
    let (_t, db) = fixture();
    // Employee 19 is inactive; give them a Friday mark straight in the table.
    db.conn()
        .execute(
            "INSERT INTO attendance_records (employee_id, date, status) \
             VALUES (19, '2026-11-27', 'PRESENT')",
            [],
        )
        .unwrap();
    let preview = db.copy_preview(d("2026-11-30"), None).unwrap();
    assert!(preview.rows.iter().all(|r| r.employee_id != 19));
    db.copy_previous_day(d("2026-11-30"), None, &[19], "admin")
        .unwrap();
    let n: i64 = db
        .conn()
        .query_row(
            "SELECT count(*) FROM attendance_records WHERE date = '2026-11-30'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn one_transaction_a_failure_writes_nothing() {
    let (_t, db) = fixture();
    // The last employee by name fails to insert, after the others are written.
    db.conn()
        .execute_batch(
            "CREATE TRIGGER boom BEFORE INSERT ON attendance_records \
             WHEN NEW.employee_id = 9 AND NEW.date = '2026-11-30' \
             BEGIN SELECT RAISE(ABORT, 'boom'); END;",
        )
        .unwrap();
    let preview = db.copy_preview(d("2026-11-30"), None).unwrap();
    let ids: Vec<i64> = preview.rows.iter().map(|r| r.employee_id).collect();
    assert_eq!(ids.last(), Some(&9), "employee 9 sorts last by name");
    let history_before: i64 = db
        .conn()
        .query_row("SELECT count(*) FROM attendance_history", [], |r| r.get(0))
        .unwrap();
    let err = db
        .copy_previous_day(d("2026-11-30"), None, &ids, "admin")
        .unwrap_err();
    assert!(err.to_string().contains("boom"), "{err}");
    assert_eq!(marked_on(&db, "2026-11-30"), 0);
    let history_after: i64 = db
        .conn()
        .query_row("SELECT count(*) FROM attendance_history", [], |r| r.get(0))
        .unwrap();
    assert_eq!(history_after, history_before);
}

#[test]
fn a_weekly_off_a_holiday_or_a_future_day_is_refused() {
    let (_t, db) = fixture();
    assert_eq!(db.copy_blocked(d("2026-11-30")).unwrap(), None);
    assert!(
        db.copy_blocked(d("2026-11-29")).unwrap().is_some(),
        "Sunday"
    );
    assert!(
        db.copy_blocked(d("2026-11-28")).unwrap().is_some(),
        "4th Saturday"
    );
    db.set_today(Some(d("2026-11-30")));
    assert!(
        db.copy_blocked(d("2026-12-01")).unwrap().is_some(),
        "future"
    );
    assert!(db.copy_preview(d("2026-12-01"), None).is_err());
    assert!(
        db.copy_previous_day(d("2026-12-01"), None, &[3], "admin")
            .is_err()
    );
    let h = db
        .add_holiday(
            d("2026-11-30"),
            "Founders' day",
            worksy_core::models::HolidayKind::Standard,
        )
        .unwrap();
    assert!(
        db.copy_blocked(d("2026-11-30"))
            .unwrap()
            .unwrap()
            .contains("Founders' day")
    );
    // A holiday is not a source day either.
    db.remove_holiday(h.id).unwrap();
    db.add_holiday(
        d("2026-11-27"),
        "Holiday",
        worksy_core::models::HolidayKind::Standard,
    )
    .unwrap();
    assert_eq!(
        db.previous_working_day(d("2026-11-30")).unwrap(),
        Some(d("2026-11-26"))
    );
}

#[test]
fn each_employee_copies_from_their_own_previous_working_day() {
    let (_t, db) = fixture();
    // Employee 3 stays Present on Fri 27.
    // Employee 4 has a Weekly off on Fri 27 and On site on Thu 26.
    // Employee 6 has a Weekly off on Fri 27, a Holiday mark on Thu 26, and Present on Wed 25.
    db.mark_attendance(
        d("2026-11-25"),
        &[Mark {
            employee_id: 6,
            status: S::Present,
            attendance_type: None,
            remarks: Some("site-c".into()),
        }],
        "admin",
    )
    .unwrap();
    db.mark_attendance(
        d("2026-11-26"),
        &[
            Mark {
                employee_id: 4,
                status: S::OnSite,
                attendance_type: None,
                remarks: Some("site-b".into()),
            },
            Mark {
                employee_id: 6,
                status: S::Holiday,
                attendance_type: None,
                remarks: None,
            },
        ],
        "admin",
    )
    .unwrap();
    db.mark_attendance(
        d("2026-11-27"),
        &[
            Mark {
                employee_id: 4,
                status: S::WeeklyOff,
                attendance_type: None,
                remarks: None,
            },
            Mark {
                employee_id: 6,
                status: S::WeeklyOff,
                attendance_type: None,
                remarks: None,
            },
        ],
        "admin",
    )
    .unwrap();

    let preview = db.copy_preview(d("2026-11-30"), None).unwrap();
    assert_eq!(preview.source, d("2026-11-27"));
    assert_eq!(preview.single_source(), None);

    let row = |id| preview.rows.iter().find(|r| r.employee_id == id).unwrap();
    assert_eq!(row(3).source, d("2026-11-27"));
    assert_eq!(row(3).status, S::Present);
    assert_eq!(row(3).skip, None);

    assert_eq!(row(4).source, d("2026-11-26"));
    assert_eq!(row(4).status, S::OnSite);
    assert_eq!(row(4).remarks.as_deref(), Some("site-b"));
    assert_eq!(row(4).skip, None);
    assert!(row(4).ticked());

    assert_eq!(row(6).source, d("2026-11-25"));
    assert_eq!(row(6).status, S::Present);
    assert_eq!(row(6).remarks.as_deref(), Some("site-c"));
    assert_eq!(row(6).skip, None);
    assert!(row(6).ticked());

    // Copying only employee 4 reports only Thu 26 as the copied source date.
    let single_report = db
        .copy_previous_day(d("2026-11-30"), None, &[4], "admin")
        .unwrap();
    assert_eq!(single_report.sources, vec![d("2026-11-26")]);
    assert_eq!(status_on(&db, 4, "2026-11-30"), Some(S::OnSite));

    // Copying 3 and 6 reports both source dates in chronological order.
    let multi_report = db
        .copy_previous_day(d("2026-11-30"), None, &[3, 6], "admin")
        .unwrap();
    assert_eq!(multi_report.sources, vec![d("2026-11-25"), d("2026-11-27")]);
    assert_eq!(status_on(&db, 3, "2026-11-30"), Some(S::Present));
    assert_eq!(status_on(&db, 6, "2026-11-30"), Some(S::Present));
}

#[test]
fn day_off_walk_stops_at_leave_or_unmarked_working_day() {
    let (_t, db) = fixture();
    // Employee 7: Present Wed 25, PaidLeave Thu 26, WeeklyOff Fri 27 -> stops at Thu 26 (Leave).
    // Employee 8: Present Wed 25, unmarked Thu 26, WeeklyOff Fri 27 -> stops at Thu 26 (no row).
    db.mark_attendance(
        d("2026-11-25"),
        &[
            Mark {
                employee_id: 7,
                status: S::Present,
                attendance_type: None,
                remarks: None,
            },
            Mark {
                employee_id: 8,
                status: S::Present,
                attendance_type: None,
                remarks: None,
            },
        ],
        "admin",
    )
    .unwrap();
    db.mark_attendance(
        d("2026-11-26"),
        &[Mark {
            employee_id: 7,
            status: S::PaidLeave,
            attendance_type: None,
            remarks: None,
        }],
        "admin",
    )
    .unwrap();
    db.conn()
        .execute(
            "DELETE FROM attendance_records WHERE employee_id = 8 AND date = '2026-11-26'",
            [],
        )
        .unwrap();
    db.mark_attendance(
        d("2026-11-27"),
        &[
            Mark {
                employee_id: 7,
                status: S::WeeklyOff,
                attendance_type: None,
                remarks: None,
            },
            Mark {
                employee_id: 8,
                status: S::WeeklyOff,
                attendance_type: None,
                remarks: None,
            },
        ],
        "admin",
    )
    .unwrap();

    let preview = db.copy_preview(d("2026-11-30"), None).unwrap();
    let seven = preview.rows.iter().find(|r| r.employee_id == 7).unwrap();
    assert_eq!(seven.source, d("2026-11-26"));
    assert_eq!(seven.skip, Some(CopySkip::Leave));
    assert!(!seven.ticked());
    assert!(preview.rows.iter().all(|r| r.employee_id != 8));

    db.copy_previous_day(d("2026-11-30"), None, &[7, 8], "admin")
        .unwrap();
    assert_eq!(status_on(&db, 7, "2026-11-30"), None);
    assert_eq!(status_on(&db, 8, "2026-11-30"), None);
}

#[test]
fn day_off_walk_skips_calendar_holidays_and_respects_joining_date() {
    let (_t, db) = fixture();
    // Thu 26 is a standard holiday; Employee 4 had WeeklyOff on Fri 27 -> lands on Wed 25.
    db.add_holiday(
        d("2026-11-26"),
        "Midweek holiday",
        worksy_core::models::HolidayKind::Standard,
    )
    .unwrap();
    db.mark_attendance(
        d("2026-11-25"),
        &[Mark {
            employee_id: 4,
            status: S::OnSite,
            attendance_type: None,
            remarks: None,
        }],
        "admin",
    )
    .unwrap();
    db.mark_attendance(
        d("2026-11-27"),
        &[Mark {
            employee_id: 4,
            status: S::WeeklyOff,
            attendance_type: None,
            remarks: None,
        }],
        "admin",
    )
    .unwrap();

    // Employee 10 joined on Fri 27 and took WeeklyOff on Fri 27; any earlier record is before
    // joining so it cannot be copied.
    db.conn()
        .execute(
            "UPDATE employees SET date_of_joining = '2026-11-27' WHERE id = 10",
            [],
        )
        .unwrap();
    db.mark_attendance(
        d("2026-11-27"),
        &[Mark {
            employee_id: 10,
            status: S::WeeklyOff,
            attendance_type: None,
            remarks: None,
        }],
        "admin",
    )
    .unwrap();

    let preview = db.copy_preview(d("2026-11-30"), None).unwrap();
    let four = preview.rows.iter().find(|r| r.employee_id == 4).unwrap();
    assert_eq!(four.source, d("2026-11-25"));
    assert_eq!(four.status, S::OnSite);
    assert_eq!(four.skip, None);

    if let Some(ten) = preview.rows.iter().find(|r| r.employee_id == 10) {
        assert_eq!(ten.skip, Some(CopySkip::JoinedLater));
    }
    db.copy_previous_day(d("2026-11-30"), None, &[4, 10], "admin")
        .unwrap();
    assert_eq!(status_on(&db, 4, "2026-11-30"), Some(S::OnSite));
    assert_eq!(status_on(&db, 10, "2026-11-30"), None);
}
