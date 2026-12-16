//! The monthly report (#15, spec #1 "Monthly pay calculation"): one row per employee with
//! Total Days, Present, Half Day, Weekly Off, Paid Leave, Comp Off, Holiday, Absent and
//! Payable Days (= Total − Absent), and what each day of the month counted as. The monthly
//! grid, the month summary and the attendance export all read it.
//!
//! A record counts through [`DayCount::of`], using the loss of pay reconciliation stored on
//! it. A day with no record falls back to the calendar (a standard holiday, else a weekly off);
//! a working day with no record is Absent. Days before joining, or after an inactive
//! employee left, are not in Total, nor is a day after today with no record (it hasn't
//! happened yet); a recorded future day, such as planned paid leave, counts as usual.
//!
//! Four queries whatever the month's length or the number of employees.

use std::collections::HashMap;

use chrono::NaiveDate;
use rusqlite::params;

use crate::calendar::{DayKind, days_in_month, kind_of};
use crate::db::{Db, Error, Result};
use crate::leave::{DayCount, round_days};
use crate::models::{AttendanceRecord, Date, Employee, Table};

/// Whose rows a report has. One employee is `Employees(vec![id])`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    All,
    Agencies(Vec<i64>),
    Employees(Vec<i64>),
}

impl Scope {
    pub(crate) fn holds(&self, e: &Employee) -> bool {
        match self {
            Scope::All => true,
            Scope::Agencies(ids) => ids.contains(&e.agency_id),
            Scope::Employees(ids) => ids.contains(&e.id),
        }
    }
}

/// What one employee's day counted as.
#[derive(Debug, Clone, PartialEq)]
pub enum ReportDay {
    /// Before joining or after leaving: not in Total.
    NotEmployed,
    Record(AttendanceRecord),
    /// No record: the calendar's weekly off or standard holiday.
    Calendar(DayKind),
    /// A working day with no record: Absent.
    Unmarked,
    /// After today, with no record: counts toward nothing yet.
    Future,
}

impl ReportDay {
    /// The day's share of the columns; `None` when it is not in Total.
    pub fn count(&self) -> Option<DayCount> {
        Some(match self {
            ReportDay::NotEmployed | ReportDay::Future => return None,
            ReportDay::Record(r) => DayCount::of(r),
            ReportDay::Calendar(DayKind::WeeklyOff) => DayCount {
                weekly_off: 1.0,
                ..DayCount::default()
            },
            ReportDay::Calendar(DayKind::Holiday(_)) => DayCount {
                holiday: 1.0,
                ..DayCount::default()
            },
            ReportDay::Calendar(DayKind::Working) | ReportDay::Unmarked => DayCount {
                absent: 1.0,
                ..DayCount::default()
            },
        })
    }
}

/// One employee's month.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportRow {
    pub employee_id: i64,
    pub name: String,
    pub agency_id: i64,
    pub agency_name: String,
    /// Day 1 first.
    pub days: Vec<ReportDay>,
    /// Days employed in the month.
    pub total_days: f64,
    /// The columns from Present to Absent, summed over the days.
    pub count: DayCount,
}

impl ReportRow {
    pub fn payable_days(&self) -> f64 {
        round_days(self.total_days - self.count.absent)
    }

