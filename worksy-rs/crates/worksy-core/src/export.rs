//! The attendance export (#20): the monthly report as an .xlsx, one row per employee in the
//! scope, the day's short code coloured by status, then the nine pay columns.

use rust_xlsxwriter::{Color, Format, FormatAlign, Workbook};

use crate::calendar::DayKind;
use crate::db::{Db, Result};
use crate::employee_import::xlsx_error;
use crate::models::{Agency, AttendanceStatus as S};
use crate::report::{MonthReport, ReportDay, ReportRow, Scope};
use crate::{comp_off_days, paid_leave_days};

/// The pay columns after the days, as the header names them.
pub const PAY_COLUMNS: [&str; 9] = [
    "Total Days",
    "Present",
    "Half Day",
    "Weekly Off",
    "Paid Leave",
    "Comp Off",
    "Holiday",
    "Absent",
    "Payable Days",
];

/// Loss of pay: absences, unmarked days and leave past the balance.
const RED: u32 = 0xDC2626;

/// A workbook ready to save, and the file name it suggests.
#[derive(Debug, Clone, PartialEq)]
pub struct Export {
    pub file_name: String,
    pub xlsx: Vec<u8>,
}

/// What a day cell shows: its code and font colour (`None` is plain).
fn day_cell(day: &ReportDay) -> (&'static str, Option<u32>) {
    match day {
        ReportDay::NotEmployed | ReportDay::Future => ("", None),
        ReportDay::Unmarked => ("A", Some(RED)),
        ReportDay::Calendar(DayKind::Holiday(_)) => (S::Holiday.short_code(), Some(0x0D9488)),
        ReportDay::Calendar(_) => (S::WeeklyOff.short_code(), Some(0x6B7280)),
        ReportDay::Record(r) => {
            let leave = paid_leave_days(r.status) + comp_off_days(r.status);
            let color = match r.status {
                _ if leave > 0.0 && r.loss_of_pay > 0.0 => Some(RED),
                S::Present | S::OnSite => None,
                S::PaidLeave => Some(0x2563EB),
                S::HalfDayPl => Some(0x16A34A),
                S::CompOff => Some(0xD97706),
                S::HalfDayCo => Some(0x7C3AED),
                S::Absent => Some(RED),
                S::HalfDay => Some(0xEA580C),
                S::WeeklyOff => Some(0x6B7280),
                S::Holiday => Some(0x0D9488),
            };
            (r.status.short_code(), color)
        }
    }
}

fn pay(r: &ReportRow) -> [f64; 9] {
    let c = &r.count;
    [
        r.total_days,
        c.present,
        c.half_day,
        c.weekly_off,
        c.paid_leave,
        c.comp_off,
        c.holiday,
        c.absent,
        r.payable_days(),
    ]
}

/// `s` lower-cased with runs of anything but letters and digits as one `-`.
fn slug(s: &str) -> String {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn workbook(report: &MonthReport) -> Result<Vec<u8>> {
    let mut wb = Workbook::new();
    let header = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x5145CD))
        .set_align(FormatAlign::Center);
    let sheet = wb
        .add_worksheet()
        .set_name(format!("Attendance {}-{:02}", report.year, report.month))
        .map_err(xlsx_error)?;
    let days = report.calendar.len() as u16;
    let mut col = 0u16;
    for title in ["#", "Employee Name", "Agency"] {
        sheet
            .write_string_with_format(0, col, title, &header)
            .map_err(xlsx_error)?;
        col += 1;
    }
    for d in 1..=days {
        sheet
            .write_number_with_format(0, col, d, &header)
            .map_err(xlsx_error)?;
        sheet.set_column_width(col, 6).map_err(xlsx_error)?;
        col += 1;
    }
    for title in PAY_COLUMNS {
        sheet
            .write_string_with_format(0, col, title, &header)
            .map_err(xlsx_error)?;
        sheet.set_column_width(col, 12).map_err(xlsx_error)?;
        col += 1;
    }
    sheet.set_column_width(0, 5).map_err(xlsx_error)?;
    sheet.set_column_width(1, 28).map_err(xlsx_error)?;
    sheet.set_column_width(2, 20).map_err(xlsx_error)?;
    sheet.set_freeze_panes(1, 3).map_err(xlsx_error)?;

    let center = Format::new().set_align(FormatAlign::Center);
    for (row, r) in (1u32..).zip(&report.rows) {
        sheet.write_number(row, 0, row).map_err(xlsx_error)?;
        sheet.write_string(row, 1, &r.name).map_err(xlsx_error)?;
        sheet
            .write_string(row, 2, &r.agency_name)
            .map_err(xlsx_error)?;
        for (c, day) in (3u16..).zip(&r.days) {
            let (code, color) = day_cell(day);
            let f = match color {
                Some(rgb) => center.clone().set_bold().set_font_color(Color::RGB(rgb)),
                None => center.clone(),
            };
            sheet
                .write_string_with_format(row, c, code, &f)
                .map_err(xlsx_error)?;
        }
        for (c, v) in (3 + days..).zip(pay(r)) {
            sheet.write_number(row, c, v).map_err(xlsx_error)?;
        }
    }
    wb.save_to_buffer().map_err(xlsx_error)
}

impl Db {
    /// The monthly report for `month` of `year` and `scope` as a workbook, named
    /// `attendance_<yyyy-mm>_<scope>.xlsx`.
    pub fn attendance_export(&self, year: i32, month: u32, scope: &Scope) -> Result<Export> {
        let report = self.monthly_report(year, month, scope)?;
        let who = match scope {
            Scope::All => "all".to_string(),
            Scope::Agencies(ids) if ids.len() == 1 => self
                .all::<Agency>()?
                .into_iter()
                .find(|a| a.id == ids[0])
                .map_or_else(|| "1-agency".into(), |a| slug(&a.name)),
            Scope::Agencies(ids) => format!("{}-agencies", ids.len()),
            Scope::Employees(ids) if ids.len() == 1 => report
                .rows
                .first()
                .map_or_else(|| "1-employee".into(), |r| slug(&r.name)),
            Scope::Employees(ids) => format!("{}-employees", ids.len()),
        };
        Ok(Export {
            file_name: format!("attendance_{year}-{month:02}_{who}.xlsx"),
            xlsx: workbook(&report)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::slug;

    #[test]
    fn slugs() {
        assert_eq!(
            slug("  Acme  Staffing (Pvt.) Ltd "),
            "acme-staffing-pvt-ltd"
        );
        assert_eq!(slug("Ravi Kumar"), "ravi-kumar");
    }
}
