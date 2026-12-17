//! Exports (#20, #21): the scope picker (all, agencies, employees or one employee) and the one
//! export dialog, for the monthly grid's attendance and the employee, leave, comp-off and flag
//! lists. The workbook and its file name come from core; the native save dialog picks where it
//! goes. The Exports page (#55) starts any of them from one place.

use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate};

use rune::{Align, El, FileDialogOptions, FileDialogResult, TextEdit, Tx, col, text};
use rune_kit::{
    Button, Cell, Checkbox, Kit, SegmentedControl, Select, SelectAppearance, TableState,
};
use worksy_core::{Export, ReportRow, Scope};

use crate::keymap::{Cmd, Cursor, EXPORT_HINTS, PERIOD_HINTS};
use crate::ui::{State, heading, muted};
use crate::widgets::{DataTable, FormModal, Panel, Toast, dialog_room, search};

/// Whose rows an export has.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    #[default]
    All,
    Agencies,
    Employees,
    Individual,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::All, Kind::Agencies, Kind::Employees, Kind::Individual];

    fn label(self) -> &'static str {
        match self {
            Kind::All => "All employees",
            Kind::Agencies => "Agencies",
            Kind::Employees => "Employees",
            Kind::Individual => "One employee",
        }
    }
}

/// The attendance export's layout (#69).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// The third parties' payroll layout: a Summary sheet, then a sheet per employee.
    #[default]
    Payroll,
    /// The monthly grid, one row per employee (#20).
    Grid,
}

impl Layout {
    pub const ALL: [Layout; 2] = [Layout::Payroll, Layout::Grid];

    fn label(self) -> &'static str {
        match self {
            Layout::Payroll => "Payroll",
            Layout::Grid => "Grid (internal)",
        }
    }

    fn next(self) -> Layout {
        match self {
            Layout::Payroll => Layout::Grid,
            Layout::Grid => Layout::Payroll,
        }
    }
}

/// An agency or employee to pick: its id, name and a detail (an employee's agency).
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub id: i64,
    pub name: String,
    pub detail: String,
}

/// The scope picker's state. The caller fills `agencies` and `employees`.
#[derive(Default)]
pub struct ScopePicker {
    pub kind: Kind,
    pub agencies: Vec<Choice>,
    pub employees: Vec<Choice>,
    /// The picked agency or employee ids, for the current kind.
    pub chosen: BTreeSet<i64>,
    pub query: TextEdit,
    pub cursor: Cursor,
    pub table: TableState,
}

impl ScopePicker {
    /// The choices the kind lists and the search keeps.
    pub fn rows(&self) -> Vec<&Choice> {
        let list = match self.kind {
            Kind::All => return Vec::new(),
            Kind::Agencies => &self.agencies,
            Kind::Employees | Kind::Individual => &self.employees,
        };
        let q = self.query.text.trim().to_lowercase();
        list.iter()
            .filter(|c| {
                q.is_empty()
                    || c.name.to_lowercase().contains(&q)
                    || c.detail.to_lowercase().contains(&q)
            })
            .collect()
    }

    /// The scope picked, or `None` while nothing is.
    pub fn scope(&self) -> Option<Scope> {
        let ids: Vec<i64> = self.chosen.iter().copied().collect();
        match self.kind {
            Kind::All => Some(Scope::All),
            _ if ids.is_empty() => None,
            Kind::Agencies => Some(Scope::Agencies(ids)),
            Kind::Employees | Kind::Individual => Some(Scope::Employees(ids)),
        }
    }

    pub fn set_kind(&mut self, kind: Kind) {
        if kind != self.kind {
            self.kind = kind;
            self.chosen.clear();
            self.cursor = Cursor::default();
        }
    }

    /// Picks or unpicks `id`. One employee keeps only the last pick.
    pub fn toggle(&mut self, id: i64) {
        if !self.chosen.remove(&id) {
            if self.kind == Kind::Individual {
                self.chosen.clear();
            }
            self.chosen.insert(id);
        }
    }
}

