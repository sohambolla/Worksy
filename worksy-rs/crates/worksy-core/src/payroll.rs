//! The payroll attendance export (#69): the layout the third parties who pay the workers ask
//! for. A `Summary` sheet, then one sheet per employee: their details, the month's summary
//! from the monthly report, a code legend and one row per day.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Weekday};
use rust_xlsxwriter::{Color, Format, Workbook, Worksheet};

use crate::calendar::{DayKind, nth_in_month};
use crate::db::{Db, Result};
use crate::employee_import::xlsx_error;
use crate::export::Export;
use crate::models::{AttendanceStatus as S, Date, Employee};
use crate::report::{MonthReport, ReportDay, ReportRow, Scope};
use crate::{comp_off_days, paid_leave_days};

/// Column A of rows 1-8 on an employee's sheet.
pub const DETAIL_LABELS: [&str; 8] = [
    "Emp ID",
    "Name",
    "Agency",
    "Department",
    "Designation",
    "Project Code",
    "Weekly Off",
    "Month",
];

/// The summary columns, on row 11 of an employee's sheet and after the names on `Summary`.
/// Comp off has no column: it counts toward Total Payable and shows only in the day rows.
pub const SUMMARY_COLUMNS: [&str; 8] = [
    "Total Days",
    "Present",
    "Half Day",
    "WO",
    "Paid Leave",
    "Bank Holiday",
    "Absent",
    "Total Payable",
];

/// The `Summary` sheet's columns before [`SUMMARY_COLUMNS`].
pub const SUMMARY_NAMES: [&str; 3] = ["Emp ID", "Name", "Agency"];

/// Row 16 of an employee's sheet.
pub const DAY_COLUMNS: [&str; 6] = ["Date", "Status", "Code", "In Time", "Out Time", "Remark"];

/// The calendar's weekly-off rule, as row 7 writes it.
pub const WEEKLY_OFF_RULE: &str = "Sunday, 2nd Saturday, 4th Saturday";

/// Row 14's legend: theirs, then our extra codes.
pub const CODE_LEGEND: &str = "P=Present, A=Absent, HD=Half Day, WO=Weekly Off, \
    BH=Bank Holiday, PL=Paid Leave, HDPL=Half Day Paid Leave, CO=Comp Off, \
    HDCO=Half Day Comp Off";

/// The 0-based rows of an employee's sheet.
const SUMMARY_TITLE_ROW: u32 = 9;
const SUMMARY_HEADER_ROW: u32 = 10;
const LEGEND_ROW: u32 = 13;
const DAY_HEADER_ROW: u32 = 15;

/// A day row's fill across Date to Remark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fill {
    /// Worked or paid leave: light green.
    Paid,
    /// Weekly off: light yellow.
    Off,
    /// Bank holiday: light pink, with dark red Status and Code.
    Holiday,
    /// Absent, not marked, or leave past the balance: light red.
    Unpaid,
}

impl Fill {
    /// The row's format, and Status and Code's.
    fn formats(self) -> (Format, Format) {
        let rgb = match self {
            Fill::Paid => 0xE2EFDA,
            Fill::Off => 0xFFF2CC,
            Fill::Holiday => 0xFCE4EC,
            Fill::Unpaid => 0xF8CBAD,
        };
        let plain = Format::new().set_background_color(Color::RGB(rgb));
        let code = match self {
            Fill::Holiday => plain
                .clone()
                .set_bold()
                .set_font_color(Color::RGB(HOLIDAY_TEXT)),
            _ => plain.clone(),
        };
        (plain, code)
    }
}

const HOLIDAY_TEXT: u32 = 0x9C0006;

/// One day row: Status, Code, Remark and its fill. Blank status and code for days that count
/// toward nothing.
#[derive(Debug, Clone, PartialEq)]
struct DayLine {
    status: &'static str,
    code: &'static str,
    remark: String,
    fill: Option<Fill>,
}

/// A status's payroll word and code.
fn payroll_code(status: S) -> (&'static str, &'static str) {
    match status {
        S::Present | S::OnSite => ("PRESENT", "P"),
        S::HalfDay => ("HALF_DAY", "HD"),
        S::PaidLeave => ("PAID_LEAVE", "PL"),
        S::HalfDayPl => ("HALF_DAY_PAID_LEAVE", "HDPL"),
        S::HalfDayCo => ("HALF_DAY_COMP_OFF", "HDCO"),
        S::CompOff => ("COMP_OFF", "CO"),
        S::Holiday => ("BANK_HOLIDAY", "BH"),
        S::WeeklyOff => ("WO", "WO"),
        S::Absent => ("ABSENT", "A"),
    }
}

