//! Attendance by date, with the old `AttendanceService` rules
//! (`backend/src/attendance/attendance.service.ts`): mark, change and delete records, each
//! with its `attendance_history` row and its leave-ledger reconciliation in the same
//! transaction. Paid leave and HDPL past the balance are loss of pay (#12), as are comp off and
//! HDCO past the comp-off balance (#14).

use std::collections::{BTreeSet, HashMap, HashSet};

use rusqlite::params;

use crate::calendar::{DayKind, is_weekly_off};
use crate::db::{Db, Error, Result};
use crate::models::{
    AttendanceHistory, AttendanceRecord, AttendanceStatus, AttendanceType, Date, Employee,
    HistoryAction,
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
    pub agency_id: i64,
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

/// The type a mark with no type gets (#74): Present is Office, On site is Client site, any other
/// status none.
pub fn default_type(status: AttendanceStatus) -> Option<AttendanceType> {
    match status {
        AttendanceStatus::Present => Some(AttendanceType::Office),
        AttendanceStatus::OnSite => Some(AttendanceType::ClientSite),
        _ => None,
    }
}

/// The type to save for a mark of `status` given `kind`, on a day whose status was `before`
/// (#74). No type takes `status`'s default. A type that is still `before`'s default follows the
/// status to its new default (Present to On site and back); any other type is kept.
pub fn resolve_type(
    status: AttendanceStatus,
    before: Option<AttendanceStatus>,
    kind: Option<AttendanceType>,
) -> Option<AttendanceType> {
    let Some(k) = kind else {
        return default_type(status);
    };
    match before {
        Some(b) if b != status && default_type(b) == Some(k) => default_type(status).or(kind),
        _ => kind,
    }
}

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

struct SourceMark {
    status: AttendanceStatus,
    attendance_type: Option<AttendanceType>,
    remarks: Option<String>,
}

/// Walks backward from `target` to find an employee's own nearest earlier day that is not a
/// weekly off, standard holiday or day-off mark, returning that date and their mark on it if any.
fn previous_mark_for<'a>(
    target: Date,
    joined: Date,
    holidays: &HashSet<Date>,
    emp_records: &'a HashMap<Date, SourceMark>,
) -> Option<(Date, &'a SourceMark)> {
    for back in 1..=LOOK_BACK_DAYS {
        let d = Date(target.0 - chrono::TimeDelta::days(back));
        if holidays.contains(&d) || is_weekly_off(d) {
            continue;
        }
        let rec = emp_records.get(&d);
        if let Some(m) = rec
            && matches!(
                m.status,
                AttendanceStatus::Holiday | AttendanceStatus::WeeklyOff
            )
        {
            if d < joined {
                return None;
            }
            continue;
        }
        return rec.map(|m| (d, m));
    }
    None
}

/// How far back [`Db::previous_working_day`] looks.
const LOOK_BACK_DAYS: i64 = 366;

/// Why a source mark isn't copied (#72).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopySkip {
    /// The employee already has a mark on the target day; it is never touched.
    AlreadyMarked,
    /// Paid leave and comp off change balances, so they are marked on purpose.
    Leave,
    /// The employee joined after the source day.
    JoinedLater,
}

/// One source-day mark in the copy preview.
#[derive(Debug, Clone, PartialEq)]
pub struct CopyRow {
    pub employee_id: i64,
    pub name: String,
    pub agency_name: String,
    /// This employee's own nearest earlier working day.
    pub source: Date,
    pub status: AttendanceStatus,
    pub attendance_type: Option<AttendanceType>,
    pub remarks: Option<String>,
    /// Why it isn't copied; `None` when it can be.
    pub skip: Option<CopySkip>,
}

impl CopyRow {
    /// Ticked in the preview to begin with: Present and On site. Half day and Absent can be
    /// ticked by hand.
    pub fn ticked(&self) -> bool {
        self.skip.is_none()
            && matches!(
                self.status,
                AttendanceStatus::Present | AttendanceStatus::OnSite
            )
    }
}

/// What copying each employee's previous working day onto `target` would do.
#[derive(Debug, Clone, PartialEq)]
pub struct CopyPreview {
    /// The calendar previous working day before `target`.
    pub source: Date,
    pub target: Date,
    /// Every active employee (of the agency filter) with a mark on their previous working day,
    /// by name.
    pub rows: Vec<CopyRow>,
}

impl CopyPreview {
    /// The shared source date when every preview row comes from the same day.
    pub fn single_source(&self) -> Option<Date> {
        let first = self.rows.first()?.source;
        self.rows.iter().all(|r| r.source == first).then_some(first)
    }
}

