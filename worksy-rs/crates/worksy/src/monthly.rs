//! The monthly report grid (#15): one row per employee, one column per day with the status
//! short code and colour from the day view, and the totals on the right. The date header row
//! and the name and agency columns stay put while the body scrolls. The numbers come from
//! core's `monthly_report`.

use chrono::{Datelike, NaiveDate};
use rune::{Align, El, TextEdit, TextStyle, Tx, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, Cell, IconButton, IconButtonVariant, Kit, Placement, Popover, Select,
    TableState, TableStyle,
};
use worksy_core::models::{Agency, AttendanceStatus as S, Date};
use worksy_core::{DayKind, ReportDay, ReportRow, Scope};

use crate::attendance::status_tone;
use crate::keymap::{Cmd, Cursor};
use crate::leave::days;
use crate::theme::{self, LINE, Tokens, Tone, tokens};
use crate::ui::{Section, State, heading};
use crate::widgets::{
    Breakpoint, CELL_PAD, CHIP_RADIUS, DataTable, Panel, Toast, WEEKDAYS, chip, dialog_room, faces,
    fit, fit_width, highlight, key_hints, picker_button, popover_motion, search, slide, text_width,
};
use rune_kit::glyphs::{CHEVRON_LEFT, CHEVRON_RIGHT};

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
    pub month_picker: MonthPicker,
    /// Row = employee, column = day (0 is the 1st).
    pub cursor: Cursor,
    pub table: TableState,
}

/// The month picker (#80): open or not, and the month its grid highlights.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MonthPicker {
    pub open: bool,
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
}

impl MonthPicker {
    /// Open on `(year, month)`.
    fn on(year: i32, month: u32) -> MonthPicker {
        MonthPicker {
            open: true,
            year,
            month,
        }
    }

    /// Moves the highlight `by` months, across years.
    fn step(&mut self, by: i32) {
        (self.year, self.month) = add_months(self.year, self.month, by);
    }
}

fn add_months(year: i32, month: u32, by: i32) -> (i32, u32) {
    let m = year * 12 + month as i32 - 1 + by;
    (m.div_euclid(12), m.rem_euclid(12) as u32 + 1)
}

/// The month picker's grid: three months a row.
const PICKER_COLS: i32 = 3;
const PICKER_WIDTH: f32 = 264.0;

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
            month_picker: MonthPicker::default(),
            cursor: Cursor::default(),
            table: TableState::default(),
        }
    }
}

impl Page {
    /// Something on the page takes the keys itself: the month picker or the agency drop-down.
    pub fn popup_open(&self) -> bool {
        self.picker || self.month_picker.open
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
        p.month_picker.open = false;
        self.load_month();
    }

    /// The database's today's month: `t`, and coming back to the report (#107).
    pub fn show_this_month(&mut self) {
        let today = self.db().today();
        self.show_month(today.year(), today.0.month());
    }

    fn step_month(&mut self, by: i32) {
        let (year, month) = add_months(self.monthly.year, self.monthly.month, by);
        self.show_month(year, month);
    }

