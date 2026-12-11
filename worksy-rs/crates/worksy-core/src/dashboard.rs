//! The dashboard (#16) and the Ctrl+K search: read-only summaries over the other queries.

use crate::attendance::Day;
use crate::attendance::DayRow;
use crate::calendar::DayKind;
use crate::db::Db;
use crate::db::Result;
use crate::flag::{FlagCounts, ListedFlag};
use crate::leave::DayCount;
use crate::models::{AttendanceStatus, Date, FlagStatus};

/// A balance under this many days is low.
pub const LOW_BALANCE: f64 = 1.0;

/// An employee with little paid leave or comp off left.
#[derive(Debug, Clone, PartialEq)]
pub struct LowBalance {
    pub employee_id: i64,
    pub name: String,
    pub agency_name: String,
    /// Paid leave available this year; `None` without an active policy.
    pub paid_leave: Option<f64>,
    pub comp_off: f64,
}

impl LowBalance {
    /// Paid leave under [`LOW_BALANCE`], for an employee on a policy.
    pub fn low_paid_leave(&self) -> bool {
        self.paid_leave.is_some_and(|b| b < LOW_BALANCE)
    }

    /// Comp off is earned by hand, so most employees have none: only a part day left or an
    /// overdraft is low.
    pub fn low_comp_off(&self) -> bool {
        self.comp_off != 0.0 && self.comp_off < LOW_BALANCE
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dashboard {
    /// The day view of the date.
    pub day: Day,
    /// Records on the day per status, most first.
    pub by_status: Vec<(AttendanceStatus, usize)>,
    /// Active employees with no record, on a working day only: weekly offs and holidays need
    /// none.
    pub unmarked: Vec<DayRow>,
    pub flags: FlagCounts,
    /// Flags not yet resolved, newest first.
    pub open_flags: Vec<ListedFlag>,
    /// Employees whose paid leave or comp off is low, by name.
    pub low: Vec<LowBalance>,
    /// Active agencies.
    pub agencies: usize,
}

impl Dashboard {
    /// Today's attendance %: see [`attendance_percent`].
    pub fn attendance_percent(&self) -> Option<f64> {
        attendance_percent(&self.day)
    }
}

/// The day's attendance %: days worked (Present and On site 1, a half day, HDPL and HDCO 0.5,
/// as the monthly report's Present counts them) over the employees expected, every active
/// employee less any marked weekly off or holiday. Unmarked employees are expected and count
/// as not there yet. `None` on a weekly off or holiday, or with no one expected.
pub fn attendance_percent(day: &Day) -> Option<f64> {
    if day.default != DayKind::Working {
        return None;
    }
    let (mut worked, mut expected) = (0.0, 0usize);
    for r in &day.rows {
        match &r.record {
            Some(rec)
                if matches!(
                    rec.status,
                    AttendanceStatus::WeeklyOff | AttendanceStatus::Holiday
                ) => {}
            Some(rec) => {
                worked += DayCount::of(rec).present;
                expected += 1;
            }
            None => expected += 1,
        }
    }
    (expected > 0).then(|| worked * 100.0 / expected as f64)
}

impl Db {
    /// The dashboard for `date`. Paid leave is the balance for `date`'s year, as the leave page
    /// shows it.
    pub fn dashboard(&self, date: Date) -> Result<Dashboard> {
        let day = self.attendance_by_date(date)?;
        let mut by_status: Vec<(AttendanceStatus, usize)> = Vec::new();
        for r in day.rows.iter().filter_map(|r| r.record.as_ref()) {
            match by_status.iter_mut().find(|(s, _)| *s == r.status) {
                Some((_, n)) => *n += 1,
                None => by_status.push((r.status, 1)),
            }
        }
        by_status.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.as_str().cmp(b.0.as_str())));
        let unmarked = match day.default {
            DayKind::Working => day
                .rows
                .iter()
                .filter(|r| r.record.is_none())
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        let mut open_flags = self.flags(None)?;
        open_flags.retain(|f| f.flag.status != FlagStatus::Resolved);
        let paid = self.leave_balances(date.year(), "", None)?;
        let low = self
            .comp_off_balances(date)?
            .into_iter()
            .map(|c| LowBalance {
                paid_leave: paid
                    .iter()
                    .find(|p| p.employee_id == c.employee_id)
                    .filter(|p| p.eligible_months.is_some())
                    .map(|p| p.available),
                employee_id: c.employee_id,
                name: c.name,
                agency_name: c.agency_name,
                comp_off: c.balance,
            })
            .filter(|l| l.low_paid_leave() || l.low_comp_off())
            .collect();
        Ok(Dashboard {
            by_status,
            unmarked,
            flags: self.flag_counts()?,
            open_flags,
            low,
            agencies: self.agencies("")?.len(),
            day,
        })
    }

    /// Active employees and agencies that `query` fuzzy-matches ([`fuzzy_score`]), best
    /// first. A blank query finds nothing.
    pub fn search(&self, query: &str) -> Result<Vec<Hit>> {
        let mut hits: Vec<(u32, Hit)> = Vec::new();
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        for l in self.employees("", None)? {
            if let Some(score) = fuzzy_score(query, &l.employee.full_name) {
                hits.push((
                    score,
                    Hit {
                        kind: HitKind::Employee,
                        id: l.employee.id,
                        name: l.employee.full_name,
                        detail: l.agency_name,
                    },
                ));
            }
        }
        for a in self.agencies("")? {
            if let Some(score) = fuzzy_score(query, &a.name) {
                hits.push((
                    score,
                    Hit {
                        kind: HitKind::Agency,
                        id: a.id,
                        name: a.name,
                        detail: a.agency_number.unwrap_or_default(),
                    },
                ));
            }
        }
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
        Ok(hits.into_iter().map(|(_, h)| h).collect())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitKind {
    Employee,
    Agency,
}

/// A search result.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub kind: HitKind,
    pub id: i64,
    pub name: String,
    /// The employee's agency, or the agency's number.
    pub detail: String,
}

/// How well `query` matches `text`, lower is better; `None` when it doesn't. Every
/// non-space character of `query` must appear in `text` in order, any case. A plain substring
/// beats a scattered match, and an earlier one beats a later one.
pub fn fuzzy_score(query: &str, text: &str) -> Option<u32> {
    let query: String = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    let text: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let q: Vec<char> = query.chars().collect();
    if q.is_empty() {
        return None;
    }
    if let Some(at) = text.windows(q.len()).position(|w| w == q.as_slice()) {
        return Some(at as u32);
    }
    // Scattered: 1000 plus the characters skipped after the first match.
    let mut chars = q.iter().peekable();
    let (mut first, mut gaps) = (None, 0u32);
    for (i, c) in text.iter().enumerate() {
        match chars.peek() {
            Some(&want) if want == c => {
                first.get_or_insert(i);
                chars.next();
            }
            Some(_) if first.is_some() => gaps += 1,
            Some(_) => {}
            None => break,
        }
    }
    chars.peek().is_none().then_some(1000 + gaps)
}
