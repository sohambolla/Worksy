//! Comp offs: every active employee's comp-off balance, crediting and adjusting it by hand, and
//! one employee's history. The rules live in core.

use rune::{Align, El, ScrollSpec, TextEdit, Tx, col, row};
use rune_kit::{Button, ButtonVariant, Cell, Field, Kit, TableState, TextInput};
use worksy_core::CompOffBalance;
use worksy_core::models::{Date, LeaveTransaction, LeaveTransactionType as T};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{State, error_line, heading, muted};
use crate::widgets::{DataTable, Toast, panel, row_button, search};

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
    /// The employee whose history (and form) shows.
    pub employee: Option<i64>,
    pub history: Vec<LeaveTransaction>,
    pub history_table: TableState,
    pub form: Option<Entry>,
    pub date: TextEdit,
    pub days: TextEdit,
    pub note: TextEdit,
}

impl Page {
    fn name(&self) -> &str {
        self.employee
            .and_then(|id| self.list.iter().find(|b| b.employee_id == id))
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
        match self.db().comp_off_history(employee_id) {
            Ok(h) => (self.comp_offs.employee, self.comp_offs.history) = (Some(employee_id), h),
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
        if let Some(i) = self
            .comp_offs
            .list
            .iter()
            .position(|b| b.employee_id == employee_id)
        {
            self.comp_offs.cursor.row = i;
        }
    }

    /// Opens the credit or adjustment form for `employee_id`, dated today.
    pub fn open_comp_off_form(&mut self, employee_id: i64, entry: Entry) {
        self.show_comp_off_history(employee_id);
        let p = &mut self.comp_offs;
        p.form = Some(entry);
        p.date = TextEdit::new(worksy_core::today().to_string());
        p.days = TextEdit::new(if entry == Entry::Credit { "1" } else { "" });
        p.note.clear();
        self.form_error = None;
    }

    pub fn close_comp_off_form(&mut self) {
        self.comp_offs.form = None;
        self.form_error = None;
    }

    /// Saves the form. On success the form closes and its field's focus is dropped, so the
    /// next keys are shortcuts again rather than typing into whatever field takes its place.
    pub fn save_comp_off(&mut self, tx: &mut Tx) {
        let p = &self.comp_offs;
        let (Some(entry), Some(id)) = (p.form, p.employee) else {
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
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    /// The comp-off list's keys.
    pub fn comp_off_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let p = &mut self.comp_offs;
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

    /// Esc: the form, then the history panel.
    pub fn comp_off_escape(&mut self) {
        if self.comp_offs.form.is_some() {
            self.close_comp_off_form();
        } else {
            self.comp_offs.employee = None;
        }
    }
}

fn form(s: &State, k: &Kit, entry: Entry) -> El {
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
    let days_hint = match entry {
        Entry::Credit => "1",
        Entry::Adjust => "-0.5",
    };
    let fields = row()
        .key("comp-off-fields")
        .gap(12.0)
        .items_end()
        .child(input(
            "comp-off-date",
            "Date",
            "2026-11-29",
            &p.date,
            140.0,
            |s| &mut s.comp_offs.date,
        ))
        .child(input(
            "comp-off-days",
            "Days",
            days_hint,
            &p.days,
            90.0,
            |s| &mut s.comp_offs.days,
        ))
        .child(input(
            "comp-off-note",
            "Note",
            "Worked on a weekly off",
            &p.note,
            300.0,
            |s| &mut s.comp_offs.note,
        ))
        .child(
            Button::new(match entry {
                Entry::Credit => "Credit",
                Entry::Adjust => "Adjust",
            })
            .variant(ButtonVariant::Contrast)
            .on_press_tx(|s: &mut State, tx: &mut Tx| s.save_comp_off(tx))
            .build(k)
            .key("comp-off-save"),
        )
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.close_comp_off_form())
                .build(k)
                .key("comp-off-cancel"),
        );
    let note = match entry {
        Entry::Credit => "Days earned, e.g. 1 for a full day worked on a weekly off.",
        Entry::Adjust => "Days to add (+) or take away (−). The balance can't go below 0.",
    };
    col()
        .key("comp-off-form")
        .gap(8.0)
        .child(muted(k, "comp-off-form-note", note))
        .child(fields)
        .children(error_line(s, k))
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
            row_button(k, "credit", "Credit", move |s| {
                s.open_comp_off_form(id, Entry::Credit)
            }),
            row_button(k, "adjust", "Adjust", move |s| {
                s.open_comp_off_form(id, Entry::Adjust)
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

fn history_panel(s: &State, k: &Kit) -> El {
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
    .empty("No comp off credited or taken yet.")
    .build(s, k);
    panel(
        k,
        "comp-off-history-panel",
        format!("History: {}", p.name()),
        Some(p.history.len()),
        vec![
            Button::new("Close")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.comp_offs.employee = None)
                .build(k)
                .key("comp-off-history-close"),
        ],
        table,
    )
}

pub fn page(s: &State, k: &Kit) -> El {
    let p = &s.comp_offs;
    let mut page = col()
        .key("comp-offs")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Comp offs"))
        .child(muted(
            k,
            "comp-off-rule",
            "Credit comp off by hand when it is earned. Marking Comp off takes 1 day and HDCO half a day; past the balance the day is loss of pay.",
        ));
    if let Some(entry) = p.form {
        let title = match entry {
            Entry::Credit => format!("Credit comp off: {}", p.name()),
            Entry::Adjust => format!("Adjust comp off: {}", p.name()),
        };
        page = page.child(panel(
            k,
            "comp-off-form-panel",
            title,
            None,
            Vec::new(),
            form(s, k, entry),
        ));
    }
    page = page.child(panel(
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
    if p.employee.is_some() {
        page = page.child(history_panel(s, k));
    }
    col()
        .key("comp-offs-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(page)
}
