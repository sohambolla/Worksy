//! Worksy domain rules and storage. No UI.

mod agency;
mod auth;
mod db;
pub mod models;

pub use agency::{AgencyInput, ListedPolicy, PolicyInput};
pub use auth::{MIN_PASSWORD_LEN, Profile, Session};
pub use db::{
    DB_FILE, Db, DoctorReport, Error, LATEST_VERSION, MigrateReport, Result, TABLES, backup,
    connect, data_dir, doctor, fingerprint, known_fingerprint, migrate, row_counts, schema_version,
    start,
};

/// The app version, shared by every Worksy crate.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
