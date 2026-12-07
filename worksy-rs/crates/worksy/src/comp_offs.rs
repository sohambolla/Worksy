//! Comp offs: every active employee's comp-off balance, crediting and adjusting it by hand, and
//! one employee's history. The rules live in core.

use rune::{Align, El, ScrollSpec, TextEdit, Tx, col, row};
use rune_kit::{Cell, Field, Kit, TableState, TextInput};
use worksy_core::CompOffBalance;
use worksy_core::models::{Date, LeaveTransaction, LeaveTransactionType as T};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{State, heading, muted};
use crate::widgets::{DataTable, FormModal, Toast, panel, row_button, row_button_tx, search};

/// What the form writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    Credit,
    Adjust,
}

#[derive(Default)]
pub struct Page {
    /// The balances the `/` search keeps.
    pub list: Vec<CompOffBalance>,
    pub query: TextEdit,
    pub cursor: Cursor,
    pub table: TableState,
    /// The employee whose history shows over the list.
    pub employee: Option<i64>,
    pub history: Vec<LeaveTransaction>,
    pub history_cursor: Cursor,
    pub history_table: TableState,
    /// The open form: whose comp off it credits or adjusts.
    pub form: Option<(i64, Entry)>,
    pub date: TextEdit,
    pub days: TextEdit,
    pub note: TextEdit,
}

impl Page {
    fn name(&self, id: i64) -> &str {
        self.list
            .iter()
            .find(|b| b.employee_id == id)
            .map_or("", |b| b.name.as_str())
    }
}

/// How a history row reads.
fn entry_label(t: &LeaveTransaction) -> &'static str {
    match (t.kind, t.attendance_record_id) {
        (T::Credit, _) => "Credit",
        (T::Deduction, _) => "Comp off taken",
        (T::Adjustment, Some(_)) => "Refund",
        _ => "Adjustment",
    }
}

