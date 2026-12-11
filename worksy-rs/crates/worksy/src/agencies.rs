//! The agencies and leave policies page: search, the agency list, the agency and policy
//! forms, and one agency's policy history. The rules live in core.

use rune::{Align, El, TextEdit, Tx, col, row};
use rune_kit::{
    Button, ButtonVariant, Cell, ControlSize, Field, Kit, Switch, TableState, TextInput,
};
use worksy_core::models::{Agency, AgencyLeavePolicy};
use worksy_core::{AgencyInput, ListedPolicy, PolicyInput, carry_summary};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{Action, State, heading, muted};
use crate::widgets::{
    Confirm, DAYS, DataTable, FormModal, SECOND, Toast, panel, row_button, row_button_tx, search,
};

/// The open form, in a [`FormModal`] over the list.
#[derive(Debug, Clone, PartialEq)]
pub enum Form {
    /// New agency (`None`) or editing one.
    Agency(Option<i64>),
    /// The agency's policy: a new one, or editing `policy_id`.
    Policy {
        agency_id: i64,
        agency_name: String,
        policy_id: Option<i64>,
    },
}

#[derive(Default)]
pub struct Page {
    pub query: TextEdit,
    pub agencies: Vec<Agency>,
    pub policies: Vec<ListedPolicy>,
    pub form: Option<Form>,
    pub name: TextEdit,
    pub number: TextEdit,
    pub leaves_per_month: TextEdit,
    pub start_month: TextEdit,
    pub end_month: TextEdit,
    pub carry_forward: bool,
    pub max_carry_forward: TextEdit,
    pub month_carry_forward: bool,
    pub max_month_carry_forward: TextEdit,
    /// The selected agency, for the list keys.
    pub cursor: Cursor,
    pub table: TableState,
    /// The agency whose policy history shows over the list, and its policies.
    pub history_of: Option<i64>,
    pub history_rows: Vec<ListedPolicy>,
    pub history_cursor: Cursor,
    pub history: TableState,
}

impl Page {
    fn active_policy(&self, agency_id: i64) -> Option<&AgencyLeavePolicy> {
        self.policies
            .iter()
            .map(|l| &l.policy)
            .find(|p| p.agency_id == agency_id && p.active)
    }

    fn policy_input(&self) -> Result<PolicyInput, String> {
        fn num<T: std::str::FromStr>(e: &TextEdit, what: &str) -> Result<T, String> {
            e.text
                .trim()
                .parse()
                .map_err(|_| format!("{what} must be a number"))
        }
        Ok(PolicyInput {
            leaves_per_month: num(&self.leaves_per_month, "Leaves per month")?,
            leave_year_start_month: num(&self.start_month, "Leave year start month")?,
            leave_year_end_month: num(&self.end_month, "Leave year end month")?,
            carry_forward: self.carry_forward,
            max_carry_forward: num(&self.max_carry_forward, "Max carry forward")?,
            month_carry_forward: self.month_carry_forward,
            max_month_carry_forward: num(
                &self.max_month_carry_forward,
                "Max monthly carry forward",
            )?,
        })
    }
}

