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
        // Migration 0010 backfills employee_agency_history from date_of_joining.
        let history = db.agency_history(e.id).unwrap();
        assert_eq!(history.len(), 1, "history for employee {}", e.id);
        assert_eq!(history[0].agency_id, e.agency_id);
        assert_eq!(history[0].effective_from, e.date_of_joining);
        assert_eq!(history[0].effective_to, None);
        assert_eq!(history[0].transfer_mode, TransferMode::CarryOver);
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
    round_trip::<EmployeeAgencyHistory>(&from, &to);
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

#[test]
fn migrate_force_refuses_while_db_is_open() {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();

    // Open via `start` (normal app lifecycle).
    let db = worksy_core::start(&s.data).unwrap().expect("database");
    let msg = refusal(worksy_core::migrate(&s.source, &s.data, true));
    assert!(msg.contains("another Worksy"), "{msg}");
    drop(db);

    // Open directly via `Db::open`.
    let db = Db::open(&s.data.join(worksy_core::DB_FILE)).unwrap();
    let msg = refusal(worksy_core::migrate(&s.source, &s.data, true));
    assert!(msg.contains("another Worksy"), "{msg}");
    drop(db);

    // Once closed, `migrate --force` succeeds.
    worksy_core::migrate(&s.source, &s.data, true).unwrap();
}

#[test]
fn concurrent_start_migrate_and_backup_are_refused() {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();

    let db = worksy_core::start(&s.data).unwrap().expect("database");
    assert!(refusal(worksy_core::start(&s.data).map(|o| o.is_some())).contains("another Worksy"));
    assert!(refusal(worksy_core::backup(&s.data)).contains("another Worksy"));
    assert!(refusal(worksy_core::migrate(&s.source, &s.data, false)).contains("another Worksy"));
    assert!(refusal(worksy_core::migrate(&s.source, &s.data, true)).contains("another Worksy"));
    drop(db);

    // Also when a separate `start_empty` holds the data directory.
    let empty_dir = s._tmp.path().join("empty");
    let empty_db = worksy_core::start_empty(&empty_dir).unwrap();
    assert!(
        refusal(worksy_core::start(&empty_dir).map(|o| o.is_some())).contains("another Worksy")
    );
    assert!(refusal(worksy_core::backup(&empty_dir)).contains("another Worksy"));
    assert!(refusal(worksy_core::migrate(&s.source, &empty_dir, true)).contains("another Worksy"));
    drop(empty_db);

    // Simulating another process holding `<data_dir>/worksy.lock`.
    let lock_file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(s.data.join("worksy.lock"))
        .unwrap();
    lock_file.try_lock().unwrap();
    assert!(refusal(worksy_core::start(&s.data).map(|o| o.is_some())).contains("another Worksy"));
    assert!(refusal(worksy_core::backup(&s.data)).contains("another Worksy"));
    assert!(refusal(worksy_core::migrate(&s.source, &s.data, true)).contains("another Worksy"));
    drop(lock_file);

    // After releasing the lock, all operations succeed again.
    let _ = worksy_core::backup(&s.data).unwrap();
    let _ = worksy_core::start(&s.data).unwrap().expect("database");
}