/// `Weekly Off (Sunday)`, `(2nd Saturday)` or `(4th Saturday)`; plain on any other day.
fn weekly_off_remark(date: Date) -> String {
    match (date.0.weekday(), nth_in_month(date)) {
        (Weekday::Sun, _) => "Weekly Off (Sunday)".into(),
        (Weekday::Sat, 2) => "Weekly Off (2nd Saturday)".into(),
        (Weekday::Sat, 4) => "Weekly Off (4th Saturday)".into(),
        _ => "Weekly Off".into(),
    }
}

fn day_line(date: Date, day: &ReportDay, calendar: &DayKind) -> DayLine {
    let blank = |remark: &str| DayLine {
        status: "",
        code: "",
        remark: remark.into(),
        fill: None,
    };
    let line = |(status, code), remark: String, fill| DayLine {
        status,
        code,
        remark,
        fill: Some(fill),
    };
    match day {
        ReportDay::Future => blank(""),
        ReportDay::NotEmployed => blank("Not employed"),
        ReportDay::Unmarked | ReportDay::Calendar(DayKind::Working) => {
            line(payroll_code(S::Absent), "Not marked".into(), Fill::Unpaid)
        }
        ReportDay::Calendar(DayKind::Holiday(name)) => {
            line(payroll_code(S::Holiday), name.clone(), Fill::Holiday)
        }
        ReportDay::Calendar(DayKind::WeeklyOff) => line(
            payroll_code(S::WeeklyOff),
            weekly_off_remark(date),
            Fill::Off,
        ),
        ReportDay::Record(r) => {
            // Leave past the balance; a half day's unworked half is not leave.
            let leave = paid_leave_days(r.status) + comp_off_days(r.status) > 0.0;
            let lop = if leave { r.loss_of_pay } else { 0.0 };
            let mut remark: Vec<String> = Vec::new();
            match (r.status, calendar) {
                (S::Holiday, DayKind::Holiday(name)) => remark.push(name.clone()),
                (S::WeeklyOff, _) => remark.push(weekly_off_remark(date)),
                (S::OnSite, _) => remark.push("On site".into()),
                _ => {}
            }
            if lop > 0.0 {
                remark.push(if lop == 1.0 {
                    "LOP".into()
                } else {
                    format!("{lop} LOP")
                });
            }
            remark.extend(r.remarks.iter().map(|s| s.trim().to_owned()));
            remark.retain(|s| !s.is_empty());
            let fill = match r.status {
                S::Holiday => Fill::Holiday,
                S::WeeklyOff => Fill::Off,
                S::Absent => Fill::Unpaid,
                _ if lop > 0.0 => Fill::Unpaid,
                _ => Fill::Paid,
            };
            line(payroll_code(r.status), remark.join("; "), fill)
        }
    }
}

/// Row 12: the 8 summary values, Total Payable last.
fn summary(r: &ReportRow) -> [f64; 8] {
    let c = &r.count;
    [
        r.total_days,
        c.present,
        c.half_day,
        c.weekly_off,
        c.paid_leave,
        c.holiday,
        c.absent,
        r.payable_days(),
    ]
}

/// A sheet name per employee name, in order: at most 31 characters, none of `[]:*?/\`, no
/// apostrophe at either end, and unique (any case) past `Summary`, with ` (2)`, ` (3)` ...
/// on repeats.
pub fn sheet_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut taken: HashSet<String> = ["summary", "history"].map(String::from).into();
    names
        .into_iter()
        .map(|name| {
            let clean: String = name
                .chars()
                .filter(|c| !"[]:*?/\\".contains(*c) && !c.is_control())
                .collect();
            let edge = |c: char| c == '\'' || c.is_whitespace();
            let clean = clean.trim_matches(edge);
            let base = if clean.is_empty() { "Employee" } else { clean };
            let fit = |suffix: &str| -> String {
                let room = 31usize.saturating_sub(suffix.chars().count());
                let head: String = base.chars().take(room).collect();
                format!("{}{suffix}", head.trim_end_matches(edge))
            };
            let mut n = 1;
            let mut name = fit("");
            while taken.contains(&name.to_lowercase()) {
                n += 1;
                name = fit(&format!(" ({n})"));
            }
            taken.insert(name.to_lowercase());
            name
        })
        .collect()
}

