//! Login, the admin seed, password change and profile. The session lives in memory only.

use std::time::{Duration, Instant};

use rusqlite::params;

use crate::db::{Db, Error, Result};
use crate::models::{DateTime, Employee, User, UserRole};

/// The old backend's bcrypt cost; existing hashes keep theirs.
pub(crate) const BCRYPT_COST: u32 = 10;
/// Minimum length for newly set passwords.
pub const MIN_PASSWORD_LEN: usize = 8;

/// Consecutive failed login attempts allowed before progressive backoff begins.
const FREE_LOGIN_ATTEMPTS: u32 = 5;
/// Maximum cooldown delay after repeated failed logins.
const MAX_BACKOFF_SECS: u64 = 60;

/// Fixed cost-10 bcrypt hash verified when no active matching user exists, keeping login timing
/// comparable whether or not the username exists.
const DUMMY_BCRYPT_HASH: &str = "$2b$10$N9qo8uLOickgx2ZMRZoMyeIjZAgcfl7p92ldGxad68LJZdL17lhWy";

const INVALID: &str = "Invalid username or password";

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct LoginThrottle {
    failures: u32,
    blocked_until: Option<Instant>,
}

/// Progressive cooldown delay after `failures` consecutive failed logins (>5 triggers backoff).
pub fn login_backoff_delay(failures: u32) -> Duration {
    if failures <= FREE_LOGIN_ATTEMPTS {
        return Duration::ZERO;
    }
    let shift = failures - FREE_LOGIN_ATTEMPTS - 1;
    let secs = 1u64
        .checked_shl(shift)
        .unwrap_or(u64::MAX)
        .min(MAX_BACKOFF_SECS);
    Duration::from_secs(secs)
}

/// The signed-in admin. Held by the UI in memory; nothing is stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub user_id: i64,
    pub username: String,
    /// The user must pick a new password before using the app.
    pub must_change_password: bool,
    /// The sign-in before this one (UTC), `None` on the first.
    pub last_sign_in: Option<DateTime>,
}

/// What the profile page shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub username: String,
    pub role: UserRole,
    pub employee_name: Option<String>,
    /// The sign-in before the current one (UTC), `None` on the first.
    pub last_sign_in: Option<DateTime>,
    pub created_at: DateTime,
    pub updated_at: DateTime,
}

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