/// A month as "December 2026".
fn month_name(year: i32, month: u32) -> String {
    NaiveDate::from_ymd_opt(year, month, 1)
        .map_or_else(String::new, |d| d.format("%B %Y").to_string())
}

/// What an export writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// The monthly report of (year, month).
    Attendance(i32, u32),
    Employees,
    /// Leave balances and ledger of a year.
    Leave(i32),
    CompOff,
    Flags,
}

impl What {
    /// The dialog's title and description.
    fn text(self) -> (String, &'static str) {
        match self {
            What::Attendance(year, month) => (
                format!("Export attendance · {}", month_name(year, month)),
                "Payroll: a Summary sheet, then one sheet per employee with their details, \
                 the month's summary and a row per day. Grid (internal): one row per employee \
                 with the day codes. The file name has the month and the scope.",
            ),
            What::Employees => (
                "Export employees".into(),
                "The employee master data, inactive employees included. The file name has the \
                 scope.",
            ),
            What::Leave(year) => (
                format!("Export leave · {year}"),
                "Paid-leave balances with Lapsed and the comp-off balance, and the year's \
                 ledger on a second sheet.",
            ),
            What::CompOff => (
                "Export comp off".into(),
                "Comp-off balances today, and every credit, adjustment and day taken on a \
                 second sheet.",
            ),
            What::Flags => (
                "Export flags".into(),
                "Every attendance flag of the picked employees, newest first.",
            ),
        }
    }
}

/// The export dialog.
#[derive(Default)]
pub struct Page {
    /// What is being exported; `None` while the dialog is closed.
    pub what: Option<What>,
    pub picker: ScopePicker,
    /// The attendance export's layout.
    pub layout: Layout,
    /// Unmarked working days in the picked scope, counted Absent.
    pub unmarked: usize,
    pub error: Option<String>,
    /// Built, waiting for the save dialog.
    pub ready: Option<Export>,
}

impl State {
    /// Opens the attendance export for the monthly grid's month, every employee picked.
    pub fn open_attendance_export(&mut self) {
        self.open_export(What::Attendance(self.monthly.year, self.monthly.month));
    }

    /// Opens the export dialog for `what`, every employee picked.
    pub fn open_export(&mut self, what: What) {
        let loaded = self.db().agencies("").and_then(|a| {
            let rows: Vec<(i64, String, String)> = match what {
                // Whoever the month's report has.
                What::Attendance(year, month) => self
                    .db()
                    .monthly_report(year, month, &Scope::All)?
                    .rows
                    .into_iter()
                    .map(|r| (r.employee_id, r.name, r.agency_name))
                    .collect(),
                _ => self
                    .db()
                    .employees("", None)?
                    .into_iter()
                    .map(|l| (l.employee.id, l.employee.full_name, l.agency_name))
                    .collect(),
            };
            Ok((a, rows))
        });
        let (agencies, rows) = match loaded {
            Ok(x) => x,
            Err(e) => return self.toast = Some(Toast::error(e.to_string())),
        };
        self.export = Page {
            what: Some(what),
            picker: ScopePicker {
                agencies: agencies
                    .into_iter()
                    .map(|a| Choice {
                        id: a.id,
                        name: a.name,
                        detail: String::new(),
                    })
                    .collect(),
                employees: rows
                    .into_iter()
                    .map(|(id, name, detail)| Choice { id, name, detail })
                    .collect(),
                table: TableState::new().key("export-scope"),
                ..ScopePicker::default()
            },
            ..Page::default()
        };
        self.count_unmarked();
    }

    pub fn close_export(&mut self) {
        self.export = Page::default();
    }

    /// Counts the unmarked working days the picked scope would export.
    fn count_unmarked(&mut self) {
        let p = &self.export;
        let (Some(What::Attendance(year, month)), Some(scope)) = (p.what, p.picker.scope()) else {
            self.export.unmarked = 0;
            return;
        };
        match self.db().monthly_report(year, month, &scope) {
            Ok(r) => self.export.unmarked = r.rows.iter().map(ReportRow::unmarked).sum(),
            Err(e) => self.export.error = Some(e.to_string()),
        }
    }

