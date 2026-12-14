//! Calendar (#10) through the core facade, on a temp copy of `oracle/fixture.sqlite`.

use chrono::{Datelike, NaiveDate};
use worksy_core::models::{Date, Holiday, HolidayKind};
use worksy_core::{DayKind, Db, Error};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

/// The fixture migrated into a temp data dir, so it has the seeded holidays.
fn fixture() -> (tempfile::TempDir, Db) {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), &tmp.path().join("data"), false).unwrap();
    let db = Db::open(&report.target).unwrap();
    (tmp, db)
}

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

fn holiday(name: &str) -> DayKind {
    DayKind::Holiday(name.into())
}

/// The weekly offs of a month, by day.
fn offs(db: &Db, year: i32, month: u32) -> Vec<u32> {
    (1..=worksy_core::days_in_month(year, month))
        .map(|day| Date(NaiveDate::from_ymd_opt(year, month, day).unwrap()))
        .filter(|&date| db.day_kind(date).unwrap() == DayKind::WeeklyOff)
        .map(|date| date.0.day())
        .collect()
}

#[test]
fn month_with_five_saturdays() {
    let (_t, db) = fixture();
    // May 2026: Saturdays 2, 9, 16, 23, 30. Sundays 3, 10, 17, 24, 31.
    assert_eq!(offs(&db, 2026, 5), [3, 9, 10, 17, 23, 24, 31]);
    for sat in ["2026-05-02", "2026-05-16", "2026-05-30"] {
        assert_eq!(db.day_kind(d(sat)).unwrap(), DayKind::Working, "{sat}");
    }
}

#[test]
fn month_with_four_saturdays() {
    let (_t, db) = fixture();
    // February 2026: Saturdays 7, 14, 21, 28. Sundays 1, 8, 15, 22.
    assert_eq!(offs(&db, 2026, 2), [1, 8, 14, 15, 22, 28]);
    assert_eq!(db.day_kind(d("2026-02-21")).unwrap(), DayKind::Working);
}

#[test]
fn standard_holiday_on_a_weekly_off_is_the_holiday() {
    let (_t, db) = fixture();
    // 2026-11-08 is the 2nd Sunday of November, a weekly off.
    assert_eq!(db.day_kind(d("2026-11-08")).unwrap(), DayKind::WeeklyOff);
    db.add_holiday(d("2026-11-08"), "Bank Holiday", HolidayKind::Standard)
        .unwrap();
    assert_eq!(
        db.day_kind(d("2026-11-08")).unwrap(),
        holiday("Bank Holiday")
    );
    // An optional holiday on a weekly off leaves it a weekly off.
    db.add_holiday(d("2026-11-14"), "Optional", HolidayKind::Optional)
        .unwrap();
    assert_eq!(db.day_kind(d("2026-11-14")).unwrap(), DayKind::WeeklyOff);
}

#[test]
fn seeded_2026_list() {
    let (_t, db) = fixture();
    let list = db.holidays(2026).unwrap();
    assert_eq!(list.len(), 25);
    assert_eq!(list.first().unwrap().name, "New Year's Day");
    assert_eq!(
        list.iter()
            .filter(|h| h.kind == HolidayKind::Standard)
            .count(),
        8
    );
    assert!(db.holidays(2025).unwrap().is_empty());
    // A standard holiday on a 3rd Saturday (otherwise working).
    assert_eq!(
        db.day_kind(d("2026-08-15")).unwrap(),
        holiday("Independence Day")
    );
    // Optional holidays stay working days.
    assert_eq!(db.day_kind(d("2026-11-10")).unwrap(), DayKind::Working);
    assert_eq!(db.day_kind(d("2026-12-25")).unwrap(), DayKind::Working);
}

#[test]
fn add_rename_move_remove() {
    let (_t, db) = fixture();
    let h = db
        .add_holiday(d("2027-01-26"), "  Republic Day ", HolidayKind::Standard)
        .unwrap();
    assert_eq!(h.name, "Republic Day");
    assert_eq!(db.holidays(2027).unwrap(), std::slice::from_ref(&h));
    assert_eq!(
        db.day_kind(d("2027-01-26")).unwrap(),
        holiday("Republic Day")
    );

    db.update_holiday(
        h.id,
        d("2027-01-25"),
        "Republic Day (obs.)",
        HolidayKind::Standard,
    )
    .unwrap();
    assert_eq!(db.day_kind(d("2027-01-26")).unwrap(), DayKind::Working);
    assert_eq!(
        db.day_kind(d("2027-01-25")).unwrap(),
        holiday("Republic Day (obs.)")
    );

    // Made optional: a working day again.
    db.update_holiday(
        h.id,
        d("2027-01-25"),
        "Republic Day (obs.)",
        HolidayKind::Optional,
    )
    .unwrap();
    assert_eq!(db.day_kind(d("2027-01-25")).unwrap(), DayKind::Working);

    db.remove_holiday(h.id).unwrap();
    assert!(db.holidays(2027).unwrap().is_empty());
}

