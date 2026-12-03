//! Exports (#20, #21): the scope picker (all, agencies, employees or one employee) and the one
//! export dialog, for the monthly grid's attendance and the employee, leave, comp-off and flag
//! lists. The workbook and its file name come from core; the native save dialog picks where it
//! goes.

use std::collections::BTreeSet;

use rune::{Align, El, FileDialogOptions, FileDialogResult, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Cell, Checkbox, Dialog, Kit, SegmentedControl, TableState};
use worksy_core::{Export, ReportRow, Scope};

use crate::keymap::{Cmd, Cursor};
use crate::ui::State;
use crate::widgets::{DataTable, Toast, panel, search};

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
                format!(
                    "Export attendance · {}",
                    chrono::NaiveDate::from_ymd_opt(year, month, 1)
                        .map_or_else(String::new, |d| d.format("%B %Y").to_string())
                ),
                "One row per employee: the day's code, then Total Days to Payable Days. The \
                 file name has the month and the scope.",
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
            What::Attendance(year, month) => db.attendance_export(year, month, &scope),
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
        match std::fs::write(&path, e.xlsx) {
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
    let tools = vec![search(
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
    )];
    let title = format!("{} picked", p.chosen.len());
    out = out.child(panel(
        k,
        "export-panel",
        title,
        Some(rows(s).len()),
        tools,
        table,
    ));
    out
}

/// A screen's Export… button (the same as its `x`), keyed `key`.
pub fn button(k: &Kit, key: &str, what: fn(&State) -> What) -> El {
    Button::new("Export…")
        .on_press(move |s: &mut State| s.open_export(what(s)))
        .build(k)
        .key(key)
}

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
    let mut body = col()
        .key("export-body")
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(12.0)
        .child(picker(s, k));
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
    let buttons = row()
        .key("export-actions")
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.close_export())
                .build(k)
                .key("export-cancel"),
        )
        .child(
            Button::new(if p.unmarked > 0 {
                "Export anyway…"
            } else {
                "Export…"
            })
            .variant(ButtonVariant::Contrast)
            .on_press_tx(|s: &mut State, tx: &mut Tx| s.start_export(tx))
            .build(k)
            .key("export-confirm"),
        );
    Dialog::new("export", title)
        .description(description)
        .width(640.0)
        .fit()
        .open(true)
        .close_button(false)
        .on_close(|s: &mut State| s.close_export())
        .child(body.child(buttons))
        .build(k, layer);
}