#[test]
fn migrate_force_swaps_atomically_and_removes_sidecars() {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();
    let target = s.data.join(worksy_core::DB_FILE);

    // Hold a read-only SQLite connection so `backup` leaves `-wal` / `-shm` behind on disk,
    // proving `migrate --force` cleans up stale sidecars after the atomic rename.
    let reader = Connection::open_with_flags(&target, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let _: i64 = reader
        .query_row("SELECT count(*) FROM users", [], |r| r.get(0))
        .unwrap();
    assert!(
        s.data.join("worksy.sqlite-wal").exists() || s.data.join("worksy.sqlite-shm").exists(),
        "reader should keep sidecars present before migrate"
    );

    // Poll `target.exists()` from another thread while `migrate(..., true)` runs: there must
    // never be a window where `worksy.sqlite` does not exist.
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let missing = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stop_c = stop.clone();
    let missing_c = missing.clone();
    let target_c = target.clone();
    let watcher = std::thread::spawn(move || {
        while !stop_c.load(std::sync::atomic::Ordering::Relaxed) {
            if !target_c.exists() {
                missing_c.store(true, std::sync::atomic::Ordering::Relaxed);
                break;
            }
        }
    });

    let report = worksy_core::migrate(&s.source, &s.data, true).unwrap();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    watcher.join().unwrap();
    drop(reader);

    assert!(
        !missing.load(std::sync::atomic::Ordering::Relaxed),
        "target disappeared during migrate --force"
    );
    assert!(
        !s.data.join("worksy.sqlite-wal").exists(),
        "stale -wal removed"
    );
    assert!(
        !s.data.join("worksy.sqlite-shm").exists(),
        "stale -shm removed"
    );
    assert_eq!(counts_of(&report.target), report.row_counts);
}

#[test]
fn db_backup_succeeds_while_db_holds_instance_lock() {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();
    let db = worksy_core::start(&s.data).unwrap().expect("database");
    // External `backup` is refused because `db` holds the instance lock...
    assert!(refusal(worksy_core::backup(&s.data)).contains("another Worksy"));
    // ...while `db.backup` succeeds in the same holding instance.
    let backed = db.backup(&s.data).unwrap();
    assert!(backed.is_file());
    assert_eq!(counts_of(&backed), counts_of(&s.source));
}

#[test]
fn migration_11_backfills_policy_accrual_only_for_system_and_monthly_accruals() {
    let s = setup();
    let src = Connection::open(&s.source).unwrap();
    src.execute(
        "INSERT INTO leave_transactions (employee_id, type, amount, date, year, remarks, created_by) \
         VALUES (3, 'ACCRUAL', 2.0, '2026-12-01', 2026, 'Bonus', 'admin')",
        [],
    )
    .unwrap();
    src.execute(
        "INSERT INTO leave_transactions (employee_id, type, amount, date, year, remarks, created_by) \
         VALUES (3, 'ACCRUAL', 1.0, '2026-01-01', 2026, 'Monthly accrual for January 2026', 'admin')",
        [],
    )
    .unwrap();
    drop(src);

    let report = worksy_core::migrate(&s.source, &s.data, false).unwrap();
    let db = Db::open(&report.target).unwrap();
    let rows = db
        .select::<LeaveTransaction>(
            "employee_id = 3 AND type = 'ACCRUAL' AND date IN ('2026-01-01', '2026-12-01')",
            [],
        )
        .unwrap();
    assert!(
        rows.iter()
            .all(|r| r.date != "2026-01-01".parse().unwrap() || r.policy_accrual)
    );
    let dec_manual = rows
        .iter()
        .find(|r| r.remarks.as_deref() == Some("Bonus"))
        .expect("manual bonus row");
    assert!(!dec_manual.policy_accrual);
}

#[test]
fn start_and_manual_backup_preserve_migrated_source_backups() {
    let s = setup();
    let src_backups = s.source.parent().unwrap().join("backups");
    fs::create_dir(&src_backups).unwrap();
    let migrated_names: Vec<String> = (1..=12)
        .map(|day| format!("worksy-2026-11-{day:02}T10-00-00-000Z.sqlite"))
        .collect();
    for name in &migrated_names {
        fs::write(src_backups.join(name), b"migrated").unwrap();
    }

    let report = worksy_core::migrate(s.source.parent().unwrap(), &s.data, false).unwrap();
    assert_eq!(report.backups_copied, 12);

    for _ in 0..12 {
        drop(worksy_core::start(&s.data).unwrap().expect("database"));
    }
    for _ in 0..12 {
        worksy_core::backup(&s.data).unwrap();
    }

    let dest_backups = s.data.join("backups");
    for name in &migrated_names {
        assert!(
            dest_backups.join(name).is_file(),
            "migrated backup {name} should survive start and manual backup rotation"
        );
    }
}

#[test]
fn start_and_manual_backup_preserve_migrate_force_prereplace_backup() {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();
    let report = worksy_core::migrate(&s.source, &s.data, true).unwrap();
    let prereplace = report.replaced_backup.expect("pre-replace backup created");
    assert!(prereplace.is_file());

    for _ in 0..12 {
        drop(worksy_core::start(&s.data).unwrap().expect("database"));
    }
    for _ in 0..12 {
        worksy_core::backup(&s.data).unwrap();
    }

    assert!(
        prereplace.is_file(),
        "pre-replace backup {} must never be deleted by rotation",
        prereplace.display()
    );
    assert_eq!(counts_of(&prereplace), report.row_counts);
}

#[test]
fn launching_many_times_in_one_day_preserves_prior_days_daily_backups() {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();
    let backups_dir = s.data.join("backups");
    fs::create_dir_all(&backups_dir).unwrap();

    // Seed prior days' automatic backups, including two on the same earlier day.
    let stale_intraday = "auto-2026-11-01T09-00-00-000Z.sqlite";
    let prior_daily = [
        "auto-2026-11-01T17-00-00-000Z.sqlite",
        "auto-2026-11-02T10-00-00-000Z.sqlite",
        "auto-2026-11-03T10-00-00-000Z.sqlite",
        "auto-2026-11-04T10-00-00-000Z.sqlite",
        "auto-2026-11-05T10-00-00-000Z.sqlite",
    ];
    fs::write(backups_dir.join(stale_intraday), b"stale").unwrap();
    for name in &prior_daily {
        fs::write(backups_dir.join(name), b"daily").unwrap();
    }

    // Also create a manual backup to verify auto rotation never deletes manual backups.
    let manual = worksy_core::backup(&s.data).unwrap();

    // Launch 12 times in one day.
    for _ in 0..12 {
        drop(worksy_core::start(&s.data).unwrap().expect("database"));
    }

    for name in &prior_daily {
        assert!(
            backups_dir.join(name).is_file(),
            "prior daily backup {name} should be preserved"
        );
    }
    assert!(
        !backups_dir.join(stale_intraday).exists(),
        "older intra-day backup {stale_intraday} should be pruned once newer backups fill the count window"
    );
    assert!(manual.is_file(), "manual backup should remain intact");

    let auto_count = fs::read_dir(&backups_dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("auto-") && n.ends_with(".sqlite"))
        .count();
    assert_eq!(auto_count, 5 + 10, "5 prior daily + 10 newest from today");
}

#[test]
fn auto_backup_daily_retention_caps_at_ten_days_and_last_backup_orders_by_time() {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();
    let backups_dir = s.data.join("backups");
    fs::create_dir_all(&backups_dir).unwrap();

    // Seed 11 distinct prior days; launching today makes 12 distinct days total, so the
    // oldest 2 days (Nov 01 and Nov 02) are pruned and Nov 03..Nov 11 + today remain.
    for day in 1..=11 {
        fs::write(
            backups_dir.join(format!("auto-2026-11-{day:02}T10-00-00-000Z.sqlite")),
            b"daily",
        )
        .unwrap();
    }
    drop(worksy_core::start(&s.data).unwrap().expect("database"));

    for day in 1..=2 {
        assert!(
            !backups_dir
                .join(format!("auto-2026-11-{day:02}T10-00-00-000Z.sqlite"))
                .exists()
        );
    }
    for day in 3..=11 {
        assert!(
            backups_dir
                .join(format!("auto-2026-11-{day:02}T10-00-00-000Z.sqlite"))
                .is_file()
        );
    }

    // `last_backup` orders by parsed timestamp across prefixes, not by filename prefix.
    fs::write(
        backups_dir.join("worksy-2090-01-01T00-00-00-000Z.sqlite"),
        b"older-than-auto",
    )
    .unwrap();
    fs::write(
        backups_dir.join("auto-2095-05-06T07-08-09-000Z.sqlite"),
        b"newest",
    )
    .unwrap();
    assert_eq!(
        worksy_core::last_backup(&s.data).unwrap().to_string(),
        "2095-05-06 07:08:09"
    );
}

fn mode(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p).unwrap().permissions().mode() & 0o777
}

