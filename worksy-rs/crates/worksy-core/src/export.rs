//! The exports (#20, #21). The attendance grid (#20, `Grid (internal)` since #69): the monthly
//! report as an .xlsx, one row per employee in the scope, the day's short code coloured by
//! status, then the nine pay columns. The default payroll layout is in `payroll.rs`.

use std::collections::HashMap;

use rust_xlsxwriter::{Color, Format, FormatAlign, Workbook};

use crate::calendar::DayKind;
use crate::db::{Db, Result};
use crate::employee_import::xlsx_error;
use crate::models::{Agency, AttendanceStatus as S, Employee};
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
    /// The monthly report for `month` of `year` and `scope` as the internal grid, named
    /// `attendance_<yyyy-mm>_<scope>.xlsx`.
    pub fn attendance_grid_export(&self, year: i32, month: u32, scope: &Scope) -> Result<Export> {
        let report = self.monthly_report(year, month, scope)?;
        Ok(Export {
            file_name: self.attendance_file_name(year, month, scope)?,
            xlsx: workbook(&report)?,
        })
    }

    /// `attendance_<yyyy-mm>_<scope>.xlsx`, for either layout.
    pub(crate) fn attendance_file_name(
        &self,
        year: i32,
        month: u32,
        scope: &Scope,
    ) -> Result<String> {
        Ok(format!(
            "attendance_{year}-{month:02}_{}.xlsx",
            self.scope_slug(scope)?
        ))
    }
}

/// A cell of the list exports.
enum V {
    S(String),
    N(f64),
}

impl From<&str> for V {
    fn from(s: &str) -> V {
        V::S(s.into())
    }
}
impl From<String> for V {
    fn from(s: String) -> V {
        V::S(s)
    }
}
impl From<f64> for V {
    fn from(n: f64) -> V {
        V::N(n)
    }
}
impl From<i64> for V {
    fn from(n: i64) -> V {
        V::N(n as f64)
    }
}

/// Adds a sheet with a bold header row on the old exports' navy, frozen under the header.
fn list_sheet(
    wb: &mut Workbook,
    name: &str,
    columns: &[(&str, f64)],
    rows: Vec<Vec<V>>,
) -> Result<()> {
    let header = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x1E3A5F));
    let sheet = wb.add_worksheet().set_name(name).map_err(xlsx_error)?;
    for (c, (title, width)) in (0u16..).zip(columns) {
        sheet
            .write_string_with_format(0, c, *title, &header)
            .map_err(xlsx_error)?;
        sheet.set_column_width(c, *width).map_err(xlsx_error)?;
    }
    sheet.set_freeze_panes(1, 0).map_err(xlsx_error)?;
    for (r, row) in (1u32..).zip(rows) {
        for (c, v) in (0u16..).zip(row) {
            match v {
                V::S(t) => sheet.write_string(r, c, t),
                V::N(n) => sheet.write_number(r, c, n),
            }
            .map_err(xlsx_error)?;
        }
    }
    Ok(())
}

fn book(sheets: impl FnOnce(&mut Workbook) -> Result<()>) -> Result<Vec<u8>> {
    let mut wb = Workbook::new();
    sheets(&mut wb)?;
    wb.save_to_buffer().map_err(xlsx_error)
}

impl Db {
    /// The file-name part for `scope`: `all`, the agency's or employee's name, or a count.
    fn scope_slug(&self, scope: &Scope) -> Result<String> {
        Ok(match scope {
            Scope::All => "all".to_string(),
            Scope::Agencies(ids) if ids.len() == 1 => self
                .select::<Agency>("id = ?1", [ids[0]])?
                .pop()
                .map_or_else(|| "1-agency".into(), |a| slug(&a.name)),
            Scope::Agencies(ids) => format!("{}-agencies", ids.len()),
            Scope::Employees(ids) if ids.len() == 1 => self
                .select::<Employee>("id = ?1", [ids[0]])?
                .pop()
                .map_or_else(|| "1-employee".into(), |e| slug(&e.full_name)),
            Scope::Employees(ids) => format!("{}-employees", ids.len()),
        })
    }