impl State {
    /// Reloads the agency list (for the search) and every policy.
    pub fn load_agencies(&mut self) {
        let loaded = self.db().agencies(&self.agencies.query.text).and_then(|a| {
            let p = self.db().leave_policies()?;
            Ok((a, p))
        });
        match loaded {
            Ok((a, p)) => (self.agencies.agencies, self.agencies.policies) = (a, p),
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
        if let Some(id) = self.agencies.history_of {
            self.show_policy_history(id);
        }
    }

    /// Opens `agency_id`'s policy history over the list and selects its row.
    pub fn show_policy_history(&mut self, agency_id: i64) {
        let p = &mut self.agencies;
        p.cursor.select(&p.agencies, |a| a.id == agency_id);
        if p.history_of != Some(agency_id) {
            p.history_cursor = Cursor::default();
        }
        p.history_of = Some(agency_id);
        p.history_rows = p
            .policies
            .iter()
            .filter(|l| l.policy.agency_id == agency_id)
            .cloned()
            .collect();
    }

    /// Esc: the form, then the policy history.
    pub fn agency_escape(&mut self) {
        if self.agencies.form.is_some() {
            self.close_agency_form();
        } else {
            self.agencies.history_of = None;
        }
    }

    pub fn open_agency_form(&mut self, agency: Option<&Agency>) {
        let p = &mut self.agencies;
        p.name = TextEdit::new(agency.map_or("", |a| &a.name));
        p.number = TextEdit::new(
            agency
                .and_then(|a| a.agency_number.as_deref())
                .unwrap_or(""),
        );
        p.form = Some(Form::Agency(agency.map(|a| a.id)));
        if let Some(a) = agency {
            p.cursor.select(&p.agencies, |x| x.id == a.id);
        }
        self.form_error = None;
    }

    pub fn open_policy_form(&mut self, agency: &Agency) {
        let p = &mut self.agencies;
        p.cursor.select(&p.agencies, |x| x.id == agency.id);
        let existing = p.active_policy(agency.id);
        let input = existing.map_or_else(PolicyInput::default, PolicyInput::from);
        p.form = Some(Form::Policy {
            agency_id: agency.id,
            agency_name: agency.name.clone(),
            policy_id: existing.map(|e| e.id),
        });
        p.leaves_per_month = TextEdit::new(input.leaves_per_month.to_string());
        p.start_month = TextEdit::new(input.leave_year_start_month.to_string());
        p.end_month = TextEdit::new(input.leave_year_end_month.to_string());
        p.carry_forward = input.carry_forward;
        p.max_carry_forward = TextEdit::new(input.max_carry_forward.to_string());
        p.month_carry_forward = input.month_carry_forward;
        p.max_month_carry_forward = TextEdit::new(input.max_month_carry_forward.to_string());
        self.form_error = None;
    }

    pub fn close_agency_form(&mut self) {
        self.agencies.form = None;
        self.form_error = None;
    }

    /// Saves the form. The saved agency's row is selected and in view, and nothing keeps the
    /// focus, so the list keys work again.
    pub fn save_agency_form(&mut self, tx: &mut Tx) {
        let Some(form) = self.agencies.form.clone() else {
            return;
        };
        let page = &self.agencies;
        let saved_id = match &form {
            Form::Agency(id) => *id,
            Form::Policy { agency_id, .. } => Some(*agency_id),
        };
        // The message, and the agency just created.
        let saved: Result<(String, Option<Agency>), String> = match form {
            Form::Agency(id) => {
                let input = AgencyInput {
                    name: page.name.text.clone(),
                    agency_number: page.number.text.clone(),
                };
                match id {
                    Some(id) => self
                        .db()
                        .update_agency(id, &input)
                        .map(|_| ("Agency updated".into(), None)),
                    None => self
                        .db()
                        .create_agency(&input)
                        .map(|a| (format!("Agency \"{}\" created", a.name), Some(a))),
                }
                .map_err(|e| e.to_string())
            }
            Form::Policy {
                agency_id,
                agency_name,
                policy_id,
            } => page.policy_input().and_then(|input| {
                match policy_id {
                    Some(id) => self.db().update_leave_policy(id, &input),
                    None => self.db().create_leave_policy(agency_id, &input),
                }
                .map(|_| (format!("Leave policy saved for {agency_name}"), None))
                .map_err(|e| e.to_string())
            }),
        };
        match saved {
            Ok((msg, created)) => {
                self.close_agency_form();
                self.load_agencies();
                tx.blur();
                let id = created.as_ref().map(|a| a.id).or(saved_id);
                let p = &mut self.agencies;
                if let Some(id) = id
                    && p.cursor.select(&p.agencies, |a| a.id == id)
                {
                    tx.scroll_into_view_in("agency-table", format!("agency-{id}"));
                }
                // As in the old app, a new agency goes straight on to its policy.
                if let Some(a) = created {
                    self.open_policy_form(&a);
                    tx.focus("leaves-per-month", true);
                }
                self.toast = Some(Toast::info(msg));
            }
            Err(e) => self.form_error = Some(e),
        }
    }

    pub fn ask_delete_agency(&mut self, agency: &Agency) {
        self.confirm = Some(Confirm {
            title: "Delete agency?".into(),
            body: format!(
                "Remove {} from active agencies? Its attendance, leave and policy history is kept. \
                 Agencies with active employees cannot be deleted; reassign or deactivate those employees first.",
                agency.name
            ),
            verb: "Delete agency".into(),
            action: Action::DeleteAgency(agency.id, agency.name.clone()),
        });
    }

    /// The agency list's keys.
    pub fn agency_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let p = &mut self.agencies;
        if p.history_of.is_some() {
            if p.history_cursor.step(cmd, p.history_rows.len(), 1)
                && let Some(l) = p.history_cursor.pick(&p.history_rows)
            {
                tx.scroll_into_view_in("policy-table", format!("policy-{}", l.policy.id));
            }
            return;
        }
        if p.cursor.step(cmd, p.agencies.len(), 1) {
            if let Some(a) = p.cursor.pick(&p.agencies) {
                tx.scroll_into_view_in("agency-table", format!("agency-{}", a.id));
            }
            return;
        }
        if cmd == Cmd::Filter {
            return tx.focus("agency-search", true);
        }
        if cmd == Cmd::New {
            self.open_agency_form(None);
            return tx.focus("agency-name", true);
        }
        let Some(a) = p.cursor.pick(&p.agencies).cloned() else {
            return;
        };
        match cmd {
            Cmd::Open => {
                self.open_agency_form(Some(&a));
                tx.focus("agency-name", true);
            }
            Cmd::Policy => {
                self.open_policy_form(&a);
                tx.focus("leaves-per-month", true);
            }
            Cmd::Delete => self.ask_delete_agency(&a),
            Cmd::History => self.show_policy_history(a.id),
            _ => {}
        }
    }

