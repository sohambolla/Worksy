//! The monthly report grid (#15): one row per employee, one column per day with the status
//! short code and colour from the day view, and the totals on the right. The date header row
//! and the name and agency columns stay put while the body scrolls. The numbers come from
//! core's `monthly_report`.

use chrono::{Datelike, NaiveDate};
use rune::TextStyle;
use rune::{Align, El, ScrollSpec, TextEdit, Tx, col, el, text};
use rune_kit::{Button, ButtonVariant, Cell, Kit, Select, TableState, TableStyle};
use worksy_core::models::{Agency, Date};
use worksy_core::{DayKind, ReportDay, ReportRow, Scope};

use crate::attendance::status_color;
use crate::keymap::{Cmd, Cursor};
use crate::leave::days;
use crate::ui::{Section, State, heading, muted};
use crate::widgets::{CELL_PAD, DataTable, DatePicker, Toast, date_picker, panel, search, tokens};

/// The filter option for every agency.
const ALL: &str = "All agencies";
/// The columns left of the days, frozen.
const FROZEN: usize = 2;
/// The widest the name and agency columns grow; longer text truncates and shows on hover.
const NAME_CAP: f32 = 240.0;

/// The totals columns, right of the days: id, title.
const TOTALS: [(&str, &str); 9] = [
    ("total", "Total"),
    ("present", "Present"),
    ("half-day", "Half day"),
    ("weekly-off", "Weekly off"),
    ("paid-leave", "Paid leave"),
    ("comp-off", "Comp off"),
    ("holiday", "Holiday"),
    ("absent", "Absent"),
    ("payable", "Payable"),
];

fn total(r: &ReportRow, id: &str) -> f64 {
    let c = &r.count;
    match id {
        "total" => r.total_days,
        "present" => c.present,
        "half-day" => c.half_day,
        "weekly-off" => c.weekly_off,
        "paid-leave" => c.paid_leave,
        "comp-off" => c.comp_off,
        "holiday" => c.holiday,
        "absent" => c.absent,
        _ => r.payable_days(),
    }
}

pub struct Page {
    pub year: i32,
    pub month: u32,
    /// What the calendar makes each day.
    pub calendar: Vec<DayKind>,
    /// The rows the agency filter and the `/` search keep.
    pub rows: Vec<ReportRow>,
    pub query: TextEdit,
    /// The agency filter; `None` is every agency.
    pub agency: Option<i64>,
    pub agencies: Vec<Agency>,
    /// The agency filter's drop-down is open.
    pub picker: bool,
    pub calendar_picker: DatePicker,
    /// Row = employee, column = day (0 is the 1st).
    pub cursor: Cursor,
    pub table: TableState,
}

impl Default for Page {
    fn default() -> Page {
        let today = worksy_core::today();
        Page {
            year: today.year(),
            month: today.0.month(),
            calendar: Vec::new(),
            rows: Vec::new(),
            query: TextEdit::default(),
            agency: None,
            agencies: Vec::new(),
            picker: false,
            calendar_picker: DatePicker::default(),
            cursor: Cursor::default(),
            table: TableState::default(),
        }
    }
}

impl Page {
    /// Something on the page takes the keys itself: the month picker or the agency drop-down.
    pub fn popup_open(&self) -> bool {
        self.picker || self.calendar_picker.open
    }

    fn first(&self) -> Date {
        Date(NaiveDate::from_ymd_opt(self.year, self.month, 1).expect("a real month"))
    }

    fn date(&self, day: usize) -> Date {
        Date(self.first().0 + chrono::TimeDelta::days(day as i64))
    }
}