    /// Employees in `scope` (active ones only when `active`), by name.
    fn scoped(&self, scope: &Scope, active: bool) -> Result<Vec<Employee>> {
        let mut found: Vec<Employee> = self
            .all::<Employee>()?
            .into_iter()
            .filter(|e| (!active || e.active) && scope.holds(e))
            .collect();
        found.sort_by(|a, b| a.full_name.cmp(&b.full_name).then(a.id.cmp(&b.id)));
        Ok(found)
    }

    fn agencies_by_id(&self) -> Result<HashMap<i64, Agency>> {
        Ok(self
            .all::<Agency>()?
            .into_iter()
            .map(|a| (a.id, a))
            .collect())
    }

    /// The employee master data, active and inactive, with the old export's columns.
    pub fn employee_export(&self, scope: &Scope) -> Result<Export> {
        let agencies = self.agencies_by_id()?;
        let rows = self
            .scoped(scope, false)?
            .into_iter()
            .map(|e| {
                let a = agencies.get(&e.agency_id);
                vec![
                    e.id.into(),
                    e.full_name.into(),
                    e.email.into(),
                    e.phone.into(),
                    a.map_or("", |a| &a.name).into(),
                    a.and_then(|a| a.agency_number.clone())
                        .unwrap_or_default()
                        .into(),
                    e.date_of_joining.to_string().into(),
                    if e.active { "Active" } else { "Inactive" }.into(),
                    e.employee_code.unwrap_or_default().into(),
                    e.department.unwrap_or_default().into(),
                    e.designation.unwrap_or_default().into(),
                    e.project_code.unwrap_or_default().into(),
                ]
            })
            .collect();
        let xlsx = book(|wb| list_sheet(wb, "Employee Master Data", &EMPLOYEE_COLUMNS, rows))?;
        Ok(Export {
            file_name: format!("employee_master_data_{}.xlsx", self.scope_slug(scope)?),
            xlsx,
        })
    }

    /// Active employees' paid-leave balances for `year` (the old columns plus Lapsed and the
    /// comp-off balance today), and a second sheet with their ledger rows for the year.
    pub fn leave_export(&self, year: i32, scope: &Scope) -> Result<Export> {
        let today = self.today();
        let (mut balances, mut ledger) = (Vec::new(), Vec::new());
        for e in self.scoped(scope, true)? {
            let b = self.leave_balance(e.id, year)?;
            balances.push(vec![
                e.id.into(),
                b.employee_name.clone().into(),
                b.agency_name.into(),
                b.date_of_joining.to_string().into(),
                b.accrued.into(),
                b.deducted.into(),
                b.adjustments.into(),
                b.carry_forward.into(),
                b.lapsed.into(),
                b.available.into(),
                self.comp_off_balance(e.id, today)?.into(),
            ]);
            for t in self.leave_ledger(e.id, year)? {
                ledger.push(vec![
                    e.id.into(),
                    b.employee_name.clone().into(),
                    t.date.to_string().into(),
                    t.kind.as_str().into(),
                    t.amount.into(),
                    t.remarks.unwrap_or_default().into(),
                    t.created_by.unwrap_or_default().into(),
                ]);
            }
        }
        let xlsx = book(|wb| {
            list_sheet(
                wb,
                &format!("Leave Balances {year}"),
                &LEAVE_COLUMNS,
                balances,
            )?;
            list_sheet(wb, &format!("Leave Ledger {year}"), &LEDGER_COLUMNS, ledger)
        })?;
        Ok(Export {
            file_name: format!("leave_report_{year}_{}.xlsx", self.scope_slug(scope)?),
            xlsx,
        })
    }

    /// Active employees' comp-off balances today, and every comp-off entry.
    pub fn comp_off_export(&self, scope: &Scope) -> Result<Export> {
        let today = self.today();
        let agencies = self.agencies_by_id()?;
        let (mut balances, mut history) = (Vec::new(), Vec::new());
        for e in self.scoped(scope, true)? {
            let agency = agencies.get(&e.agency_id).map_or("", |a| &a.name);
            balances.push(vec![
                e.id.into(),
                e.full_name.clone().into(),
                agency.into(),
                self.comp_off_balance(e.id, today)?.into(),
            ]);
            for t in self.comp_off_history(e.id)? {
                history.push(vec![
                    e.id.into(),
                    e.full_name.clone().into(),
                    t.date.to_string().into(),
                    t.kind.as_str().into(),
                    t.amount.into(),
                    t.remarks.unwrap_or_default().into(),
                    t.created_by.unwrap_or_default().into(),
                ]);
            }
        }
        let xlsx = book(|wb| {
            list_sheet(wb, "Comp-Off Balances", &COMP_OFF_COLUMNS, balances)?;
            list_sheet(wb, "Comp-Off History", &LEDGER_COLUMNS, history)
        })?;
        Ok(Export {
            file_name: format!("comp_off_{today}_{}.xlsx", self.scope_slug(scope)?),
            xlsx,
        })
    }

