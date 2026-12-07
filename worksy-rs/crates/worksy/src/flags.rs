//! The flag review page: status filter chips with counts, the flag list and the review form.
//! Flags came from the mobile app, so none are created here. The rules live in core.

use rune::{Align, El, ScrollSpec, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Cell, Field, Kit, TableState, TextInput};
use worksy_core::models::FlagStatus;
use worksy_core::{FlagCounts, ListedFlag};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{Action, State, error_line, heading};
use crate::widgets::{Confirm, DataTable, Toast, panel, row_button};

/// The filter chips, in order; `None` is all flags.
pub const FILTERS: [Option<FlagStatus>; 4] = [
    None,
    Some(FlagStatus::Open),
    Some(FlagStatus::UnderReview),
    Some(FlagStatus::Resolved),
];

fn title(status: Option<FlagStatus>) -> &'static str {
    match status {
        None => "All",
        Some(FlagStatus::Open) => "Open",
        Some(FlagStatus::UnderReview) => "Under review",
        Some(FlagStatus::Resolved) => "Resolved",
    }
}

#[derive(Default)]
pub struct Page {
    pub filter: Option<FlagStatus>,
    pub list: Vec<ListedFlag>,
    pub counts: FlagCounts,
    /// The flag the review form is open for.
    pub review: Option<i64>,
    pub note: TextEdit,
    pub cursor: Cursor,
    pub table: TableState,
}