impl State {
    /// Loads the month for the agency filter, then keeps the rows the search matches.
    pub fn load_month(&mut self) {
        let p = &self.monthly;
        let scope = p.agency.map_or(Scope::All, |a| Scope::Agencies(vec![a]));
        let loaded = self.db().agencies("").and_then(|a| {
            let r = self.db().monthly_report(p.year, p.month, &scope)?;
            Ok((a, r))
        });
        match loaded {
            Ok((agencies, report)) => {
                let p = &mut self.monthly;
                let query = p.query.text.trim().to_lowercase();
                p.agencies = agencies;
                p.calendar = report.calendar;
                p.rows = report
                    .rows
                    .into_iter()
                    .filter(|r| {
                        query.is_empty()
                            || r.name.to_lowercase().contains(&query)
                            || r.agency_name.to_lowercase().contains(&query)
                    })
                    .collect();
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    pub fn show_month(&mut self, year: i32, month: u32) {
        let p = &mut self.monthly;
        (p.year, p.month) = (year, month);
        p.calendar_picker.open = false;
        self.load_month();
    }

    fn step_month(&mut self, by: i32) {
        let p = &self.monthly;
        let m = p.year * 12 + p.month as i32 - 1 + by;
        self.show_month(m.div_euclid(12), m.rem_euclid(12) as u32 + 1);
    }

    pub fn filter_month(&mut self, agency: Option<i64>) {
        self.monthly.agency = agency;
        self.monthly.picker = false;
        self.load_month();
    }

    /// Opens day `day` (0 is the 1st) of row `i`'s employee in the day view, with its edit
    /// form.
    pub fn open_grid_day(&mut self, i: usize, day: usize) {
        let p = &mut self.monthly;
        let Some(r) = p.rows.get(i) else { return };
        let (id, name, date) = (r.employee_id, r.name.clone(), p.date(day));
        (p.cursor.row, p.cursor.col) = (i, day);
        self.go(Section::Attendance);
        self.show_day(date);
        self.open_attendance_form(id);
        if self.attendance.form != Some(id) {
            self.toast = Some(Toast::info(format!(
                "{name} has left: the day view lists active employees only"
            )));
        }
    }

    /// The grid's keys.
    pub fn monthly_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let p = &mut self.monthly;
        if p.cursor.step(cmd, p.rows.len(), p.calendar.len()) {
            if let Some(r) = p.cursor.pick(&p.rows) {
                let cell = format!("emp-{}/d{}", r.employee_id, p.cursor.col + 1);
                tx.scroll_into_view_in("monthly-table", cell);
            }
            return;
        }
        match cmd {
            Cmd::PrevMonth => self.step_month(-1),
            Cmd::NextMonth => self.step_month(1),
            Cmd::ThisMonth => {
                let today = worksy_core::today();
                self.show_month(today.year(), today.0.month());
            }
            Cmd::PickDate => {
                p.calendar_picker = DatePicker {
                    open: true,
                    month: (p.year, p.month),
                };
            }
            Cmd::Filter => tx.focus("monthly-search", true),
            Cmd::AgencyFilter => p.picker = true,
            Cmd::Export => self.open_attendance_export(),
            Cmd::Open => {
                let (row, col) = (
                    p.cursor.row.min(p.rows.len().saturating_sub(1)),
                    p.cursor.col,
                );
                self.open_grid_day(row, col);
                tx.focus("attendance-remarks", true);
            }
            _ => {}
        }
    }

    /// Esc: closes the month picker or the agency drop-down.
    pub fn monthly_escape(&mut self) {
        let p = &mut self.monthly;
        p.picker = false;
        p.calendar_picker.open = false;
    }
}

/// What a day cell shows: its code, colour and, for an unmarked working day, a highlight.
fn day_cell(s: &State, k: &Kit, i: usize, day: usize) -> Cell {
    let p = &s.monthly;
    let selected = p.cursor.row == i && p.cursor.col == day;
    let (code, color, fill) = match &p.rows[i].days[day] {
        // Not employed, or not happened yet: blank.
        ReportDay::NotEmployed | ReportDay::Future => ("", None, None),
        ReportDay::Record(r) => (
            r.status.short_code(),
            status_color(k, r.status, r.loss_of_pay),
            None,
        ),
        ReportDay::Calendar(DayKind::Holiday(_)) => (
            "HO",
            status_color(k, worksy_core::models::AttendanceStatus::Holiday, 0.0),
            None,
        ),
        ReportDay::Calendar(_) => (
            "WO",
            status_color(k, worksy_core::models::AttendanceStatus::WeeklyOff, 0.0),
            None,
        ),
        ReportDay::Unmarked => ("–", Some(k.c.danger.fg), Some(k.c.danger.bg)),
    };
    let t = tokens(k);
    let fill = if selected {
        Some(t.selected)
    } else {
        fill.or_else(|| column_fill(s, k, day))
    };
    // Pinned to the grid cell's edges, past its padding, so a column's shade has no gaps.
    let mut cell = el()
        .key("cell")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .child(
            text(code)
                .font(k.ty.body)
                .color(color.unwrap_or(k.c.text_base)),
        )
        .on_press(move |s: &mut State| s.open_grid_day(i, day));
    if let Some(f) = fill {
        cell = cell.fill(f);
    }
    Cell::el(cell)
}

/// The shade of day `day`'s whole column: today, or a weekly off or holiday.
fn column_fill(s: &State, k: &Kit, day: usize) -> Option<rune::Color> {
    let t = tokens(k);
    let p = &s.monthly;
    if p.date(day) == s.db().today() {
        Some(t.today)
    } else if matches!(p.calendar.get(day), Some(DayKind::Working) | None) {
        None
    } else {
        Some(t.off_day)
    }
}

/// `text`'s width in `font`, in points at 100%.
fn width(text: &str, font: TextStyle) -> f32 {
    rune::text::measure(text, &[], font, None).0
}

/// Day `day`'s header: the weekday's three letters above the date ("Thu" over "3").
pub fn day_title(date: Date) -> String {
    format!("{}\n{}", date.0.format("%a"), date.0.day())
}

/// A column wide enough for `widest` (its header and cells) plus the cell padding, rounded up
/// so a zoomed layout never cuts it by a fraction of a point.
fn fit(widest: f32) -> f32 {
    (widest + 2.0 * CELL_PAD + 2.0).ceil()
}

fn grid(s: &State, k: &Kit) -> El {
    let p = &s.monthly;
    let header = TableStyle::from_kit(k).header_font;
    let body = k.ty.body;
    let widest = |title: &str, cells: &mut dyn Iterator<Item = &str>| {
        cells
            .map(|c| width(c, body))
            .fold(width(title, header), f32::max)
    };
    // Each line of a day header, and the longest code (HDPL, HDCO).
    let day_w = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
        .map(|d| fit(widest(d, &mut ["30", "HDPL", "HDCO"].into_iter())))
        .into_iter()
        .fold(0.0, f32::max);
    let name_w = fit(widest("Name", &mut p.rows.iter().map(|r| r.name.as_str()))).min(NAME_CAP);
    let agency_w = fit(widest(
        "Agency",
        &mut p.rows.iter().map(|r| r.agency_name.as_str()),
    ))
    .min(NAME_CAP);
    let header_h = rune::text::measure("Wed\n30", &[], header, None).1 + 12.0;
    let mut table = DataTable::new(
        "monthly-table",
        (|s| &s.monthly.table, |s| &mut s.monthly.table),
        |s| s.monthly.rows.len(),
        |s, i| format!("emp-{}", s.monthly.rows[i].employee_id),
    )
    .frozen(FROZEN)
    .header_height(header_h)
    .column("name", "Name", name_w, Align::Start)
    .column("agency", "Agency", agency_w, Align::Start);
    for day in 0..p.calendar.len() {
        let title = day_title(p.date(day));
        table = table.column(&format!("d{}", day + 1), &title, day_w, Align::Center);
    }
    for (id, title) in TOTALS {
        let w = fit(widest(title, &mut ["000.5"].into_iter()));
        table = table.column(id, title, w, Align::End);
    }
    let kit = k.clone();
    table
        .cells(move |s, i, col| {
            let r = &s.monthly.rows[i];
            match col {
                "name" => Cell::text(&r.name),
                "agency" => Cell::text(&r.agency_name),
                c if c.starts_with('d') => match c[1..].parse::<usize>() {
                    Ok(day) => day_cell(s, &kit, i, day - 1),
                    Err(_) => Cell::text(""),
                },
                id => {
                    let cell = Cell::text(days(total(r, id))).mono();
                    match id {
                        "absent" if r.count.absent > 0.0 => cell.color(kit.c.danger.fg),
                        _ => cell,
                    }
                }
            }
        })
        .selection(p.cursor.row, |s, i| s.monthly.cursor.row = i)
        .empty(if p.query.text.trim().is_empty() {
            "No employees this month."
        } else {
            "No employees match the search."
        })
        .build(s, k)
}

/// Previous/next month, the month picker and This month.
fn month_bar(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.monthly;
    let ghost = |label: &str, key: &str, f: fn(&mut State)| {
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .on_press(f)
            .build(k)
            .key(key)
    };
    rune::row()
        .key("month-bar")
        .gap(8.0)
        .items_center()
        .child(ghost("‹ Previous month", "prev-month", |s| {
            s.step_month(-1)
        }))
        .child(date_picker(
            k,
            layer,
            "monthly-month",
            p.first(),
            p.calendar_picker,
            |s| &mut s.monthly.calendar_picker,
            |s, d| s.show_month(d.year(), d.0.month()),
        ))
        .child(ghost("Next month ›", "next-month", |s| s.step_month(1)))
        .child(ghost("This month", "this-month", |s| {
            let today = worksy_core::today();
            s.show_month(today.year(), today.0.month());
        }))
}

pub fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.monthly;
    let mut filters = vec![ALL];
    filters.extend(p.agencies.iter().map(|a| a.name.as_str()));
    let current = p
        .agency
        .and_then(|id| p.agencies.iter().find(|a| a.id == id))
        .map_or(ALL, |a| a.name.as_str());
    let filter = Select::new("monthly-agency-filter", &filters)
        .label("Filter by agency")
        .current(Some(current))
        .width(200.0)
        .open(p.picker)
        .on_toggle(|s: &mut State| s.monthly.picker = !s.monthly.picker)
        .on_close(|s: &mut State| s.monthly.picker = false)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            let id = s
                .monthly
                .agencies
                .iter()
                .find(|a| a.name == v)
                .map(|a| a.id);
            s.filter_month(id);
        })
        .build(k, layer);
    let export = crate::export::button(k, "monthly-export", |s| {
        crate::export::What::Attendance(s.monthly.year, s.monthly.month)
    });
    let tools = vec![
        search(
            k,
            "monthly-search",
            "Search name or agency",
            &p.query,
            |s| &mut s.monthly.query,
            State::load_month,
        ),
        filter,
        export,
    ];
    let unmarked: usize = p.rows.iter().map(ReportRow::unmarked).sum();
    let month = p.first().0.format("%B %Y");
    let title = match unmarked {
        0 => format!("{month}"),
        n => format!("{month} · {n} unmarked working day(s), counted absent"),
    };
    let page = col()
        .key("monthly")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Monthly report"))
        .child(month_bar(s, k, layer))
        .child(muted(
            k,
            "monthly-legend",
            "P present · OS on site · H half day · HDPL half day + paid leave · HDCO half day + comp off · \
             PL paid leave · CO comp off · WO weekly off · HO holiday · A absent · – not marked (absent). \
             Red leave is loss of pay. Payable = Total − Absent.",
        ))
        .child(panel(
            k,
            "monthly-panel",
            title,
            Some(p.rows.len()),
            tools,
            grid(s, k),
        ));
    col()
        .key("monthly-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(page)
}
