//! Reviewing attendance flags, with the old `FlagService` rules (`backend/src/flag`). Flags
//! were raised from the mobile app, which is not used any more, so none are created here.

use rusqlite::params;

use crate::db::{Db, Error, Result};
use crate::models::{AttendanceFlag, Employee, FlagStatus, Timestamp};

/// A row of the flag list.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedFlag {
    pub flag: AttendanceFlag,
    /// `Employee #<id>` when the employee row is gone, as the old page showed.
    pub employee_name: String,
}

/// Flags per status, as the old `getFlagCounts`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlagCounts {
    pub open: usize,
    pub under_review: usize,
    pub resolved: usize,
    pub total: usize,
}

impl FlagCounts {
    /// The count for one status, or `total` for `None`.
    pub fn of(&self, status: Option<FlagStatus>) -> usize {
        match status {
            None => self.total,
            Some(FlagStatus::Open) => self.open,
            Some(FlagStatus::UnderReview) => self.under_review,
            Some(FlagStatus::Resolved) => self.resolved,
        }
    }
}

impl Db {
    fn flag(&self, id: i64) -> Result<AttendanceFlag> {
        match self.select::<AttendanceFlag>("id = ?1", [id])?.pop() {
            Some(f) => Ok(f),
            None => Err(Error::Refused("Flag not found".into())),
        }
    }

    /// Flags with `status` (all for `None`), newest first.
    pub fn flags(&self, status: Option<FlagStatus>) -> Result<Vec<ListedFlag>> {
        let mut flags = self
            .select::<AttendanceFlag>("?1 IS NULL OR status = ?1", [status.map(|s| s.as_str())])?;
        flags.sort_by_key(|f| std::cmp::Reverse((f.created_at, f.id)));
        let names: std::collections::HashMap<i64, String> = self
            .all::<Employee>()?
            .into_iter()
            .map(|e| (e.id, e.full_name))
            .collect();
        Ok(flags
            .into_iter()
            .map(|flag| ListedFlag {
                employee_name: names
                    .get(&flag.employee_id)
                    .cloned()
                    .unwrap_or_else(|| format!("Employee #{}", flag.employee_id)),
                flag,
            })
            .collect())
    }

    pub fn flag_counts(&self) -> Result<FlagCounts> {
        let mut c = FlagCounts::default();
        for f in self.all::<AttendanceFlag>()? {
            match f.status {
                FlagStatus::Open => c.open += 1,
                FlagStatus::UnderReview => c.under_review += 1,
                FlagStatus::Resolved => c.resolved += 1,
            }
            c.total += 1;
        }
        Ok(c)
    }

    /// Sets the flag's status and records `by` as the reviewer, as the old `updateFlagStatus`:
    /// a blank `note` keeps the old note, and moving to resolved stamps `resolved_at` now.
    /// Re-opening keeps the last resolution's `resolved_at`.
    pub fn update_flag_status(
        &self,
        id: i64,
        status: FlagStatus,
        note: &str,
        by: &str,
    ) -> Result<AttendanceFlag> {
        self.flag(id)?;
        let note = Some(note.trim()).filter(|n| !n.is_empty());
        let by = Some(by).filter(|b| !b.is_empty());
        // Stored as `toISOString()` text, to the millisecond.
        let now =
            (status == FlagStatus::Resolved).then(|| Timestamp(chrono::Utc::now().naive_utc()));
        self.conn().execute(
            "UPDATE attendance_flags SET status = ?1, resolution_note = coalesce(?2, resolution_note), \
             resolved_by = coalesce(?3, resolved_by), resolved_at = coalesce(?4, resolved_at), \
             updated_at = datetime('now') WHERE id = ?5",
            params![status, note, by, now, id],
        )?;
        self.flag(id)
    }
}
