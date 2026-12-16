//! Rows of the 9 baseline tables, `holidays` (migration 2), `attendance_type` (migration 3),
//! `loss_of_pay` (migration 4), `ledger_kind` (migration 5), the month carry-forward rules
//! (migration 6), the employee details (migration 7), the last sign-in (migration 8), the
//! exit date (migration 9), employee agency history (migration 10) and the policy accrual flag
//! (migration 11), typed so that reading a row and writing it back stores exactly what TypeORM
//! stored (see `oracle/README.md`, TypeORM sqlite storage formats).

use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};

/// A date or time stored as TEXT. Parsing refuses any text that would not format back
/// to the same string, so a row always round-trips byte for byte.
macro_rules! text_time {
    ($(#[$doc:meta])* $name:ident($inner:ty) = $fmt:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub $inner);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0.format($fmt))
            }
        }

        impl std::str::FromStr for $name {
            type Err = String;
            fn from_str(s: &str) -> Result<Self, String> {
                let v = <$inner>::parse_from_str(s, $fmt).map(Self).map_err(|e| format!("{s:?}: {e}"))?;
                if v.to_string() == s { Ok(v) } else { Err(format!("{s:?} is not in the {:?} format", $fmt)) }
            }
        }

        impl FromSql for $name {
            fn column_result(v: ValueRef<'_>) -> FromSqlResult<Self> {
                v.as_str()?.parse().map_err(|e: String| FromSqlError::Other(e.into()))
            }
        }

        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(self.to_string().into())
            }
        }
    };
}

text_time!(
    /// `date`, `date_of_joining`: `2026-11-10`.
    Date(NaiveDate) = "%Y-%m-%d"
);
impl Date {
    pub fn year(self) -> i32 {
        chrono::Datelike::year(&self.0)
    }
}

text_time!(
    /// `created_at`, `updated_at` (SQLite `datetime('now')`, UTC): `2026-12-02 04:34:39`.
    DateTime(NaiveDateTime) = "%Y-%m-%d %H:%M:%S"
);
text_time!(
    /// `attendance_flags.resolved_at` (JS `toISOString()`, UTC): `2026-12-02T04:34:39.327Z`.
    Timestamp(NaiveDateTime) = "%Y-%m-%dT%H:%M:%S%.3fZ"
);

/// A string enum stored as TEXT. Unknown values are a read error, never silently mapped.
macro_rules! text_enum {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),+ }

        impl $name {
            /// Every variant, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }
        }

        impl std::str::FromStr for $name {
            type Err = String;
            fn from_str(s: &str) -> Result<Self, String> {
                match s {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(format!("unknown {} {s:?}", stringify!($name))),
                }
            }
        }

        impl FromSql for $name {
            fn column_result(v: ValueRef<'_>) -> FromSqlResult<Self> {
                v.as_str()?.parse().map_err(|e: String| FromSqlError::Other(e.into()))
            }
        }

        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(self.as_str().into())
            }
        }
    };
}

text_enum!(UserRole { Admin = "ADMIN", Employee = "EMPLOYEE" });
text_enum!(AttendanceStatus {
    Present = "PRESENT",
    OnSite = "ON_SITE",
    HalfDay = "HALF_DAY",
    // Half day worked + half day paid leave (#12).
    HalfDayPl = "HALF_DAY_PL",
    // Half day worked + half day comp off (#14).
    HalfDayCo = "HALF_DAY_CO",
    PaidLeave = "PAID_LEAVE",
    CompOff = "COMP_OFF",
    WeeklyOff = "WEEKLY_OFF",
    Holiday = "HOLIDAY",
    Absent = "ABSENT",
});

/// Authoritative display and leave-weight metadata for an [`AttendanceStatus`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttendanceStatusMeta {
    pub short_code: &'static str,
    pub label: &'static str,
    pub legend: &'static str,
    pub paid_leave_days: f64,
    pub comp_off_days: f64,
}

