//! Ctrl+K: fuzzy search over the screens, employees and agencies, and the jumps it (and the
//! dashboard) makes to a screen with a record selected. The matching lives in core.

use rune::{Align, El, TextEdit, Tx, col};
use rune_kit::{Cell, Dialog, Kit, TableState, TextInput};
use worksy_core::{HitKind, fuzzy_score};

use crate::keymap::{Cmd, Cursor, Overlay, SEARCH_HINTS};
use crate::ui::{Section, State};
use crate::widgets::{
    DataTable, Toast, dialog_room, dialog_width, key_hints, row_button_tx, rows_fitting,
};

/// Where a jump lands: a screen, with the record selected and, for the dashboard's rows, its
/// form or detail open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jump {
    Screen(Section),
    Employee(i64),
    Agency(i64),
    /// Today's attendance day view.
    Today,
    /// Today's attendance form for the employee.
    Mark(i64),
    /// The flag's review form.
    Flag(i64),
    /// The employee's leave ledger.
    Leave(i64),
    /// The employee's comp-off history.
    CompOff(i64),
}

/// A search result row.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub jump: Jump,
    pub name: String,
    pub kind: &'static str,
    pub detail: String,
}

pub struct Search {
    pub query: TextEdit,
    pub found: Vec<Found>,
    pub cursor: Cursor,
    pub table: TableState,
}

impl Default for Search {
    fn default() -> Search {
        Search {
            query: TextEdit::default(),
            found: Vec::new(),
            cursor: Cursor::default(),
            // Its own key: the kit sizes a table's flex columns by the viewport keyed
            // `{key}/viewport`, and under the default "table" that is the page's table behind
            // the dialog, which pushed Type and Agency out of view.
            table: TableState::new().key("search-results"),
        }
    }
}

impl State {
    pub fn open_search(&mut self, tx: &mut Tx) {
        self.search = Search::default();
        self.update_search();
        self.overlay = Some(Overlay::Search);
        tx.focus("search-query", true);
    }

    /// Re-runs the search for the typed query: matching screens first, then records.
    pub fn update_search(&mut self) {
        let q = self.search.query.text.clone();
        let mut screens: Vec<_> = Section::ALL
            .into_iter()
            .filter_map(|s| {
                let score = if q.trim().is_empty() {
                    Some(0)
                } else {
                    fuzzy_score(&q, s.title())
                };
                score.map(|n| (n, s))
            })
            .collect();
        screens.sort_by_key(|&(n, _)| n);
        let mut found: Vec<Found> = screens
            .into_iter()
            .map(|(_, s)| Found {
                jump: Jump::Screen(s),
                name: s.title().into(),
                kind: "Screen",
                detail: String::new(),
            })
            .collect();
        match self.db().search(&q) {
            Ok(hits) => found.extend(hits.into_iter().map(|h| Found {
                jump: match h.kind {
                    HitKind::Employee => Jump::Employee(h.id),
                    HitKind::Agency => Jump::Agency(h.id),
                },
                name: h.name,
                kind: match h.kind {
                    HitKind::Employee => "Employee",
                    HitKind::Agency => "Agency",
                },
                detail: h.detail,
            })),
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
        self.search.found = found;
        self.search.cursor = Cursor::default();
    }

    /// Opens the selected result.
    pub fn open_found(&mut self, tx: &mut Tx) {
        if let Some(f) = self.search.cursor.pick(&self.search.found) {
            let jump = f.jump;
            self.jump(jump, tx);
        }
    }

    /// The search overlay's keys.
    pub fn search_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let page = visible_rows(self);
        let p = &mut self.search;
        let row = p.cursor.row;
        let moved = match cmd {
            Cmd::PageDown => {
                p.cursor.row = (row + page).min(p.found.len().saturating_sub(1));
                true
            }
            Cmd::PageUp => {
                p.cursor.row = row.saturating_sub(page);
                true
            }
            _ => p.cursor.step(cmd, p.found.len(), 1),
        };
        if moved {
            if let Some(i) = p.cursor.pick(&p.found).map(|_| p.cursor.row) {
                tx.scroll_into_view_in("search-table", format!("found-{i}"));
            }
            return;
        }
        match cmd {
            Cmd::Open => self.open_found(tx),
            Cmd::Filter => tx.focus("search-query", true),
            _ => {}
        }
    }