impl State {
    /// Loads the balances (as of today) and the open history.
    pub fn load_comp_offs(&mut self) {
        let query = self.comp_offs.query.text.trim().to_lowercase();
        match self.db().comp_off_balances(worksy_core::today()) {
            Ok(all) => {
                self.comp_offs.list = all
                    .into_iter()
                    .filter(|b| {
                        query.is_empty()
                            || b.name.to_lowercase().contains(&query)
                            || b.agency_name.to_lowercase().contains(&query)
                    })
                    .collect();
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
        if let Some(id) = self.comp_offs.employee {
            self.show_comp_off_history(id);
        }
    }

    pub fn show_comp_off_history(&mut self, employee_id: i64) {
        let p = &mut self.comp_offs;
        if p.employee != Some(employee_id) {
            p.history_cursor = Cursor::default();
        }
        match self.db().comp_off_history(employee_id) {
            Ok(h) => (self.comp_offs.employee, self.comp_offs.history) = (Some(employee_id), h),
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
        let p = &mut self.comp_offs;
        p.cursor.select(&p.list, |b| b.employee_id == employee_id);
    }

    /// Opens the credit or adjustment form for `employee_id`, dated today, and selects their
    /// row.
    pub fn open_comp_off_form(&mut self, employee_id: i64, entry: Entry) {
        let p = &mut self.comp_offs;
        p.cursor.select(&p.list, |b| b.employee_id == employee_id);
        p.form = Some((employee_id, entry));
        p.date = TextEdit::new(worksy_core::today().to_string());
        p.days = TextEdit::new(if entry == Entry::Credit { "1" } else { "" });
        p.note.clear();
        self.form_error = None;
    }

    pub fn close_comp_off_form(&mut self) {
        self.comp_offs.form = None;
        self.form_error = None;
    }

    /// Saves the form. On success the form closes, the employee's row is selected and in view,
    /// and nothing keeps the focus, so the next keys are shortcuts again.
    pub fn save_comp_off(&mut self, tx: &mut Tx) {
        let p = &self.comp_offs;
        let Some((id, entry)) = p.form else {
            return;
        };
        let Ok(date) = p.date.text.trim().parse::<Date>() else {
            self.form_error = Some("Date must be a real date written YYYY-MM-DD".into());
            return;
        };
        let Ok(days) = p.days.text.trim().parse::<f64>() else {
            self.form_error = Some("Days must be a number, e.g. 1 or 0.5".into());
            return;
        };
        let by = self
            .session
            .as_ref()
            .map_or("admin", |s| s.username.as_str());
        let note = &p.note.text;
        let saved = match entry {
            Entry::Credit => self.db().credit_comp_off(id, date, days, note, by),
            Entry::Adjust => self.db().adjust_comp_off(id, date, days, note, by),
        };
        match saved {
            Ok(_) => {
                tx.blur();
                self.close_comp_off_form();
                self.toast = Some(Toast::info(match entry {
                    Entry::Credit => "Comp off credited",
                    Entry::Adjust => "Comp off adjusted",
                }));
                self.load_comp_offs();
                let p = &mut self.comp_offs;
                if p.cursor.select(&p.list, |b| b.employee_id == id) {
                    tx.scroll_into_view_in("comp-off-table", format!("co-{id}"));
                }
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    /// The comp-off list's keys.
    pub fn comp_off_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let p = &mut self.comp_offs;
        if p.employee.is_some() {
            if p.history_cursor.step(cmd, p.history.len(), 1)
                && let Some(t) = p.history_cursor.pick(&p.history)
            {
                tx.scroll_into_view_in("comp-off-history", format!("co-entry-{}", t.id));
            }
            return;
        }
        if p.cursor.step(cmd, p.list.len(), 1) {
            if let Some(b) = p.cursor.pick(&p.list) {
                tx.scroll_into_view_in("comp-off-table", format!("co-{}", b.employee_id));
            }
            return;
        }
        let selected = p.cursor.pick(&p.list).map(|b| b.employee_id);
        match (cmd, selected) {
            (Cmd::Filter, _) => tx.focus("comp-off-search", true),
            (Cmd::Open, Some(id)) => self.show_comp_off_history(id),
            (Cmd::New, Some(id)) => {
                self.open_comp_off_form(id, Entry::Credit);
                tx.focus("comp-off-days", true);
            }
            (Cmd::Adjust, Some(id)) => {
                self.open_comp_off_form(id, Entry::Adjust);
                tx.focus("comp-off-days", true);
            }
            _ => {}
        }
    }

    /// Esc: the form, then the history.
    pub fn comp_off_escape(&mut self) {
        if self.comp_offs.form.is_some() {
            self.close_comp_off_form();
        } else {
            self.comp_offs.employee = None;
        }
    }
}

fn form_modal(s: &State, k: &Kit, id: i64, entry: Entry, layer: &mut Vec<El>) {
    let p = &s.comp_offs;
    let input = |key: &str,
                 label: &str,
                 placeholder: &str,
                 edit: &TextEdit,
                 width: f32,
                 lens: fn(&mut State) -> &mut TextEdit| {
        col().w(width).child(
            Field::new()
                .label(label)
                .control(
                    TextInput::new(edit)
                        .label(label)
                        .placeholder(placeholder)
                        .width(None)
                        .on_edit(lens)
                        .on_submit(|s: &mut State, tx: &mut Tx| s.save_comp_off(tx))
                        .build(k)
                        .key(key),
                )
                .build(k),
        )
    };
    let (title, save, days_hint, note) = match entry {
        Entry::Credit => (
            "Credit comp off",
            "Credit",
            "1",
            "Days earned, e.g. 1 for a full day worked on a weekly off.",
        ),
        Entry::Adjust => (
            "Adjust comp off",
            "Adjust",
            "-0.5",
            "Days to add (+) or take away (−). The balance can't go below 0.",
        ),
    };
    FormModal::new(
        "comp-off-form",
        format!("{title}: {}", p.name(id)),
        State::close_comp_off_form,
    )
    .child(muted(k, "comp-off-form-note", note))
    .child(
        row()
            .key("comp-off-fields")
            .w_full()
            .gap(12.0)
            .child(input(
                "comp-off-days",
                "Days",
                days_hint,
                &p.days,
                120.0,
                |s| &mut s.comp_offs.days,
            ))
            .child(input(
                "comp-off-date",
                "Date",
                "2026-11-29",
                &p.date,
                160.0,
                |s| &mut s.comp_offs.date,
            )),
    )
    .child(input(
        "comp-off-note",
        "Note",
        "Worked on a weekly off",
        &p.note,
        448.0,
        |s| &mut s.comp_offs.note,
    ))
    .save(save, State::save_comp_off)
    .build(s, k, layer);
}

fn balance_table(s: &State, k: &Kit) -> El {
    let p = &s.comp_offs;
    DataTable::new(
        "comp-off-table",
        (|s| &s.comp_offs.table, |s| &mut s.comp_offs.table),
        |s| s.comp_offs.list.len(),
        |s, i| format!("co-{}", s.comp_offs.list[i].employee_id),
    )
    .column("name", "Name", 0.0, Align::Start)
    .column("agency", "Agency", 180.0, Align::Start)
    .column("balance", "Balance (days)", 130.0, Align::End)
    .cells(|s, i, col| {
        let b = &s.comp_offs.list[i];
        match col {
            "name" => Cell::text(&b.name),
            "agency" => Cell::text(&b.agency_name),
            _ => Cell::text(b.balance.to_string()).mono(),
        }
    })
    .actions(230.0, |s, i, k| {
        let id = s.comp_offs.list[i].employee_id;
        vec![
            row_button_tx(k, "credit", "Credit", move |s, tx| {
                s.open_comp_off_form(id, Entry::Credit);
                tx.focus("comp-off-days", true);
            }),
            row_button_tx(k, "adjust", "Adjust", move |s, tx| {
                s.open_comp_off_form(id, Entry::Adjust);
                tx.focus("comp-off-days", true);
            }),
            row_button(k, "history", "History", move |s| {
                s.show_comp_off_history(id)
            }),
        ]
    })
    .selection(p.cursor.row, |s, i| s.comp_offs.cursor.row = i)
    .empty(if p.query.text.trim().is_empty() {
        "No active employees."
    } else {
        "No employees match the search."
    })
    .build(s, k)
}

/// `id`'s comp-off history, over the list.
fn history_modal(s: &State, k: &Kit, id: i64, layer: &mut Vec<El>) {
    let p = &s.comp_offs;
    let table = DataTable::new(
        "comp-off-history",
        (
            |s| &s.comp_offs.history_table,
            |s| &mut s.comp_offs.history_table,
        ),
        |s| s.comp_offs.history.len(),
        |s, i| format!("co-entry-{}", s.comp_offs.history[i].id),
    )
    .column("date", "Date", 110.0, Align::End)
    .column("entry", "Entry", 140.0, Align::Start)
    .column("days", "Days", 80.0, Align::End)
    .column("note", "Note", 0.0, Align::Start)
    .column("by", "By", 110.0, Align::Start)
    .cells(|s, i, col| {
        let t = &s.comp_offs.history[i];
        match col {
            "date" => Cell::text(t.date.to_string()).mono(),
            "entry" => Cell::text(entry_label(t)),
            "days" => Cell::text(format!("{:+}", t.amount)).mono(),
            "note" => Cell::text(t.remarks.clone().unwrap_or_default()),
            _ => Cell::text(t.created_by.clone().unwrap_or_default()),
        }
    })
    .selection(p.history_cursor.row, |s, i| {
        s.comp_offs.history_cursor.row = i
    })
    .empty("No comp off credited or taken yet.")
    .build(s, k);
    FormModal::new(
        "comp-off-history-panel",
        format!("History: {} ({})", p.name(id), p.history.len()),
        |s| s.comp_offs.employee = None,
    )
    .width(820.0)
    .child(table)
    .build(s, k, layer);
}

pub fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.comp_offs;
    if let Some(id) = p.employee {
        history_modal(s, k, id, layer);
    }
    if let Some((id, entry)) = p.form {
        form_modal(s, k, id, entry, layer);
    }
    let page = col()
        .key("comp-offs")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Comp offs"))
        .child(muted(
            k,
            "comp-off-rule",
            "Credit comp off by hand when it is earned. Marking Comp off takes 1 day and HDCO half a day; past the balance the day is loss of pay.",
        ))
        .child(panel(
            k,
            "comp-off-panel",
            "Balances today",
            Some(p.list.len()),
            vec![
                search(
                    k,
                    "comp-off-search",
                    "Search name or agency",
                    &p.query,
                    |s| &mut s.comp_offs.query,
                    State::load_comp_offs,
                ),
                crate::export::button(k, "comp-off-export", |_| crate::export::What::CompOff),
            ],
            balance_table(s, k),
        ));
    col()
        .key("comp-offs-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(page)
}
