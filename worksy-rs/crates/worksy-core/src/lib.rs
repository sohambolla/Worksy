//! Worksy domain rules and storage. No UI.

mod db;
pub mod models;

pub use db::{
    DB_FILE, Db, DoctorReport, Error, LATEST_VERSION, MigrateReport, Result, TABLES, backup,
    connect, data_dir, doctor, fingerprint, known_fingerprint, migrate, row_counts, schema_version,
    vulkan_devices,
};

/// The app version, shared by every Worksy crate.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
