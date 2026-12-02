//! The agencies and leave policies page: search, the agency list, the agency and policy
//! forms, and every policy. The rules live in core.

use rune::{El, ScrollSpec, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Field, Kit, Switch, TextInput};
use worksy_core::models::{Agency, AgencyLeavePolicy};
use worksy_core::{AgencyInput, ListedPolicy, PolicyInput};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{Action, State, error_line, heading, muted};
use crate::widgets::{Confirm, Toast};

/// The open form, shown above the list.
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
    /// The selected agency, for the list keys.
    pub cursor: Cursor,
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
        self.form_error = None;
    }

    pub fn open_policy_form(&mut self, agency: &Agency) {
        let p = &mut self.agencies;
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
        self.form_error = None;
    }

    pub fn close_agency_form(&mut self) {
        self.agencies.form = None;
        self.form_error = None;
    }

    pub fn save_agency_form(&mut self) {
        let Some(form) = self.agencies.form.clone() else {
            return;
        };
        let page = &self.agencies;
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
                // As in the old app, a new agency goes straight on to its policy.
                if let Some(a) = created {
                    self.open_policy_form(&a);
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
        if p.cursor.step(cmd, p.agencies.len(), 1) {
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
                .on_submit(|s: &mut State, _: &mut Tx| s.save_agency_form())
                .build(k)
                .key(key),
        )
        .build(k)
}

fn small(k: &Kit, t: impl Into<String>, w: f32) -> El {
    text(t.into()).font(k.ty.body).color(k.c.text_base).w(w)
}

fn months(p: &AgencyLeavePolicy) -> String {
    format!("{}–{}", p.leave_year_start_month, p.leave_year_end_month)
}

fn carry(p: &AgencyLeavePolicy) -> String {
    match (p.carry_forward, p.max_carry_forward) {
        (false, _) => "No carry forward".into(),
        (true, m) if m > 0.0 => format!("Carry forward up to {m} days"),
        (true, _) => "Carry forward, no cap".into(),
    }
}

pub fn page(s: &State, k: &Kit) -> El {
    let p = &s.agencies;
    let mut page = col()
        .key("agencies")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Agencies & leave policies"))
        .child(
            row()
                .key("agency-toolbar")
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    TextInput::new(&p.query)
                        .label("Search agencies")
                        .placeholder("Search agencies")
                        .width(Some(320.0))
                        .on_edit(|s: &mut State| &mut s.agencies.query)
                        .on_change(|s: &mut State, _: &mut Tx| s.load_agencies())
                        .build(k)
                        .key("agency-search"),
                )
                .child(
                    Button::new("Add agency")
                        .variant(ButtonVariant::Contrast)
                        .on_press(|s: &mut State| s.open_agency_form(None))
                        .build(k)
                        .key("add-agency"),
                ),
        );
    if let Some(form) = &p.form {
        page = page.child(form_panel(s, k, form));
    }
    page = page.child(agency_list(s, k)).child(policy_list(s, k));
    col()
        .key("agencies-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(page)
}

fn form_panel(s: &State, k: &Kit, form: &Form) -> El {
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
            // New policy fields (#24's month carry) go in this list.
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
                Switch::new(p.carry_forward)
                    .label("Carry unused leave into the next leave year")
                    .on_toggle(|s: &mut State| s.agencies.carry_forward = !s.agencies.carry_forward)
                    .build(k)
                    .key("carry-forward"),
                input(
                    k,
                    "max-carry-forward",
                    "Max carry forward days (0 = no cap)",
                    &p.max_carry_forward,
                    |s| &mut s.agencies.max_carry_forward,
                ),
            ],
        ),
    };
    fields.extend(error_line(s, k));
    col()
        .key("agency-form")
        .w(480.0)
        .gap(12.0)
        .padding(16.0)
        .fill(k.c.layer_01)
        .child(
            text(title)
                .key("form-title")
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .children(fields)
        .child(
            row()
                .key("form-actions")
                .gap(8.0)
                .justify_end()
                .w_full()
                .child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::Ghost)
                        .on_press(|s: &mut State| s.close_agency_form())
                        .build(k)
                        .key("form-cancel"),
                )
                .child(
                    Button::new("Save")
                        .variant(ButtonVariant::Contrast)
                        .on_press(|s: &mut State| s.save_agency_form())
                        .build(k)
                        .key("form-save"),
                ),
        )
}

fn agency_list(s: &State, k: &Kit) -> El {
    let p = &s.agencies;
    let mut list = col().key("agency-list").w_full().gap(4.0).child(
        text("Agencies")
            .key("agencies-title")
            .font(k.ty.ui_medium)
            .color(k.c.text_base),
    );
    if p.agencies.is_empty() {
        let note = if p.query.text.trim().is_empty() {
            "No agencies yet. Add one to get started."
        } else {
            "No agencies match the search."
        };
        return list.child(muted(k, "agencies-empty", note));
    }
    for (i, a) in p.agencies.iter().enumerate() {
        let policy = p.active_policy(a.id);
        let (accrual, year, carry) = match policy {
            Some(p) => (
                format!("{} leaves/month", p.leaves_per_month),
                months(p),
                carry(p),
            ),
            None => ("No policy".into(), String::new(), String::new()),
        };
        let key = format!("agency-{}", a.id);
        let (edit, pol, del) = (a.clone(), a.clone(), a.clone());
        let mut line = row();
        if p.cursor.on(i, p.agencies.len()) {
            line = line.fill(k.c.layer_01);
        }
        list = list.child(
            line.key(key.clone())
                .w_full()
                .gap(8.0)
                .items_center()
                .child(small(k, a.name.clone(), 200.0))
                .child(small(k, a.agency_number.clone().unwrap_or_default(), 120.0))
                .child(small(k, accrual, 140.0))
                .child(small(k, year, 60.0))
                .child(text(carry).font(k.ty.body).color(k.c.text_muted).grow(1.0))
                .child(
                    Button::new("Edit")
                        .variant(ButtonVariant::Ghost)
                        .on_press(move |s: &mut State| s.open_agency_form(Some(&edit)))
                        .build(k)
                        .key(format!("{key}-edit")),
                )
                .child(
                    Button::new("Policy")
                        .variant(ButtonVariant::Ghost)
                        .on_press(move |s: &mut State| s.open_policy_form(&pol))
                        .build(k)
                        .key(format!("{key}-policy")),
                )
                .child(
                    Button::new("Delete")
                        .variant(ButtonVariant::Ghost)
                        .on_press(move |s: &mut State| s.ask_delete_agency(&del))
                        .build(k)
                        .key(format!("{key}-delete")),
                ),
        );
    }
    list
}

fn policy_list(s: &State, k: &Kit) -> El {
    let mut list = col().key("policy-list").w_full().gap(4.0).child(
        text("All leave policies")
            .key("policies-title")
            .font(k.ty.ui_medium)
            .color(k.c.text_base),
    );
    for l in &s.agencies.policies {
        let p = &l.policy;
        list = list.child(
            row()
                .key(format!("policy-{}", p.id))
                .w_full()
                .gap(8.0)
                .child(small(k, l.agency_name.clone(), 200.0))
                .child(small(
                    k,
                    format!("{} leaves/month", p.leaves_per_month),
                    140.0,
                ))
                .child(small(k, months(p), 60.0))
                .child(small(k, carry(p), 240.0))
                .child(small(k, if p.active { "Active" } else { "Replaced" }, 80.0))
                .child(
                    text(format!("{} UTC", p.created_at))
                        .font(k.ty.body)
                        .color(k.c.text_muted),
                ),
        );
    }
    list
}
