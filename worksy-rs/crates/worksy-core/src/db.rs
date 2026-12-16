//! SQLite storage: connections, schema versioning, migrate, backup and doctor.

use std::fmt;
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use sha2::{Digest, Sha256};

use crate::models::Table;

/// Schema migrations. Entry `i` takes the schema to version `i + 1`; the baseline is version 1.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_baseline.sql"),
    include_str!("../migrations/0002_holidays.sql"),
    include_str!("../migrations/0003_attendance_type.sql"),
    include_str!("../migrations/0004_loss_of_pay.sql"),
    include_str!("../migrations/0005_comp_off_ledger.sql"),
    include_str!("../migrations/0006_month_carry_forward.sql"),
    include_str!("../migrations/0007_employee_details.sql"),
    include_str!("../migrations/0008_last_sign_in.sql"),
    include_str!("../migrations/0009_exit_date.sql"),
    include_str!("../migrations/0010_employee_agency_history.sql"),
    include_str!("../migrations/0011_policy_accrual.sql"),
];

/// Schema version this build writes.
pub const LATEST_VERSION: u32 = MIGRATIONS.len() as u32;

/// The 9 baseline tables, parents before children.
pub const TABLES: [&str; 9] = [
    "users",
    "agencies",
    "agency_leave_policies",
    "employees",
    "attendance_records",
    "attendance_history",
    "leave_transactions",
    "attendance_flags",
    "attendance_report_approvals",
];

/// The database file name, on Windows and in the data dir.
pub const DB_FILE: &str = "worksy.sqlite";
const LOCK_FILE: &str = "worksy.lock";
const BACKUP_DIR: &str = "backups";
const KEEP_BACKUPS: usize = 10;
const AUTO_BACKUP_PREFIX: &str = "auto-";
const MANUAL_BACKUP_PREFIX: &str = "manual-";
const PRE_REPLACE_BACKUP_PREFIX: &str = "pre-replace-";
const LEGACY_BACKUP_PREFIX: &str = "worksy-";

#[derive(Clone, Copy)]
enum BackupKind {
    /// Automatic startup backup created by `start()`.
    Auto,
    /// Manual backup created by `worksy backup` or the Profile page.
    Manual,
    /// Pre-replace backup created before `migrate --force` overwrites an existing DB.
    PreReplace,
}