impl AttendanceStatus {
    /// Authoritative metadata for this status: codes, UI labels, legend text, and leave weights.
    pub const fn meta(self) -> &'static AttendanceStatusMeta {
        use AttendanceStatus as S;
        match self {
            S::Present => &AttendanceStatusMeta {
                short_code: "P",
                label: "Present",
                legend: "Present",
                paid_leave_days: 0.0,
                comp_off_days: 0.0,
            },
            S::OnSite => &AttendanceStatusMeta {
                short_code: "OS",
                label: "On site",
                legend: "On site",
                paid_leave_days: 0.0,
                comp_off_days: 0.0,
            },
            S::HalfDay => &AttendanceStatusMeta {
                short_code: "H",
                label: "Half day",
                legend: "Half day",
                paid_leave_days: 0.0,
                comp_off_days: 0.0,
            },
            S::HalfDayPl => &AttendanceStatusMeta {
                short_code: "HDPL",
                label: "HDPL",
                legend: "Half day + half paid leave",
                paid_leave_days: 0.5,
                comp_off_days: 0.0,
            },
            S::HalfDayCo => &AttendanceStatusMeta {
                short_code: "HDCO",
                label: "HDCO",
                legend: "Half day + half comp off",
                paid_leave_days: 0.0,
                comp_off_days: 0.5,
            },
            S::PaidLeave => &AttendanceStatusMeta {
                short_code: "PL",
                label: "Paid leave",
                legend: "Paid leave",
                paid_leave_days: 1.0,
                comp_off_days: 0.0,
            },
            S::CompOff => &AttendanceStatusMeta {
                short_code: "CO",
                label: "Comp off",
                legend: "Comp off",
                paid_leave_days: 0.0,
                comp_off_days: 1.0,
            },
            S::WeeklyOff => &AttendanceStatusMeta {
                short_code: "WO",
                label: "Weekly off",
                legend: "Weekly off",
                paid_leave_days: 0.0,
                comp_off_days: 0.0,
            },
            S::Holiday => &AttendanceStatusMeta {
                short_code: "HO",
                label: "Holiday",
                legend: "Holiday",
                paid_leave_days: 0.0,
                comp_off_days: 0.0,
            },
            S::Absent => &AttendanceStatusMeta {
                short_code: "A",
                label: "Absent",
                legend: "Absent",
                paid_leave_days: 0.0,
                comp_off_days: 0.0,
            },
        }
    }

    /// The status's short code in the monthly grid and the attendance export.
    pub const fn short_code(self) -> &'static str {
        self.meta().short_code
    }

    /// The status's human-readable label for tables, pickers, and history.
    pub const fn label(self) -> &'static str {
        self.meta().label
    }

    /// The status's description in the code legend popover.
    pub const fn legend(self) -> &'static str {
        self.meta().legend
    }

    /// Days of paid leave this status draws from the paid-leave ledger.
    pub const fn paid_leave_days(self) -> f64 {
        self.meta().paid_leave_days
    }

    /// Days of comp off this status draws from the comp-off ledger.
    pub const fn comp_off_days(self) -> f64 {
        self.meta().comp_off_days
    }

    /// Whether this status draws from the paid-leave or comp-off ledger.
    pub const fn takes_leave(self) -> bool {
        self.paid_leave_days() + self.comp_off_days() > 0.0
    }
}
text_enum!(
    /// Where the day was worked (migration 3). The old desktop app had no type.
    AttendanceType {
        Office = "OFFICE",
        WorkFromHome = "WORK_FROM_HOME",
        ClientSite = "CLIENT_SITE",
        FieldWork = "FIELD_WORK",
        BusinessTravel = "BUSINESS_TRAVEL",
        Other = "OTHER",
    }
);
text_enum!(HistoryAction { Marked = "MARKED", Updated = "UPDATED", Deleted = "DELETED" });
text_enum!(LeaveTransactionType {
    Accrual = "ACCRUAL",
    Deduction = "DEDUCTION",
    Adjustment = "ADJUSTMENT",
    CarryForward = "CARRY_FORWARD",
    OpeningBalance = "OPENING_BALANCE",
    // A comp-off day earned, credited by hand (#14).
    Credit = "CREDIT",
    // Unused leave that did not carry forward (#24), negative, dated the period's last day.
    Lapse = "LAPSE",
});
text_enum!(
    /// Which ledger a leave transaction is in (migration 5).
    LedgerKind { PaidLeave = "PL", CompOff = "COMP_OFF" }
);
text_enum!(FlagStatus { Open = "OPEN", UnderReview = "UNDER_REVIEW", Resolved = "RESOLVED" });
text_enum!(ApprovalStatus { Pending = "PENDING", Approved = "APPROVED", Expired = "EXPIRED" });
text_enum!(
    /// Only `Standard` holidays are non-working; `Optional` ones stay working days.
    HolidayKind { Standard = "STANDARD", Optional = "OPTIONAL" }
);
text_enum!(
    /// How leave balances are handled when an employee transfers to another agency (#141).
    TransferMode { CarryOver = "CARRY_OVER", StartAfresh = "START_AFRESH" }
);

