//! The flag review page: status filter chips with counts, the flag list and the review form.
//! Flags came from the mobile app, so none are created here. The rules live in core.

use rune::{Align, El, TextEdit, Tx, col, text};
use rune_kit::{Button, ButtonVariant, Cell, Field, Kit, TableState, TextInput};
use worksy_core::models::FlagStatus;
use worksy_core::{FlagCounts, ListedFlag};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{Action, State, heading};
use crate::widgets::{
    Confirm, DataTable, FormModal, MINUTE, Panel, Toast, row_button, row_button_tx,
};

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
        let p = &mut self.flags;
        p.cursor.select(&p.list, |x| x.flag.id == f.flag.id);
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

    /// Resolves the flag under review with its note, keeping its row selected while the filter
    /// still lists it.
    pub fn resolve_reviewed_flag(&mut self, tx: &mut Tx) {
        let p = &self.flags;
        let Some(f) = p
            .review
            .and_then(|id| p.list.iter().find(|f| f.flag.id == id))
            .cloned()
        else {
            return;
        };
        self.set_flag_status(&f, FlagStatus::Resolved);
        tx.blur();
        let p = &mut self.flags;
        let id = f.flag.id;
        if p.cursor.select(&p.list, |x| x.flag.id == id) {
            tx.scroll_into_view_in("flag-table", format!("flag-{id}"));
        }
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

pub fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.flags;
    if let Some(f) = p
        .review
        .and_then(|id| p.list.iter().find(|f| f.flag.id == id))
    {
        review_modal(s, k, f, layer);
    }
    let mut page = col()
        .key("flags")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Flags"));
    let chips = FILTERS
        .iter()
        .map(|&status| {
            Button::new(format!("{} ({})", title(status), p.counts.of(status)))
                .variant(if status == p.filter {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Neutral
                })
                .on_press(move |s: &mut State| s.filter_flags(status))
                .build(k)
                .key(format!(
                    "filter-{}",
                    title(status).to_lowercase().replace(' ', "-")
                ))
        })
        .collect();
    page = page.child(
        Panel::new("flag-panel")
            .count(p.list.len())
            .centre(chips)
            .footer(
                vec![crate::export::button(k, "flag-export", |_| {
                    crate::export::What::Flags
                })],
                Vec::new(),
            )
            .build(k, flag_table(s, k)),
    );
    crate::widgets::screen(s, "flags-scroll", page)
}

fn review_modal(s: &State, k: &Kit, f: &ListedFlag, layer: &mut Vec<El>) {
    let status_button = |label: &str, key: &str, status: FlagStatus| {
        let f = f.clone();
        Button::new(label)
            .variant(ButtonVariant::Neutral)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.set_flag_status(&f, status);
                tx.blur();
            })
            .build(k)
            .key(key)
    };
    FormModal::new(
        "flag-form",
        format!("Review {}'s flag for {}", f.employee_name, f.flag.date),
        State::close_flag_review,
    )
    .width(520.0)
    .child(
        text(format!("Reason: \u{201c}{}\u{201d}", f.flag.reason))
            .key("flag-reason")
            .font(k.ty.body)
            .color(k.c.text_base)
            .wrap()
            .w_full(),
    )
    .child(
        Field::new()
            .label("Resolution note")
            .control(
                TextInput::new(&s.flags.note)
                    .label("Resolution note")
                    .width(None)
                    .on_edit(|s: &mut State| &mut s.flags.note)
                    .on_submit(|s: &mut State, tx: &mut Tx| s.resolve_reviewed_flag(tx))
                    .build(k)
                    .key("flag-note"),
            )
            .build(k),
    )
    .action(status_button("Open", "form-open", FlagStatus::Open))
    .action(status_button(
        "Under review",
        "form-review",
        FlagStatus::UnderReview,
    ))
    .save("Resolve", State::resolve_reviewed_flag)
    .build(s, k, layer);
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
    .date("date", "Date")
    .column("reason", "Reason", 0.0, Align::Start)
    .fit(
        "status",
        "Status",
        FlagStatus::ALL.iter().map(|&f| title(Some(f))),
        Align::Start,
    )
    .column("by", "Resolved by", 120.0, Align::Start)
    .fit("at", "Resolved at (UTC)", [MINUTE], Align::End)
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
    .actions(176.0, |s, i, k| {
        let f = s.flags.list[i].clone();
        let (review, quick) = (f.clone(), f.clone());
        let (label, status) = if f.flag.status == FlagStatus::Resolved {
            ("Reopen", FlagStatus::Open)
        } else {
            ("Resolve", FlagStatus::Resolved)
        };
        vec![
            row_button_tx(k, "review", "Review", move |s, tx| {
                s.open_flag_review(&review);
                tx.focus("flag-note", true);
            }),
            row_button(k, "quick", label, move |s| {
                s.set_flag_status(&quick, status)
            }),
        ]
    })
    .selection(p.cursor.row, |s, i| s.flags.cursor.row = i)
    .empty(empty)
    .fill()
    .build(s, k)
}
