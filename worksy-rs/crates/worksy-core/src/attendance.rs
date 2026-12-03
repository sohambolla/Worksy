//! Attendance by date, with the old `AttendanceService` rules
//! (`backend/src/attendance/attendance.service.ts`): mark, change and delete records, each
//! with its `attendance_history` row in the same transaction. Paid leave also moves the leave
//! ledger and comp off the comp-off ledger, so each is marked, changed and deleted only once its
//! reconciliation exists (#12, #14).

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};

use crate::calendar::DayKind;
use crate::db::{Db, Error, Result};
use crate::models::{
    AttendanceHistory, AttendanceRecord, AttendanceStatus, AttendanceType, Date, HistoryAction,
};

/// One employee's attendance to save for a date.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub employee_id: i64,
    pub status: AttendanceStatus,
    pub attendance_type: Option<AttendanceType>,
    /// Blank is no remarks.
    pub remarks: Option<String>,
}

/// An active employee on the day view, with their record if they have one.
#[derive(Debug, Clone, PartialEq)]
pub struct DayRow {
    pub employee_id: i64,
    pub name: String,
    pub agency_name: String,
    pub record: Option<AttendanceRecord>,
}

/// Every active employee's attendance on `date`, by name. `default` is what the calendar
/// makes the day for anyone without a record.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub date: Date,
    pub default: DayKind,
    pub rows: Vec<DayRow>,
}

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

/// Statuses that move a ledger, which only reconciliation (#12, #14) may touch.
fn moves_ledger(status: AttendanceStatus) -> bool {
    matches!(
        status,
        AttendanceStatus::PaidLeave | AttendanceStatus::CompOff
    )
}

const LEDGER_LATER: &str = "Paid leave and comp off can't be marked, changed or deleted here yet";

impl Db {
    /// The day view for `date`.
    pub fn attendance_by_date(&self, date: Date) -> Result<Day> {
        let mut records: HashMap<i64, AttendanceRecord> = self
            .select::<AttendanceRecord>("date = ?1", [date])?
            .into_iter()
            .map(|r| (r.employee_id, r))
            .collect();
        let mut stmt = self.conn().prepare_cached(
            "SELECT e.id, e.full_name, coalesce(a.name, '') FROM employees e \
             LEFT JOIN agencies a ON a.id = e.agency_id WHERE e.active = 1 ORDER BY e.full_name, e.id",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .map(|r| {
                let (employee_id, name, agency_name) = r?;
                Ok(DayRow {
                    record: records.remove(&employee_id),
                    employee_id,
                    name,
                    agency_name,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Day {
            date,
            default: self.day_kind(date)?,
            rows,
        })
    }

    /// Marks or changes each employee's record for `date`, all or none, writing a `MARKED`
    /// or `UPDATED` history row for each.
    pub fn mark_attendance(
        &self,
        date: Date,
        marks: &[Mark],
        marked_by: &str,
    ) -> Result<Vec<AttendanceRecord>> {
        let mut seen = std::collections::HashSet::new();
        if !marks.iter().all(|m| seen.insert(m.employee_id)) {
            return refused("Each employee can only be included once per attendance date");
        }
        if marks.iter().any(|m| moves_ledger(m.status)) {
            return refused(LEDGER_LATER);
        }
        let tx = self.conn().unchecked_transaction()?;
        let mut saved = Vec::with_capacity(marks.len());
        for m in marks {
            let known: Option<i64> = tx
                .query_row(
                    "SELECT id FROM employees WHERE id = ?1",
                    [m.employee_id],
                    |r| r.get(0),
                )
                .optional()?;
            if known.is_none() {
                return refused(format!("Employee {} not found", m.employee_id));
            }
            let remarks = m
                .remarks
                .as_deref()
                .map(str::trim)
                .filter(|r| !r.is_empty());
            let existing = self.record_on(m.employee_id, date)?;
            let id = match &existing {
                Some(r) if moves_ledger(r.status) => return refused(LEDGER_LATER),
                Some(r) => {
                    tx.execute(
                        "UPDATE attendance_records SET status = ?1, attendance_type = ?2, \
                         marked_by = ?3, remarks = ?4, updated_at = datetime('now') WHERE id = ?5",
                        params![m.status, m.attendance_type, marked_by, remarks, r.id],
                    )?;
                    r.id
                }
                None => {
                    tx.execute(
                        "INSERT INTO attendance_records \
                         (employee_id, date, status, attendance_type, marked_by, remarks) \
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            m.employee_id,
                            date,
                            m.status,
                            m.attendance_type,
                            marked_by,
                            remarks
                        ],
                    )?;
                    tx.last_insert_rowid()
                }
            };
            let before = existing.map(|r| r.status);
            let action = if before.is_some() {
                HistoryAction::Updated
            } else {
                HistoryAction::Marked
            };
            self.write_history(
                id,
                m.employee_id,
                date,
                before,
                Some(m.status),
                action,
                marked_by,
                remarks,
            )?;
            saved.extend(self.select::<AttendanceRecord>("id = ?1", [id])?);
        }
        tx.commit()?;
        Ok(saved)
    }

    /// Deletes record `record_id`, keeping a `DELETED` history row.
    pub fn delete_attendance(&self, record_id: i64, changed_by: &str) -> Result<()> {
        let Some(r) = self
            .select::<AttendanceRecord>("id = ?1", [record_id])?
            .pop()
        else {
            return refused("Attendance record not found");
        };
        if moves_ledger(r.status) {
            return refused(LEDGER_LATER);
        }
        let tx = self.conn().unchecked_transaction()?;
        self.write_history(
            r.id,
            r.employee_id,
            r.date,
            Some(r.status),
            None,
            HistoryAction::Deleted,
            changed_by,
            r.remarks.as_deref(),
        )?;
        tx.execute("DELETE FROM attendance_records WHERE id = ?1", [r.id])?;
        tx.commit()?;
        Ok(())
    }

    /// Every change to `employee_id`'s attendance on `date`, oldest first (by `created_at`,
    /// then id, as the old backend listed them).
    pub fn attendance_history(
        &self,
        employee_id: i64,
        date: Date,
    ) -> Result<Vec<AttendanceHistory>> {
        let mut rows: Vec<AttendanceHistory> =
            self.select("employee_id = ?1 AND date = ?2", params![employee_id, date])?;
        rows.sort_by_key(|h| (h.created_at, h.id));
        Ok(rows)
    }

    fn record_on(&self, employee_id: i64, date: Date) -> Result<Option<AttendanceRecord>> {
        Ok(self
            .select::<AttendanceRecord>(
                "employee_id = ?1 AND date = ?2",
                params![employee_id, date],
            )?
            .pop())
    }

    #[allow(clippy::too_many_arguments)]
    fn write_history(
        &self,
        record_id: i64,
        employee_id: i64,
        date: Date,
        before: Option<AttendanceStatus>,
        after: Option<AttendanceStatus>,
        action: HistoryAction,
        changed_by: &str,
        remarks: Option<&str>,
    ) -> Result<()> {
        self.conn().execute(
            "INSERT INTO attendance_history (attendance_record_id, employee_id, date, \
             status_before, status_after, action, changed_by, remarks) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                record_id,
                employee_id,
                date,
                before,
                after,
                action,
                changed_by,
                remarks
            ],
        )?;
        Ok(())
    }
}
