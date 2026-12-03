//! Flag review through the core facade, on a copy of the fixture. The fixture has one flag and
//! `oracle/golden` has no flag cases, so the tests add their own flags and the expectations
//! come from `backend/src/flag/flag.service.ts`.

use std::path::Path;

use worksy_core::models::FlagStatus::{Open, Resolved, UnderReview};
use worksy_core::{Db, Error, FlagCounts};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn fixture_db(dir: &Path) -> Db {
    let report = worksy_core::migrate(Path::new(FIXTURE), dir, false).unwrap();
    Db::open(&report.target).unwrap()
}

/// Adds an open flag as the mobile app did, `created_at` set so the order is known.
fn raise(db: &Db, employee_id: i64, date: &str, created: &str) -> i64 {
    db.conn()
        .execute(
            "INSERT INTO attendance_flags (employee_id, date, reason, created_at, updated_at) \
             VALUES (?1, ?2, 'Was at the client site', ?3, ?3)",
            rusqlite::params![employee_id, date, created],
        )
        .unwrap();
    db.conn().last_insert_rowid()
}

fn counts(open: usize, under_review: usize, resolved: usize) -> FlagCounts {
    FlagCounts {
        open,
        under_review,
        resolved,
        total: open + under_review + resolved,
    }
}

#[test]
fn lists_newest_first_with_names_and_filters_by_status() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let fixture = db.flags(None).unwrap();
    assert_eq!(fixture.len(), 1);
    assert_eq!(fixture[0].flag.status, Resolved);

    let a = raise(&db, 2, "2026-11-20", "2026-11-21 09:00:00");
    let b = raise(&db, 3, "2026-11-22", "2026-11-23 09:00:00");
    let ids: Vec<_> = db.flags(None).unwrap().iter().map(|l| l.flag.id).collect();
    assert_eq!(ids, [b, a, fixture[0].flag.id]);

    let open = db.flags(Some(Open)).unwrap();
    assert_eq!(open.len(), 2);
    let name: String = db
        .conn()
        .query_row("SELECT full_name FROM employees WHERE id = 3", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(open[0].employee_name, name);
    assert!(db.flags(Some(UnderReview)).unwrap().is_empty());
    assert_eq!(db.flag_counts().unwrap(), counts(2, 0, 1));
}

#[test]
fn status_change_records_reviewer_and_resolution_time() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let id = raise(&db, 2, "2026-11-20", "2026-11-21 09:00:00");

    let f = db
        .update_flag_status(id, UnderReview, "  ", "admin")
        .unwrap();
    assert_eq!(f.status, UnderReview);
    assert_eq!(f.resolved_by.as_deref(), Some("admin"));
    assert_eq!((f.resolution_note, f.resolved_at), (None, None));
    assert_eq!(db.flag_counts().unwrap(), counts(0, 1, 1));

    let before = chrono::Utc::now().naive_utc();
    let f = db
        .update_flag_status(id, Resolved, " Checked with the agency ", "admin")
        .unwrap();
    assert_eq!(f.status, Resolved);
    assert_eq!(
        f.resolution_note.as_deref(),
        Some("Checked with the agency")
    );
    let at = f.resolved_at.expect("resolving stamps the time").0;
    assert!(at >= before - chrono::Duration::milliseconds(1));
    // Stored the way `toISOString()` wrote it.
    let raw: String = db
        .conn()
        .query_row(
            "SELECT resolved_at FROM attendance_flags WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(raw.ends_with('Z') && raw.len() == 24, "{raw}");
    assert_eq!(db.flag_counts().unwrap(), counts(0, 0, 2));

    // Re-opening with no note keeps the note and the last resolution time.
    let f = db.update_flag_status(id, Open, "", "admin").unwrap();
    assert_eq!(f.status, Open);
    assert_eq!(
        f.resolution_note.as_deref(),
        Some("Checked with the agency")
    );
    assert_eq!(f.resolved_at.map(|t| t.0), Some(at));
    assert_eq!(db.flag_counts().unwrap(), counts(1, 0, 1));
}

#[test]
fn unknown_flag_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    match db.update_flag_status(999, Resolved, "", "admin") {
        Err(Error::Refused(m)) => assert_eq!(m, "Flag not found"),
        other => panic!("expected a refusal, got {other:?}"),
    }
}
