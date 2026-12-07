//! The leave page: every employee's balance for a year (search, agency filter), one
//! employee's ledger, and the manual credit, debit and adjustment form. The rules live in core.

use rune::{Align, El, ScrollSpec, TextEdit, Tx, col, row};
use rune_kit::{
    Button, ButtonVariant, Cell, Field, Kit, SegmentedControl, Select, TableState, TextInput,
};
use worksy_core::LeaveBalance;
use worksy_core::models::{Agency, Date, LeaveTransaction, LeaveTransactionType as T};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{State, heading, muted};
use crate::widgets::{
    DataTable, FormModal, Toast, panel, row_button, row_button_tx, search, year_bar,
};

/// The filter option for every agency.
const ALL: &str = "All agencies";

/// What a manual entry does to the balance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Entry {
    #[default]
    Credit,
    Debit,
    Adjustment,
}

impl Entry {
    const ALL: [Entry; 3] = [Entry::Credit, Entry::Debit, Entry::Adjustment];

    fn label(self) -> &'static str {
        match self {
            Entry::Credit => "Credit",
            Entry::Debit => "Debit",
            Entry::Adjustment => "Adjustment (±)",
        }
    }
}

#[derive(Default)]
pub struct Page {
    pub year: i32,
    pub query: TextEdit,
    /// The agency filter; `None` is every agency.
    pub agency: Option<i64>,
    pub agencies: Vec<Agency>,
    /// The agency filter's drop-down is open.
    pub picker: bool,
    pub list: Vec<LeaveBalance>,
    pub cursor: Cursor,
    pub table: TableState,
    /// The employee whose ledger shows over the list.
    pub ledger: Option<i64>,
    pub rows: Vec<LeaveTransaction>,
    pub ledger_cursor: Cursor,
    pub ledger_table: TableState,
    /// The open manual-entry form: whose balance it changes, and how.
    pub form: Option<(i64, Entry)>,
    pub amount: TextEdit,
    pub date: TextEdit,
    pub reason: TextEdit,
    /// The open opening-balance import (#19).
    pub opening: Option<crate::opening::Importing>,
    pub opening_table: TableState,
}

impl Page {
    fn name(&self, id: i64) -> String {
        self.list
            .iter()
            .find(|b| b.employee_id == id)
            .map_or_else(|| format!("Employee {id}"), |b| b.employee_name.clone())
    }
}

/// Days without trailing zeros: `1.25`, `3`.
pub(crate) fn days(v: f64) -> String {
    format!("{}", v + 0.0)
}

fn kind_label(t: &LeaveTransaction) -> &'static str {
    match t.kind {
        T::Accrual => "Accrual",
        T::Deduction => "Deduction",
        T::Adjustment if t.attendance_record_id.is_some() && t.amount > 0.0 => "Refund",
        T::Adjustment => "Adjustment",
        T::CarryForward => "Carry forward",
        T::OpeningBalance => "Opening balance",
        T::Credit => "Credit",
        T::Lapse => "Lapsed",
    }
}