    /// Flags of the employees in `scope`, newest first, with the old export's columns. All
    /// keeps the flags of deleted employees too.
    pub fn flag_export(&self, scope: &Scope) -> Result<Export> {
        let agencies = self.agencies_by_id()?;
        let employees: HashMap<i64, Employee> = self
            .all::<Employee>()?
            .into_iter()
            .map(|e| (e.id, e))
            .collect();
        let rows = self
            .flags(None)?
            .into_iter()
            .filter_map(|l| {
                let e = employees.get(&l.flag.employee_id);
                if !matches!(scope, Scope::All) && !e.is_some_and(|e| scope.holds(e)) {
                    return None;
                }
                let f = l.flag;
                let agency = e.and_then(|e| agencies.get(&e.agency_id));
                Some(vec![
                    f.id.into(),
                    e.map_or("", |e| &e.full_name).into(),
                    agency.map_or("", |a| &a.name).into(),
                    f.date.to_string().into(),
                    f.reason.into(),
                    f.status.as_str().into(),
                    f.resolution_note.unwrap_or_default().into(),
                    f.resolved_by.unwrap_or_default().into(),
                    // The old export's `toISOString()` of the UTC created_at.
                    f.created_at
                        .0
                        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
                        .to_string()
                        .into(),
                ])
            })
            .collect();
        let xlsx = book(|wb| list_sheet(wb, "Attendance Flags", &FLAG_COLUMNS, rows))?;
        Ok(Export {
            file_name: format!("attendance_flags_{}.xlsx", self.scope_slug(scope)?),
            xlsx,
        })
    }
}

/// `backend/src/export/export.service.ts`'s columns and widths.
/// The payroll details (#69) come after them.
pub const EMPLOYEE_COLUMNS: [(&str, f64); 12] = [
    ("ID", 6.0),
    ("Full Name", 25.0),
    ("Email", 25.0),
    ("Phone", 15.0),
    ("Agency", 20.0),
    ("Agency Number", 15.0),
    ("Date of Joining", 15.0),
    ("Status", 10.0),
    ("Emp ID", 14.0),
    ("Department", 18.0),
    ("Designation", 18.0),
    ("Project Code", 14.0),
];

/// The old leave report's columns, with Lapsed (#24) before the balance and the comp-off
/// balance (#21) after it.
pub const LEAVE_COLUMNS: [(&str, f64); 11] = [
    ("ID", 6.0),
    ("Employee Name", 25.0),
    ("Agency", 20.0),
    ("Date of Joining", 15.0),
    ("Accrued", 10.0),
    ("Deducted", 10.0),
    ("Adjustments", 12.0),
    ("Carry Forward", 14.0),
    ("Lapsed", 10.0),
    ("Available Balance", 16.0),
    ("Comp-Off Balance", 16.0),
];

/// Ledger rows: the leave ledger's and the comp-off history's sheet.
pub const LEDGER_COLUMNS: [(&str, f64); 7] = [
    ("Employee ID", 11.0),
    ("Employee Name", 25.0),
    ("Date", 12.0),
    ("Type", 16.0),
    ("Days", 8.0),
    ("Remarks", 40.0),
    ("By", 12.0),
];

pub const COMP_OFF_COLUMNS: [(&str, f64); 4] = [
    ("ID", 6.0),
    ("Employee Name", 25.0),
    ("Agency", 20.0),
    ("Balance", 10.0),
];

pub const FLAG_COLUMNS: [(&str, f64); 9] = [
    ("ID", 6.0),
    ("Employee Name", 25.0),
    ("Agency", 20.0),
    ("Date", 12.0),
    ("Reason", 30.0),
    ("Status", 15.0),
    ("Resolution Note", 30.0),
    ("Resolved By", 15.0),
    ("Created At", 20.0),
];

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