    /// Goes to the jump's screen and selects its record, closing the search.
    pub fn jump(&mut self, to: Jump, tx: &mut Tx) {
        self.overlay = None;
        tx.blur();
        match to {
            Jump::Screen(s) => self.go(s),
            Jump::Employee(id) => {
                let p = &mut self.employees;
                (p.agency, p.cursor) = (None, Cursor::default());
                p.query.clear();
                self.go(Section::Employees);
                let p = &mut self.employees;
                if p.cursor.select(&p.list, |e| e.employee.id == id) {
                    tx.scroll_into_view_in("employee-table", format!("employee-{id}"));
                }
            }
            Jump::Agency(id) => {
                self.agencies.query.clear();
                self.go(Section::Agencies);
                let p = &mut self.agencies;
                if p.cursor.select(&p.agencies, |a| a.id == id) {
                    tx.scroll_into_view_in("agency-table", format!("agency-{id}"));
                }
            }
            Jump::Today => {
                self.attendance.date = self.db().today();
                self.attendance.query.clear();
                self.attendance.cursor = Cursor::default();
                self.go(Section::Attendance);
            }
            Jump::Mark(id) => {
                self.attendance.date = self.db().today();
                self.attendance.query.clear();
                self.go(Section::Attendance);
                let p = &mut self.attendance;
                if p.cursor.select(&p.list, |r| r.employee_id == id) {
                    tx.scroll_into_view_in("attendance-table", format!("att-{id}"));
                    self.attendance_key(Cmd::Open, tx);
                }
            }
            Jump::Flag(id) => {
                self.flags.filter = None;
                self.go(Section::Flags);
                let p = &mut self.flags;
                if p.cursor.select(&p.list, |f| f.flag.id == id) {
                    tx.scroll_into_view_in("flag-table", format!("flag-{id}"));
                    self.flag_key(Cmd::Open, tx);
                }
            }
            Jump::Leave(id) => {
                let year = self.db().today().year();
                let p = &mut self.leave;
                (p.year, p.agency) = (year, None);
                p.query.clear();
                self.go(Section::Leave);
                let p = &mut self.leave;
                if p.cursor.select(&p.list, |b| b.employee_id == id) {
                    tx.scroll_into_view_in("leave-table", format!("leave-{id}"));
                    self.leave_key(Cmd::Open, tx);
                }
            }
            Jump::CompOff(id) => {
                self.comp_offs.query.clear();
                self.go(Section::CompOffs);
                let p = &mut self.comp_offs;
                if p.cursor.select(&p.list, |b| b.employee_id == id) {
                    tx.scroll_into_view_in("comp-off-table", format!("co-{id}"));
                    self.comp_off_key(Cmd::Open, tx);
                }
            }
        }
    }
}

const SEARCH_W: f32 = 560.0;
/// The search dialog's height less its table's: the layer's margins, the dialog's header, the
/// field, two gaps, the hint row and the bottom padding. `search_hints_fit_on_one_line` checks it.
const SEARCH_CHROME: f32 = 2.0 * 16.0 + 50.0 + 28.0 + 2.0 * 12.0 + 16.0 + 16.0;

/// The result rows the dialog shows: a full table's, fewer on a short window so the dialog and
/// its hint row stay in it (#75). PgUp/PgDn move this many.
pub fn visible_rows(s: &State) -> usize {
    rows_fitting(s.window.get()[1] - SEARCH_CHROME)
}

/// The Ctrl+K dialog: the query and its results.
pub fn overlay(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let table = DataTable::new(
        "search-table",
        (|s| &s.search.table, |s| &mut s.search.table),
        |s| s.search.found.len(),
        |_, i| format!("found-{i}"),
    )
    .column("name", "Name", 0.0, Align::Start)
    .fit(
        "kind",
        "Type",
        ["Screen", "Employee", "Agency"],
        Align::Start,
    )
    .column("detail", "Agency / number", 150.0, Align::Start)
    .cells(|s, i, col| {
        let f = &s.search.found[i];
        match col {
            "name" => Cell::text(&f.name),
            "kind" => Cell::text(f.kind).muted(),
            _ => Cell::text(&f.detail).muted(),
        }
    })
    .actions(70.0, |s, i, k| {
        let jump = s.search.found[i].jump;
        vec![row_button_tx(k, "go", "Go", move |s, tx| s.jump(jump, tx))]
    })
    .selection(s.search.cursor.row, |s, i| s.search.cursor.row = i)
    .empty("Nothing matches. Try fewer letters.")
    .max_rows(visible_rows(s))
    .build(s, k);
    let body = col()
        .key("search-body")
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(12.0)
        .child(
            TextInput::new(&s.search.query)
                .label("Search")
                .placeholder("Employee, agency or screen")
                .leading_icon(k.glyph.search)
                .width(None)
                .on_edit(|s: &mut State| &mut s.search.query)
                .on_change(|s: &mut State, _: &mut Tx| s.update_search())
                .on_submit(|s: &mut State, tx: &mut Tx| s.open_found(tx))
                .build(k)
                .key("search-query"),
        )
        .child(table)
        .child(key_hints(
            k,
            "search-keys",
            SEARCH_HINTS,
            dialog_room(s, SEARCH_W),
        ));
    let at = layer.len();
    Dialog::new("search", "Search")
        .width(dialog_width(s, SEARCH_W))
        .fit()
        .open(true)
        .on_close(|s: &mut State| s.overlay = None)
        .child(body)
        .build(k, layer);
    crate::widgets::dialog_motion(s, layer, at);
}