fn chmod(p: &Path, m: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
}

/// SD7/P9: a pre-existing loose data folder and database are locked down by `start()`.
#[test]
fn start_tightens_loose_data_dir_database_and_backups() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    drop(worksy_core::start_empty(&data).unwrap());
    worksy_core::backup(&data).unwrap();
    let db = data.join("worksy.sqlite");
    let backups = data.join("backups");
    let backup = fs::read_dir(&backups)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    chmod(&data, 0o755);
    chmod(&db, 0o644);
    chmod(&backups, 0o755);
    chmod(&backup, 0o644);

    let db_handle = worksy_core::start(&data).unwrap().unwrap();
    assert_eq!(mode(&data), 0o700);
    assert_eq!(mode(&db), 0o600);
    assert_eq!(mode(&backups), 0o700);
    for entry in fs::read_dir(&backups).unwrap() {
        assert_eq!(mode(&entry.unwrap().path()), 0o600);
    }
    for suffix in ["-wal", "-shm"] {
        let side = data.join(format!("worksy.sqlite{suffix}"));
        if side.exists() {
            assert_eq!(mode(&side), 0o600, "{suffix}");
        }
    }
    drop(db_handle);
}

/// `migrate` into a pre-existing 0755 folder also ends 0700 / 0600.
#[test]
fn migrate_tightens_existing_data_dir() {
    let s = setup();
    fs::create_dir(&s.data).unwrap();
    chmod(&s.data, 0o755);
    worksy_core::migrate(&s.source, &s.data, false).unwrap();
    assert_eq!(mode(&s.data), 0o700);
    assert_eq!(mode(&s.data.join("worksy.sqlite")), 0o600);
}