/// A table row type. `COLUMNS` lists every column of the table, in schema order.
pub trait Table: Sized {
    const NAME: &'static str;
    const COLUMNS: &'static [&'static str];
    fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self>;
    fn values(&self) -> Vec<&dyn ToSql>;
}

macro_rules! column {
    ($field:ident) => {
        stringify!($field)
    };
    ($field:ident $col:literal) => {
        $col
    };
}

macro_rules! table {
    ($(#[$doc:meta])* $name:ident = $table:literal { $($field:ident $([$col:literal])?: $ty:ty),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name { $(pub $field: $ty),+ }

        impl Table for $name {
            const NAME: &'static str = $table;
            const COLUMNS: &'static [&'static str] = &[$(column!($field $($col)?)),+];
            fn from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
                Ok(Self { $($field: row.get(column!($field $($col)?))?),+ })
            }
            fn values(&self) -> Vec<&dyn ToSql> {
                vec![$(&self.$field),+]
            }
        }
    };
}

table!(User = "users" {
    id: i64,
    username: String,
    password_hash: String,
    role: UserRole,
    employee_id: Option<i64>,
    must_change_password: bool,
    active: bool,
    created_at: DateTime,
    updated_at: DateTime,
    last_login_at: Option<DateTime>,
});

table!(Agency = "agencies" {
    id: i64,
    name: String,
    agency_number: Option<String>,
    manager_email: Option<String>,
    active: bool,
    created_at: DateTime,
    updated_at: DateTime,
});

table!(AgencyLeavePolicy = "agency_leave_policies" {
    id: i64,
    agency_id: i64,
    leaves_per_month: f64,
    paid_leave_deduction_days: f64,
    allow_negative_balance: bool,
    leave_year_start_month: u32,
    leave_year_end_month: u32,
    carry_forward: bool,
    max_carry_forward: f64,
    active: bool,
    created_at: DateTime,
    updated_at: DateTime,
    // Month carry-forward rules (migration 5): unused leave rolls into the next month, up to
    // the cap (0 = none). Off, it lapses at month end.
    month_carry_forward: bool,
    max_month_carry_forward: f64,
    // First day of the month the carry rules last changed; lapse and carry entries before it
    // are never recomputed.
    carry_rules_from: Option<Date>,
});

table!(Employee = "employees" {
    id: i64,
    full_name: String,
    email: String,
    phone: String,
    agency_id: i64,
    date_of_joining: Date,
    profile_photo: Option<String>,
    active: bool,
    created_at: DateTime,
    updated_at: DateTime,
    // The payroll export's details (migration 7), all optional.
    employee_code: Option<String>,
    department: Option<String>,
    designation: Option<String>,
    project_code: Option<String>,
    // Last working day when deactivated (migration 9), cleared on reactivation.
    exit_date: Option<Date>,
});

table!(
    /// Effective agency assignment range (migration 10, #141).
    EmployeeAgencyHistory = "employee_agency_history" {
        id: i64,
        employee_id: i64,
        agency_id: i64,
        effective_from: Date,
        effective_to: Option<Date>,
        transfer_mode: TransferMode,
        created_at: DateTime,
    }
);

table!(AttendanceRecord = "attendance_records" {
    id: i64,
    employee_id: i64,
    date: Date,
    status: AttendanceStatus,
    marked_by: Option<String>,
    remarks: Option<String>,
    created_at: DateTime,
    updated_at: DateTime,
    attendance_type: Option<AttendanceType>,
    // Days of the record that are unpaid (migration 4).
    loss_of_pay: f64,
});

impl AttendanceRecord {
    /// Whether this record is a leave-taking status with uncovered loss of pay.
    pub fn is_loss_of_pay(&self) -> bool {
        self.status.takes_leave() && self.loss_of_pay > 0.0
    }
}

table!(AttendanceHistory = "attendance_history" {
    id: i64,
    attendance_record_id: Option<i64>,
    employee_id: i64,
    date: Date,
    status_before: Option<AttendanceStatus>,
    status_after: Option<AttendanceStatus>,
    action: HistoryAction,
    changed_by: Option<String>,
    remarks: Option<String>,
    created_at: DateTime,
});