    /// The month picker's keys: the arrows move, H/L change the year, Enter shows the month.
    fn month_picker_key(&mut self, cmd: Cmd) {
        let m = &mut self.monthly.month_picker;
        match cmd {
            Cmd::Left => m.step(-1),
            Cmd::Right => m.step(1),
            Cmd::Up => m.step(-PICKER_COLS),
            Cmd::Down => m.step(PICKER_COLS),
            Cmd::PrevYear => m.year -= 1,
            Cmd::NextYear => m.year += 1,
            Cmd::Open => {
                let (year, month) = (m.year, m.month);
                self.show_month(year, month);
            }
            _ => {}
        }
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
        if self.monthly.month_picker.open {
            return self.month_picker_key(cmd);
        }
        let p = &mut self.monthly;
        let was = p.cursor.col;
        if p.cursor.step(cmd, p.rows.len(), p.calendar.len()) {
            let col = p.cursor.col;
            // Up, down or right the cell itself. Left, the day `lead` left of it, which rune
            // puts at the left edge under the frozen columns, so the cell clears them; near the
            // start, the Name: scrolled right back.
            let at = if col >= was {
                format!("d{}", col + 1)
            } else {
                match reveal_lead(self) {
                    lead if col >= lead => format!("d{}", col - lead + 1),
                    _ => "name".into(),
                }
            };
            let p = &self.monthly;
            if let Some(r) = p.cursor.pick(&p.rows) {
                let cell = format!("emp-{}/{at}", r.employee_id);
                tx.scroll_into_view_in("monthly-table", cell);
            }
            return;
        }
        match cmd {
            Cmd::PrevMonth => self.step_month(-1),
            Cmd::NextMonth => self.step_month(1),
            Cmd::ThisMonth => self.show_this_month(),
            Cmd::PickDate => p.month_picker = MonthPicker::on(p.year, p.month),
            Cmd::Filter => tx.focus("monthly-search", true),
            Cmd::AgencyFilter => p.picker = true,
            Cmd::Export => self.open_attendance_export(),
            Cmd::Open => {
                let (row, col) = (selected_row(p), p.cursor.col);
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
        p.month_picker.open = false;
    }
}

/// The selected row: the cursor's, kept on the grid.
fn selected_row(p: &Page) -> usize {
    p.cursor.row.min(p.rows.len().saturating_sub(1))
}

/// The Name in bold, so the selected row's reads first (#78).
fn bold(k: &Kit) -> TextStyle {
    TextStyle {
        weight: 700.0,
        ..k.ty.body
    }
}

/// What a day cell shows: its code as a status chip, over the column's shade. In the selected
/// day's column the crosshair's tint lies over the shade, and in the selected row's cell the
/// stronger tint with the accent border (#78); both slide to the next cell as the row's band
/// does, so the cell lands with the band. All of them opaque, mixed with what they cover:
/// renderers blend see-through colours differently, and contrast on them stays exact.
fn day_cell(s: &State, k: &Kit, t: &Tokens, i: usize, day: usize) -> Cell {
    let p = &s.monthly;
    let code = match &p.rows[i].days[day] {
        // Not employed, or not happened yet: blank.
        ReportDay::NotEmployed | ReportDay::Future => None,
        ReportDay::Record(r) => Some((r.status.short_code(), status_tone(r.status, r.loss_of_pay))),
        ReportDay::Calendar(DayKind::Holiday(_)) => Some((S::Holiday.short_code(), Tone::Holiday)),
        ReportDay::Calendar(_) => Some((S::WeeklyOff.short_code(), Tone::WeeklyOff)),
        ReportDay::Unmarked => Some(("–", Tone::Unmarked)),
    };
    // Pinned to the grid cell's edges, past its padding, so a column's shade has no gaps.
    let mut cell = el()
        .key("cell")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        // A click moves the crosshair; a double click opens the day, as Enter does (#78).
        .on_press(move |s: &mut State| (s.monthly.cursor.row, s.monthly.cursor.col) = (i, day))
        .on_double_press(move |s: &mut State, tx: &mut Tx| {
            s.open_grid_day(i, day);
            tx.focus("attendance-remarks", true);
        });
    let shade = column_fill(s, t, day);
    if let Some(f) = shade {
        cell = cell.fill(f);
    }
    // What the crosshair tints: the column's shade, else the row's stripe.
    let under = shade.unwrap_or(if i % 2 == 1 { t.stripe } else { t.row });
    let selected = i == selected_row(p);
    if selected && let Some(f) = shade {
        // Its shade covers the row's band, so it carries its own, as a frozen cell does.
        let id = format!("monthly-row-d{}", day + 1);
        cell = cell.child(slide(s, el().key("row-tint").fill(t.select(f)), &id));
    }
    if day == p.cursor.col && selected {
        let band = el()
            .key("cross")
            .fill(t.cross(under))
            .border(LINE, t.accent)
            .radius(CHIP_RADIUS);
        cell = cell.child(slide(s, band, "monthly-cross"));
    } else if day == p.cursor.col {
        // Each row's tint slides along its own row.
        let id = format!("monthly-column-{}", p.rows[i].employee_id);
        cell = cell.child(slide(s, el().key("column").fill(t.select(under)), &id));
    }
    if let Some((code, tone)) = code {
        cell = cell.child(chip(k, tone, code));
    }
    Cell::el(cell)
}

/// A frozen Name or Agency cell. rune-kit paints frozen cells opaque, over the row's
/// highlight, so the selected row's carry their own, which moves with the row's (#84), and
/// each carries its row's stripe (#78).
fn frozen_cell(s: &State, k: &Kit, tk: &Tokens, i: usize, col: &str, t: &str) -> Cell {
    let p = &s.monthly;
    let mut cell = rune::row()
        .key("frozen")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .px(CELL_PAD)
        .center_y()
        .fill(if i % 2 == 1 { tk.stripe } else { tk.row });
    let selected = selected_row(p) == i;
    if selected {
        let id = format!("monthly-table-selection-{col}");
        cell = cell.child(highlight(s, tk.selected, &id));
    }
    let font = if selected && col == "name" {
        bold(k)
    } else {
        k.ty.body
    };
    Cell::el(
        cell.child(
            rune::text(t)
                .font(font)
                .color(TableStyle::from_kit(k).text)
                .truncate()
                .shrink()
                .min_w(0.0)
                .help_when_truncated(t),
        ),
    )
}

/// The shade of day `day`'s whole column: today, or a weekly off or holiday.
fn column_fill(s: &State, t: &Tokens, day: usize) -> Option<rune::Color> {
    let p = &s.monthly;
    if p.date(day) == s.db().today() {
        Some(t.today)
    } else if matches!(p.calendar.get(day), Some(DayKind::Working) | None) {
        None
    } else {
        Some(t.off_day)
    }
}

/// Day `day`'s header: the weekday's three letters above the date ("Thu" over "3").
pub fn day_title(date: Date) -> String {
    format!("{}\n{}", date.0.format("%a"), date.0.day())
}

/// Day `day`'s header (#95, #114): its title, both lines centred in the column, over the
/// column's shade (today, a weekly off or a holiday) as its body has. Under the crosshair, the
/// column's tint as it lies on a plain row, opaque over any shade: mixed with the shade (or
/// the header's darker fill) instead, the text misses 4.5:1 in Latte, Frappé and Macchiato.
/// It slides along as the body's does. `h` is the header's height; shade and tint reach past
/// the cell's padding to its edges. Every day header is drawn here, so rune lays each out the
/// same from frame to frame and the tint slides in from the last one's place. Hidden from
/// accessibility as the default title is: the column header keeps its own label.
fn day_header(s: &State, k: &Kit, t: &Tokens, day: usize, h: f32) -> El {
    let p = &s.monthly;
    let mut head = col().key("day-head").w_full().h(h).center().a11y_hidden();
    let shade = column_fill(s, t, day);
    let tinted = day == p.cursor.col && !p.rows.is_empty();
    if shade.is_some() || tinted {
        let mut column = el()
            .key("head-column")
            .pin(Some(-CELL_PAD), Some(0.0), Some(-CELL_PAD), Some(0.0))
            .clip_soft(0.0)
            .paint_order(-1);
        if let Some(f) = shade {
            column = column.fill(f);
        }
        if tinted {
            let mut band = el()
                .key("head-tint")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(t.select(t.row));
            // As `slide`, without its `animated_changes`: the fill never changes, and with it
            // the tint fades in again after the page has, past the 200 ms motion budget.
            if !s.reduced_motion.get() {
                band = band
                    .matched("monthly-head-column")
                    .matched_in_place()
                    .matched_motion(theme::motion::slide());
            }
            column = column.child(band);
        }
        head = head.child(column);
    }
    // Wrapped, so each line centres on its own (unwrapped text aligns as one block); the
    // column fits its widest line, so nothing wraps further.
    head.child(
        text(day_title(p.date(day)))
            .key("title")
            .font(TableStyle::from_kit(k).header_font)
            .color(k.c.text_base)
            .wrap()
            .align(Align::Center)
            .w_full(),
    )
}

/// Each line of a day header, and the longest code (HDPL, HDCO): every day as wide.
fn day_widest() -> impl Iterator<Item = &'static str> {
    WEEKDAYS.into_iter().chain(["30", "HDPL", "HDCO"])
}

/// The Name and Agency columns' widths: as wide as their widest text, the Name in bold since
/// the selected one is (#78), and at most [`NAME_CAP`].
fn frozen_widths(p: &Page, k: &Kit) -> (f32, f32) {
    let header = TableStyle::from_kit(k).header_font;
    let widest = |title: &str, font: TextStyle, cells: &mut dyn Iterator<Item = &str>| {
        let w = cells
            .map(|c| text_width(c, font))
            .fold(text_width(title, header), f32::max);
        fit(w).min(NAME_CAP)
    };
    (
        widest("Name", bold(k), &mut p.rows.iter().map(|r| r.name.as_str())),
        widest(
            "Agency",
            k.ty.body,
            &mut p.rows.iter().map(|r| r.agency_name.as_str()),
        ),
    )
}

/// How many days left of the cursor's to scroll into view, so that stepping left its cell
/// lands clear of the frozen columns: rune reveals a cell at the viewport's left edge, under
/// them (#78).
fn reveal_lead(s: &State) -> usize {
    let (p, k) = (&s.monthly, theme::kit(s.settings.theme));
    let (name, agency) = frozen_widths(p, &k);
    let frozen = name
        + if s.breakpoint() == Breakpoint::Wide {
            agency
        } else {
            0.0
        };
    let faces = faces(&k);
    let day = (0..p.calendar.len())
        .map(|d| fit_width(faces, &day_title(p.date(d)), day_widest()))
        .fold(1.0, f32::max);
    (frozen / day).ceil() as usize
}

fn grid(s: &State, k: &Kit) -> El {
    let p = &s.monthly;
    let header = TableStyle::from_kit(k).header_font;
    let (name_w, agency_w) = frozen_widths(p, k);
    let header_h = rune::text::measure("Wed\n30", &[], header, None).1 + 12.0;
    let mut table = DataTable::new(
        "monthly-table",
        (|s| &s.monthly.table, |s| &mut s.monthly.table),
        |s| s.monthly.rows.len(),
        |s, i| format!("emp-{}", s.monthly.rows[i].employee_id),
    )
    .frozen(FROZEN)
    .header_height(header_h)
    .flex("name", "Name", name_w, Align::Start)
    .column("agency", "Agency", agency_w, Align::Start)
    .low();
    for day in 0..p.calendar.len() {
        let title = day_title(p.date(day));
        table = table.fit(
            &format!("d{}", day + 1),
            &title,
            day_widest(),
            Align::Center,
        );
    }
    for (id, title) in TOTALS {
        table = table.fit(id, title, ["000.5"], Align::End);
    }
    // Once a build: every cell reads them.
    let (kit, t) = (k.clone(), tokens(k));
    table
        .headers(move |s, col, k| {
            let day = col.strip_prefix('d')?.parse::<usize>().ok()?;
            Some(day_header(s, k, &t, day - 1, header_h))
        })
        .cells(move |s, i, col| {
            let r = &s.monthly.rows[i];
            match col {
                "name" => frozen_cell(s, &kit, &t, i, col, &r.name),
                "agency" => frozen_cell(s, &kit, &t, i, col, &r.agency_name),
                c if c.starts_with('d') => match c[1..].parse::<usize>() {
                    Ok(day) => day_cell(s, &kit, &t, i, day - 1),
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
        .fill()
        .build(s, k)
}

/// The month picker (#80): a button with a calendar icon, the month and a chevron, that opens
/// a month and year grid. ‹ › page the years; picking a month shows it.
fn month_picker(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.monthly;
    let m = p.month_picker;
    let (year, month) = (p.year, p.month);
    let label = p.first().0.format("%B %Y").to_string();
    let trigger = picker_button(k, label)
        .help("Pick a month  D")
        .on_press(move |s: &mut State| {
            let p = &mut s.monthly.month_picker;
            *p = if p.open {
                MonthPicker::default()
            } else {
                MonthPicker::on(year, month)
            };
        })
        .build(k)
        .key("monthly-month-button");
    let mut popover = Popover::new("monthly-month")
        .label("Pick a month")
        .trigger(trigger)
        .placement(Placement::BottomStart)
        .open(m.open)
        .on_close(|s: &mut State| s.monthly.month_picker.open = false);
    if m.open {
        let year_button = |glyph, key: &str, label: &str, by: i32| {
            IconButton::new(glyph)
                .variant(IconButtonVariant::Ghost)
                .label(label)
                .on_press(move |s: &mut State| s.monthly.month_picker.year += by)
                .build(k)
                .key(key)
        };
        let mut grid = col().key("months").gap(4.0);
        for r in 0..4 {
            let mut line = row().key(format!("months-{r}")).gap(4.0);
            for c in 1..=PICKER_COLS as u32 {
                let n = r * PICKER_COLS as u32 + c;
                let name = chrono::Month::try_from(n as u8).map_or("", |m| m.name());
                let variant = if (m.year, n) == (year, month) {
                    ButtonVariant::Contrast
                } else if n == m.month {
                    ButtonVariant::Neutral
                } else {
                    ButtonVariant::Ghost
                };
                let at = m.year;
                line = line.child(
                    Button::new(&name[..3])
                        .variant(variant)
                        .help(format!("{name} {at}"))
                        .on_press(move |s: &mut State| s.show_month(at, n))
                        .build(k)
                        .key(format!("month-{n}"))
                        .w(0.0)
                        .grow(1.0),
                );
            }
            grid = grid.child(line);
        }
        popover = popover.child(
            col()
                .key("month-picker")
                .w(PICKER_WIDTH)
                .gap(8.0)
                .child(
                    row()
                        .key("year-bar")
                        .w_full()
                        .items_center()
                        .child(year_button(&CHEVRON_LEFT, "prev-year", "Previous year", -1))
                        .child(
                            row().grow(1.0).justify_center().child(
                                text(m.year.to_string())
                                    .key("picker-year")
                                    .font(k.ty.ui_medium)
                                    .color(k.c.text_base),
                            ),
                        )
                        .child(year_button(&CHEVRON_RIGHT, "next-year", "Next year", 1)),
                )
                .child(grid)
                .child(key_hints(
                    k,
                    "month-picker-hints",
                    crate::keymap::MONTH_PICKER_HINTS,
                    dialog_room(s, PICKER_WIDTH + 64.0).min(PICKER_WIDTH),
                )),
        );
    }
    let at = layer.len();
    let built = popover.build(k, layer);
    popover_motion(s, layer, at);
    built
}

/// Previous/next month as icon buttons round the month picker.
fn month_bar(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let step = |glyph, key: &str, label: &str, by: i32| {
        IconButton::new(glyph)
            .label(label)
            .on_press(move |s: &mut State| s.step_month(by))
            .build(k)
            .key(key)
    };
    rune::row()
        .key("month-bar")
        .gap(8.0)
        .items_center()
        .child(step(
            &CHEVRON_LEFT,
            "prev-month",
            "Previous month  Shift+H",
            -1,
        ))
        .child(month_picker(s, k, layer))
        .child(step(&CHEVRON_RIGHT, "next-month", "Next month  Shift+L", 1))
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
    let centre = vec![
        search(
            k,
            "monthly-search",
            "Search name or agency",
            &p.query,
            |s| &mut s.monthly.query,
            State::load_month,
        ),
        filter,
    ];
    let unmarked: usize = p.rows.iter().map(ReportRow::unmarked).sum();
    let mut panel = Panel::new("monthly-panel")
        .count(p.rows.len())
        .centre(centre)
        .actions(vec![crate::widgets::legend(s, k, layer)])
        .footer(vec![export], Vec::new());
    // The legend (? button) explains that unmarked days count as absent.
    match unmarked {
        0 => {}
        1 => panel = panel.note("1 unmarked day"),
        n => panel = panel.note(format!("{n} unmarked days")),
    }
    let page = col()
        .key("monthly")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Monthly report"))
        .child(month_bar(s, k, layer))
        .child(panel.build(k, grid(s, k)));
    crate::widgets::screen(s, "monthly-scroll", page)
}