impl State {
    /// Reloads the agencies, the balances for the year, search and filter, and the ledger.
    pub fn load_leave(&mut self) {
        let p = &self.leave;
        let loaded = self.db().agencies("").and_then(|a| {
            let list = self.db().leave_balances(p.year, &p.query.text, p.agency)?;
            let rows = match p.ledger {
                Some(id) => self.db().leave_ledger(id, p.year)?,
                None => Vec::new(),
            };
            Ok((a, list, rows))
        });
        match loaded {
            Ok((a, list, rows)) => {
                let p = &mut self.leave;
                (p.agencies, p.list, p.rows) = (a, list, rows);
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    pub fn show_leave_year(&mut self, year: i32) {
        self.leave.year = year;
        self.load_leave();
    }

    pub fn filter_leave(&mut self, agency: Option<i64>) {
        self.leave.agency = agency;
        self.leave.picker = false;
        self.load_leave();
    }

    /// Shows `id`'s ledger over the list and selects their row.
    pub fn open_ledger(&mut self, id: i64) {
        let p = &mut self.leave;
        p.cursor.select(&p.list, |b| b.employee_id == id);
        if p.ledger != Some(id) {
            p.ledger_cursor = Cursor::default();
        }
        p.ledger = Some(id);
        self.load_leave();
    }

    /// Opens the manual-entry form for `id` and selects their row.
    pub fn open_leave_form(&mut self, id: i64) {
        let today = worksy_core::today();
        let p = &mut self.leave;
        p.cursor.select(&p.list, |b| b.employee_id == id);
        p.form = Some((id, Entry::Credit));
        p.amount.clear();
        p.reason.clear();
        p.date = TextEdit::new(if p.year == today.year() {
            today.to_string()
        } else {
            format!("{}-12-31", p.year)
        });
        self.form_error = None;
    }

    pub fn close_leave_form(&mut self) {
        self.leave.form = None;
        self.form_error = None;
    }

    /// Saves the form's entry. The employee's row is selected and in view after, and nothing
    /// keeps the focus.
    pub fn save_leave_entry(&mut self, tx: &mut Tx) {
        let p = &self.leave;
        let Some((id, kind)) = p.form else {
            return;
        };
        let Ok(amount) = p.amount.text.trim().parse::<f64>() else {
            self.form_error = Some("Amount must be a number of days, like 1 or 0.5".into());
            return;
        };
        let Ok(date) = p.date.text.trim().parse::<Date>() else {
            self.form_error = Some("Date must be a real date written YYYY-MM-DD".into());
            return;
        };
        let by = self
            .session
            .as_ref()
            .map_or("admin", |s| s.username.as_str());
        let (db, reason) = (self.db(), p.reason.text.as_str());
        let saved = match kind {
            Entry::Credit => db.add_accrual(id, amount, date, reason, by),
            Entry::Debit => db.deduct_leave(id, amount, date, reason, by),
            Entry::Adjustment => db.add_adjustment(id, amount, date, reason, by),
        };
        match saved {
            Ok(t) => {
                let msg = format!(
                    "{} of {} day(s) saved for {}",
                    kind.label().trim_end_matches(" (±)"),
                    days(t.amount.abs()),
                    self.leave.name(id)
                );
                self.close_leave_form();
                self.toast = Some(Toast::info(msg));
                self.show_leave_year(date.year());
                tx.blur();
                let p = &mut self.leave;
                if p.cursor.select(&p.list, |b| b.employee_id == id) {
                    tx.scroll_into_view_in("leave-table", format!("leave-{id}"));
                }
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    /// Writes `id`'s missing monthly accruals for the shown year.
    pub fn initialize_leave(&mut self, id: i64) {
        let by = self
            .session
            .as_ref()
            .map_or("admin", |s| s.username.as_str());
        match self.db().initialize_leaves(id, self.leave.year, by) {
            Ok(n) => {
                self.toast = Some(Toast::info(format!(
                    "{n} monthly accrual(s) written for {}",
                    self.leave.name(id)
                )));
                self.open_ledger(id);
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    /// The balance list's keys, or the opening-balance dialog's while it is open.
    pub fn leave_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        if self.leave.opening.is_some() {
            return self.opening_key(cmd, tx);
        }
        let p = &mut self.leave;
        if p.ledger.is_some() {
            if p.ledger_cursor.step(cmd, p.rows.len(), 1)
                && let Some(t) = p.ledger_cursor.pick(&p.rows)
            {
                tx.scroll_into_view_in("ledger-table", format!("ledger-{}", t.id));
            }
            return;
        }
        if p.cursor.step(cmd, p.list.len(), 1) {
            if let Some(b) = p.cursor.pick(&p.list) {
                tx.scroll_into_view_in("leave-table", format!("leave-{}", b.employee_id));
            }
            return;
        }
        let year = p.year;
        match cmd {
            Cmd::PrevYear => return self.show_leave_year(year - 1),
            Cmd::NextYear => return self.show_leave_year(year + 1),
            Cmd::ThisYear => return self.show_leave_year(worksy_core::today().year()),
            Cmd::Filter => return tx.focus("leave-search", true),
            Cmd::AgencyFilter => {
                p.picker = true;
                return;
            }
            Cmd::ImportOpening => return crate::opening::pick(tx),
            Cmd::ImportTemplate => return crate::opening::save_template(tx),
            _ => {}
        }
        let Some(id) = p.cursor.pick(&p.list).map(|b| b.employee_id) else {
            return;
        };
        match cmd {
            Cmd::Open => self.open_ledger(id),
            Cmd::New => {
                self.open_leave_form(id);
                tx.focus("leave-amount", true);
            }
            Cmd::Initialize => self.initialize_leave(id),
            _ => {}
        }
    }

    /// Esc: closes the opening-balance dialog, else the drop-down, else the form, else the
    /// ledger.
    pub fn leave_escape(&mut self) {
        let p = &mut self.leave;
        if p.opening.take().is_some() {
            return;
        }
        if std::mem::take(&mut p.picker) {
            return;
        }
        if p.form.is_some() {
            return self.close_leave_form();
        }
        p.ledger = None;
        p.rows.clear();
    }
}

pub fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.leave;
    let mut filters = vec![ALL];
    filters.extend(p.agencies.iter().map(|a| a.name.as_str()));
    let current = p
        .agency
        .and_then(|id| p.agencies.iter().find(|a| a.id == id))
        .map_or(ALL, |a| a.name.as_str());
    let filter = Select::new("leave-agency-filter", &filters)
        .label("Filter by agency")
        .current(Some(current))
        .width(220.0)
        .open(p.picker)
        .on_toggle(|s: &mut State| s.leave.picker = !s.leave.picker)
        .on_close(|s: &mut State| s.leave.picker = false)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            let id = s.leave.agencies.iter().find(|a| a.name == v).map(|a| a.id);
            s.filter_leave(id);
        })
        .build(k, layer);
    let tools = vec![
        search(
            k,
            "leave-search",
            "Search name, email or phone",
            &p.query,
            |s| &mut s.leave.query,
            State::load_leave,
        ),
        filter,
        year_bar(k, "leave-year-bar", p.year, State::show_leave_year),
        crate::export::button(k, "leave-export", |s| {
            crate::export::What::Leave(s.leave.year)
        }),
    ];
    if let Some(id) = p.ledger {
        ledger_modal(s, k, id, layer);
    }
    if let Some((id, kind)) = p.form {
        form_modal(s, k, id, kind, layer);
    }
    crate::opening::dialog(s, k, layer);
    let page = col()
        .key("leave")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Leave"))
        .child(muted(
            k,
            "leave-rule",
            "Balances count the year's ledger. Credits, debits and adjustments need a reason, and re-check paid leave taken after them.",
        ))
        .child(crate::opening::buttons(k))
        .child(panel(
            k,
            "leave-panel",
            format!("Balances {}", p.year),
            Some(p.list.len()),
            tools,
            balance_table(s, k),
        ));
    col()
        .key("leave-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(page)
}

fn form_modal(s: &State, k: &Kit, id: i64, kind: Entry, layer: &mut Vec<El>) {
    let p = &s.leave;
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
                        .on_submit(|s: &mut State, tx: &mut Tx| s.save_leave_entry(tx))
                        .build(k)
                        .key(key),
                )
                .build(k),
        )
    };
    let labels = Entry::ALL.map(Entry::label);
    let at = Entry::ALL.iter().position(|&e| e == kind);
    let kinds = SegmentedControl::new(&labels, at)
        .label("Entry")
        .fit()
        .on_pick(|s: &mut State, i: usize, _: &mut Tx| {
            if let Some((_, kind)) = &mut s.leave.form {
                *kind = Entry::ALL[i];
            }
        })
        .build(k)
        .key("leave-kind");
    let amount_label = if kind == Entry::Adjustment {
        "Days (− takes away)"
    } else {
        "Days"
    };
    FormModal::new(
        "leave-form",
        format!("New leave entry for {}", p.name(id)),
        State::close_leave_form,
    )
    .child(
        row()
            .key("leave-fields")
            .w_full()
            .gap(12.0)
            .child(input(
                "leave-amount",
                amount_label,
                "1",
                &p.amount,
                160.0,
                |s| &mut s.leave.amount,
            ))
            .child(input(
                "leave-date",
                "Date",
                "2026-01-31",
                &p.date,
                160.0,
                |s| &mut s.leave.date,
            )),
    )
    .child(input(
        "leave-reason",
        "Reason",
        "Why the balance changes",
        &p.reason,
        448.0,
        |s| &mut s.leave.reason,
    ))
    .child(row().key("leave-kind-row").child(kinds))
    .save("Save", State::save_leave_entry)
    .build(s, k, layer);
}

/// `id`'s ledger for the shown year, over the list.
fn ledger_modal(s: &State, k: &Kit, id: i64, layer: &mut Vec<El>) {
    let p = &s.leave;
    FormModal::new(
        "ledger-panel",
        format!("Ledger {} · {} ({})", p.year, p.name(id), p.rows.len()),
        |s| {
            s.leave.ledger = None;
            s.leave.rows.clear();
        },
    )
    .width(820.0)
    .child(ledger_table(s, k))
    .action(
        Button::new("Initialize accruals")
            .variant(ButtonVariant::Ghost)
            .on_press(move |s: &mut State| s.initialize_leave(id))
            .build(k)
            .key("leave-initialize"),
    )
    .action(
        Button::new("Add entry")
            .variant(ButtonVariant::Contrast)
            .on_press_tx(move |s: &mut State, tx: &mut Tx| {
                s.open_leave_form(id);
                tx.focus("leave-amount", true);
            })
            .build(k)
            .key("leave-add-entry"),
    )
    .build(s, k, layer);
}

fn balance_table(s: &State, k: &Kit) -> El {
    let p = &s.leave;
    let empty = if p.query.text.trim().is_empty() && p.agency.is_none() {
        "No employees yet."
    } else {
        "No employees match the search."
    };
    DataTable::new(
        "leave-table",
        (|s| &s.leave.table, |s| &mut s.leave.table),
        |s| s.leave.list.len(),
        |s, i| format!("leave-{}", s.leave.list[i].employee_id),
    )
    .column("name", "Name", 0.0, Align::Start)
    .column("agency", "Agency", 130.0, Align::Start)
    .column("per-month", "Per month", 80.0, Align::End)
    .column("carry", "Carried", 70.0, Align::End)
    .column("accrued", "Accrued", 70.0, Align::End)
    .column("taken", "Taken", 60.0, Align::End)
    .column("adjusted", "Adjusted", 76.0, Align::End)
    .column("lapsed", "Lapsed", 66.0, Align::End)
    .column("balance", "Balance", 70.0, Align::End)
    .column("projected", "Year end", 76.0, Align::End)
    .cells(|s, i, col| {
        let b = &s.leave.list[i];
        let n = |v: f64| Cell::text(days(v)).mono();
        match col {
            "name" => Cell::text(&b.employee_name),
            "agency" => Cell::text(&b.agency_name),
            "per-month" => n(b.leaves_per_month),
            "carry" => n(b.carry_forward),
            "accrued" => n(b.accrued),
            "taken" => n(b.deducted),
            "adjusted" => n(b.adjustments),
            "lapsed" => n(b.lapsed),
            "balance" => n(b.available),
            _ => n(b.projected_year_end).muted(),
        }
    })
    .actions(170.0, |s, i, k| {
        let id = s.leave.list[i].employee_id;
        vec![
            row_button(k, "ledger", "Ledger", move |s| s.open_ledger(id)),
            row_button_tx(k, "add-entry", "Add entry", move |s, tx| {
                s.open_leave_form(id);
                tx.focus("leave-amount", true);
            }),
        ]
    })
    .selection(p.cursor.row, |s, i| s.leave.cursor.row = i)
    .empty(empty)
    .build(s, k)
}

fn ledger_table(s: &State, k: &Kit) -> El {
    DataTable::new(
        "ledger-table",
        (|s| &s.leave.ledger_table, |s| &mut s.leave.ledger_table),
        |s| s.leave.rows.len(),
        |s, i| format!("ledger-{}", s.leave.rows[i].id),
    )
    .column("date", "Date", 110.0, Align::End)
    .column("kind", "Type", 130.0, Align::Start)
    .column("amount", "Days", 70.0, Align::End)
    .column("remarks", "Reason", 0.0, Align::Start)
    .column("by", "By", 100.0, Align::Start)
    .cells(|s, i, col| {
        let t = &s.leave.rows[i];
        match col {
            "date" => Cell::text(t.date.to_string()).mono(),
            "kind" => Cell::text(kind_label(t)),
            "amount" => Cell::text(format!("{:+}", t.amount + 0.0)).mono(),
            "remarks" => Cell::text(t.remarks.clone().unwrap_or_default()),
            _ => Cell::text(t.created_by.clone().unwrap_or_default()).muted(),
        }
    })
    .selection(s.leave.ledger_cursor.row, |s, i| {
        s.leave.ledger_cursor.row = i
    })
    .empty(format!("No ledger entries in {}.", s.leave.year))
    .build(s, k)
}
