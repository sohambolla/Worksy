//! Employees, with the old `EmployeeService` rules (`backend/src/employee/employee.service.ts`
//! and its DTOs): validation, usernames, profile photos, search and delete.

use std::collections::HashMap;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use rusqlite::{OptionalExtension, params};

use crate::db::{Db, Error, Result};
use crate::models::{Agency, Date, Employee, User};

/// Largest profile photo, in bytes of image data. 100 KB itself is refused.
pub const PHOTO_MAX_BYTES: usize = 100 * 1024;
/// The old DTO's limit on the stored text (a data URL of a 100 KB image fits).
const PHOTO_MAX_CHARS: usize = 140_000;

const PHOTO_TOO_BIG: &str = "Profile images must be smaller than 100 KB.";
const PHOTO_KIND: &str = "Profile photos must be JPEG, PNG or WebP images.";

/// Longest Emp ID, department, designation or project code (#69), in characters.
pub const DETAIL_MAX_CHARS: usize = 100;

/// What the employee form (and the old create/update DTOs) carry.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EmployeeInput {
    pub full_name: String,
    pub email: String,
    pub phone: String,
    /// An existing agency. Without it, `agency_name` names one, found by name (any case) or
    /// created with `agency_number`.
    pub agency_id: Option<i64>,
    pub agency_name: String,
    pub agency_number: String,
    /// `YYYY-MM-DD`.
    pub date_of_joining: String,
    /// Blank for none, a `data:image/{jpeg,png,webp};base64,` URL or an HTTPS URL.
    pub profile_photo: String,
    /// The payroll export's details (#69), blank for none: Emp ID, department, designation
    /// and project code.
    pub employee_code: String,
    pub department: String,
    pub designation: String,
    pub project_code: String,
}

/// A field the input fails on, with the old DTO's message.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldError {
    pub field: &'static str,
    pub message: String,
}

/// A row of the employee list.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedEmployee {
    pub employee: Employee,
    pub agency_name: String,
    /// The employee's login, if they have one.
    pub username: Option<String>,
}

/// A new employee and the login made for them. The first password is the phone number, and
/// must be changed.
#[derive(Debug, Clone, PartialEq)]
pub struct CreatedEmployee {
    pub employee: Employee,
    pub username: String,
}

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