    fn set_export_kind(&mut self, kind: Kind) {
        self.export.picker.set_kind(kind);
        self.export.error = None;
        self.count_unmarked();
    }

    /// Only the attendance export has layouts.
    fn set_export_layout(&mut self, layout: Layout) {
        if matches!(self.export.what, Some(What::Attendance(..))) {
            self.export.layout = layout;
        }
    }

    fn toggle_export(&mut self, id: i64) {
        self.export.picker.toggle(id);
        self.export.error = None;
        self.count_unmarked();
    }

    /// Builds the workbook for the picked scope and asks where to save it.
    pub fn start_export(&mut self, tx: &mut Tx) {
        let Some(what) = self.export.what else {
            return;
        };
        let Some(scope) = self.export.picker.scope() else {
            self.export.error = Some(match self.export.picker.kind {
                Kind::Agencies => "Pick at least one agency.".into(),
                _ => "Pick at least one employee.".into(),
            });
            return;
        };
        let db = self.db();
        let built = match what {
            What::Attendance(year, month) => match self.export.layout {
                Layout::Payroll => db.attendance_export(year, month, &scope),
                Layout::Grid => db.attendance_grid_export(year, month, &scope),
            },
            What::Employees => db.employee_export(&scope),
            What::Leave(year) => db.leave_export(year, &scope),
            What::CompOff => db.comp_off_export(&scope),
            What::Flags => db.flag_export(&scope),
        };
        match built {
            Ok(e) => {
                let options = FileDialogOptions {
                    title: "Save the export".into(),
                    file_name: Some(e.file_name.clone()),
                    ..Default::default()
                };
                self.export.ready = Some(e);
                tx.save_file(
                    options.filter("Excel workbook", &["xlsx"]),
                    |s: &mut State, picked, _: &mut Tx| s.save_export(picked),
                );
            }
            Err(e) => self.export.error = Some(e.to_string()),
        }
    }

    /// Writes the built workbook where the save dialog says, then closes the dialog.
    fn save_export(&mut self, picked: FileDialogResult) {
        let path = match picked {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(e) => return self.toast = Some(Toast::error(e.to_string())),
        };
        let Some(e) = self.export.ready.take() else {
            return;
        };
        match worksy_core::write_atomic(&path, &e.xlsx) {
            Ok(()) => {
                self.toast = Some(Toast::info(format!("Exported to {}", path.display())));
                self.close_export();
            }
            Err(err) => self.export.error = Some(format!("Cannot write {}: {err}", path.display())),
        }
    }

    /// The dialog's keys: move, pick, next scope, search, export.
    pub fn export_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let p = &mut self.export.picker;
        let n = p.rows().len();
        if p.cursor.step(cmd, n, 1) {
            if let Some(c) = p.cursor.pick(&p.rows()) {
                tx.scroll_into_view_in("export-table", format!("scope-{}", c.id));
            }
            return;
        }
        match cmd {
            Cmd::Toggle => {
                if let Some(id) = p.cursor.pick(&p.rows()).map(|c| c.id) {
                    self.toggle_export(id);
                }
            }
            Cmd::NextFilter => {
                let i = Kind::ALL.iter().position(|&k| k == p.kind).unwrap_or(0);
                self.set_export_kind(Kind::ALL[(i + 1) % Kind::ALL.len()]);
            }
            Cmd::Filter if p.kind != Kind::All => tx.focus("export-search", true),
            Cmd::NextFormat => self.set_export_layout(self.export.layout.next()),
            _ => {}
        }
    }
}

fn rows(s: &State) -> Vec<&Choice> {
    s.export.picker.rows()
}

