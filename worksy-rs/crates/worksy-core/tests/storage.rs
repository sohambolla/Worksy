//! Migrate, round-trip, refusal and backup tests, each on a temp copy of `oracle/fixture.sqlite`.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags};
use worksy_core::models::*;
use worksy_core::{Db, Error, TABLES};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

/// A temp dir holding `windows/worksy.sqlite` (a copy of the fixture) and an empty `data/` path.
struct Setup {
    _tmp: tempfile::TempDir,
    source: PathBuf,
    data: PathBuf,
}

fn setup() -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let windows = tmp.path().join("windows");
    fs::create_dir(&windows).unwrap();
    let source = windows.join("worksy.sqlite");
    fs::copy(FIXTURE, &source).unwrap();
    let data = tmp.path().join("data");
    Setup {
        _tmp: tmp,
        source,
        data,
    }
}

fn counts_of(path: &Path) -> Vec<(&'static str, i64)> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    worksy_core::row_counts(&conn).unwrap()
}

#[test]
fn migrate_copies_rows_and_leaves_source_bytes_unchanged() {
    let s = setup();
    let backups = s.source.parent().unwrap().join("backups");
    fs::create_dir(&backups).unwrap();
    fs::write(
        backups.join("worksy-2026-11-01T10-00-00-000Z.sqlite"),
        b"old",
    )
    .unwrap();
    let before = fs::read(&s.source).unwrap();
    let source_counts = counts_of(&s.source);

    let report = worksy_core::migrate(s.source.parent().unwrap(), &s.data, false).unwrap();

    assert_eq!(fs::read(&s.source).unwrap(), before, "source bytes changed");
    assert_eq!(fs::read(FIXTURE).unwrap(), before, "oracle fixture changed");
    assert_eq!(report.row_counts, source_counts);
    assert_eq!(counts_of(&report.target), source_counts);
    assert!(source_counts.iter().all(|&(_, n)| n >= 0) && source_counts.len() == 9);
    assert_eq!(report.schema_version, worksy_core::LATEST_VERSION);
    assert_eq!(report.backups_copied, 1);
    assert!(
        s.data
            .join("backups/worksy-2026-11-01T10-00-00-000Z.sqlite")
            .is_file()
    );
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&s.data).unwrap().permissions().mode() & 0o777,
        0o700
    );

    // The copy is in WAL mode with foreign keys on, at the latest user_version.
    let db = Db::open(&report.target).unwrap();
    let pragma = |p: &str| {
        db.conn()
            .query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, Value>(0))
            .unwrap()
    };
    assert_eq!(pragma("journal_mode"), Value::Text("wal".into()));
    assert_eq!(pragma("foreign_keys"), Value::Integer(1));
    assert_eq!(
        pragma("user_version"),
        Value::Integer(worksy_core::LATEST_VERSION.into())
    );

    let doctor = worksy_core::doctor(&s.data).unwrap();
    assert_eq!(doctor.integrity, "ok");
    assert_eq!(doctor.foreign_key_violations, 0);
    assert_eq!(doctor.schema, Ok(worksy_core::LATEST_VERSION));

    // Migration 0009 backfills inactive employees' exit_date once from date(updated_at).
    for e in db.all::<Employee>().unwrap() {
        if e.active {
            assert_eq!(e.exit_date, None, "active employee {}", e.id);
        } else {
            assert_eq!(
                e.exit_date,
                Some(Date(e.updated_at.0.date())),
                "inactive employee {}",
                e.id
            );
        }
    }
}

