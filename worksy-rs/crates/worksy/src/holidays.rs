//! The holiday screen: holidays by year; add, rename, move and remove.

use rune::{Align, El, ScrollSpec, TextEdit, Tx, col};
use rune_kit::{Button, ButtonVariant, Cell, Checkbox, Field, Kit, TableState, TextInput};
use worksy_core::models::{Date, Holiday, HolidayKind};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{Action, State, heading, muted};
use crate::widgets::{
    Confirm, DataTable, FormModal, Toast, panel, row_button, row_button_tx, year_bar,
};

/// The holiday screen's state.
#[derive(Default)]
pub struct Holidays {
    pub year: i32,
    pub list: Vec<Holiday>,
    /// The open form: a new holiday (`Some(None)`) or editing one.
    pub form: Option<Option<i64>>,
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
        self.holidays.form = Some(Some(id));
        // The row being edited is the selected one.
        if let Some(i) = self.holidays.list.iter().position(|h| h.id == id) {
            self.holidays.cursor.row = i;
        }
        self.form_error = None;
    }

    /// Opens an empty form for a new holiday.
    pub fn new_holiday(&mut self) {
        self.close_holiday_form();
        self.holidays.form = Some(None);
    }

    pub fn close_holiday_form(&mut self) {
        let h = &mut self.holidays;
        h.form = None;
        h.date.clear();
        h.name.clear();
        h.optional = false;
        self.form_error = None;
    }

    /// Adds the form's holiday, or saves the one being edited. Shows its year after, with the
    /// holiday selected and in view.
    pub fn save_holiday(&mut self, tx: &mut Tx) {
        let h = &self.holidays;
        let Some(editing) = h.form else {
            return;
        };
        let Ok(date) = h.date.text.trim().parse::<Date>() else {
            self.form_error = Some("Date must be a real date written YYYY-MM-DD".into());
            return;
        };
        let kind = if h.optional {
            HolidayKind::Optional
        } else {
            HolidayKind::Standard
        };
        let saved = match editing {
            Some(id) => self
                .db()
                .update_holiday(id, date, &h.name.text, kind)
                .map(|()| ("Holiday saved", id)),
            None => self
                .db()
                .add_holiday(date, &h.name.text, kind)
                .map(|h| ("Holiday added", h.id)),
        };
        match saved {
            Ok((msg, id)) => {
                self.close_holiday_form();
                self.toast = Some(Toast::info(msg));
                self.show_holidays(date.year());
                tx.blur();
                let h = &mut self.holidays;
                if h.cursor.select(&h.list, |x| x.id == id) {
                    tx.scroll_into_view_in("holiday-table", format!("holiday-{id}"));
                }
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
                self.new_holiday();
                tx.focus("holiday-date", true);
            }
            (Cmd::Open, Some(id)) => {
                self.edit_holiday(id);
                tx.focus("holiday-date", true);
            }
            (Cmd::Delete, Some(id)) => self.ask_remove_holiday(id),
            _ => {}
        }
    }

    pub fn remove_holiday(&mut self, id: i64) {
        match self.db().remove_holiday(id) {
            Ok(()) => {
                if self.holidays.form == Some(Some(id)) {
                    self.close_holiday_form();
                }
                self.toast = Some(Toast::info("Holiday removed"));
                self.show_holidays(self.holidays.year);
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }
}

fn form_modal(s: &State, k: &Kit, editing: Option<i64>, layer: &mut Vec<El>) {
    let h = &s.holidays;
    let input = |key: &str,
                 label: &str,
                 placeholder: &str,
                 edit: &TextEdit,
                 lens: fn(&mut State) -> &mut TextEdit| {
        Field::new()
            .label(label)
            .control(
                TextInput::new(edit)
                    .label(label)
                    .placeholder(placeholder)
                    .width(None)
                    .on_edit(lens)
                    .on_submit(|s: &mut State, tx: &mut Tx| s.save_holiday(tx))
                    .build(k)
                    .key(key),
            )
            .build(k)
    };
    let (title, save) = match editing {
        Some(_) => ("Edit holiday", "Save"),
        None => ("Add holiday", "Add holiday"),
    };
    FormModal::new("holiday-form", title, State::close_holiday_form)
        .child(input("holiday-date", "Date", "2026-01-26", &h.date, |s| {
            &mut s.holidays.date
        }))
        .child(input(
            "holiday-name",
            "Name",
            "Republic Day",
            &h.name,
            |s| &mut s.holidays.name,
        ))
        .child(
            Checkbox::new(h.optional)
                .label("Optional (stays a working day)")
                .on_toggle(|s: &mut State| s.holidays.optional = !s.holidays.optional)
                .build(k)
                .key("holiday-optional"),
        )
        .save(save, State::save_holiday)
        .build(s, k, layer);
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
            row_button_tx(k, "edit", "Edit", move |s, tx| {
                s.edit_holiday(id);
                tx.focus("holiday-date", true);
            }),
            row_button(k, "remove", "Remove", move |s| s.ask_remove_holiday(id)),
        ]
    })
    .selection(h.cursor.row, |s, i| s.holidays.cursor.row = i)
    .empty(format!("No holidays in {}.", h.year))
    .build(s, k)
}

pub fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let h = &s.holidays;
    if let Some(editing) = h.form {
        form_modal(s, k, editing, layer);
    }
    let add = Button::new("Add holiday")
        .variant(ButtonVariant::Contrast)
        .on_press_tx(|s: &mut State, tx: &mut Tx| {
            s.new_holiday();
            tx.focus("holiday-date", true);
        })
        .build(k)
        .key("add-holiday");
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
        .child(panel(
            k,
            "holiday-panel",
            format!("Holidays {}", h.year),
            Some(h.list.len()),
            vec![year_bar(k, "year-bar", h.year, State::show_holidays), add],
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