table!(LeaveTransaction = "leave_transactions" {
    id: i64,
    employee_id: i64,
    attendance_record_id: Option<i64>,
    kind["type"]: LeaveTransactionType,
    amount: f64,
    date: Date,
    year: i32,
    remarks: Option<String>,
    created_by: Option<String>,
    created_at: DateTime,
    ledger_kind: LedgerKind,
    policy_accrual: bool,
});

table!(AttendanceFlag = "attendance_flags" {
    id: i64,
    employee_id: i64,
    date: Date,
    reason: String,
    status: FlagStatus,
    resolution_note: Option<String>,
    resolved_by: Option<String>,
    resolved_at: Option<Timestamp>,
    created_at: DateTime,
    updated_at: DateTime,
});

table!(
    /// Added by migration 2 (#10).
    Holiday = "holidays" {
        id: i64,
        date: Date,
        name: String,
        kind: HolidayKind,
    }
);

table!(
    /// No behaviour in the app; kept and migrated. `expires_at`/`approved_at` stay raw text
    /// because their format was never observed.
    AttendanceReportApproval = "attendance_report_approvals" {
        id: i64,
        agency_id: i64,
        agency_name: String,
        manager_email: String,
        year: i32,
        month: u32,
        token_hash: String,
        snapshot_json: String,
        status: ApprovalStatus,
        delivery_json: Option<String>,
        expires_at: Option<String>,
        approved_at: Option<String>,
        created_at: DateTime,
        updated_at: DateTime,
    }
);

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use chrono::{NaiveDate, NaiveDateTime};

    use super::*;
    use crate::{comp_off_days, paid_leave_days};

    fn sample_record(status: AttendanceStatus, loss_of_pay: f64) -> AttendanceRecord {
        let date = Date(NaiveDate::from_ymd_opt(2026, 11, 10).unwrap());
        let now = DateTime(NaiveDateTime::new(
            date.0,
            chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
        ));
        AttendanceRecord {
            id: 1,
            employee_id: 1,
            date,
            status,
            marked_by: None,
            remarks: None,
            created_at: now,
            updated_at: now,
            attendance_type: None,
            loss_of_pay,
        }
    }

    #[test]
    fn status_metadata_table_is_complete_and_unique() {
        let mut codes = HashSet::new();
        let mut labels = HashSet::new();
        let mut legends = HashSet::new();
        for &status in AttendanceStatus::ALL {
            let meta = status.meta();
            assert!(!meta.short_code.is_empty());
            assert!(!meta.label.is_empty());
            assert!(!meta.legend.is_empty());
            assert!(codes.insert(meta.short_code), "duplicate short_code");
            assert!(labels.insert(meta.label), "duplicate label");
            assert!(legends.insert(meta.legend), "duplicate legend");
            assert_eq!(status.short_code(), meta.short_code);
            assert_eq!(status.label(), meta.label);
            assert_eq!(status.legend(), meta.legend);
            assert_eq!(status.paid_leave_days(), paid_leave_days(status));
            assert_eq!(status.comp_off_days(), comp_off_days(status));
            assert_eq!(
                status.takes_leave(),
                meta.paid_leave_days + meta.comp_off_days > 0.0
            );
        }
        assert_eq!(codes.len(), 10);
    }

    #[test]
    fn record_is_loss_of_pay_only_for_uncovered_leave() {
        for &status in AttendanceStatus::ALL {
            assert!(!sample_record(status, 0.0).is_loss_of_pay());
            assert_eq!(
                sample_record(status, 0.5).is_loss_of_pay(),
                status.takes_leave()
            );
        }
        assert!(!sample_record(AttendanceStatus::Absent, 1.0).is_loss_of_pay());
        assert!(!sample_record(AttendanceStatus::HalfDay, 0.5).is_loss_of_pay());
        assert!(sample_record(AttendanceStatus::PaidLeave, 1.0).is_loss_of_pay());
        assert!(sample_record(AttendanceStatus::HalfDayPl, 0.5).is_loss_of_pay());
        assert!(sample_record(AttendanceStatus::CompOff, 1.0).is_loss_of_pay());
        assert!(sample_record(AttendanceStatus::HalfDayCo, 0.5).is_loss_of_pay());
    }
}