struct Styles {
    header: Format,
    bold: Format,
    one_decimal: Format,
}

impl Styles {
    fn new() -> Styles {
        Styles {
            header: Format::new()
                .set_bold()
                .set_font_color(Color::White)
                .set_background_color(Color::Black),
            bold: Format::new().set_bold(),
            one_decimal: Format::new().set_num_format("0.0"),
        }
    }
}

/// Writes `titles` as a header row at `row`.
fn header(sheet: &mut Worksheet, row: u32, titles: &[&str], f: &Format) -> Result<()> {
    for (c, t) in (0u16..).zip(titles) {
        sheet
            .write_string_with_format(row, c, *t, f)
            .map_err(xlsx_error)?;
    }
    Ok(())
}

/// The 8 summary values from `col` on `row`, Total Payable with one decimal.
fn summary_cells(
    sheet: &mut Worksheet,
    row: u32,
    col: u16,
    r: &ReportRow,
    st: &Styles,
) -> Result<()> {
    for (c, v) in (col..).zip(summary(r)) {
        if c == col + 7 {
            sheet.write_number_with_format(row, c, v, &st.one_decimal)
        } else {
            sheet.write_number(row, c, v)
        }
        .map_err(xlsx_error)?;
    }
    Ok(())
}

fn employee_sheet(
    wb: &mut Workbook,
    name: &str,
    report: &MonthReport,
    r: &ReportRow,
    e: Option<&Employee>,
    st: &Styles,
) -> Result<()> {
    let sheet = wb.add_worksheet().set_name(name).map_err(xlsx_error)?;
    let detail =
        |f: fn(&Employee) -> &Option<String>| e.and_then(|e| f(e).clone()).unwrap_or_default();
    let values = [
        detail(|e| &e.employee_code),
        r.name.clone(),
        r.agency_name.clone(),
        detail(|e| &e.department),
        detail(|e| &e.designation),
        detail(|e| &e.project_code),
        WEEKLY_OFF_RULE.into(),
        format!("{}-{:02}", report.year, report.month),
    ];
    for (row, (label, value)) in (0u32..).zip(DETAIL_LABELS.iter().zip(values)) {
        sheet.write_string(row, 0, *label).map_err(xlsx_error)?;
        if !value.is_empty() {
            sheet.write_string(row, 1, value).map_err(xlsx_error)?;
        }
    }
    sheet
        .write_string_with_format(SUMMARY_TITLE_ROW, 0, "Monthly Summary", &st.bold)
        .map_err(xlsx_error)?;
    header(sheet, SUMMARY_HEADER_ROW, &SUMMARY_COLUMNS, &st.header)?;
    summary_cells(sheet, SUMMARY_HEADER_ROW + 1, 0, r, st)?;
    sheet
        .write_string(LEGEND_ROW, 0, "Code Legend")
        .map_err(xlsx_error)?;
    sheet
        .write_string(LEGEND_ROW, 1, CODE_LEGEND)
        .map_err(xlsx_error)?;
    header(sheet, DAY_HEADER_ROW, &DAY_COLUMNS, &st.header)?;
    for (i, day) in r.days.iter().enumerate() {
        let row = DAY_HEADER_ROW + 1 + i as u32;
        let date = report.date(i);
        let l = day_line(date, day, &report.calendar[i]);
        let formats = l.fill.map(Fill::formats);
        let cells = [
            date.to_string(),
            l.status.into(),
            l.code.into(),
            String::new(),
            String::new(),
            l.remark,
        ];
        for (c, text) in (0u16..).zip(cells) {
            match &formats {
                Some((plain, code)) => {
                    let f = if c == 1 || c == 2 { code } else { plain };
                    if text.is_empty() {
                        sheet.write_blank(row, c, f)
                    } else {
                        sheet.write_string_with_format(row, c, text, f)
                    }
                }
                None if text.is_empty() => continue,
                None => sheet.write_string(row, c, text),
            }
            .map_err(xlsx_error)?;
        }
    }
    for (c, w) in (0u16..).zip([14.0, 22.0, 12.0, 10.0, 12.0, 34.0, 10.0, 14.0]) {
        sheet.set_column_width(c, w).map_err(xlsx_error)?;
    }
    sheet.set_portrait();
    sheet.set_print_fit_to_pages(1, 0);
    sheet
        .set_repeat_rows(0, DAY_HEADER_ROW)
        .map_err(xlsx_error)?;
    Ok(())
}

