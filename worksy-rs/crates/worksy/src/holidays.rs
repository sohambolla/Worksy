//! The holiday screen: holidays by year; add, rename, move and remove.

use rune::{El, ScrollSpec, TextEdit, Tx, col, row, text};
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, Checkbox, Field, Kit, TextInput};
use worksy_core::models::{Date, Holiday, HolidayKind};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{Action, State, error_line, heading, muted};
use crate::widgets::{Confirm, Toast};

/// The holiday screen's state.
#[derive(Default)]
pub struct Holidays {
    pub year: i32,
    pub list: Vec<Holiday>,
    /// The holiday the form edits; `None` adds a new one.
    pub editing: Option<i64>,
    pub date: TextEdit,
    pub name: TextEdit,
    pub optional: bool,
    /// The selected holiday, for the list keys.
    pub cursor: Cursor,
}

impl State {
    /// Loads `year`'s holidays.
    pub fn show_holidays(&mut self, year: i32) {
        self.holidays.year = year;
        match self.db().holidays(year) {
            Ok(list) => self.holidays.list = list,
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    pub fn edit_holiday(&mut self, id: i64) {
        let Some(h) = self.holidays.list.iter().find(|h| h.id == id) else {
            return;
        };
        self.holidays.date = TextEdit::new(h.date.to_string());
        self.holidays.name = TextEdit::new(h.name.clone());
        self.holidays.optional = h.kind == HolidayKind::Optional;
        self.holidays.editing = Some(id);
        self.form_error = None;
    }

    pub fn clear_holiday_form(&mut self) {
        let h = &mut self.holidays;
        h.editing = None;
        h.date.clear();
        h.name.clear();
        h.optional = false;
        self.form_error = None;
    }

    /// Adds the form's holiday, or saves the one being edited. Shows its year after.
    pub fn save_holiday(&mut self) {
        let h = &self.holidays;
        let Ok(date) = h.date.text.trim().parse::<Date>() else {
            self.form_error = Some("Date must be a real date written YYYY-MM-DD".into());
            return;
        };
        let kind = if h.optional {
            HolidayKind::Optional
        } else {
            HolidayKind::Standard
        };
        let saved = match h.editing {
            Some(id) => self
                .db()
                .update_holiday(id, date, &h.name.text, kind)
                .map(|()| "Holiday saved"),
            None => self
                .db()
                .add_holiday(date, &h.name.text, kind)
                .map(|_| "Holiday added"),
        };
        match saved {
            Ok(msg) => {
                self.clear_holiday_form();
                self.toast = Some(Toast::info(msg));
                self.show_holidays(date.year());
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    pub fn ask_remove_holiday(&mut self, id: i64) {
        let Some(h) = self.holidays.list.iter().find(|h| h.id == id) else {
            return;
        };
        self.confirm = Some(Confirm {
            title: "Remove holiday?".into(),
            body: format!("{} on {} becomes a normal day again.", h.name, h.date),
            verb: "Remove".into(),
            action: Action::RemoveHoliday(id),
        });
    }

    /// The holiday list's keys.
    pub fn holiday_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let h = &mut self.holidays;
        if h.cursor.step(cmd, h.list.len(), 1) {
            return;
        }
        let year = h.year;
        let id = h.cursor.pick(&h.list).map(|x| x.id);
        match (cmd, id) {
            (Cmd::PrevYear, _) => self.show_holidays(year - 1),
            (Cmd::NextYear, _) => self.show_holidays(year + 1),
            (Cmd::ThisYear, _) => self.show_holidays(worksy_core::today().year()),
            (Cmd::New, _) => {
                self.clear_holiday_form();
                tx.focus("holiday-date", true);
            }
            (Cmd::Open, Some(id)) => {
                self.edit_holiday(id);
                tx.focus("holiday-name", true);
            }
            (Cmd::Delete, Some(id)) => self.ask_remove_holiday(id),
            _ => {}
        }
    }

    pub fn remove_holiday(&mut self, id: i64) {
        match self.db().remove_holiday(id) {
            Ok(()) => {
                if self.holidays.editing == Some(id) {
                    self.clear_holiday_form();
                }
                self.toast = Some(Toast::info("Holiday removed"));
                self.show_holidays(self.holidays.year);
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }
}

fn year_bar(s: &State, k: &Kit) -> El {
    let year = s.holidays.year;
    row()
        .key("year-bar")
        .gap(8.0)
        .items_center()
        .child(
            Button::new(format!("‹ {}", year - 1))
                .variant(ButtonVariant::Ghost)
                .on_press(move |s: &mut State| s.show_holidays(year - 1))
                .build(k)
                .key("year-prev"),
        )
        .child(
            text(year.to_string())
                .key("year")
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(
            Button::new(format!("{} ›", year + 1))
                .variant(ButtonVariant::Ghost)
                .on_press(move |s: &mut State| s.show_holidays(year + 1))
                .build(k)
                .key("year-next"),
        )
}

fn form(s: &State, k: &Kit) -> El {
    let h = &s.holidays;
    let input = |key: &str,
                 label: &str,
                 placeholder: &str,
                 edit: &TextEdit,
                 width: f32,
                 lens: fn(&mut State) -> &mut TextEdit| {
        // A Field fills its parent's width, so give it a column of its own.
        col().w(width).child(
            Field::new()
                .label(label)
                .control(
                    TextInput::new(edit)
                        .label(label)
                        .placeholder(placeholder)
                        .width(None)
                        .on_edit(lens)
                        .on_submit(|s: &mut State, _: &mut Tx| s.save_holiday())
                        .build(k)
                        .key(key),
                )
                .build(k),
        )
    };
    let mut fields = row()
        .key("holiday-form")
        .gap(12.0)
        .items_end()
        .child(input(
            "holiday-date",
            "Date",
            "2026-01-26",
            &h.date,
            140.0,
            |s| &mut s.holidays.date,
        ))
        .child(input(
            "holiday-name",
            "Name",
            "Republic Day",
            &h.name,
            260.0,
            |s| &mut s.holidays.name,
        ))
        .child(
            Checkbox::new(h.optional)
                .label("Optional (stays a working day)")
                .on_toggle(|s: &mut State| s.holidays.optional = !s.holidays.optional)
                .build(k)
                .key("holiday-optional"),
        )
        .child(
            Button::new(if h.editing.is_some() {
                "Save"
            } else {
                "Add holiday"
            })
            .variant(ButtonVariant::Contrast)
            .on_press(|s: &mut State| s.save_holiday())
            .build(k)
            .key("holiday-save"),
        );
    if h.editing.is_some() {
        fields = fields.child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.clear_holiday_form())
                .build(k)
                .key("holiday-cancel"),
        );
    }
    let mut form = col().key("holiday-editor").gap(8.0).child(fields);
    if let Some(e) = error_line(s, k) {
        form = form.child(e);
    }
    form
}

fn holiday_row(h: &Holiday, editing: bool, selected: bool, k: &Kit) -> El {
    let id = h.id;
    let (kind, variant) = match h.kind {
        HolidayKind::Standard => ("Holiday", BadgeVariant::Accent),
        HolidayKind::Optional => ("Optional", BadgeVariant::Subtle),
    };
    let cell = |t: String, w: f32| text(t).font(k.ty.body).color(k.c.text_base).w(w);
    let mut r = row()
        .key(format!("holiday-{id}"))
        .w_full()
        .gap(12.0)
        .py(4.0)
        .items_center()
        .child(cell(h.date.to_string(), 96.0))
        .child(cell(h.date.0.format("%a").to_string(), 36.0))
        .child(
            text(h.name.clone())
                .font(k.ty.body)
                .color(k.c.text_base)
                .grow(1.0),
        )
        .child(Badge::new(kind).variant(variant).build(k))
        .child(
            Button::new("Edit")
                .variant(ButtonVariant::Ghost)
                .on_press(move |s: &mut State| s.edit_holiday(id))
                .build(k)
                .key("edit"),
        )
        .child(
            Button::new("Remove")
                .variant(ButtonVariant::Ghost)
                .on_press(move |s: &mut State| s.ask_remove_holiday(id))
                .build(k)
                .key("remove"),
        );
    if editing {
        r = r.fill(k.c.layer_02);
    } else if selected {
        r = r.fill(k.c.layer_01);
    }
    r
}

pub fn page(s: &State, k: &Kit) -> El {
    let h = &s.holidays;
    let list = if h.list.is_empty() {
        muted(k, "holiday-empty", format!("No holidays in {}.", h.year))
    } else {
        col().key("holiday-rows").w_full().children(
            h.list
                .iter()
                .enumerate()
                .map(|(i, x)| {
                    holiday_row(x, h.editing == Some(x.id), h.cursor.on(i, h.list.len()), k)
                })
                .collect::<Vec<_>>(),
        )
    };
    col()
        .key("holidays")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .child(heading(k, "page-title", "Holidays & weekly offs"))
        .child(muted(
            k,
            "holiday-rule",
            "Every Sunday and the 2nd and 4th Saturdays are weekly offs. Holidays are non-working days; optional holidays stay working days.",
        ))
        .child(year_bar(s, k))
        .child(form(s, k))
        .child(
            col()
                .key("holiday-list")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(list),
        )
}