/// The scope picker: the kind, then the agencies or employees to tick.
fn picker(s: &State, k: &Kit) -> El {
    let p = &s.export.picker;
    let labels = Kind::ALL.map(Kind::label);
    let at = Kind::ALL.iter().position(|&x| x == p.kind);
    let kinds = SegmentedControl::new(&labels, at)
        .label("Export")
        .fit()
        .on_pick(|s: &mut State, i: usize, _: &mut Tx| s.set_export_kind(Kind::ALL[i]))
        .build(k)
        .key("export-kind");
    let mut out = col().key("export-scope").w_full().gap(12.0).child(kinds);
    if p.kind == Kind::All {
        return out;
    }
    let agencies = p.kind == Kind::Agencies;
    let mut table = DataTable::new(
        "export-table",
        (|s| &s.export.picker.table, |s| &mut s.export.picker.table),
        |s| rows(s).len(),
        |s, i| format!("scope-{}", rows(s)[i].id),
    )
    .column("pick", "", 44.0, Align::Center)
    .column(
        "name",
        if agencies { "Agency" } else { "Name" },
        0.0,
        Align::Start,
    );
    if !agencies {
        table = table.column("detail", "Agency", 160.0, Align::Start);
    }
    let kit = k.clone();
    let table = table
        .cells(move |s, i, col| {
            let c = rows(s)[i];
            match col {
                "pick" => {
                    let id = c.id;
                    Cell::el(
                        Checkbox::new(s.export.picker.chosen.contains(&id))
                            .label(c.name.clone())
                            .hide_label()
                            .on_toggle(move |s: &mut State| s.toggle_export(id))
                            .build(&kit)
                            .key("pick"),
                    )
                }
                "name" => Cell::text(&c.name),
                _ => Cell::text(&c.detail),
            }
        })
        .selection(p.cursor.row, |s, i| s.export.picker.cursor.row = i)
        .empty(if agencies {
            "No agencies match."
        } else {
            "No employees match."
        })
        .build(s, k);
    let search = search(
        k,
        "export-search",
        if agencies {
            "Search agencies"
        } else {
            "Search name or agency"
        },
        &p.query,
        |s| &mut s.export.picker.query,
        |s| s.export.picker.cursor = Cursor::default(),
    );
    out = out.child(
        Panel::new("export-panel")
            .title(format!("{} picked", p.chosen.len()))
            .count(rows(s).len())
            .centre(vec![search])
            .build(k, table),
    );
    out
}

/// A screen's Export… button (the same as its `x`), keyed `key`.
pub fn button(k: &Kit, key: &str, what: fn(&State) -> What) -> El {
    Button::new("Export…")
        .on_press(move |s: &mut State| s.open_export(what(s)))
        .build(k)
        .key(key)
}

const EXPORT_W: f32 = 640.0;

/// The export dialog: the scope, a warning about unmarked days, then Export.
pub fn dialog(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let p = &s.export;
    let Some(what) = p.what else {
        return;
    };
    let (title, description) = what.text();
    let danger = k.c.danger.fg;
    let line = |key: &str, msg: String| {
        text(msg)
            .key(key)
            .role("alert")
            .font(k.ty.body)
            .color(danger)
            .wrap()
            .w_full()
    };
    let mut body = col().key("export-body").w_full().gap(12.0);
    if let What::Attendance(..) = what {
        let labels = Layout::ALL.map(Layout::label);
        let at = Layout::ALL.iter().position(|&l| l == p.layout);
        body = body.child(
            SegmentedControl::new(&labels, at)
                .label("Format")
                .fit()
                .on_pick(|s: &mut State, i: usize, _: &mut Tx| s.set_export_layout(Layout::ALL[i]))
                .build(k)
                .key("export-layout"),
        );
    }
    body = body.child(picker(s, k));
    if p.unmarked > 0 {
        body = body.child(line(
            "export-unmarked",
            format!(
                "{} unmarked working day(s) in this export are counted Absent. Mark them in \
                 the day view first, or export anyway.",
                p.unmarked
            ),
        ));
    }
    if let Some(e) = &p.error {
        body = body.child(line("export-error", e.clone()));
    }
    let confirm = if p.unmarked > 0 {
        "Export anyway…"
    } else {
        "Export…"
    };
    FormModal::new("export", title, State::close_export)
        .note(description)
        .width(EXPORT_W)
        .split()
        .child(body)
        .save(confirm, State::start_export)
        .hints(EXPORT_HINTS)
        .build(s, k, layer);
}

