//! Login, the admin seed, password change and profile. The session lives in memory only.

use rusqlite::params;

use crate::db::{Db, Error, Result};
use crate::models::{DateTime, Employee, User, UserRole};

/// The old backend's bcrypt cost; existing hashes keep theirs.
pub(crate) const BCRYPT_COST: u32 = 10;
/// The old backend's `ChangePasswordDto` minimum.
pub const MIN_PASSWORD_LEN: usize = 4;

const INVALID: &str = "Invalid username or password";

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

fn verify(password: &str, hash: &str) -> bool {
    bcrypt::verify(password, hash).unwrap_or(false)
}

impl Db {
    fn user(&self, id: i64) -> Result<User> {
        match self.select::<User>("id = ?1", [id])?.pop() {
            Some(u) => Ok(u),
            None => refused("User not found"),
        }
    }

    /// Checks the password against the stored bcrypt hash. Usernames match case-insensitively
    /// (the old backend lower-cased them) and inactive users can't log in. Only admins may.
    /// Signing in with the default `"admin"` password always forces a password change.
    pub fn login(&self, username: &str, password: &str) -> Result<Session> {
        let username = username.trim().to_lowercase();
        let Some(user) = self
            .select::<User>("username = ?1 AND active = 1", [&username])?
            .pop()
        else {
            return refused(INVALID);
        };
        if !verify(password, &user.password_hash) {
            return refused(INVALID);
        }
        if user.role != UserRole::Admin {
            return refused("Only administrators can sign in to Worksy");
        }
        let must_change_password = user.must_change_password || password == "admin";
        self.conn().execute(
            "UPDATE users SET last_login_at = datetime('now'), must_change_password = ?2 WHERE id = ?1",
            params![user.id, must_change_password],
        )?;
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
        if new.chars().count() < MIN_PASSWORD_LEN {
            return refused(format!(
                "New password must be at least {MIN_PASSWORD_LEN} characters"
            ));
        }
        if new == current {
            return refused("New password must be different from the current one");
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
