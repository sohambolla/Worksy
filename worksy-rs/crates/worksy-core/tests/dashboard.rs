//! The dashboard and Ctrl+K search (#16) through the facade, on a copy of the fixture. The
//! counts must match the day view and the flag page, so they are checked against those queries.

use std::path::Path;

use worksy_core::models::AttendanceStatus::*;
use worksy_core::models::FlagStatus;
use worksy_core::{Db, HitKind, Mark, attendance_percent, fuzzy_score};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn fixture_db(dir: &Path) -> Db {
    let report = worksy_core::migrate(Path::new(FIXTURE), dir, false).unwrap();
    let db = Db::open(&report.target).unwrap();
    db.set_today(Some("2026-12-03".parse().unwrap()));
    db
}

#[test]
fn counts_match_the_day_view() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let d = db.dashboard("2026-12-01".parse().unwrap()).unwrap();
    assert_eq!(
        d.by_status,
        vec![(Present, 12), (OnSite, 5), (Absent, 1), (PaidLeave, 1)]
    );
    let day = db
        .attendance_by_date("2026-12-01".parse().unwrap())
        .unwrap();
    assert_eq!(d.day, day);
    let marked = day.rows.iter().filter(|r| r.record.is_some()).count();
    assert_eq!(d.by_status.iter().map(|(_, n)| n).sum::<usize>(), marked);
    assert!(d.unmarked.is_empty());

    // A working day with nothing marked yet: everyone is unmarked.
    let d = db.dashboard("2026-12-03".parse().unwrap()).unwrap();
    assert!(d.by_status.is_empty());
    assert_eq!(d.unmarked.len(), 19);
    // A Sunday needs no marks.
    let d = db.dashboard("2026-12-06".parse().unwrap()).unwrap();
    assert!(d.unmarked.is_empty());
}

#[test]
fn attendance_percent_weighs_half_days() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    // Fully marked: 12 present and 5 on site of 19.
    let d = db.dashboard("2026-12-01".parse().unwrap()).unwrap();
    assert_eq!(d.day.rows.len(), 19);
    assert_eq!(d.attendance_percent(), Some(17.0 * 100.0 / 19.0));
    assert_eq!(d.agencies, db.agencies("").unwrap().len());

    // Nothing marked yet: everyone is expected, no one counted.
    let date = "2026-12-03".parse().unwrap();
    assert_eq!(db.dashboard(date).unwrap().attendance_percent(), Some(0.0));

    // One of each status, the rest unmarked. Weekly off and holiday aren't expected.
    let statuses = [
        Present, OnSite, HalfDay, HalfDayPl, HalfDayCo, PaidLeave, CompOff, Absent, Holiday,
        WeeklyOff,
    ];
    let day = db.attendance_by_date(date).unwrap();
    let marks: Vec<Mark> = day
        .rows
        .iter()
        .zip(statuses)
        .map(|(r, status)| Mark {
            employee_id: r.employee_id,
            status,
            attendance_type: None,
            remarks: None,
        })
        .collect();
    db.mark_attendance(date, &marks, "admin").unwrap();
    let d = db.dashboard(date).unwrap();
    // 1 + 1 + 0.5 × 3 worked, of 19 − 2 expected.
    assert_eq!(d.attendance_percent(), Some(3.5 * 100.0 / 17.0));
    assert_eq!(attendance_percent(&d.day), d.attendance_percent());

    // A Sunday has no attendance %.
    let sunday = db.dashboard("2026-12-06".parse().unwrap()).unwrap();
    assert_eq!(sunday.attendance_percent(), None);
}