#[cfg(test)]
thread_local! {
    static LAST_VERIFIED_HASH: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

fn verify(password: &str, hash: &str) -> bool {
    #[cfg(test)]
    LAST_VERIFIED_HASH.with(|cell| *cell.borrow_mut() = Some(hash.to_owned()));
    bcrypt::verify(password, hash).unwrap_or(false)
}

impl Db {
    /// Pins the clock used for login backoff checks, for deterministic tests.
    pub fn set_login_now(&self, now: Option<Instant>) {
        self.login_now.set(now);
    }

    fn current_login_now(&self) -> Instant {
        self.login_now.get().unwrap_or_else(Instant::now)
    }

    fn record_login_failure(&self, now: Instant) {
        let mut throttle = self.login_throttle.get();
        let failures = throttle.failures.saturating_add(1);
        let delay = login_backoff_delay(failures);
        throttle.failures = failures;
        throttle.blocked_until = (!delay.is_zero()).then(|| now + delay);
        self.login_throttle.set(throttle);
    }

    fn user(&self, id: i64) -> Result<User> {
        match self.select::<User>("id = ?1", [id])?.pop() {
            Some(u) => Ok(u),
            None => refused("User not found"),
        }
    }

    /// Checks the password against the stored bcrypt hash. Usernames match case-insensitively
    /// (the old backend lower-cased them) and inactive users can't log in. Only admins may.
    /// Signing in with the default `"admin"` password always forces a password change.
    ///
    /// Unknown and inactive usernames still run [`bcrypt::verify`] against a fixed dummy hash so
    /// timing doesn't leak valid accounts. After 5 consecutive failures, further attempts hit a
    /// progressive in-memory cooldown until a successful login resets it.
    pub fn login(&self, username: &str, password: &str) -> Result<Session> {
        let now = self.current_login_now();
        if let Some(until) = self.login_throttle.get().blocked_until
            && now < until
        {
            let remaining = until.duration_since(now);
            let secs = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
            let unit = if secs == 1 { "second" } else { "seconds" };
            return refused(format!(
                "Too many failed login attempts. Try again in {secs} {unit}."
            ));
        }

        let username = username.trim().to_lowercase();
        let Some(user) = self
            .select::<User>("username = ?1 AND active = 1", [&username])?
            .pop()
        else {
            let _ = verify(password, DUMMY_BCRYPT_HASH);
            self.record_login_failure(now);
            return refused(INVALID);
        };
        if !verify(password, &user.password_hash) {
            self.record_login_failure(now);
            return refused(INVALID);
        }
        if user.role != UserRole::Admin {
            self.record_login_failure(now);
            return refused("Only administrators can sign in to Worksy");
        }
        let must_change_password = user.must_change_password || password == "admin";
        self.conn().execute(
            "UPDATE users SET last_login_at = datetime('now'), must_change_password = ?2 WHERE id = ?1",
            params![user.id, must_change_password],
        )?;
        self.login_throttle.set(LoginThrottle::default());
        Ok(Session {
            user_id: user.id,
            username: user.username,
            must_change_password,
            last_sign_in: user.last_login_at,
        })
    }

    /// Replaces the password after checking the current one, and clears the forced change.
    pub fn change_password(&self, session: &mut Session, current: &str, new: &str) -> Result<()> {
        let user = self.user(session.user_id)?;
        if !verify(current, &user.password_hash) {
            return refused("Current password is incorrect");
        }
        if new == current {
            return refused("New password must be different from the current one");
        }
        if new.chars().count() < MIN_PASSWORD_LEN {
            return refused(format!(
                "New password must be at least {MIN_PASSWORD_LEN} characters"
            ));
        }
        let hash = bcrypt::hash(new, BCRYPT_COST)
            .map_err(|e| Error::Refused(format!("cannot hash password: {e}")))?;
        self.conn().execute(
            "UPDATE users SET password_hash = ?1, must_change_password = 0, updated_at = datetime('now') WHERE id = ?2",
            params![hash, user.id],
        )?;
        session.must_change_password = false;
        Ok(())
    }

    pub fn profile(&self, session: &Session) -> Result<Profile> {
        let user = self.user(session.user_id)?;
        let employee = match user.employee_id {
            Some(id) => self.select::<Employee>("id = ?1", [id])?.pop(),
            None => None,
        };
        Ok(Profile {
            username: user.username,
            role: user.role,
            employee_name: employee.map(|e| e.full_name),
            last_sign_in: session.last_sign_in,
            created_at: user.created_at,
            updated_at: user.updated_at,
        })
    }

    /// Creates `admin`/`admin` with a forced password change when no active admin exists.
    /// If the `admin` username already belongs to an inactive admin, reactivates it as
    /// `admin`/`admin` with a forced password change. Returns whether it created or reactivated one.
    pub fn seed_admin(&self) -> Result<bool> {
        let active_admins: i64 = self.conn().query_row(
            "SELECT count(*) FROM users WHERE role = 'ADMIN' AND active = 1",
            [],
            |r| r.get(0),
        )?;
        if active_admins > 0 {
            return Ok(false);
        }
        let existing = self.select::<User>("username = 'admin'", [])?.pop();
        if existing.as_ref().is_some_and(|u| u.role != UserRole::Admin) {
            return refused(
                "No active admin exists, and the username admin belongs to another user",
            );
        }
        let hash = bcrypt::hash("admin", BCRYPT_COST)
            .map_err(|e| Error::Refused(format!("cannot hash password: {e}")))?;
        match existing {
            Some(user) => {
                // active_admins == 0 above guarantees an existing ADMIN named `admin` is inactive.
                self.conn().execute(
                    "UPDATE users SET password_hash = ?1, must_change_password = 1, active = 1, updated_at = datetime('now') WHERE id = ?2",
                    params![hash, user.id],
                )?;
            }
            None => {
                self.conn().execute(
                    "INSERT INTO users (username, password_hash, role, employee_id, must_change_password, active) \
                     VALUES ('admin', ?1, 'ADMIN', NULL, 1, 1)",
                    [hash],
                )?;
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dummy_hash_is_valid_cost_10_bcrypt() {
        assert!(DUMMY_BCRYPT_HASH.starts_with("$2b$10$"));
        assert!(bcrypt::verify("anything", DUMMY_BCRYPT_HASH).is_ok());
    }

    #[test]
    fn unknown_and_inactive_logins_verify_dummy_hash() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Db::create(&tmp.path().join("worksy.sqlite")).unwrap();
        db.seed_admin().unwrap();
        let hash = bcrypt::hash("oldpass12", 4).unwrap();
        db.conn()
            .execute(
                "INSERT INTO users (username, password_hash, role, employee_id, must_change_password, active) \
                 VALUES ('inactive', ?1, 'ADMIN', NULL, 0, 0)",
                [&hash],
            )
            .unwrap();

        for user in ["nobody", "inactive"] {
            LAST_VERIFIED_HASH.with(|cell| *cell.borrow_mut() = None);
            let err = db.login(user, "secret").unwrap_err();
            assert!(matches!(err, Error::Refused(m) if m == INVALID));
            let verified = LAST_VERIFIED_HASH.with(|cell| cell.borrow().clone());
            assert_eq!(verified.as_deref(), Some(DUMMY_BCRYPT_HASH), "{user}");
        }
    }

    #[test]
    fn backoff_schedule_starts_after_five_failures_and_caps() {
        for f in 0..=5 {
            assert_eq!(login_backoff_delay(f), Duration::ZERO, "failures={f}");
        }
        assert_eq!(login_backoff_delay(6), Duration::from_secs(1));
        assert_eq!(login_backoff_delay(7), Duration::from_secs(2));
        assert_eq!(login_backoff_delay(8), Duration::from_secs(4));
        assert_eq!(login_backoff_delay(9), Duration::from_secs(8));
        assert_eq!(login_backoff_delay(10), Duration::from_secs(16));
        assert_eq!(login_backoff_delay(11), Duration::from_secs(32));
        assert_eq!(login_backoff_delay(12), Duration::from_secs(60));
        assert_eq!(login_backoff_delay(100), Duration::from_secs(60));
    }
}
