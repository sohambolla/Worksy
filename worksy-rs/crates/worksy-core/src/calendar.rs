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

/// One holiday in a year-copy preview (#102): its date in the previous year and the date it
/// moves to in the target year.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HolidayCopyPreview {
    pub source_date: Date,
    pub date: Date,
    pub name: String,
    pub kind: HolidayKind,
}

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

/// Shifts `date` to `year`, moving 29 Feb to 28 Feb when `year` is not a leap year.
fn move_to_year(date: Date, year: i32) -> Result<Date> {
    let d = date.0;
    let day = if d.month() == 2 && d.day() == 29 && NaiveDate::from_ymd_opt(year, 2, 29).is_none() {
        28
    } else {
        d.day()
    };
    NaiveDate::from_ymd_opt(year, d.month(), day)
        .map(Date)
        .ok_or_else(|| Error::Refused(format!("Invalid year {year}")))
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

    fn insert_holiday(&self, date: Date, name: &str, kind: HolidayKind) -> Result<Holiday> {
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

    /// Adds a holiday. One holiday per date.
    pub fn add_holiday(&self, date: Date, name: &str, kind: HolidayKind) -> Result<Holiday> {
        self.insert_holiday(date, name, kind)
    }

    /// Previews copying `year - 1`'s holidays into `year`. Refuses when `year` already has
    /// holidays or `year - 1` has none. Saves nothing.
    pub fn preview_copy_holidays(&self, year: i32) -> Result<Vec<HolidayCopyPreview>> {
        if !self.holidays(year)?.is_empty() {
            return refused(format!("{year} already has holidays"));
        }
        let prev = self.holidays(year - 1)?;
        if prev.is_empty() {
            return refused(format!("No holidays in {} to copy", year - 1));
        }
        prev.into_iter()
            .map(|h| {
                Ok(HolidayCopyPreview {
                    source_date: h.date,
                    date: move_to_year(h.date, year)?,
                    name: h.name,
                    kind: h.kind,
                })
            })
            .collect()
    }

    /// Copies `year - 1`'s holidays into empty `year` in one transaction (#102). Names and kinds
    /// stay the same; 29 Feb becomes 28 Feb in a non-leap year. Uses the same insert rules as
    /// [`Self::add_holiday`]; a failure part-way saves nothing.
    pub fn copy_holidays(&self, year: i32) -> Result<Vec<Holiday>> {
        let preview = self.preview_copy_holidays(year)?;
        let tx = self.conn().unchecked_transaction()?;
        let mut copied = Vec::with_capacity(preview.len());
        for h in preview {
            copied.push(self.insert_holiday(h.date, &h.name, h.kind)?);
        }
        tx.commit()?;
        Ok(copied)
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