/// The Exports page (#55): one row per export. Attendance and leave ask for their month or
/// year, then every export goes through the same dialog as the screens' Export… buttons.
#[derive(Default)]
pub struct Hub {
    pub cursor: Cursor,
    pub table: TableState,
    /// The attendance or leave export waiting for its month or year.
    pub ask: Option<What>,
    /// The month or year list is open.
    pub picking: bool,
}

/// The page's rows, in order: the name and a one-line description.
const ITEMS: [(&str, &str); 5] = [
    (
        "Attendance (monthly)",
        "One month's attendance and pay totals (payroll or grid).",
    ),
    (
        "Employees",
        "The employee master data, inactive employees included.",
    ),
    (
        "Leave balances and ledger",
        "One year's paid-leave and comp-off balances, and its ledger.",
    ),
    (
        "Comp offs",
        "Comp-off balances today, and every credit, adjustment and day taken.",
    ),
    ("Flags", "Every attendance flag, newest first."),
];

impl State {
    /// Row `i`'s export: attendance starts at the monthly grid's month, leave at the leave
    /// page's year.
    fn hub_item(&self, i: usize) -> What {
        [
            What::Attendance(self.monthly.year, self.monthly.month),
            What::Employees,
            What::Leave(self.leave.year),
            What::CompOff,
            What::Flags,
        ][i]
    }

    /// Starts row `i`'s export, asking for the month or year first where it has one.
    pub fn pick_export(&mut self, i: usize) {
        match self.hub_item(i) {
            w @ (What::Attendance(..) | What::Leave(_)) => self.exports.ask = Some(w),
            w => self.open_export(w),
        }
    }

    /// Moves the asked month (attendance) or year (leave) by `by`.
    fn step_period(&mut self, by: i32) {
        self.exports.ask = match self.exports.ask {
            Some(What::Attendance(year, month)) => {
                let m = year * 12 + month as i32 - 1 + by;
                Some(What::Attendance(
                    m.div_euclid(12),
                    m.rem_euclid(12) as u32 + 1,
                ))
            }
            Some(What::Leave(year)) => Some(What::Leave(year + by)),
            other => other,
        };
    }

    pub fn close_period(&mut self) {
        self.exports.ask = None;
        self.exports.picking = false;
    }

    /// From the month or year on to the scope picker.
    pub fn continue_export(&mut self) {
        if let Some(what) = self.exports.ask.take() {
            self.open_export(what);
        }
    }

    /// The month or year step's keys.
    pub fn period_key(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::PrevMonth => self.step_period(-1),
            Cmd::NextMonth => self.step_period(1),
            _ => {}
        }
    }

    /// The page's keys: move, then Enter or x exports the selected row.
    pub fn exports_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let moved = self.exports.cursor.step(cmd, ITEMS.len(), 1);
        let row = self.exports.cursor.row;
        if moved {
            tx.scroll_into_view_in("exports-table", format!("export-{row}"));
        } else if matches!(cmd, Cmd::Open | Cmd::Export) {
            self.pick_export(row);
        }
    }
}

pub fn page(s: &State, k: &Kit) -> El {
    let table = DataTable::new(
        "exports-table",
        (|s| &s.exports.table, |s| &mut s.exports.table),
        |_| ITEMS.len(),
        |_, i| format!("export-{i}"),
    )
    .fit("name", "Export", ITEMS.iter().map(|i| i.0), Align::Start)
    .column("about", "What it has", 0.0, Align::Start)
    .cells(|_, i, col| {
        Cell::text(if col == "name" {
            ITEMS[i].0
        } else {
            ITEMS[i].1
        })
    })
    // The page's one action: the toolbar's bordered Export… (#106), not a ghost row button.
    .actions(110.0, |_, i, k| {
        vec![
            Button::new("Export…")
                .on_press(move |s: &mut State| s.pick_export(i))
                .build(k)
                .key("export"),
        ]
    })
    .selection(s.exports.cursor.row, |s, i| s.exports.cursor.row = i)
    .build(s, k);
    let page = col()
        .key("exports")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Exports"))
        .child(muted(
            k,
            "exports-note",
            "Each export saves the same workbook as Export… on its screen. Pick everyone, \
             agencies, employees or one employee next.",
        ))
        .child(
            Panel::new("exports-panel")
                .count(ITEMS.len())
                .build(k, table),
        );
    crate::widgets::screen(s, "exports-scroll", page)
}

