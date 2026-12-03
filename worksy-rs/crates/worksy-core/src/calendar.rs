//! The calendar: what a date is by default, before any attendance record. Weekly offs follow
//! the banking calendar and are computed; holidays live in the `holidays` table.

use chrono::{Datelike, NaiveDate, Weekday};
use rusqlite::params;

use crate::db::{Db, Error, Result};
use crate::models::{Date, Holiday, HolidayKind};

/// What a date is when no attendance record says otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DayKind {
    Working,
    WeeklyOff,
    /// A standard holiday, with its name.
    Holiday(String),
}

/// Today in the local time zone.
pub fn today() -> Date {
    Date(chrono::Local::now().date_naive())
}

/// Every Sunday, and the 2nd and 4th Saturday of the month. Fixed, not configurable.
pub fn is_weekly_off(date: Date) -> bool {
    match date.0.weekday() {
        Weekday::Sun => true,
        Weekday::Sat => matches!(nth_in_month(date), 2 | 4),
        _ => false,
    }
}

/// Which occurrence of its weekday in the month `date` is: 1 for days 1–7, 2 for 8–14, ...
pub fn nth_in_month(date: Date) -> u32 {
    (date.0.day() - 1) / 7 + 1
}

/// Days in `month` (1–12) of `year`.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    let (y, m) = next_month(year, month);
    NaiveDate::from_ymd_opt(y, m, 1)
        .and_then(|d| d.pred_opt())
        .map_or(0, |d| d.day())
}

/// The month after `month` (1–12) of `year`, as `(year, month)`.
pub fn next_month(year: i32, month: u32) -> (i32, u32) {
    if month >= 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    }
}

/// What `date` is by default, given its standard holiday if it has one. The holiday wins over
/// a weekly off.
pub(crate) fn kind_of(date: Date, holiday: Option<Holiday>) -> DayKind {
    match holiday {
        Some(h) => DayKind::Holiday(h.name),
        None if is_weekly_off(date) => DayKind::WeeklyOff,
        None => DayKind::Working,
    }
}

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return refused("Holiday name is required");
    }
    Ok(name.to_owned())
}

impl Db {
    /// What `date` is by default. A standard holiday wins over a weekly off, so a holiday
    /// on a Sunday still shows its name. Optional holidays are working days.
    pub fn day_kind(&self, date: Date) -> Result<DayKind> {
        let holiday = self.standard_holidays(date, date)?.pop();
        Ok(kind_of(date, holiday))
    }

    /// The standard holidays from `from` to `to`, by id.
    pub(crate) fn standard_holidays(&self, from: Date, to: Date) -> Result<Vec<Holiday>> {
        self.select(
            "date >= ?1 AND date <= ?2 AND kind = ?3",
            params![from, to, HolidayKind::Standard],
        )
    }

    /// The holidays of `year`, by date.
    pub fn holidays(&self, year: i32) -> Result<Vec<Holiday>> {
        let mut rows = self.select::<Holiday>("substr(date, 1, 4) = ?1", [format!("{year:04}")])?;
        rows.sort_by_key(|h| h.date);
        Ok(rows)
    }

    fn holiday_on(&self, date: Date, except: i64) -> Result<Option<Holiday>> {
        Ok(self
            .select::<Holiday>("date = ?1 AND id != ?2", params![date, except])?
            .pop())
    }

    fn refuse_taken(&self, date: Date, except: i64) -> Result<()> {
        match self.holiday_on(date, except)? {
            Some(h) => refused(format!("{date} is already a holiday: {}", h.name)),
            None => Ok(()),
        }
    }

    /// Adds a holiday. One holiday per date.
    pub fn add_holiday(&self, date: Date, name: &str, kind: HolidayKind) -> Result<Holiday> {
        let name = clean_name(name)?;
        self.refuse_taken(date, 0)?;
        self.conn().execute(
            "INSERT INTO holidays (date, name, kind) VALUES (?1, ?2, ?3)",
            params![date, name, kind],
        )?;
        Ok(Holiday {
            id: self.conn().last_insert_rowid(),
            date,
            name,
            kind,
        })
    }

    /// Renames, moves or re-kinds holiday `id`.
    pub fn update_holiday(&self, id: i64, date: Date, name: &str, kind: HolidayKind) -> Result<()> {
        let name = clean_name(name)?;
        self.refuse_taken(date, id)?;
        let n = self.conn().execute(
            "UPDATE holidays SET date = ?1, name = ?2, kind = ?3 WHERE id = ?4",
            params![date, name, kind, id],
        )?;
        if n == 0 {
            return refused("Holiday not found");
        }
        Ok(())
    }

    pub fn remove_holiday(&self, id: i64) -> Result<()> {
        if self
            .conn()
            .execute("DELETE FROM holidays WHERE id = ?1", [id])?
            == 0
        {
            return refused("Holiday not found");
        }
        Ok(())
    }
}
