//! The holiday screen: holidays by year; add, rename, move and remove.

use rune::{Align, El, ScrollSpec, TextEdit, Tx, col, row};
use rune_kit::{
    Button, ButtonVariant, Cell, Checkbox, Field, Kit, SegmentedControl, TableState, TextInput,
};
use worksy_core::models::{Date, Holiday, HolidayKind};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{Action, State, error_line, heading, muted};
use crate::widgets::{Confirm, DataTable, Toast, panel, row_button};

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
    pub table: TableState,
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
        // The row being edited is the selected one.
        if let Some(i) = self.holidays.list.iter().position(|h| h.id == id) {
            self.holidays.cursor.row = i;
        }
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
            if let Some(x) = h.cursor.pick(&h.list) {
                tx.scroll_into_view_in("holiday-table", format!("holiday-{}", x.id));
            }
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

/// The year switcher: last year, this one and next, as a segmented control.
fn year_bar(s: &State, k: &Kit) -> El {
    let year = s.holidays.year;
    let labels = [year - 1, year, year + 1].map(|y| y.to_string());
    SegmentedControl::new(&labels, Some(1))
        .label("Year")
        .fit()
        .on_pick(move |s: &mut State, i: usize, _: &mut Tx| {
            if i != 1 {
                s.show_holidays(year + i as i32 - 1);
            }
        })
        .build(k)
        .key("year-bar")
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

fn holiday_table(s: &State, k: &Kit) -> El {
    let h = &s.holidays;
    DataTable::new(
        "holiday-table",
        (|s| &s.holidays.table, |s| &mut s.holidays.table),
        |s| s.holidays.list.len(),
        |s, i| format!("holiday-{}", s.holidays.list[i].id),
    )
    .column("date", "Date", 110.0, Align::End)
    .column("day", "Day", 60.0, Align::Start)
    .column("name", "Name", 0.0, Align::Start)
    .column("kind", "Kind", 110.0, Align::Start)
    .cells(|s, i, col| {
        let h = &s.holidays.list[i];
        match col {
            "date" => Cell::text(h.date.to_string()).mono(),
            "day" => Cell::text(h.date.0.format("%a").to_string()).muted(),
            "name" => Cell::text(&h.name),
            _ => Cell::text(match h.kind {
                HolidayKind::Standard => "Holiday",
                HolidayKind::Optional => "Optional",
            }),
        }
    })
    .actions(160.0, |s, i, k| {
        let id = s.holidays.list[i].id;
        vec![
            row_button(k, "edit", "Edit", move |s| s.edit_holiday(id)),
            row_button(k, "remove", "Remove", move |s| s.ask_remove_holiday(id)),
        ]
    })
    .selection(h.cursor.row, |s, i| s.holidays.cursor.row = i)
    .empty(format!("No holidays in {}.", h.year))
    .build(s, k)
}

pub fn page(s: &State, k: &Kit) -> El {
    let h = &s.holidays;
    let form_title = if h.editing.is_some() {
        "Edit holiday"
    } else {
        "Add holiday"
    };
    let page = col()
        .key("holidays")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Holidays & weekly offs"))
        .child(muted(
            k,
            "holiday-rule",
            "Every Sunday and the 2nd and 4th Saturdays are weekly offs. Holidays are non-working days; optional holidays stay working days.",
        ))
        .child(panel(k, "holiday-form-panel", form_title, None, Vec::new(), form(s, k)))
        .child(panel(
            k,
            "holiday-panel",
            format!("Holidays {}", h.year),
            Some(h.list.len()),
            vec![year_bar(s, k)],
            holiday_table(s, k),
        ));
    col()
        .key("holidays-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(page)
}