    pub fn delete_agency(&mut self, id: i64, name: &str) {
        match self.db().delete_agency(id) {
            Ok(()) => {
                if self.agencies.form == Some(Form::Agency(Some(id))) {
                    self.close_agency_form();
                }
                self.load_agencies();
                self.toast = Some(Toast::info(format!("Agency \"{name}\" removed")));
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }
}

fn input(
    k: &Kit,
    key: &str,
    label: &str,
    edit: &TextEdit,
    lens: fn(&mut State) -> &mut TextEdit,
) -> El {
    Field::new()
        .label(label)
        .control(
            TextInput::new(edit)
                .label(label)
                .width(None)
                .on_edit(lens)
                .on_submit(|s: &mut State, tx: &mut Tx| s.save_agency_form(tx))
                .build(k)
                .key(key),
        )
        .build(k)
}

fn months(p: &AgencyLeavePolicy) -> String {
    format!("{}–{}", p.leave_year_start_month, p.leave_year_end_month)
}

/// The yearly rule as before (#24 left it as is), after the month rule when it is not the
/// default "carry all".
fn carry(p: &AgencyLeavePolicy) -> String {
    let year = match (p.carry_forward, p.max_carry_forward) {
        (false, _) => "No".to_owned(),
        (true, m) if m > 0.0 => format!("Up to {m} days"),
        (true, _) => "No cap".into(),
    };
    match (p.month_carry_forward, p.max_month_carry_forward) {
        (false, _) => "Lapses each month".into(),
        (true, m) if m > 0.0 => format!("Monthly up to {m} days · yearly: {year}"),
        _ => year,
    }
}

/// The policy columns both tables share.
fn policy_cell(p: Option<&AgencyLeavePolicy>, col: &str) -> Cell {
    let Some(p) = p else {
        return Cell::text(if col == "leaves" { "No policy" } else { "" }).muted();
    };
    match col {
        "leaves" => Cell::text(p.leaves_per_month.to_string()).mono(),
        "year" => Cell::text(months(p)).mono(),
        _ => Cell::text(carry(p)),
    }
}

fn policy_columns(t: DataTable) -> DataTable {
    t.fit(
        "leaves",
        "Leaves/month",
        [DAYS[0], DAYS[1], "No policy"],
        Align::End,
    )
    .fit("year", "Leave year", ["12–12"], Align::End)
    .column("carry", "Carry forward", 0.0, Align::Start)
}

pub fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.agencies;
    if let Some(id) = p.history_of {
        history_modal(s, k, id, layer);
    }
    if let Some(form) = &p.form {
        form_modal(s, k, form, layer);
    }
    let page = col().key("agencies").w_full().gap(16.0).child(heading(
        k,
        "page-title",
        "Agencies & leave policies",
    ));
    let tools = vec![
        search(
            k,
            "agency-search",
            "Search agencies",
            &p.query,
            |s| &mut s.agencies.query,
            State::load_agencies,
        ),
        Button::new("Add agency")
            .variant(ButtonVariant::Contrast)
            .control_size(ControlSize::Large)
            .on_press_tx(|s: &mut State, tx: &mut Tx| {
                s.open_agency_form(None);
                tx.focus("agency-name", true);
            })
            .build(k)
            .key("add-agency"),
    ];
    let page = page.child(panel(
        k,
        "agency-panel",
        "Agencies",
        Some(p.agencies.len()),
        tools,
        agency_table(s, k),
    ));
    crate::widgets::screen(s, "agencies-scroll", page)
}

fn form_modal(s: &State, k: &Kit, form: &Form, layer: &mut Vec<El>) {
    let p = &s.agencies;
    let (title, mut fields) = match form {
        Form::Agency(id) => (
            if id.is_some() {
                "Edit agency".to_owned()
            } else {
                "Add agency".to_owned()
            },
            vec![
                input(k, "agency-name", "Agency name", &p.name, |s| {
                    &mut s.agencies.name
                }),
                input(
                    k,
                    "agency-number",
                    "Agency number (optional)",
                    &p.number,
                    |s| &mut s.agencies.number,
                ),
            ],
        ),
        Form::Policy { agency_name, .. } => (
            format!("Leave policy for {agency_name}"),
            vec![
                input(
                    k,
                    "leaves-per-month",
                    "Leaves per month",
                    &p.leaves_per_month,
                    |s| &mut s.agencies.leaves_per_month,
                ),
                row()
                    .key("leave-year")
                    .w_full()
                    .gap(8.0)
                    .child(col().grow(1.0).child(input(
                        k,
                        "start-month",
                        "Leave year start month (1–12)",
                        &p.start_month,
                        |s| &mut s.agencies.start_month,
                    )))
                    .child(col().grow(1.0).child(input(
                        k,
                        "end-month",
                        "Leave year end month (1–12)",
                        &p.end_month,
                        |s| &mut s.agencies.end_month,
                    ))),
                Switch::new(p.month_carry_forward)
                    .label("Carry unused leave into the next month")
                    .on_toggle(|s: &mut State| {
                        let p = &mut s.agencies;
                        p.month_carry_forward = !p.month_carry_forward;
                        // Year carry needs month carry.
                        p.carry_forward &= p.month_carry_forward;
                    })
                    .build(k)
                    .key("month-carry-forward"),
                input(
                    k,
                    "max-month-carry-forward",
                    "Max days carried to the next month (0 = no cap)",
                    &p.max_month_carry_forward,
                    |s| &mut s.agencies.max_month_carry_forward,
                ),
            ],
        ),
    };
    if matches!(form, Form::Policy { .. }) {
        if p.month_carry_forward {
            fields.push(
                Switch::new(p.carry_forward)
                    .label("Carry unused leave into the next leave year")
                    .on_toggle(|s: &mut State| s.agencies.carry_forward = !s.agencies.carry_forward)
                    .build(k)
                    .key("carry-forward"),
            );
            fields.push(input(
                k,
                "max-carry-forward",
                "Max carry forward days (0 = no cap)",
                &p.max_carry_forward,
                |s| &mut s.agencies.max_carry_forward,
            ));
        } else {
            fields.push(muted(
                k,
                "carry-forward-off",
                "Yearly carry forward needs monthly carry forward.",
            ));
        }
        if let Ok(input) = p.policy_input() {
            fields.push(muted(k, "carry-summary", carry_summary(&input)));
        }
    }
    FormModal::new("agency-form", title, State::close_agency_form)
        .children(fields)
        .save("Save", State::save_agency_form)
        .build(s, k, layer);
}

fn agency_table(s: &State, k: &Kit) -> El {
    let p = &s.agencies;
    let empty = if p.query.text.trim().is_empty() {
        "No agencies yet. Add one to get started."
    } else {
        "No agencies match the search."
    };
    let t = DataTable::new(
        "agency-table",
        (|s| &s.agencies.table, |s| &mut s.agencies.table),
        |s| s.agencies.agencies.len(),
        |s, i| format!("agency-{}", s.agencies.agencies[i].id),
    )
    .column("name", "Name", 0.0, Align::Start)
    .fit(
        "code",
        "Code",
        p.agencies.iter().filter_map(|a| a.agency_number.as_deref()),
        Align::Start,
    );
    policy_columns(t)
        .cells(|s, i, col| {
            let p = &s.agencies;
            let a = &p.agencies[i];
            match col {
                "name" => Cell::text(&a.name),
                "code" => Cell::text(a.agency_number.clone().unwrap_or_default()),
                _ => policy_cell(p.active_policy(a.id), col),
            }
        })
        .actions(270.0, |s, i, k| {
            let a = &s.agencies.agencies[i];
            let (edit, pol, del, id) = (a.clone(), a.clone(), a.clone(), a.id);
            vec![
                row_button_tx(k, "edit", "Edit", move |s, tx| {
                    s.open_agency_form(Some(&edit));
                    tx.focus("agency-name", true);
                }),
                row_button_tx(k, "policy", "Policy", move |s, tx| {
                    s.open_policy_form(&pol);
                    tx.focus("leaves-per-month", true);
                }),
                row_button(k, "history", "History", move |s| s.show_policy_history(id)),
                row_button(k, "delete", "Delete", move |s| s.ask_delete_agency(&del)),
            ]
        })
        .selection(p.cursor.row, |s, i| s.agencies.cursor.row = i)
        .empty(empty)
        .fill()
        .build(s, k)
}

/// `agency_id`'s policies, newest first, over the list.
fn history_modal(s: &State, k: &Kit, agency_id: i64, layer: &mut Vec<El>) {
    let p = &s.agencies;
    let name = p
        .agencies
        .iter()
        .find(|a| a.id == agency_id)
        .map_or("", |a| a.name.as_str());
    let table = policy_columns(DataTable::new(
        "policy-table",
        (|s| &s.agencies.history, |s| &mut s.agencies.history),
        |s| s.agencies.history_rows.len(),
        |s, i| format!("policy-{}", s.agencies.history_rows[i].policy.id),
    ))
    .fit("status", "Status", ["Active", "Replaced"], Align::Start)
    .fit("created", "Created (UTC)", [SECOND], Align::End)
    .low()
    .cells(|s, i, col| {
        let p = &s.agencies.history_rows[i].policy;
        match col {
            "status" if p.active => Cell::text("Active"),
            "status" => Cell::text("Replaced").muted(),
            "created" => Cell::text(p.created_at.to_string()).mono().muted(),
            _ => policy_cell(Some(p), col),
        }
    })
    .selection(p.history_cursor.row, |s, i| {
        s.agencies.history_cursor.row = i
    })
    .empty("No leave policy yet. Press p on the agency to add one.")
    .build(s, k);
    FormModal::new(
        "policy-history",
        format!("Policy history: {name} ({})", p.history_rows.len()),
        |s| s.agencies.history_of = None,
    )
    .width(820.0)
    .child(table)
    .build(s, k, layer);
}
