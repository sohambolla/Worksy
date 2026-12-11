//! Login, seed, password change, profile and app start, through the core facade.

use std::fs;
use std::path::Path;

use worksy_core::models::{User, UserRole};
use worksy_core::{Db, Error};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

/// The fixture migrated into `dir`. Every fixture password is "fixture".
fn fixture_db(dir: &Path) -> Db {
    let report = worksy_core::migrate(Path::new(FIXTURE), dir, false).unwrap();
    Db::open(&report.target).unwrap()
}

fn refusal<T: std::fmt::Debug>(r: worksy_core::Result<T>) -> String {
    match r {
        Err(Error::Refused(m)) => m,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn fixture_admin_logs_in_with_existing_bcrypt_hash() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let s = db.login("admin", "fixture").unwrap();
    assert_eq!(s.username, "admin");
    assert!(!s.must_change_password);
    assert_eq!(db.login("  ADMIN ", "fixture").unwrap().user_id, s.user_id);

    let p = db.profile(&s).unwrap();
    assert_eq!(
        (p.username.as_str(), p.role, p.employee_name),
        ("admin", UserRole::Admin, None)
    );
}

#[test]
fn wrong_password_unknown_and_inactive_users_are_refused_alike() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    for (user, pass) in [
        ("admin", "wrong"),
        ("admin", ""),
        ("nobody", "fixture"),
        ("user2", "fixture"),
    ] {
        assert_eq!(
            refusal(db.login(user, pass)),
            "Invalid username or password",
            "{user}"
        );
    }
}

#[test]
fn employees_are_refused_after_a_correct_password() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let employee = db
        .select::<User>("role = 'EMPLOYEE' AND active = 1", [])
        .unwrap()
        .remove(0);
    assert_eq!(
        refusal(db.login(&employee.username, "fixture")),
        "Only administrators can sign in to Worksy"
    );
    assert_eq!(
        refusal(db.login(&employee.username, "wrong")),
        "Invalid username or password"
    );
}

#[test]
fn seed_only_when_no_admin_exists() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let before = db.all::<User>().unwrap();
    assert!(!db.seed_admin().unwrap());
    assert_eq!(db.all::<User>().unwrap(), before);

    let fresh = Db::create(&tmp.path().join("fresh.sqlite")).unwrap();
    assert!(fresh.seed_admin().unwrap());
    assert!(!fresh.seed_admin().unwrap());
    let users = fresh.all::<User>().unwrap();
    assert_eq!(users.len(), 1);
    let admin = &users[0];
    assert_eq!(
        (admin.username.as_str(), admin.role),
        ("admin", UserRole::Admin)
    );
    assert!(admin.must_change_password && admin.active && admin.employee_id.is_none());
}

#[test]
fn forced_password_change_flow() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Db::create(&tmp.path().join("fresh.sqlite")).unwrap();
    db.seed_admin().unwrap();

    let mut s = db.login("admin", "admin").unwrap();
    assert!(s.must_change_password);
    assert_eq!(
        refusal(db.change_password(&mut s, "wrong", "s3cret")),
        "Current password is incorrect"
    );
    assert_eq!(
        refusal(db.change_password(&mut s, "admin", "abc")),
        "New password must be at least 4 characters"
    );
    assert_eq!(
        refusal(db.change_password(&mut s, "admin", "admin")),
        "New password must be different from the current one"
    );
    assert!(s.must_change_password);

    db.change_password(&mut s, "admin", "s3cret").unwrap();
    assert!(!s.must_change_password);
    assert_eq!(
        refusal(db.login("admin", "admin")),
        "Invalid username or password"
    );
    let again = db.login("admin", "s3cret").unwrap();
    assert!(!again.must_change_password);
    let stored = &db.all::<User>().unwrap()[0];
    assert!(
        stored.password_hash.starts_with("$2b$10$"),
        "{}",
        stored.password_hash
    );
}

#[test]
fn start_backs_up_keeps_ten_and_opens() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    assert!(
        worksy_core::start(&data).unwrap().is_none(),
        "no database yet"
    );

    drop(fixture_db(&data));
    for _ in 0..12 {
        let db = worksy_core::start(&data).unwrap().expect("database");
        db.login("admin", "fixture").unwrap();
    }
    assert_eq!(fs::read_dir(data.join("backups")).unwrap().count(), 10);
}

#[test]
fn start_empty_seeds_admin_and_refuses_an_existing_database() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("new/data");
    let db = worksy_core::start_empty(&data).unwrap();
    assert!(db.login("admin", "admin").unwrap().must_change_password);
    drop(db);
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&data).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(
        worksy_core::start(&data).unwrap().is_some(),
        "opens afterwards"
    );
    assert!(refusal(worksy_core::start_empty(&data).map(drop)).ends_with("already exists"));
}

/// #64: each sign-in remembers the one before it, for the profile page. A failed one doesn't
/// count.
#[test]
fn last_sign_in_is_the_one_before() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let first = db.login("admin", "fixture").unwrap();
    assert_eq!(
        first.last_sign_in, None,
        "the fixture has never signed in here"
    );
    assert_eq!(db.profile(&first).unwrap().last_sign_in, None);

    let stamp = "2026-12-01 08:30:00";
    db.conn()
        .execute(
            "UPDATE users SET last_login_at = ?1 WHERE id = ?2",
            rusqlite::params![stamp, first.user_id],
        )
        .unwrap();
    refusal(db.login("admin", "wrong"));
    let second = db.login("admin", "fixture").unwrap();
    assert_eq!(second.last_sign_in.unwrap().to_string(), stamp);
    assert_eq!(
        db.profile(&second).unwrap().last_sign_in,
        second.last_sign_in
    );

    // That sign-in was stored in turn, as now.
    let third = db.login("admin", "fixture").unwrap();
    let at = third.last_sign_in.expect("second sign-in stored").0;
    let now = chrono::Utc::now().naive_utc();
    assert!((now - at).num_seconds().abs() < 60, "{at} vs {now}");
}
