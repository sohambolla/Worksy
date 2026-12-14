//! Worksy domain rules and storage. No UI.

mod agency;
mod attendance;
mod auth;
mod balance;
mod calendar;
mod comp_off;
mod dashboard;
mod db;
mod employee;
mod employee_import;
mod export;
mod flag;
mod leave;
pub mod models;
mod opening_balance;
mod payroll;
mod report;
mod settings;

pub use agency::{AgencyInput, ListedPolicy, PolicyInput, carry_summary};
pub use attendance::{
    CopyPreview, CopyReport, CopyRow, CopySkip, Day, DayRow, Mark, default_type, resolve_type,
};
pub use auth::{MIN_PASSWORD_LEN, Profile, Session};
pub use balance::LeaveBalance;
pub use calendar::{
    DayKind, HolidayCopyPreview, days_in_month, is_weekly_off, next_month, nth_in_month, today,
};
pub use comp_off::CompOffBalance;
pub use dashboard::{
    Dashboard, Hit, HitKind, LOW_BALANCE, LowBalance, attendance_percent, fuzzy_score,
};
pub use db::{
    DB_FILE, Db, DoctorReport, Error, LATEST_VERSION, MigrateReport, Result, TABLES, backup,
    connect, data_dir, doctor, fingerprint, known_fingerprint, last_backup, migrate, row_counts,
    schema_version, start, start_empty,
};
pub use employee::{
    CreatedEmployee, DETAIL_MAX_CHARS, EmployeeInput, FieldError, ListedEmployee, PHOTO_MAX_BYTES,
    check_photo, photo_bytes, photo_from_file,
};
pub use employee_import::{ImportReport, ImportRow, employee_import_template};
pub use export::{
    COMP_OFF_COLUMNS, EMPLOYEE_COLUMNS, Export, FLAG_COLUMNS, LEAVE_COLUMNS, LEDGER_COLUMNS,
    PAY_COLUMNS,
};
pub use flag::{FlagCounts, ListedFlag};
pub use leave::{DayBalance, DayCount, Period, carry_forward, comp_off_days, paid_leave_days};
pub use opening_balance::{OPENING_MAX_ROWS, OpeningImported, OpeningPreview, OpeningRow};
pub use payroll::{
    CODE_LEGEND, DAY_COLUMNS, DETAIL_LABELS, SUMMARY_COLUMNS, SUMMARY_NAMES, WEEKLY_OFF_RULE,
    sheet_names,
};
pub use report::{MonthReport, ReportDay, ReportRow, Scope};
pub use settings::{Settings, Theme, ZOOM_MAX, ZOOM_MIN, ZOOM_STEP, settings_file};

/// The app version, shared by every Worksy crate.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