/// What [`Db::copy_previous_day`] wrote.
#[derive(Debug, Clone, PartialEq)]
pub struct CopyReport {
    /// The calendar previous working day before `target`.
    pub source: Date,
    /// Distinct source dates actually copied, in chronological order.
    pub sources: Vec<Date>,
    pub copied: Vec<AttendanceRecord>,
}

impl Db {
    /// The day view for `date`.
    pub fn attendance_by_date(&self, date: Date) -> Result<Day> {
        let mut records: HashMap<i64, AttendanceRecord> = self
            .select::<AttendanceRecord>("date = ?1", [date])?
            .into_iter()
            .map(|r| (r.employee_id, r))
            .collect();
        let mut stmt = self.conn().prepare_cached(
            "SELECT e.id, e.full_name, e.agency_id, coalesce(a.name, '') FROM employees e \
             LEFT JOIN agencies a ON a.id = e.agency_id WHERE e.active = 1 ORDER BY e.full_name, e.id",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .map(|r| {
                let (employee_id, name, agency_id, agency_name) = r?;
                Ok(DayRow {
                    record: records.remove(&employee_id),
                    employee_id,
                    name,
                    agency_id,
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
    /// or `UPDATED` history row for each and reconciling the paid-leave and comp-off ledgers
    /// (theirs from `date` on) in the same transaction.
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
        let tx = self.conn().unchecked_transaction()?;
        let mut saved = Vec::with_capacity(marks.len());
        for m in marks {
            let Some(employee) = self.select::<Employee>("id = ?1", [m.employee_id])?.pop() else {
                return refused(format!("Employee {} not found", m.employee_id));
            };
            let remarks = m
                .remarks
                .as_deref()
                .map(str::trim)
                .filter(|r| !r.is_empty());
            let existing = self.record_on(m.employee_id, date)?;
            let kind = resolve_type(
                m.status,
                existing.as_ref().map(|r| r.status),
                m.attendance_type,
            );
            let id = match &existing {
                Some(r) => {
                    tx.execute(
                        "UPDATE attendance_records SET status = ?1, attendance_type = ?2, \
                         marked_by = ?3, remarks = ?4, updated_at = datetime('now') WHERE id = ?5",
                        params![m.status, kind, marked_by, remarks, r.id],
                    )?;
                    r.id
                }
                None => {
                    tx.execute(
                        "INSERT INTO attendance_records \
                         (employee_id, date, status, attendance_type, marked_by, remarks) \
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        params![m.employee_id, date, m.status, kind, marked_by, remarks],
                    )?;
                    tx.last_insert_rowid()
                }
            };
            let record = self.select::<AttendanceRecord>("id = ?1", [id])?.remove(0);
            let lop = self.reconcile_leave(&employee, &record, Some(m.status), marked_by)?;
            tx.execute(
                "UPDATE attendance_records SET loss_of_pay = ?1 WHERE id = ?2",
                params![lop, id],
            )?;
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
            self.reconcile_later(&employee, date, marked_by)?;
            saved.extend(self.select::<AttendanceRecord>("id = ?1", [id])?);
        }
        tx.commit()?;
        Ok(saved)
    }

    /// Deletes record `record_id`, keeping a `DELETED` history row, refunding its paid leave or
    /// comp off and re-reconciling the employee's later days, all in one transaction.
    pub fn delete_attendance(&self, record_id: i64, changed_by: &str) -> Result<()> {
        let Some(r) = self
            .select::<AttendanceRecord>("id = ?1", [record_id])?
            .pop()
        else {
            return refused("Attendance record not found");
        };
        let Some(employee) = self.select::<Employee>("id = ?1", [r.employee_id])?.pop() else {
            return refused("Employee not found");
        };
        let tx = self.conn().unchecked_transaction()?;
        self.reconcile_leave(&employee, &r, None, changed_by)?;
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
        self.reconcile_later(&employee, r.date, changed_by)?;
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

    /// The nearest day before `date` that is neither a weekly off nor a standard holiday, or
    /// `None` when there is none in the year before it.
    pub fn previous_working_day(&self, date: Date) -> Result<Option<Date>> {
        for back in 1..=LOOK_BACK_DAYS {
            let d = Date(date.0 - chrono::TimeDelta::days(back));
            if self.day_kind(d)? == DayKind::Working {
                return Ok(Some(d));
            }
        }
        Ok(None)
    }

    /// Why marks can't be copied onto `date`, or `None` when they can: a weekly off, a holiday
    /// or a day after today.
    pub fn copy_blocked(&self, date: Date) -> Result<Option<String>> {
        Ok(match self.day_kind(date)? {
            DayKind::WeeklyOff => Some("Not on a weekly off".into()),
            DayKind::Holiday(name) => Some(format!("Not on a holiday ({name})")),
            DayKind::Working if date > self.today() => Some("Not on a day after today".into()),
            DayKind::Working => None,
        })
    }

    /// What copying each employee's previous working day's marks onto `target` would do, for
    /// the active employees of `agency` (every agency when `None`). Each employee walks back
    /// independently past weekly offs, standard holidays and their own day-off marks. Saves
    /// nothing.
    pub fn copy_preview(&self, target: Date, agency: Option<i64>) -> Result<CopyPreview> {
        if let Some(why) = self.copy_blocked(target)? {
            return refused(why);
        }
        let Some(source) = self.previous_working_day(target)? else {
            return refused("No working day in the year before this one");
        };
        let earliest = Date(target.0 - chrono::TimeDelta::days(LOOK_BACK_DAYS));
        let yesterday = Date(target.0 - chrono::TimeDelta::days(1));
        let holidays: HashSet<Date> = self
            .standard_holidays(earliest, yesterday)?
            .into_iter()
            .map(|h| h.date)
            .collect();

        let mut emp_stmt = self.conn().prepare_cached(
            "SELECT e.id, e.full_name, coalesce(a.name, ''), e.date_of_joining \
             FROM employees e LEFT JOIN agencies a ON a.id = e.agency_id \
             WHERE e.active = 1 AND (?1 IS NULL OR e.agency_id = ?1) \
             ORDER BY e.full_name, e.id",
        )?;
        let employees: Vec<(i64, String, String, Date)> = emp_stmt
            .query_map(params![agency], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<rusqlite::Result<_>>()?;

        let mut rec_stmt = self.conn().prepare_cached(
            "SELECT r.employee_id, r.date, r.status, r.attendance_type, r.remarks \
             FROM attendance_records r JOIN employees e ON e.id = r.employee_id \
             WHERE r.date >= ?1 AND r.date <= ?2 AND e.active = 1 AND (?3 IS NULL OR e.agency_id = ?3)",
        )?;
        let mut records: HashMap<i64, HashMap<Date, SourceMark>> = HashMap::new();
        for item in rec_stmt.query_map(params![earliest, target, agency], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Date>(1)?,
                SourceMark {
                    status: r.get(2)?,
                    attendance_type: r.get(3)?,
                    remarks: r.get(4)?,
                },
            ))
        })? {
            let (emp_id, date, mark) = item?;
            records.entry(emp_id).or_default().insert(date, mark);
        }

        let mut rows = Vec::new();
        for (employee_id, name, agency_name, joined) in employees {
            let Some(emp_records) = records.get(&employee_id) else {
                continue;
            };
            let Some((d, m)) = previous_mark_for(target, joined, &holidays, emp_records) else {
                continue;
            };
            let marked = emp_records.contains_key(&target);
            let skip = if marked {
                Some(CopySkip::AlreadyMarked)
            } else if m.status.takes_leave() {
                Some(CopySkip::Leave)
            } else if joined > d {
                Some(CopySkip::JoinedLater)
            } else {
                None
            };
            rows.push(CopyRow {
                employee_id,
                name,
                agency_name,
                source: d,
                status: m.status,
                attendance_type: m.attendance_type,
                remarks: m.remarks.clone(),
                skip,
            });
        }
        Ok(CopyPreview {
            source,
            target,
            rows,
        })
    }

    /// Copies each employee's previous working day's marks of `employees` onto `target`, in one
    /// transaction through [`Db::mark_attendance`] (history rows, `marked_by`, loss of pay).
    /// Rows the preview skips are never written, whatever `employees` says.
    pub fn copy_previous_day(
        &self,
        target: Date,
        agency: Option<i64>,
        employees: &[i64],
        marked_by: &str,
    ) -> Result<CopyReport> {
        let preview = self.copy_preview(target, agency)?;
        let mut sources = BTreeSet::new();
        let mut marks = Vec::new();
        for r in preview.rows {
            if r.skip.is_none() && employees.contains(&r.employee_id) {
                sources.insert(r.source);
                marks.push(Mark {
                    employee_id: r.employee_id,
                    status: r.status,
                    attendance_type: r.attendance_type,
                    remarks: r.remarks,
                });
            }
        }
        Ok(CopyReport {
            source: preview.source,
            sources: sources.into_iter().collect(),
            copied: self.mark_attendance(target, &marks, marked_by)?,
        })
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