#[test]
fn open_flags_match_the_flag_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let date = "2026-12-03".parse().unwrap();
    let d = db.dashboard(date).unwrap();
    assert_eq!(d.flags, db.flag_counts().unwrap());
    assert!(
        d.open_flags.is_empty(),
        "the fixture's one flag is resolved"
    );

    db.conn()
        .execute(
            "INSERT INTO attendance_flags (employee_id, date, reason, created_at, updated_at) \
             VALUES (1, '2026-12-02', 'Late', '2026-12-02 10:00:00', '2026-12-02 10:00:00')",
            [],
        )
        .unwrap();
    let id = db.conn().last_insert_rowid();
    let d = db.dashboard(date).unwrap();
    assert_eq!(d.flags.open, 1);
    assert_eq!(d.open_flags.len(), 1);
    assert_eq!(d.open_flags[0].flag.id, id);
    db.update_flag_status(id, FlagStatus::UnderReview, "", "admin")
        .unwrap();
    assert_eq!(db.dashboard(date).unwrap().open_flags.len(), 1);
    db.update_flag_status(id, FlagStatus::Resolved, "", "admin")
        .unwrap();
    assert!(db.dashboard(date).unwrap().open_flags.is_empty());
}

#[test]
fn low_balances_match_the_leave_and_comp_off_pages() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let date = "2026-12-03".parse().unwrap();
    let d = db.dashboard(date).unwrap();
    let paid = db.leave_balances(2026, "", None).unwrap();
    for l in &d.low {
        assert!(l.low_paid_leave() || l.low_comp_off(), "{l:?}");
        let p = paid
            .iter()
            .find(|p| p.employee_id == l.employee_id)
            .unwrap();
        assert_eq!(l.paid_leave.is_some(), p.eligible_months.is_some());
        if let Some(b) = l.paid_leave {
            assert_eq!(b, p.available);
        }
    }
    let want: Vec<_> = paid
        .iter()
        .filter(|p| p.eligible_months.is_some() && p.available < worksy_core::LOW_BALANCE)
        .map(|p| p.employee_id)
        .collect();
    let got: Vec<_> = d
        .low
        .iter()
        .filter(|l| l.low_paid_leave())
        .map(|l| l.employee_id)
        .collect();
    assert_eq!(got, want);

    // Half a comp-off day left is low; none at all is the usual state and is not.
    let id = d
        .unmarked
        .iter()
        .find(|r| !d.low.iter().any(|l| l.employee_id == r.employee_id))
        .map(|r| r.employee_id)
        .expect("someone has paid leave left");
    db.credit_comp_off(id, date, 0.5, "Overtime", "admin")
        .unwrap();
    let l = db.dashboard(date).unwrap().low;
    let l = l.iter().find(|l| l.employee_id == id).unwrap();
    assert_eq!(l.comp_off, 0.5);
    assert!(l.low_comp_off() && !l.low_paid_leave());
}

#[test]
fn search_finds_employees_and_agencies_by_fuzzy_name() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    assert!(db.search("  ").unwrap().is_empty());
    let employee = db.employees("", None).unwrap().remove(0).employee;
    let hits = db.search(&employee.full_name.to_uppercase()).unwrap();
    assert_eq!((hits[0].kind, hits[0].id), (HitKind::Employee, employee.id));

    let agency = db.agencies("").unwrap().remove(0);
    let hits = db.search(&agency.name).unwrap();
    let hit = hits.iter().find(|h| h.kind == HitKind::Agency).unwrap();
    assert_eq!(hit.id, agency.id);

    // Initials match in order, with gaps.
    let initials: String = employee
        .full_name
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .collect();
    let hits = db.search(&initials).unwrap();
    assert!(
        hits.iter()
            .any(|h| h.id == employee.id && h.kind == HitKind::Employee)
    );
    assert!(db.search("zzzzqqqq").unwrap().is_empty());
}

#[test]
fn fuzzy_score_ranks_substrings_first() {
    assert_eq!(fuzzy_score("ann", "Anna Rao"), Some(0));
    assert_eq!(fuzzy_score("rao", "Anna Rao"), Some(5));
    assert_eq!(fuzzy_score("a r", "Anna Rao"), Some(1004));
    assert_eq!(fuzzy_score("ar", "Anna Rao"), Some(1004));
    assert_eq!(fuzzy_score("ra a", "Anna Rao"), None);
    assert_eq!(fuzzy_score("", "Anna"), None);
    assert!(fuzzy_score("anna", "Anna Rao") < fuzzy_score("ar", "Anna Rao"));
}