fn workbook(report: &MonthReport, employees: &HashMap<i64, Employee>) -> Result<Vec<u8>> {
    let st = Styles::new();
    let mut wb = Workbook::new();
    let code = |r: &ReportRow| {
        employees
            .get(&r.employee_id)
            .and_then(|e| e.employee_code.clone())
            .unwrap_or_default()
    };
    let sheet = wb.add_worksheet().set_name("Summary").map_err(xlsx_error)?;
    let titles: Vec<&str> = SUMMARY_NAMES
        .iter()
        .chain(&SUMMARY_COLUMNS)
        .copied()
        .collect();
    header(sheet, 0, &titles, &st.header)?;
    for (row, r) in (1u32..).zip(&report.rows) {
        for (c, text) in (0u16..).zip([code(r), r.name.clone(), r.agency_name.clone()]) {
            sheet.write_string(row, c, text).map_err(xlsx_error)?;
        }
        summary_cells(sheet, row, 3, r, &st)?;
    }
    for (c, w) in (0u16..).zip([14.0, 28.0, 22.0]) {
        sheet.set_column_width(c, w).map_err(xlsx_error)?;
    }
    for c in 3..3 + SUMMARY_COLUMNS.len() as u16 {
        sheet.set_column_width(c, 13).map_err(xlsx_error)?;
    }
    sheet.set_freeze_panes(1, 0).map_err(xlsx_error)?;

    let names = sheet_names(report.rows.iter().map(|r| r.name.as_str()));
    for (name, r) in names.iter().zip(&report.rows) {
        employee_sheet(&mut wb, name, report, r, employees.get(&r.employee_id), &st)?;
    }
    wb.save_to_buffer().map_err(xlsx_error)
}

impl Db {
    /// The monthly report for `month` of `year` and `scope` in the payroll layout, named
    /// `attendance_<yyyy-mm>_<scope>.xlsx`. The default attendance export.
    pub fn attendance_export(&self, year: i32, month: u32, scope: &Scope) -> Result<Export> {
        let report = self.monthly_report(year, month, scope)?;
        let employees: HashMap<i64, Employee> = self
            .all::<Employee>()?
            .into_iter()
            .map(|e| (e.id, e))
            .collect();
        Ok(Export {
            file_name: self.attendance_file_name(year, month, scope)?,
            xlsx: workbook(&report, &employees)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[test]
    fn weekly_off_remarks_name_the_rule() {
        assert_eq!(weekly_off_remark(date("2026-10-04")), "Weekly Off (Sunday)");
        assert_eq!(
            weekly_off_remark(date("2026-10-10")),
            "Weekly Off (2nd Saturday)"
        );
        assert_eq!(
            weekly_off_remark(date("2026-10-24")),
            "Weekly Off (4th Saturday)"
        );
        assert_eq!(weekly_off_remark(date("2026-10-07")), "Weekly Off");
    }

    #[test]
    fn sheet_names_are_valid_and_unique() {
        let long = "A Very Long Employee Name That Goes On And On";
        let got = sheet_names([
            "Ravi: Kumar [Sr]/*?\\",
            "Ravi Kumar Sr",
            "ravi kumar sr",
            long,
            long,
            "'Quoted'",
            "' 'Nested' '",
            "x ' ",
            "Summary",
            "[]",
        ]);
        assert_eq!(
            got,
            [
                "Ravi Kumar Sr",
                "Ravi Kumar Sr (2)",
                "ravi kumar sr (3)",
                "A Very Long Employee Name That ",
                "A Very Long Employee Name T (2)",
                "Quoted",
                "Nested",
                "x",
                "Summary (2)",
                "Employee",
            ]
            .map(|s| s.trim_end().to_string())
        );
        for n in &got {
            rust_xlsxwriter::utility::check_sheet_name(n).unwrap();
        }
    }
}