/// `name@domain.tld`, as the old import checked it.
fn valid_email(email: &str) -> bool {
    let Some((user, domain)) = email.split_once('@') else {
        return false;
    };
    let Some((host, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    let plain = |s: &str| !s.is_empty() && !s.contains(|c: char| c.is_whitespace() || c == '@');
    plain(user) && plain(host) && plain(tld) && tld.chars().count() >= 2
}

impl EmployeeInput {
    /// The old DTO checks, each failing field once.
    pub fn validate(&self) -> Vec<FieldError> {
        let mut errors = Vec::new();
        let mut fail = |field, message: &str| {
            errors.push(FieldError {
                field,
                message: message.into(),
            })
        };
        if self.full_name.trim().is_empty() {
            fail("full_name", "full_name should not be empty");
        }
        if !valid_email(self.email.trim()) {
            fail("email", "email must be a valid email address");
        }
        let phone = self.phone.trim();
        if phone.len() != 10 || !phone.bytes().all(|b| b.is_ascii_digit()) {
            fail(
                "phone",
                "phone must contain exactly 10 digits (numbers only)",
            );
        }
        if self.date_of_joining.trim().parse::<Date>().is_err() {
            fail(
                "date_of_joining",
                "date_of_joining must be a real date written YYYY-MM-DD",
            );
        }
        if let Some((field, message)) = self.detail_too_long() {
            fail(field, &message);
        }
        errors
    }

    /// The optional details' fields, labels and values.
    pub(crate) fn detail_fields(&self) -> [(&'static str, &'static str, &str); 4] {
        [
            ("employee_code", "Emp ID", &self.employee_code),
            ("department", "Department", &self.department),
            ("designation", "Designation", &self.designation),
            ("project_code", "Project Code", &self.project_code),
        ]
    }

    /// The first optional detail over [`DETAIL_MAX_CHARS`]: its field and message.
    pub(crate) fn detail_too_long(&self) -> Option<(&'static str, String)> {
        self.detail_fields()
            .into_iter()
            .find(|(_, _, v)| v.trim().chars().count() > DETAIL_MAX_CHARS)
            .map(|(field, label, _)| {
                (
                    field,
                    format!("{label} must be at most {DETAIL_MAX_CHARS} characters"),
                )
            })
    }

    /// The optional details, trimmed, blank as `None`: code, department, designation, project.
    fn details(&self) -> [Option<&str>; 4] {
        [
            &self.employee_code,
            &self.department,
            &self.designation,
            &self.project_code,
        ]
        .map(|s| Some(s.trim()).filter(|s| !s.is_empty()))
    }

    /// Refuses with the first failing field's message.
    fn check(&self) -> Result<()> {
        match self.validate().into_iter().next() {
            Some(e) => refused(e.message),
            None => Ok(()),
        }
    }
}

/// The photo to store: `None` for blank, else the checked data or HTTPS URL.
pub fn check_photo(photo: &str) -> Result<Option<String>> {
    let photo = photo.trim();
    if photo.is_empty() {
        return Ok(None);
    }
    if photo.len() > PHOTO_MAX_CHARS {
        return refused("Profile photo data must be smaller than 100 KB.");
    }
    if photo
        .get(..5)
        .is_some_and(|p| p.eq_ignore_ascii_case("data:"))
    {
        return match photo_bytes(photo) {
            Some(bytes) if bytes.len() >= PHOTO_MAX_BYTES => refused(PHOTO_TOO_BIG),
            Some(_) => Ok(Some(photo.to_owned())),
            None => refused(PHOTO_KIND),
        };
    }
    // ponytail: checks scheme and host only; the old backend also normalized via `new URL`.
    let invalid = "Profile Photo URL must be a valid HTTPS image URL.";
    let Some((scheme, rest)) = photo.split_once(':') else {
        return refused(invalid);
    };
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return refused(invalid);
    }
    if !scheme.eq_ignore_ascii_case("https") {
        return refused("Profile Photo URL must use HTTPS.");
    }
    let host = rest
        .strip_prefix("//")
        .map(|r| r.split(['/', '?', '#']).next().unwrap_or(""));
    if host.is_none_or(str::is_empty) || photo.contains(char::is_whitespace) {
        return refused(invalid);
    }
    Ok(Some(photo.to_owned()))
}

/// The image inside a JPEG, PNG or WebP data URL, or `None` for anything else.
pub fn photo_bytes(photo: &str) -> Option<Vec<u8>> {
    let (head, data) = photo.split_once(',')?;
    let kind = head
        .to_ascii_lowercase()
        .strip_prefix("data:image/")?
        .strip_suffix(";base64")?
        .to_owned();
    if !["jpeg", "png", "webp"].contains(&kind.as_str()) {
        return None;
    }
    BASE64.decode(data).ok()
}

/// A picked image file as a photo data URL. Refuses anything but JPEG, PNG or WebP under 100 KB.
pub fn photo_from_file(bytes: &[u8]) -> Result<String> {
    let kind = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpeg"
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        return refused(PHOTO_KIND);
    };
    if bytes.len() >= PHOTO_MAX_BYTES {
        return refused(PHOTO_TOO_BIG);
    }
    Ok(format!("data:image/{kind};base64,{}", BASE64.encode(bytes)))
}

/// The first password's hash: the phone number.
pub(crate) fn password_hash(phone: &str) -> Result<String> {
    bcrypt::hash(phone.trim(), crate::auth::BCRYPT_COST)
        .map_err(|e| Error::Refused(format!("cannot hash the password: {e}")))
}

/// The old rule: the name's words run together in lower case (`Soham Bolla` → `sohambolla`).
fn base_username(full_name: &str) -> String {
    full_name
        .split_whitespace()
        .collect::<String>()
        .to_lowercase()
}

impl Db {
    pub(crate) fn employee(&self, id: i64) -> Result<Employee> {
        match self.select::<Employee>("id = ?1", [id])?.pop() {
            Some(e) => Ok(e),
            None => refused("Employee not found"),
        }
    }

    /// The first free username: `base`, then `base1`, `base2`, ... over every user, active or not.
    fn free_username(&self, full_name: &str) -> Result<String> {
        let base = base_username(full_name);
        let taken = |name: &str| -> Result<bool> {
            Ok(self
                .conn()
                .query_row(
                    "SELECT 1 FROM users WHERE username = ?1",
                    [name],
                    |_| Ok(()),
                )
                .optional()?
                .is_some())
        };
        let mut name = base.clone();
        let mut n = 1;
        while taken(&name)? {
            name = format!("{base}{n}");
            n += 1;
        }
        Ok(name)
    }