impl BackupKind {
    fn prefix(self) -> &'static str {
        match self {
            BackupKind::Auto => AUTO_BACKUP_PREFIX,
            BackupKind::Manual => MANUAL_BACKUP_PREFIX,
            BackupKind::PreReplace => PRE_REPLACE_BACKUP_PREFIX,
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    /// The operation was refused; the message says why.
    Refused(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Sqlite(e) => write!(f, "database error: {e}"),
            Error::Io(e) => write!(f, "file error: {e}"),
            Error::Refused(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Sqlite(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

/// The data dir: `override_dir`, else `$WORKSY_DATA_DIR`, else `$XDG_DATA_HOME/worksy`,
/// else `~/.local/share/worksy`.
pub fn data_dir(override_dir: Option<PathBuf>) -> Result<PathBuf> {
    let env = |k| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    resolve_data_dir(
        override_dir,
        env("WORKSY_DATA_DIR"),
        env("XDG_DATA_HOME"),
        env("HOME"),
    )
    .map_or_else(|| refused("no data dir: set WORKSY_DATA_DIR or HOME"), Ok)
}

fn resolve_data_dir(
    override_dir: Option<PathBuf>,
    worksy: Option<PathBuf>,
    xdg: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    override_dir
        .or(worksy)
        .or_else(|| xdg.filter(|p| p.is_absolute()).map(|p| p.join("worksy")))
        .or_else(|| home.map(|h| h.join(".local/share/worksy")))
}

/// Creates `dir` (and missing parents) with mode 0700. An existing dir is left as it is.
fn create_private_dir(dir: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    Ok(())
}

/// Sets `path`'s permission bits to `mode`; a missing path is skipped.
fn chmod(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    match fs::set_permissions(path, fs::Permissions::from_mode(mode)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

/// Locks down an existing data dir: 0700 on the folder and `backups/`, 0600 on the database,
/// its WAL/SHM files, the lock file and every backup. Story 21: readable only by the owner.
fn tighten_permissions(data_dir: &Path) -> Result<()> {
    chmod(data_dir, 0o700)?;
    for name in [DB_FILE, "worksy.sqlite-wal", "worksy.sqlite-shm", LOCK_FILE] {
        chmod(&data_dir.join(name), 0o600)?;
    }
    let backups = data_dir.join(BACKUP_DIR);
    if backups.is_dir() {
        chmod(&backups, 0o700)?;
        for entry in fs::read_dir(&backups)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                chmod(&entry.path(), 0o600)?;
            }
        }
    }
    Ok(())
}

fn path_str(path: &Path) -> Result<&str> {
    path.to_str().map_or_else(
        || refused(format!("path is not UTF-8: {}", path.display())),
        Ok,
    )
}

/// Opens an existing database read-write with WAL and foreign keys on.
/// Every read-write connection goes through here.
pub fn connect(path: &Path) -> Result<Connection> {
    let flags = OpenFlags::default().difference(OpenFlags::SQLITE_OPEN_CREATE);
    let conn = Connection::open_with_flags(path, flags)?;
    let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    if mode != "wal" {
        return refused(format!(
            "{}: cannot turn on WAL (journal mode is {mode})",
            path.display()
        ));
    }
    conn.pragma_update(None, "foreign_keys", true)?;
    Ok(conn)
}

/// Opens a database read-only, for a source that must never be written. WAL is not turned on
/// because that would rewrite the file header.
fn connect_read_only(path: &Path) -> Result<Connection> {
    if !path.is_file() {
        return refused(format!("no database at {}", path.display()));
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    Ok(conn)
}

/// SHA-256 of the schema in `sqlite_master`, sorted, with whitespace collapsed.
pub fn fingerprint(conn: &Connection) -> Result<String> {
    let mut stmt = conn.prepare(
        "SELECT type, name, tbl_name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY type, name",
    )?;
    let mut rows = stmt.query([])?;
    let mut hash = Sha256::new();
    while let Some(r) = rows.next()? {
        let sql: String = r.get(3)?;
        let sql = sql.split_whitespace().collect::<Vec<_>>().join(" ");
        let line = format!(
            "{}|{}|{}|{sql}\n",
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?
        );
        hash.update(line.as_bytes());
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Runs migrations `from..to` (0-based) on `conn`. Does not touch `user_version`.
fn run_migrations(conn: &Connection, from: u32, to: u32) -> Result<()> {
    for sql in &MIGRATIONS[from as usize..to as usize] {
        // SQLite makes sqlite_sequence itself and refuses to create it.
        let sql: Vec<_> = sql
            .lines()
            .filter(|l| !l.starts_with("CREATE TABLE sqlite_sequence"))
            .collect();
        conn.execute_batch(&sql.join("\n"))?;
    }
    Ok(())
}

/// The fingerprint a database at schema `version` must have.
pub fn known_fingerprint(version: u32) -> Result<String> {
    let conn = Connection::open_in_memory()?;
    run_migrations(&conn, 0, version)?;
    fingerprint(&conn)
}

/// The database's schema version, after checking its fingerprint matches that version.
/// `user_version` 0 is a database made by the old app (TypeORM), which is the baseline.
pub fn schema_version(conn: &Connection) -> Result<u32> {
    let stored: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let version = stored.max(1);
    if version > LATEST_VERSION {
        return refused(format!(
            "schema version {version} is newer than this Worksy understands ({LATEST_VERSION}); update Worksy"
        ));
    }
    let found = fingerprint(conn)?;
    if found != known_fingerprint(version)? {
        return refused(format!(
            "unknown schema (fingerprint {found}, user_version {stored}): this is not a Worksy database Worksy recognizes"
        ));
    }
    Ok(version)
}

/// Applies pending migrations in one transaction and sets `user_version` to the latest.
fn apply_pending(conn: &Connection) -> Result<()> {
    let version = schema_version(conn)?;
    let tx = conn.unchecked_transaction()?;
    run_migrations(&tx, version, LATEST_VERSION)?;
    tx.pragma_update(None, "user_version", LATEST_VERSION)?;
    tx.commit()?;
    Ok(())
}

fn integrity(conn: &Connection) -> Result<String> {
    let mut stmt = conn.prepare("PRAGMA integrity_check")?;
    let lines: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(lines.join("; "))
}

fn foreign_key_violations(conn: &Connection) -> Result<usize> {
    let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
    Ok(stmt.query_map([], |_| Ok(()))?.count())
}

/// Integrity, foreign keys and fingerprint. Returns the schema version.
fn verify(conn: &Connection, path: &Path) -> Result<u32> {
    let where_ = path.display();
    let integrity = integrity(conn)?;
    if integrity != "ok" {
        return refused(format!("{where_}: integrity check failed: {integrity}"));
    }
    let violations = foreign_key_violations(conn)?;
    if violations > 0 {
        return refused(format!(
            "{where_}: {violations} foreign key violation(s); run PRAGMA foreign_key_check"
        ));
    }
    schema_version(conn).map_err(|e| Error::Refused(format!("{where_}: {e}")))
}

/// Row count per table, in `TABLES` order.
pub fn row_counts(conn: &Connection) -> Result<Vec<(&'static str, i64)>> {
    TABLES
        .iter()
        .map(|&t| {
            Ok((
                t,
                conn.query_row(&format!("SELECT count(*) FROM \"{t}\""), [], |r| r.get(0))?,
            ))
        })
        .collect()
}

/// Advisory exclusive `flock` on `<data_dir>/worksy.lock`, held for the lifetime of the guard.
struct InstanceLock {
    _file: fs::File,
    dir: PathBuf,
}

impl InstanceLock {
    /// Acquires an exclusive non-blocking `flock` on `<dir>/worksy.lock`.
    /// Never unlinks the lock file on drop so concurrent openers share the same inode.
    fn acquire(dir: &Path) -> Result<Self> {
        use std::os::unix::fs::OpenOptionsExt;
        create_private_dir(dir)?;
        let file = fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .open(dir.join(LOCK_FILE))?;
        match file.try_lock() {
            Ok(()) => Ok(Self {
                _file: file,
                dir: dir.to_path_buf(),
            }),
            Err(fs::TryLockError::WouldBlock) => refused(format!(
                "another Worksy instance is already using {}",
                dir.display()
            )),
            Err(fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }
}

fn lock_for_db_path(path: &Path) -> Result<Option<InstanceLock>> {
    if path.file_name() != Some(std::ffi::OsStr::new(DB_FILE)) {
        return Ok(None);
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !dir.is_dir() {
        return Ok(None);
    }
    Ok(Some(InstanceLock::acquire(dir)?))
}

fn same_dir(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (fs::canonicalize(a), fs::canonicalize(b)),
            (Ok(ca), Ok(cb)) if ca == cb
        )
}

/// An open Worksy database at the latest schema.
pub struct Db {
    conn: Connection,
    /// Today for the rules, when a test pins it; else the local date.
    today: std::cell::Cell<Option<crate::models::Date>>,
    /// Exclusive instance lock on `<data_dir>/worksy.lock`, held while open.
    lock: Option<InstanceLock>,
    /// In-memory consecutive failed login tracking and backoff window.
    pub(crate) login_throttle: std::cell::Cell<crate::auth::LoginThrottle>,
    /// Clock override for deterministic login backoff tests.
    pub(crate) login_now: std::cell::Cell<Option<std::time::Instant>>,
}

impl Db {
    /// Opens an existing database. Refuses an unknown schema; applies pending migrations.
    pub fn open(path: &Path) -> Result<Db> {
        let lock = lock_for_db_path(path)?;
        Self::open_with_lock(path, lock)
    }

    fn open_with_lock(path: &Path, lock: Option<InstanceLock>) -> Result<Db> {
        let conn = connect(path)?;
        apply_pending(&conn)?;
        Ok(Db {
            conn,
            today: Default::default(),
            lock,
            login_throttle: Default::default(),
            login_now: Default::default(),
        })
    }

    /// Creates a new, empty database at the latest schema. Refuses an existing file.
    pub fn create(path: &Path) -> Result<Db> {
        if path.exists() {
            return refused(format!("{} already exists", path.display()));
        }
        let lock = lock_for_db_path(path)?;
        Self::create_with_lock(path, lock)
    }

    fn create_with_lock(path: &Path, lock: Option<InstanceLock>) -> Result<Db> {
        if path.exists() {
            return refused(format!("{} already exists", path.display()));
        }
        Connection::open(path)?;
        let conn = connect(path)?;
        let tx = conn.unchecked_transaction()?;
        run_migrations(&tx, 0, LATEST_VERSION)?;
        tx.pragma_update(None, "user_version", LATEST_VERSION)?;
        tx.commit()?;
        Ok(Db {
            conn,
            today: Default::default(),
            lock,
            login_throttle: Default::default(),
            login_now: Default::default(),
        })
    }

    /// Writes a timestamped backup of `data_dir` without re-acquiring the lock if this `Db`
    /// already holds it.
    pub fn backup(&self, data_dir: &Path) -> Result<PathBuf> {
        let _guard = if self
            .lock
            .as_ref()
            .is_some_and(|l| same_dir(&l.dir, data_dir))
        {
            None
        } else {
            if !data_dir.is_dir() {
                return refused(format!(
                    "no database at {}",
                    data_dir.join(DB_FILE).display()
                ));
            }
            Some(InstanceLock::acquire(data_dir)?)
        };
        backup_locked(data_dir, BackupKind::Manual)
    }

    /// Pins the date the rules treat as today (accruals run up to it). For tests that replay
    /// a capture made on a known day.
    pub fn set_today(&self, date: Option<crate::models::Date>) {
        self.today.set(date);
    }

    /// Today, or the date pinned with [`Db::set_today`].
    pub fn today(&self) -> crate::models::Date {
        self.today.get().unwrap_or_else(crate::calendar::today)
    }

    /// The database's size in bytes: its pages, without the write-ahead log.
    pub fn size_bytes(&self) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT page_count * page_size FROM pragma_page_count(), pragma_page_size()",
            [],
            |r| r.get(0),
        )?)
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// For hooks that need it mutable, such as a test tracing the statements run.
    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// Every row of `T`'s table, by id.
    pub fn all<T: Table>(&self) -> Result<Vec<T>> {
        self.select("1", [])
    }

    /// The rows of `T`'s table matching the SQL condition `filter`, by id.
    pub fn select<T: Table>(&self, filter: &str, params: impl rusqlite::Params) -> Result<Vec<T>> {
        let sql = format!(
            "SELECT {} FROM \"{}\" WHERE {filter} ORDER BY id",
            quoted(T::COLUMNS),
            T::NAME
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let rows = stmt
            .query_map(params, T::from_row)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// Inserts `row` with its own id.
    pub fn insert<T: Table>(&self, row: &T) -> Result<()> {
        let marks = vec!["?"; T::COLUMNS.len()].join(", ");
        let sql = format!(
            "INSERT INTO \"{}\" ({}) VALUES ({marks})",
            T::NAME,
            quoted(T::COLUMNS)
        );
        self.conn.prepare_cached(&sql)?.execute(&*row.values())?;
        Ok(())
    }
}

fn quoted(cols: &[&str]) -> String {
    cols.iter()
        .map(|c| format!("\"{c}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Removes `-wal` and `-shm` sidecar files for a database path, if present.
fn remove_sidecar_files(path: &Path) -> Result<()> {
    for suffix in ["-wal", "-shm"] {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        match fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

/// Removes a database file and its WAL/SHM side files, if present.
fn remove_db_files(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    remove_sidecar_files(path)
}

/// What `migrate` did.
#[derive(Debug)]
pub struct MigrateReport {
    pub source: PathBuf,
    pub target: PathBuf,
    /// Backup of the replaced target (with `force`).
    pub replaced_backup: Option<PathBuf>,
    pub schema_version: u32,
    pub row_counts: Vec<(&'static str, i64)>,
    /// Files copied from the source's `backups/` folder.
    pub backups_copied: usize,
}

impl fmt::Display for MigrateReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "migrated {} -> {}",
            self.source.display(),
            self.target.display()
        )?;
        if let Some(b) = &self.replaced_backup {
            writeln!(f, "previous database backed up to {}", b.display())?;
        }
        writeln!(
            f,
            "schema version {}; integrity ok; foreign keys ok",
            self.schema_version
        )?;
        for (table, n) in &self.row_counts {
            writeln!(f, "  {table:<28} {n:>7}")?;
        }
        write!(f, "{} backup file(s) copied", self.backups_copied)
    }
}

/// Copies a Windows `worksy.sqlite` (`from` is the file or the folder holding it) into
/// `data_dir`. The source is only ever opened read-only.
pub fn migrate(from: &Path, data_dir: &Path, force: bool) -> Result<MigrateReport> {
    let source = if from.is_dir() {
        from.join(DB_FILE)
    } else {
        from.to_path_buf()
    };
    let src = connect_read_only(&source)?;
    verify(&src, &source)?;
    let counts = row_counts(&src)?;

    let _lock = InstanceLock::acquire(data_dir)?;
    let target = data_dir.join(DB_FILE);
    let replaced_backup = if target.exists() {
        if !force {
            return refused(format!(
                "{} already exists; pass --force to replace it (it is backed up first)",
                target.display()
            ));
        }
        Some(backup_locked(data_dir, BackupKind::PreReplace)?)
    } else {
        None
    };

    let tmp = data_dir.join(format!("{DB_FILE}.migrating"));
    remove_db_files(&tmp)?;
    src.execute("VACUUM INTO ?1", [path_str(&tmp)?])?;
    drop(src);

    let schema_version = {
        let conn = connect(&tmp)?;
        apply_pending(&conn)?;
        let version = verify(&conn, &tmp)?;
        let after = row_counts(&conn)?;
        if after != counts {
            return refused(format!(
                "row counts changed during copy: {counts:?} -> {after:?}"
            ));
        }
        version
    }; // Closing the last connection checkpoints and removes tmp's WAL.

    // Atomically replace target, then remove any stale WAL/SHM sidecars from the old database.
    fs::rename(&tmp, &target)?;
    remove_sidecar_files(&target)?;

    let mut backups_copied = 0;
    let src_backups = source.parent().unwrap_or(Path::new(".")).join(BACKUP_DIR);
    if src_backups.is_dir() {
        let dest = data_dir.join(BACKUP_DIR);
        create_private_dir(&dest)?;
        for entry in fs::read_dir(&src_backups)? {
            let entry = entry?;
            let to = dest.join(entry.file_name());
            if entry.file_type()?.is_file() && !to.exists() {
                fs::copy(entry.path(), to)?;
                backups_copied += 1;
            }
        }
    }

    tighten_permissions(data_dir)?;
    Ok(MigrateReport {
        source,
        target,
        replaced_backup,
        schema_version,
        row_counts: counts,
        backups_copied,
    })
}

/// What `restore` did.
#[derive(Debug)]
pub struct RestoreReport {
    pub source: PathBuf,
    /// Safety backup of the database that was replaced (exempt from rotation). `None` if there was none.
    pub previous_backup: Option<PathBuf>,
    pub row_counts: Vec<(&'static str, i64)>,
}

impl fmt::Display for RestoreReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "restored {}", self.source.display())?;
        if let Some(b) = &self.previous_backup {
            writeln!(f, "previous database backed up to {}", b.display())?;
        }
        for (table, n) in &self.row_counts {
            writeln!(f, "  {table:<28} {n:>7}")?;
        }
        write!(f, "integrity ok; foreign keys ok")
    }
}

/// Replaces the data dir's database with the backup `from`. Takes the instance lock first (so a
/// running Worksy refuses it), verifies `from` before touching anything, backs up the current
/// database as a `pre-replace-` file, then renames a verified copy into place.
pub fn restore(from: &Path, data_dir: &Path) -> Result<RestoreReport> {
    if !data_dir.is_dir() {
        return refused(format!("no data folder at {}", data_dir.display()));
    }
    let _lock = InstanceLock::acquire(data_dir)?;
    let src = connect_read_only(from)?;
    verify(&src, from)?;

    let target = data_dir.join(DB_FILE);
    let previous_backup = if target.is_file() {
        Some(backup_locked(data_dir, BackupKind::PreReplace)?)
    } else {
        None
    };

    let tmp = data_dir.join(format!("{DB_FILE}.restoring"));
    remove_db_files(&tmp)?;
    src.execute("VACUUM INTO ?1", [path_str(&tmp)?])?;
    let counts = row_counts(&src)?;
    drop(src);

    {
        let conn = connect(&tmp)?;
        apply_pending(&conn)?;
        verify(&conn, &tmp)?;
        let after = row_counts(&conn)?;
        if after != counts {
            return refused(format!(
                "row counts changed during copy: {counts:?} -> {after:?}"
            ));
        }
    } // Closing the last connection checkpoints and removes tmp's WAL.

    fs::rename(&tmp, &target)?;
    remove_sidecar_files(&target)?;
    tighten_permissions(data_dir)?;
    Ok(RestoreReport {
        source: from.to_path_buf(),
        previous_backup,
        row_counts: counts,
    })
}

/// Opens the data dir's database for the app: writes an automatic startup backup first
/// (retaining the newest 10 plus one daily restore point per calendar day for 10 days),
/// opens it and seeds the admin. `None` when there is no database yet.
pub fn start(data_dir: &Path) -> Result<Option<Db>> {
    if !data_dir.is_dir() {
        return Ok(None);
    }
    let lock = InstanceLock::acquire(data_dir)?;
    let path = data_dir.join(DB_FILE);
    if !path.is_file() {
        return Ok(None);
    }
    backup_locked(data_dir, BackupKind::Auto)?;
    let db = Db::open_with_lock(&path, Some(lock))?;
    db.seed_admin()?;
    tighten_permissions(data_dir)?;
    Ok(Some(db))
}

/// Creates an empty database in `data_dir` (made with mode 0700) with the seeded `admin/admin`,
/// who must change the password on first login. Refuses an existing database.
pub fn start_empty(data_dir: &Path) -> Result<Db> {
    let lock = InstanceLock::acquire(data_dir)?;
    let db = Db::create_with_lock(&data_dir.join(DB_FILE), Some(lock))?;
    db.seed_admin()?;
    tighten_permissions(data_dir)?;
    Ok(db)
}

/// Copies the data dir's database to `backups/manual-<UTC time>.sqlite` and keeps the newest 10
/// manual backups without touching migrated, pre-replace or automatic backups.
pub fn backup(data_dir: &Path) -> Result<PathBuf> {
    if !data_dir.is_dir() {
        return refused(format!(
            "no database at {}",
            data_dir.join(DB_FILE).display()
        ));
    }
    let _lock = InstanceLock::acquire(data_dir)?;
    backup_locked(data_dir, BackupKind::Manual)
}

fn backup_locked(data_dir: &Path, kind: BackupKind) -> Result<PathBuf> {
    let db = data_dir.join(DB_FILE);
    if !db.is_file() {
        return refused(format!("no database at {}", db.display()));
    }
    let conn = connect(&db)?;
    let dir = data_dir.join(BACKUP_DIR);
    create_private_dir(&dir)?;
    let prefix = kind.prefix();
    let path = loop {
        let now: String =
            conn.query_row("SELECT strftime('%Y-%m-%dT%H-%M-%f', 'now')", [], |r| {
                r.get(0)
            })?;
        let p = dir.join(format!("{prefix}{}Z.sqlite", now.replace('.', "-")));
        if !p.exists() {
            break p;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    };
    conn.execute("VACUUM INTO ?1", [path_str(&path)?])?;

    match kind {
        BackupKind::Auto => prune_auto_backups(&dir)?,
        BackupKind::Manual => prune_manual_backups(&dir)?,
        BackupKind::PreReplace => {}
    }
    tighten_permissions(data_dir)?;
    Ok(path)
}

fn parse_backup_timestamp(name: &str, prefix: &str) -> Option<chrono::NaiveDateTime> {
    let rest = name.strip_prefix(prefix)?.strip_suffix(".sqlite")?;
    chrono::NaiveDateTime::parse_from_str(rest, "%Y-%m-%dT%H-%M-%S-%3fZ").ok()
}

/// Matching backup files in `dir` for `prefixes`, sorted newest first by parsed UTC timestamp.
fn dated_backups(dir: &Path, prefixes: &[&str]) -> Result<Vec<(String, chrono::NaiveDateTime)>> {
    let mut entries: Vec<_> = fs::read_dir(dir)?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|name| {
            let ts = prefixes
                .iter()
                .find_map(|prefix| parse_backup_timestamp(&name, prefix))?;
            Some((name, ts))
        })
        .collect();
    entries.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    Ok(entries)
}

fn prune_manual_backups(dir: &Path) -> Result<()> {
    for (old, _) in dated_backups(dir, &[MANUAL_BACKUP_PREFIX])?
        .into_iter()
        .skip(KEEP_BACKUPS)
    {
        fs::remove_file(dir.join(old))?;
    }
    Ok(())
}

/// Retains the newest `KEEP_BACKUPS` automatic backups plus the latest automatic backup for each
/// of the newest `KEEP_BACKUPS` calendar days so multiple launches in one day never evict prior
/// days' restore points.
fn prune_auto_backups(dir: &Path) -> Result<()> {
    let mut seen_days = std::collections::HashSet::new();
    for (idx, (name, ts)) in dated_backups(dir, &[AUTO_BACKUP_PREFIX])?
        .into_iter()
        .enumerate()
    {
        let is_daily = seen_days.insert(ts.date()) && seen_days.len() <= KEEP_BACKUPS;
        let is_recent = idx < KEEP_BACKUPS;
        if !is_recent && !is_daily {
            fs::remove_file(dir.join(name))?;
        }
    }
    Ok(())
}

/// When the data dir's newest backup was taken (UTC, from its name). `None` without one.
pub fn last_backup(data_dir: &Path) -> Option<crate::models::DateTime> {
    let entries = dated_backups(
        &data_dir.join(BACKUP_DIR),
        &[
            AUTO_BACKUP_PREFIX,
            MANUAL_BACKUP_PREFIX,
            PRE_REPLACE_BACKUP_PREFIX,
            LEGACY_BACKUP_PREFIX,
        ],
    )
    .ok()?;
    entries
        .into_iter()
        .find_map(|(_, ts)| chrono::Timelike::with_nanosecond(&ts, 0).map(crate::models::DateTime))
}

/// Health of the data dir's database.
#[derive(Debug)]
pub struct DoctorReport {
    pub database: PathBuf,
    pub integrity: String,
    pub foreign_key_violations: usize,
    /// The schema version, or why the schema is not recognized.
    pub schema: std::result::Result<u32, String>,
    /// The data dir (wider than 0700) and database file (wider than 0600) with their modes.
    pub loose_permissions: Vec<(PathBuf, u32)>,
}

impl DoctorReport {
    pub fn healthy(&self) -> bool {
        self.integrity == "ok" && self.foreign_key_violations == 0 && self.schema.is_ok()
    }
}

impl fmt::Display for DoctorReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mark = |ok: bool| if ok { "ok  " } else { "FAIL" };
        writeln!(f, "database      {}", self.database.display())?;
        writeln!(
            f,
            "{} integrity    {}",
            mark(self.integrity == "ok"),
            self.integrity
        )?;
        writeln!(
            f,
            "{} foreign keys {} violation(s)",
            mark(self.foreign_key_violations == 0),
            self.foreign_key_violations
        )?;
        match &self.schema {
            Ok(v) => write!(f, "ok   schema       version {v} (latest {LATEST_VERSION})")?,
            Err(e) => write!(f, "FAIL schema       {e}")?,
        }
        for (path, mode) in &self.loose_permissions {
            write!(
                f,
                "\nWARN permissions  {} is {mode:04o}; run `worksy backup` or start Worksy to fix",
                path.display()
            )?;
        }
        Ok(())
    }
}

/// Checks the data dir's database without migrating it.
pub fn doctor(data_dir: &Path) -> Result<DoctorReport> {
    let database = data_dir.join(DB_FILE);
    if !database.is_file() {
        return refused(format!(
            "no database at {}; run `worksy migrate` first",
            database.display()
        ));
    }
    let conn = connect(&database)?;
    let loose_permissions = [(data_dir, 0o077), (database.as_path(), 0o177)]
        .into_iter()
        .filter_map(|(p, wider)| {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(p).ok()?.permissions().mode() & 0o777;
            (mode & wider != 0).then(|| (p.to_path_buf(), mode))
        })
        .collect();
    Ok(DoctorReport {
        loose_permissions,
        integrity: integrity(&conn)?,
        foreign_key_violations: foreign_key_violations(&conn)?,
        schema: schema_version(&conn).map_err(|e| e.to_string()),
        database,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_dir_precedence() {
        let p = |s: &str| Some(PathBuf::from(s));
        assert_eq!(
            resolve_data_dir(p("/o"), p("/w"), p("/x"), p("/h")),
            p("/o")
        );
        assert_eq!(resolve_data_dir(None, p("/w"), p("/x"), p("/h")), p("/w"));
        assert_eq!(
            resolve_data_dir(None, None, p("/x"), p("/h")),
            p("/x/worksy")
        );
        assert_eq!(
            resolve_data_dir(None, None, p("rel"), p("/h")),
            p("/h/.local/share/worksy")
        );
        assert_eq!(resolve_data_dir(None, None, None, None), None);
    }

    #[test]
    fn baseline_is_the_oracle_schema_verbatim() {
        let oracle = include_str!("../../../../oracle/fixture.sqlite.schema.sql");
        assert_eq!(MIGRATIONS[0], oracle);
    }
}