impl State {
    pub fn load_flags(&mut self) {
        let loaded = self
            .db()
            .flags(self.flags.filter)
            .and_then(|l| Ok((l, self.db().flag_counts()?)));
        match loaded {
            Ok((l, c)) => (self.flags.list, self.flags.counts) = (l, c),
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    pub fn filter_flags(&mut self, status: Option<FlagStatus>) {
        self.flags.filter = status;
        self.flags.cursor = Cursor::default();
        self.load_flags();
    }

    pub fn open_flag_review(&mut self, f: &ListedFlag) {
        self.flags.review = Some(f.flag.id);
        self.flags.note = TextEdit::new(f.flag.resolution_note.as_deref().unwrap_or(""));
        self.form_error = None;
    }

    pub fn close_flag_review(&mut self) {
        self.flags.review = None;
        self.form_error = None;
    }

    /// Changes the flag's status, with the review form's note when it is open for this flag.
    /// Taking a resolved flag back asks first.
    pub fn set_flag_status(&mut self, f: &ListedFlag, status: FlagStatus) {
        if f.flag.status == FlagStatus::Resolved && status != FlagStatus::Resolved {
            self.confirm = Some(Confirm {
                title: "Reopen flag?".into(),
                body: format!(
                    "{}'s flag for {} is resolved. Move it back to {}?",
                    f.employee_name,
                    f.flag.date,
                    title(Some(status)).to_lowercase()
                ),
                verb: "Reopen flag".into(),
                action: Action::SetFlagStatus(f.flag.id, status),
            });
            return;
        }
        self.apply_flag_status(f.flag.id, status);
    }

    pub fn apply_flag_status(&mut self, id: i64, status: FlagStatus) {
        let note = if self.flags.review == Some(id) {
            self.flags.note.text.clone()
        } else {
            String::new()
        };
        let by = self.session.as_ref().map_or("", |s| s.username.as_str());
        match self.db().update_flag_status(id, status, &note, by) {
            Ok(_) => {
                if self.flags.review == Some(id) {
                    self.close_flag_review();
                }
                self.load_flags();
                self.toast = Some(Toast::info(format!(
                    "Flag marked {}",
                    title(Some(status)).to_lowercase()
                )));
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    /// The flag list's keys.
    pub fn flag_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let p = &mut self.flags;
        if p.cursor.step(cmd, p.list.len(), 1) {
            if let Some(f) = p.cursor.pick(&p.list) {
                tx.scroll_into_view_in("flag-table", format!("flag-{}", f.flag.id));
            }
            return;
        }
        if cmd == Cmd::NextFilter {
            let i = FILTERS.iter().position(|&f| f == p.filter).unwrap_or(0);
            return self.filter_flags(FILTERS[(i + 1) % FILTERS.len()]);
        }
        let Some(f) = p.cursor.pick(&p.list).cloned() else {
            return;
        };
        match cmd {
            Cmd::Open => {
                self.open_flag_review(&f);
                tx.focus("flag-note", true);
            }
            Cmd::SetFlag(status) => self.set_flag_status(&f, status),
            _ => {}
        }
    }
}

pub fn page(s: &State, k: &Kit) -> El {
    let p = &s.flags;
    let mut page = col()
        .key("flags")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Flags"));
    if let Some(f) = p
        .review
        .and_then(|id| p.list.iter().find(|f| f.flag.id == id))
    {
        page = page.child(review_panel(s, k, f));
    }
    let chips = FILTERS
        .iter()
        .map(|&status| {
            Button::new(format!("{} ({})", title(status), p.counts.of(status)))
                .variant(if status == p.filter {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Ghost
                })
                .on_press(move |s: &mut State| s.filter_flags(status))
                .build(k)
                .key(format!(
                    "filter-{}",
                    title(status).to_lowercase().replace(' ', "-")
                ))
        })
        .chain([crate::export::button(k, "flag-export", |_| {
            crate::export::What::Flags
        })])
        .collect();
    page = page.child(panel(
        k,
        "flag-panel",
        "Attendance flags",
        Some(p.list.len()),
        chips,
        flag_table(s, k),
    ));
    col()
        .key("flags-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(page)
}

fn review_panel(s: &State, k: &Kit, f: &ListedFlag) -> El {
    let status_button = |label: &str, key: &str, status: FlagStatus, variant| {
        let f = f.clone();
        Button::new(label)
            .variant(variant)
            .on_press(move |s: &mut State| s.set_flag_status(&f, status))
            .build(k)
            .key(key)
    };
    let mut fields = vec![
        text(format!("Reason: \u{201c}{}\u{201d}", f.flag.reason))
            .key("flag-reason")
            .font(k.ty.body)
            .color(k.c.text_base)
            .wrap()
            .w_full(),
        Field::new()
            .label("Resolution note")
            .control(
                TextInput::new(&s.flags.note)
                    .label("Resolution note")
                    .width(None)
                    .on_edit(|s: &mut State| &mut s.flags.note)
                    .build(k)
                    .key("flag-note"),
            )
            .build(k),
    ];
    fields.extend(error_line(s, k));
    col()
        .key("flag-form")
        .w(520.0)
        .gap(12.0)
        .padding(16.0)
        .fill(k.c.layer_01)
        .child(
            text(format!(
                "Review {}'s flag for {}",
                f.employee_name, f.flag.date
            ))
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
                        .on_press(|s: &mut State| s.close_flag_review())
                        .build(k)
                        .key("form-cancel"),
                )
                .child(status_button(
                    "Open",
                    "form-open",
                    FlagStatus::Open,
                    ButtonVariant::Ghost,
                ))
                .child(status_button(
                    "Under review",
                    "form-review",
                    FlagStatus::UnderReview,
                    ButtonVariant::Ghost,
                ))
                .child(status_button(
                    "Resolve",
                    "form-resolve",
                    FlagStatus::Resolved,
                    ButtonVariant::Contrast,
                )),
        )
}

fn flag_table(s: &State, k: &Kit) -> El {
    let p = &s.flags;
    let empty = match p.filter {
        None => "No attendance flags. Flags were raised from the mobile app, which is no longer \
                 used, so new ones are not created here."
            .to_owned(),
        status => format!("No {} flags.", title(status).to_lowercase()),
    };
    DataTable::new(
        "flag-table",
        (|s| &s.flags.table, |s| &mut s.flags.table),
        |s| s.flags.list.len(),
        |s, i| format!("flag-{}", s.flags.list[i].flag.id),
    )
    .column("employee", "Employee", 0.0, Align::Start)
    .column("date", "Date", 100.0, Align::End)
    .column("reason", "Reason", 0.0, Align::Start)
    .column("status", "Status", 110.0, Align::Start)
    .column("by", "Resolved by", 100.0, Align::Start)
    .column("at", "Resolved at (UTC)", 150.0, Align::End)
    .cells(|s, i, col| {
        let l = &s.flags.list[i];
        let f = &l.flag;
        match col {
            "employee" => Cell::text(&l.employee_name),
            "date" => Cell::text(f.date.to_string()).mono(),
            "reason" => Cell::text(&f.reason),
            "status" => Cell::text(title(Some(f.status))),
            "by" => Cell::text(f.resolved_by.clone().unwrap_or_default()),
            _ => Cell::text(
                f.resolved_at
                    .map(|t| t.0.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_default(),
            )
            .mono()
            .muted(),
        }
    })
    .actions(170.0, |s, i, k| {
        let f = s.flags.list[i].clone();
        let (review, quick) = (f.clone(), f.clone());
        let (label, status) = if f.flag.status == FlagStatus::Resolved {
            ("Reopen", FlagStatus::Open)
        } else {
            ("Resolve", FlagStatus::Resolved)
        };
        vec![
            row_button(k, "review", "Review", move |s| s.open_flag_review(&review)),
            row_button(k, "quick", label, move |s| {
                s.set_flag_status(&quick, status)
            }),
        ]
    })
    .selection(p.cursor.row, |s, i| s.flags.cursor.row = i)
    .empty(empty)
    .build(s, k)
}