/// `doctor` reports loose modes without changing them, and is quiet when tight.
#[test]
fn doctor_warns_about_loose_permissions() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    drop(worksy_core::start_empty(&data).unwrap());
    let tight = worksy_core::doctor(&data).unwrap();
    assert!(!tight.to_string().contains("WARN"), "{tight}");

    chmod(&data, 0o755);
    chmod(&data.join("worksy.sqlite"), 0o644);
    let loose = worksy_core::doctor(&data).unwrap().to_string();
    assert!(
        loose.contains("WARN") && loose.contains("0755") && loose.contains("0644"),
        "{loose}"
    );
    assert_eq!(mode(&data), 0o755, "doctor must not change modes");
}

/// A data dir holding a migrated copy of the fixture, plus a valid backup of it.
fn restore_setup() -> (Setup, PathBuf) {
    let s = setup();
    worksy_core::migrate(&s.source, &s.data, false).unwrap();
    let good = worksy_core::backup(&s.data).unwrap();
    (s, good)
}

fn pre_replace_backups(data: &Path) -> Vec<PathBuf> {
    fs::read_dir(data.join("backups"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("pre-replace-")
        })
        .collect()
}

#[test]
fn restore_refuses_bad_files_and_leaves_live_db_untouched() {
    let (s, _) = restore_setup();
    let live = s.data.join("worksy.sqlite");
    let before = fs::read(&live).unwrap();

    let garbage = s.data.join("garbage.sqlite");
    fs::write(&garbage, b"this is not a database at all, just text").unwrap();
    assert!(worksy_core::restore(&garbage, &s.data).is_err());

    let foreign = s.data.join("foreign.sqlite");
    Connection::open(&foreign)
        .unwrap()
        .execute_batch("CREATE TABLE t (x INTEGER)")
        .unwrap();
    assert!(refusal(worksy_core::restore(&foreign, &s.data)).contains("unknown schema"));

    assert!(worksy_core::restore(&s.data.join("missing.sqlite"), &s.data).is_err());
    assert_eq!(fs::read(&live).unwrap(), before, "live db changed");
    assert!(pre_replace_backups(&s.data).is_empty());
}

#[test]
fn restore_is_refused_while_an_instance_is_open() {
    let (s, good) = restore_setup();
    let live = s.data.join("worksy.sqlite");
    let _open = Db::open(&live).unwrap();
    let before = fs::read(&live).unwrap();
    let msg = refusal(worksy_core::restore(&good, &s.data));
    assert!(!msg.is_empty());
    assert_eq!(fs::read(&live).unwrap(), before);
}

#[test]
fn restore_swaps_in_backup_after_safety_backup_and_round_trips_counts() {
    let (s, good) = restore_setup();
    let live = s.data.join("worksy.sqlite");
    let good_counts = counts_of(&good);
    // Make the live db differ from the backup, and leave a stale sidecar behind.
    Connection::open(&live)
        .unwrap()
        .execute_batch("DELETE FROM attendance_flags; DELETE FROM attendance_report_approvals")
        .unwrap();
    fs::write(s.data.join("worksy.sqlite-wal"), b"stale").unwrap();
    let live_counts = counts_of(&live);

    let report = worksy_core::restore(&good, &s.data).unwrap();

    assert!(!s.data.join("worksy.sqlite-wal").exists());
    assert_eq!(report.row_counts, good_counts);
    assert_eq!(counts_of(&live), good_counts);
    let safety = report.previous_backup.expect("safety backup");
    assert_eq!(counts_of(&safety), live_counts);
    assert_eq!(pre_replace_backups(&s.data), vec![safety]);
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&live).unwrap().permissions().mode() & 0o777,
        0o600
    );
    Db::open(&live).unwrap();
}