    /// Working days with no record.
    pub fn unmarked(&self) -> usize {
        self.days
            .iter()
            .filter(|d| **d == ReportDay::Unmarked)
            .count()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthReport {
    pub year: i32,
    pub month: u32,
    /// What the calendar makes each day, day 1 first.
    pub calendar: Vec<DayKind>,
    /// By name.
    pub rows: Vec<ReportRow>,
}

impl MonthReport {
    pub fn date(&self, day: usize) -> Date {
        Date(NaiveDate::from_ymd_opt(self.year, self.month, day as u32 + 1).expect("in the month"))
    }
}

/// The day an inactive employee left: their stored exit date, falling back to `updated_at`
/// when unset.
fn left_on(e: &Employee) -> Option<Date> {
    (!e.active).then(|| e.exit_date.unwrap_or_else(|| Date(e.updated_at.0.date())))
}

struct AgencySpan {
    agency_id: i64,
    agency_name: String,
    effective_from: Date,
    effective_to: Option<Date>,
}

impl Db {
    /// The monthly report for `month` (1–12) of `year`: every employee in `scope` who was
    /// employed some day of it, by name.
    pub fn monthly_report(&self, year: i32, month: u32, scope: &Scope) -> Result<MonthReport> {
        let n = days_in_month(year, month);
        if n == 0 {
            return Err(Error::Refused(format!("No month {month} in {year}")));
        }
        let today = self.today();
        let day = |d: u32| Date(NaiveDate::from_ymd_opt(year, month, d).expect("in the month"));
        let (first, last) = (day(1), day(n));

        let mut holidays: HashMap<Date, _> = self
            .standard_holidays(first, last)?
            .into_iter()
            .map(|h| (h.date, h))
            .collect();
        let calendar: Vec<DayKind> = (1..=n)
            .map(|d| kind_of(day(d), holidays.remove(&day(d))))
            .collect();

        let emp_cols: String = Employee::COLUMNS
            .iter()
            .map(|c| format!("e.\"{c}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let emp_sql = format!(
            "SELECT {emp_cols}, coalesce(a.name, '') AS fallback_agency_name \
             FROM employees e LEFT JOIN agencies a ON a.id = e.agency_id \
             WHERE e.date_of_joining <= ?1 \
             AND (e.active = 1 OR coalesce(e.exit_date, date(e.updated_at)) >= ?2) \
             ORDER BY e.id"
        );
        let mut emp_stmt = self.conn().prepare_cached(&emp_sql)?;
        let mut employees: Vec<(Employee, String)> = emp_stmt
            .query_map(params![last, first], |r| {
                let e = Employee::from_row(r)?;
                let name: String = r.get("fallback_agency_name")?;
                Ok((e, name))
            })?
            .collect::<rusqlite::Result<_>>()?;
        if let Scope::Employees(ids) = scope {
            employees.retain(|(e, _)| ids.contains(&e.id));
        }
        employees.sort_by(|(a, _), (b, _)| a.full_name.cmp(&b.full_name).then(a.id.cmp(&b.id)));

        let mut history: HashMap<i64, Vec<AgencySpan>> = HashMap::new();
        {
            let mut h_stmt = self.conn().prepare_cached(
                "SELECT h.employee_id, h.agency_id, coalesce(a.name, ''), h.effective_from, h.effective_to \
                 FROM employee_agency_history h LEFT JOIN agencies a ON a.id = h.agency_id \
                 WHERE h.effective_from <= ?1 AND (h.effective_to IS NULL OR h.effective_to >= ?2) \
                 ORDER BY h.effective_from, h.id",
            )?;
            let mut h_rows = h_stmt.query(params![last, first])?;
            while let Some(r) = h_rows.next()? {
                let emp_id: i64 = r.get(0)?;
                history.entry(emp_id).or_default().push(AgencySpan {
                    agency_id: r.get(1)?,
                    agency_name: r.get(2)?,
                    effective_from: r.get(3)?,
                    effective_to: r.get(4)?,
                });
            }
        }

        let mut records: HashMap<(i64, Date), AttendanceRecord> = self
            .select::<AttendanceRecord>("date >= ?1 AND date <= ?2", params![first, last])?
            .into_iter()
            .map(|r| ((r.employee_id, r.date), r))
            .collect();

        let rows = employees
            .into_iter()
            .filter_map(|(e, fallback_agency_name)| {
                let left = left_on(&e);
                let spans = history.remove(&e.id).unwrap_or_default();
                let mut report_agency: Option<(i64, String)> = None;
                let days: Vec<ReportDay> = (1..=n)
                    .map(|d| {
                        let date = day(d);
                        if date < e.date_of_joining || left.is_some_and(|l| date > l) {
                            return ReportDay::NotEmployed;
                        }
                        let (day_agency_id, day_agency_name) = spans
                            .iter()
                            .rfind(|s| {
                                s.effective_from <= date
                                    && s.effective_to.is_none_or(|to| date <= to)
                            })
                            .map_or((e.agency_id, fallback_agency_name.as_str()), |s| {
                                (s.agency_id, s.agency_name.as_str())
                            });
                        if let Scope::Agencies(ids) = scope
                            && !ids.contains(&day_agency_id)
                        {
                            return ReportDay::NotEmployed;
                        }
                        if report_agency
                            .as_ref()
                            .is_none_or(|(id, _)| *id != day_agency_id)
                        {
                            report_agency = Some((day_agency_id, day_agency_name.to_owned()));
                        }
                        match (records.remove(&(e.id, date)), &calendar[d as usize - 1]) {
                            (Some(r), _) => ReportDay::Record(r),
                            (None, _) if date > today => ReportDay::Future,
                            (None, DayKind::Working) => ReportDay::Unmarked,
                            (None, kind) => ReportDay::Calendar(kind.clone()),
                        }
                    })
                    .collect();
                let (agency_id, agency_name) = report_agency?;
                let mut count = DayCount::default();
                let mut total_days = 0.0;
                for c in days.iter().filter_map(ReportDay::count) {
                    count += c;
                    total_days += 1.0;
                }
                let r = round_days;
                Some(ReportRow {
                    employee_id: e.id,
                    agency_name,
                    agency_id,
                    name: e.full_name,
                    days,
                    total_days,
                    count: DayCount {
                        present: r(count.present),
                        half_day: r(count.half_day),
                        weekly_off: r(count.weekly_off),
                        paid_leave: r(count.paid_leave),
                        comp_off: r(count.comp_off),
                        holiday: r(count.holiday),
                        absent: r(count.absent),
                    },
                })
            })
            .collect();
        Ok(MonthReport {
            year,
            month,
            calendar,
            rows,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unmarked_working_day_is_absent_and_a_calendar_day_is_not() {
        let absent = ReportDay::Unmarked.count().unwrap();
        assert_eq!(absent.absent, 1.0);
        let off = ReportDay::Calendar(DayKind::WeeklyOff).count().unwrap();
        assert_eq!((off.weekly_off, off.absent), (1.0, 0.0));
        assert_eq!(ReportDay::NotEmployed.count(), None);
        assert_eq!(ReportDay::Future.count(), None);
    }

    #[test]
    fn month_dates() {
        let r = MonthReport {
            year: 2026,
            month: 2,
            calendar: vec![],
            rows: vec![],
        };
        assert_eq!(r.date(0).to_string(), "2026-02-01");
        assert_eq!(r.date(27).to_string(), "2026-02-28");
    }
}