#[test]
fn refusals() {
    let (_t, db) = fixture();
    let msg = |r: worksy_core::Result<_>| match r {
        Err(Error::Refused(m)) => m,
        other => panic!("expected a refusal, got {other:?}"),
    };
    assert_eq!(
        msg(db
            .add_holiday(d("2026-01-01"), "Again", HolidayKind::Standard)
            .map(|_| ())),
        "2026-01-01 is already a holiday: New Year's Day"
    );
    assert_eq!(
        msg(db
            .add_holiday(d("2027-01-01"), "  ", HolidayKind::Standard)
            .map(|_| ())),
        "Holiday name is required"
    );
    let republic = db.holidays(2026).unwrap()[3].clone();
    assert_eq!(republic.name, "Republic Day");
    // Moving onto another holiday's date is refused; keeping its own date is fine.
    assert_eq!(
        msg(db.update_holiday(republic.id, d("2026-01-01"), "X", HolidayKind::Standard)),
        "2026-01-01 is already a holiday: New Year's Day"
    );
    db.update_holiday(
        republic.id,
        republic.date,
        "Republic Day",
        HolidayKind::Standard,
    )
    .unwrap();
    assert_eq!(
        msg(db.update_holiday(9999, d("2027-01-01"), "X", HolidayKind::Standard)),
        "Holiday not found"
    );
    assert_eq!(msg(db.remove_holiday(9999)), "Holiday not found");
    assert_eq!(db.all::<Holiday>().unwrap().len(), 25);
}

#[test]
fn copy_year_keeps_names_kinds_and_shifts_dates() {
    let (_t, db) = fixture();
    let src = db.holidays(2026).unwrap();
    assert_eq!(src.len(), 25);

    let preview = db.preview_copy_holidays(2027).unwrap();
    assert_eq!(preview.len(), 25);
    assert!(
        db.holidays(2027).unwrap().is_empty(),
        "preview saves nothing"
    );
    for (p, s) in preview.iter().zip(&src) {
        assert_eq!(p.source_date, s.date);
        assert_eq!(p.date.year(), 2027);
        assert_eq!(p.date.0.month(), s.date.0.month());
        assert_eq!(p.date.0.day(), s.date.0.day());
        assert_eq!(p.name, s.name);
        assert_eq!(p.kind, s.kind);
    }

    let copied = db.copy_holidays(2027).unwrap();
    assert_eq!(copied.len(), 25);
    let got = db.holidays(2027).unwrap();
    assert_eq!(got, copied);
    for (g, s) in got.iter().zip(&src) {
        assert_eq!(g.date.year(), 2027);
        assert_eq!(g.date.0.month(), s.date.0.month());
        assert_eq!(g.date.0.day(), s.date.0.day());
        assert_eq!(g.name, s.name);
        assert_eq!(g.kind, s.kind);
    }
    assert_eq!(
        db.day_kind(d("2027-01-26")).unwrap(),
        holiday("Republic Day")
    );
    assert_eq!(db.day_kind(d("2027-11-10")).unwrap(), DayKind::Working);
}

#[test]
fn copy_year_handles_leap_day() {
    let (_t, db) = fixture();
    db.add_holiday(d("2024-01-01"), "New Year", HolidayKind::Standard)
        .unwrap();
    db.add_holiday(d("2024-02-29"), "Leap Day", HolidayKind::Optional)
        .unwrap();

    let copied = db.copy_holidays(2025).unwrap();
    assert_eq!(copied.len(), 2);
    assert_eq!(copied[0].date, d("2025-01-01"));
    assert_eq!(copied[0].name, "New Year");
    assert_eq!(copied[0].kind, HolidayKind::Standard);
    assert_eq!(copied[1].date, d("2025-02-28"));
    assert_eq!(copied[1].name, "Leap Day");
    assert_eq!(copied[1].kind, HolidayKind::Optional);
}

#[test]
fn copy_year_is_atomic_on_partway_failure() {
    // Collision when both Feb 28 and Feb 29 exist in a leap year and are copied to a non-leap year.
    let (_t, db) = fixture();
    db.add_holiday(d("2024-01-26"), "Republic Day", HolidayKind::Standard)
        .unwrap();
    db.add_holiday(d("2024-02-28"), "Day One", HolidayKind::Standard)
        .unwrap();
    db.add_holiday(d("2024-02-29"), "Day Two", HolidayKind::Optional)
        .unwrap();
    let err = db.copy_holidays(2025).unwrap_err();
    assert!(matches!(err, Error::Refused(_)), "{err:?}");
    assert!(
        db.holidays(2025).unwrap().is_empty(),
        "collision part-way must roll back earlier inserts"
    );

    // Trigger failure mid-transaction when copying 2026 -> 2027.
    db.conn()
        .execute_batch(
            "CREATE TEMP TRIGGER fail_third_holiday BEFORE INSERT ON holidays
             WHEN NEW.date = '2027-01-15'
             BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
        )
        .unwrap();
    assert!(db.copy_holidays(2027).is_err());
    assert!(
        db.holidays(2027).unwrap().is_empty(),
        "mid-transaction error must save nothing"
    );
}

#[test]
fn copy_year_refuses_non_empty_target_and_empty_source() {
    let (_t, db) = fixture();
    fn refusal<T: std::fmt::Debug>(r: worksy_core::Result<T>) -> String {
        match r {
            Err(Error::Refused(m)) => m,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    // Source year 2024 is empty.
    assert_eq!(
        refusal(db.preview_copy_holidays(2025)),
        "No holidays in 2024 to copy"
    );
    assert_eq!(
        refusal(db.copy_holidays(2025)),
        "No holidays in 2024 to copy"
    );

    // Target year 2027 already has a holiday.
    let existing = db
        .add_holiday(d("2027-01-26"), "Republic Day", HolidayKind::Standard)
        .unwrap();
    assert_eq!(
        refusal(db.preview_copy_holidays(2027)),
        "2027 already has holidays"
    );
    assert_eq!(refusal(db.copy_holidays(2027)), "2027 already has holidays");
    assert_eq!(db.holidays(2027).unwrap(), std::slice::from_ref(&existing));
}