    /// Refuses an email (any case) another employee, active or not, already has.
    fn check_email_free(&self, email: &str, except: Option<i64>) -> Result<()> {
        let taken = self
            .conn()
            .query_row(
                "SELECT 1 FROM employees WHERE lower(email) = ?1 AND id IS NOT ?2",
                params![email, except],
                |_| Ok(()),
            )
            .optional()?;
        match taken {
            Some(()) => refused("An employee with this email already exists"),
            None => Ok(()),
        }
    }

    /// The input's active agency: `agency_id`, or the agency named `agency_name` (any case),
    /// created when there is none.
    fn employee_agency(&self, input: &EmployeeInput) -> Result<i64> {
        let id = match input.agency_id {
            Some(id) => id,
            None => {
                let name = input.agency_name.trim();
                if name.is_empty() {
                    return refused("Select an existing agency or enter a new agency name");
                }
                let found = self
                    .conn()
                    .query_row(
                        "SELECT id FROM agencies WHERE lower(name) = lower(?1)",
                        [name],
                        |r| r.get(0),
                    )
                    .optional()?;
                match found {
                    Some(id) => id,
                    None => {
                        let number = Some(input.agency_number.trim()).filter(|n| !n.is_empty());
                        self.conn().execute(
                            "INSERT INTO agencies (name, agency_number) VALUES (?1, ?2)",
                            params![name, number],
                        )?;
                        self.conn().last_insert_rowid()
                    }
                }
            }
        };
        if self
            .select::<Agency>("id = ?1 AND active = 1", [id])?
            .is_empty()
        {
            return refused("Agency not found");
        }
        Ok(id)
    }

    /// Active employees whose name, email or phone contains `query` (any case), in `agency`
    /// when given, by name. A blank query lists all.
    pub fn employees(&self, query: &str, agency: Option<i64>) -> Result<Vec<ListedEmployee>> {
        self.employees_filtered(query, agency, Some(true))
    }

    /// Employees matching `query` (any case), `agency`, and optionally `active` (`Some(true)` for
    /// active, `Some(false)` for inactive, `None` for all), by name.
    pub fn employees_filtered(
        &self,
        query: &str,
        agency: Option<i64>,
        active: Option<bool>,
    ) -> Result<Vec<ListedEmployee>> {
        let active_val = active.map(i32::from);
        let mut found = self.select::<Employee>(
            "(?3 IS NULL OR active = ?3) AND (?2 IS NULL OR agency_id = ?2) \
             AND (instr(lower(full_name), lower(?1)) > 0 \
             OR instr(lower(email), lower(?1)) > 0 OR instr(phone, ?1) > 0)",
            params![query.trim(), agency, active_val],
        )?;
        found.sort_by(|a, b| a.full_name.cmp(&b.full_name).then(a.id.cmp(&b.id)));
        let agencies: HashMap<i64, String> = self
            .all::<Agency>()?
            .into_iter()
            .map(|a| (a.id, a.name))
            .collect();
        let usernames: HashMap<i64, String> = self
            .select::<User>("employee_id IS NOT NULL", [])?
            .into_iter()
            .filter_map(|u| Some((u.employee_id?, u.username)))
            .collect();
        Ok(found
            .into_iter()
            .map(|e| ListedEmployee {
                agency_name: agencies.get(&e.agency_id).cloned().unwrap_or_default(),
                username: usernames.get(&e.id).cloned(),
                employee: e,
            })
            .collect())
    }

    /// Creates the employee, a new agency if `agency_name` names none, and the employee's
    /// login (password = phone, to be changed), all in one transaction.
    pub fn create_employee(&self, input: &EmployeeInput) -> Result<CreatedEmployee> {
        input.check()?;
        let hash = password_hash(&input.phone)?;
        let tx = self.conn().unchecked_transaction()?;
        let created = self.insert_employee(input, &hash)?;
        tx.commit()?;
        Ok(created)
    }