/// The months or years the period list offers (#81), newest first: 24 months or 5 years up to
/// `today`'s, stretched to reach `picked` when that is outside them.
fn periods(picked: What, today: (i32, u32)) -> Vec<What> {
    match picked {
        What::Attendance(year, month) => {
            let at = |y: i32, m: u32| y * 12 + m as i32 - 1;
            let picked = at(year, month);
            let newest = at(today.0, today.1).max(picked);
            (picked.min(newest - 23)..=newest)
                .rev()
                .map(|m| What::Attendance(m.div_euclid(12), m.rem_euclid(12) as u32 + 1))
                .collect()
        }
        What::Leave(year) => {
            let newest = today.0.max(year);
            (year.min(newest - 4)..=newest)
                .rev()
                .map(What::Leave)
                .collect()
        }
        _ => Vec::new(),
    }
}

/// A period as its list shows it.
fn period_label(what: What) -> String {
    match what {
        What::Attendance(year, month) => month_name(year, month),
        What::Leave(year) => year.to_string(),
        _ => String::new(),
    }
}

const PERIOD_W: f32 = 480.0;

/// The month (attendance) or year (leave) step before the scope picker.
pub fn period_dialog(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(what) = s.exports.ask else {
        return;
    };
    let unit = match what {
        What::Attendance(..) => "month",
        _ => "year",
    };
    let today = s.db().today().0;
    let periods = periods(what, (today.year(), today.month()));
    let labels: Vec<String> = periods.iter().map(|&p| period_label(p)).collect();
    let label = format!("Export {unit}");
    let mut popups = Vec::new();
    let list = Select::new("export-period-list", &labels)
        .label(label.clone())
        .appearance(SelectAppearance::Field)
        .fill()
        .menu_width(dialog_room(s, PERIOD_W))
        .current(Some(&period_label(what)))
        .open(s.exports.picking)
        .on_toggle(|s: &mut State| s.exports.picking = !s.exports.picking)
        .on_close(|s: &mut State| s.exports.picking = false)
        .on_choose(move |s: &mut State, v: &str, tx: &mut Tx| {
            if let Some(&p) = periods.iter().find(|&&p| period_label(p) == v) {
                s.exports.ask = Some(p);
            }
            s.exports.picking = false;
            tx.focus("form-save", false);
        })
        .build(k, &mut popups);
    let field = col()
        .key("period-field")
        .w_full()
        .gap(4.0)
        .child(muted(k, "period-label", label))
        .child(list);
    FormModal::new(
        "export-period",
        format!("Pick the {unit} to export"),
        State::close_period,
    )
    .subtitle("Then choose who to export")
    .width(PERIOD_W)
    .split()
    .child(field)
    .popups(popups)
    .save("Continue", |s, _| s.continue_export())
    .hints(PERIOD_HINTS)
    .build(s, k, layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #81: 24 months, newest first, ending at today's, stretched to hold the picked one.
    #[test]
    fn period_list() {
        let months = periods(What::Attendance(2026, 11), (2026, 12));
        assert_eq!(months.len(), 24);
        assert_eq!(months[0], What::Attendance(2026, 12));
        assert_eq!(months[23], What::Attendance(2025, 1));
        let old = periods(What::Attendance(2024, 11), (2026, 12));
        assert_eq!(old.last(), Some(&What::Attendance(2024, 11)));
        let ahead = periods(What::Attendance(2027, 2), (2026, 12));
        assert_eq!(ahead[0], What::Attendance(2027, 2));
        assert_eq!(
            periods(What::Leave(2026), (2026, 12)),
            [2026, 2025, 2024, 2023, 2022].map(What::Leave)
        );
    }
}