#[test]
fn fixture_fingerprint_is_the_baseline() {
    let conn = Connection::open_with_flags(FIXTURE, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(
        worksy_core::fingerprint(&conn).unwrap(),
        worksy_core::known_fingerprint(1).unwrap()
    );
}

/// Every stored value of `T`'s table, with its storage class, by id.
fn raw_rows<T: Table>(conn: &Connection) -> Vec<Vec<Value>> {
    let mut stmt = conn
        .prepare(&format!("SELECT * FROM \"{}\" ORDER BY id", T::NAME))
        .unwrap();
    let n = stmt.column_count();
    stmt.query_map([], |r| (0..n).map(|i| r.get::<_, Value>(i)).collect())
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn round_trip<T: Table>(from: &Db, to: &Db) {
    let cols: Vec<String> = from
        .conn()
        .prepare(&format!(
            "SELECT name FROM pragma_table_info('{}')",
            T::NAME
        ))
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(cols, T::COLUMNS, "{} columns", T::NAME);
    let rows: Vec<T> = from.all().unwrap();
    for row in &rows {
        to.insert(row).unwrap();
    }
    let expected = raw_rows::<T>(from.conn());
    assert_eq!(rows.len(), expected.len());
    assert_eq!(raw_rows::<T>(to.conn()), expected, "{} values", T::NAME);
}

#[test]
fn every_column_of_every_table_round_trips() {
    let s = setup();
    let report = worksy_core::migrate(&s.source, &s.data, false).unwrap();
    let from = Db::open(&report.target).unwrap();
    let to = Db::create(&s.data.join("roundtrip.sqlite")).unwrap();

    round_trip::<User>(&from, &to);
    round_trip::<Agency>(&from, &to);
    round_trip::<AgencyLeavePolicy>(&from, &to);
    round_trip::<Employee>(&from, &to);
    round_trip::<AttendanceRecord>(&from, &to);
    round_trip::<AttendanceHistory>(&from, &to);
    round_trip::<LeaveTransaction>(&from, &to);
    round_trip::<AttendanceFlag>(&from, &to);
    round_trip::<AttendanceReportApproval>(&from, &to);
    let names = [
        User::NAME,
        Agency::NAME,
        AgencyLeavePolicy::NAME,
        Employee::NAME,
        AttendanceRecord::NAME,
        AttendanceHistory::NAME,
        LeaveTransaction::NAME,
        AttendanceFlag::NAME,
        AttendanceReportApproval::NAME,
    ];
    assert_eq!(names, TABLES);

    // A freshly created database has the baseline fingerprint too.
    assert_eq!(
        worksy_core::schema_version(to.conn()).unwrap(),
        worksy_core::LATEST_VERSION
    );
}

#[test]
fn text_formats_refuse_anything_that_would_not_round_trip() {
    assert!("2026-11-10".parse::<Date>().is_ok());
    assert!("2026-1-10".parse::<Date>().is_err());
    assert!("2026-12-02 04:34:39".parse::<DateTime>().is_ok());
    assert!("2026-12-02T04:34:39".parse::<DateTime>().is_err());
    assert!("2026-12-02T04:34:39.327Z".parse::<Timestamp>().is_ok());
    assert!("2026-12-02T04:34:39.32Z".parse::<Timestamp>().is_err());
    assert!("PAID_LEAVE".parse::<AttendanceStatus>().is_ok());
    assert!("paid_leave".parse::<AttendanceStatus>().is_err());
}

fn refusal(r: worksy_core::Result<impl std::fmt::Debug>) -> String {
    match r {
        Err(Error::Refused(m)) => m,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn unknown_schema_is_refused() {
    let s = setup();
    Connection::open(&s.source)
        .unwrap()
        .execute_batch("ALTER TABLE agencies ADD COLUMN extra varchar")
        .unwrap();
    let msg = refusal(worksy_core::migrate(&s.source, &s.data, false));
    assert!(msg.contains("unknown schema"), "{msg}");
    assert!(!s.data.join("worksy.sqlite").exists());
}

#[test]
fn existing_target_is_refused_without_force_and_backed_up_with_it() {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();
    let msg = refusal(worksy_core::migrate(&s.source, &s.data, false));
    assert!(msg.contains("--force"), "{msg}");

    let report = worksy_core::migrate(&s.source, &s.data, true).unwrap();
    let backup = report.replaced_backup.expect("target backed up");
    assert_eq!(counts_of(&backup), report.row_counts);
    assert_eq!(counts_of(&report.target), report.row_counts);
}

#[test]
fn backup_keeps_the_newest_ten() {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();
    let made: Vec<PathBuf> = (0..12)
        .map(|_| worksy_core::backup(&s.data).unwrap())
        .collect();

    let mut left: Vec<PathBuf> = fs::read_dir(s.data.join("backups"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    left.sort();
    assert_eq!(left, made[2..]);
    assert_eq!(counts_of(&made[11]), counts_of(&s.source));
}

/// #64: the profile page's Back up now: a new file, and `last_backup` reads its time.
#[test]
fn back_up_now_is_the_last_backup() {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();
    assert_eq!(worksy_core::last_backup(&s.data), None, "none yet");

    let before = chrono::Utc::now().naive_utc() - chrono::Duration::seconds(1);
    let made = worksy_core::backup(&s.data).unwrap();
    assert!(made.is_file());
    assert_eq!(counts_of(&made), counts_of(&s.source));
    let at = worksy_core::last_backup(&s.data).expect("a backup").0;
    assert!(
        before <= at && at <= chrono::Utc::now().naive_utc(),
        "{at} is now"
    );
    // The newest wins, and other files in backups/ are ignored.
    let dir = s.data.join("backups");
    fs::write(dir.join("worksy-2099-01-02T03-04-05-678Z.sqlite"), "").unwrap();
    fs::write(dir.join("notes.txt"), "").unwrap();
    assert_eq!(
        worksy_core::last_backup(&s.data).unwrap().to_string(),
        "2099-01-02 03:04:05"
    );

    let db = Db::open(&s.data.join("worksy.sqlite")).unwrap();
    let size = db.size_bytes().unwrap();
    assert!(size > 0 && size % 1024 == 0, "{size} is whole pages");
}