    /// The old `createEmployee` after its input checks, without its own transaction: email
    /// free, then the agency, then the photo. The caller commits or rolls back.
    pub(crate) fn insert_employee(
        &self,
        input: &EmployeeInput,
        hash: &str,
    ) -> Result<CreatedEmployee> {
        let email = input.email.trim().to_lowercase();
        self.check_email_free(&email, None)?;
        let username = self.free_username(&input.full_name)?;
        let agency_id = self.employee_agency(input)?;
        let photo = check_photo(&input.profile_photo)?;
        let [code, department, designation, project] = input.details();
        self.conn().execute(
            "INSERT INTO employees (full_name, email, phone, agency_id, date_of_joining, profile_photo, \
             employee_code, department, designation, project_code) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                input.full_name.trim(),
                email,
                input.phone.trim(),
                agency_id,
                input.date_of_joining.trim(),
                photo,
                code,
                department,
                designation,
                project
            ],
        )?;
        let id = self.conn().last_insert_rowid();
        self.conn().execute(
            "INSERT INTO users (username, password_hash, role, employee_id, must_change_password) \
             VALUES (?1, ?2, 'EMPLOYEE', ?3, 1)",
            params![username, hash, id],
        )?;
        Ok(CreatedEmployee {
            employee: self.employee(id)?,
            username,
        })
    }

    /// Changes the employee's details. Their login keeps its username and password.
    pub fn update_employee(&self, id: i64, input: &EmployeeInput) -> Result<Employee> {
        self.employee(id)?;
        input.check()?;
        let email = input.email.trim().to_lowercase();
        self.check_email_free(&email, Some(id))?;
        let photo = check_photo(&input.profile_photo)?;
        let tx = self.conn().unchecked_transaction()?;
        let agency_id = self.employee_agency(input)?;
        let [code, department, designation, project] = input.details();
        tx.execute(
            "UPDATE employees SET full_name = ?1, email = ?2, phone = ?3, agency_id = ?4, \
             date_of_joining = ?5, profile_photo = ?6, employee_code = ?7, department = ?8, \
             designation = ?9, project_code = ?10, updated_at = datetime('now') WHERE id = ?11",
            params![
                input.full_name.trim(),
                email,
                input.phone.trim(),
                agency_id,
                input.date_of_joining.trim(),
                photo,
                code,
                department,
                designation,
                project,
                id
            ],
        )?;
        tx.commit()?;
        self.employee(id)
    }

    /// Deactivates the employee with their last working day (`exit_date`) and turns off their
    /// login, as the old app did. Their attendance, leave and history rows are kept.
    pub fn delete_employee(&self, id: i64, exit_date: Date) -> Result<()> {
        let Some(e) = self
            .select::<Employee>("id = ?1 AND active = 1", [id])?
            .pop()
        else {
            return refused("Employee not found");
        };
        if exit_date < e.date_of_joining {
            return refused(format!(
                "Exit date cannot be before date of joining ({})",
                e.date_of_joining
            ));
        }
        let tx = self.conn().unchecked_transaction()?;
        tx.execute(
            "UPDATE employees SET active = 0, exit_date = ?1, updated_at = datetime('now') WHERE id = ?2",
            params![exit_date, id],
        )?;
        tx.execute(
            "UPDATE users SET active = 0, updated_at = datetime('now') WHERE employee_id = ?1",
            [id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Reactivates an inactive employee, clearing `exit_date`, and turns their login back on.
    pub fn reactivate_employee(&self, id: i64) -> Result<Employee> {
        let e = self.employee(id)?;
        if e.active {
            return refused("Employee is already active");
        }
        if self
            .select::<Agency>("id = ?1 AND active = 1", [e.agency_id])?
            .is_empty()
        {
            return refused("Cannot reactivate an employee whose agency is inactive");
        }
        let tx = self.conn().unchecked_transaction()?;
        tx.execute(
            "UPDATE employees SET active = 1, exit_date = NULL, updated_at = datetime('now') WHERE id = ?1",
            [id],
        )?;
        tx.execute(
            "UPDATE users SET active = 1, updated_at = datetime('now') WHERE employee_id = ?1",
            [id],
        )?;
        tx.commit()?;
        self.employee(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames_join_the_words_in_lower_case() {
        assert_eq!(base_username("  Soham   Bolla "), "sohambolla");
        assert_eq!(base_username("ÉLodie Ng"), "élodieng");
    }

    #[test]
    fn emails() {
        for ok in ["a@b.co", "soham.bolla@example.com"] {
            assert!(valid_email(ok), "{ok}");
        }
        for bad in [
            "Sohamboll@gmail",
            "a@b.c",
            "@b.co",
            "a b@c.co",
            "a@@b.co",
            "",
        ] {
            assert!(!valid_email(bad), "{bad}");
        }
    }
}
