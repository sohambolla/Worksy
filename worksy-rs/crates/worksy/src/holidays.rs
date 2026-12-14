//! The holiday screen: holidays by year; add, rename, move and remove.

use rune::{Align, El, TextEdit, Tx, col, text};
use rune_kit::{
    Button, ButtonVariant, Cell, Checkbox, ControlSize, Field, Kit, TableState, TextInput,
};
use worksy_core::HolidayCopyPreview;
use worksy_core::models::{Date, Holiday, HolidayKind};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{Action, State, heading, muted};
use crate::widgets::{
    Confirm, DATE, DataTable, FormModal, Toast, WEEKDAYS, panel, row_button, row_button_tx,
    year_bar,
};

/// The open copy-year preview (#102): copying `year - 1`'s holidays into `year`.
pub struct CopyHolidays {
    pub year: i32,
    pub rows: Vec<HolidayCopyPreview>,
    pub cursor: Cursor,
}

/// The holiday screen's state.
#[derive(Default)]
pub struct Holidays {
    pub year: i32,
    pub list: Vec<Holiday>,
    /// True when `year` is empty and `year - 1` has holidays to copy (#102).
    pub can_copy: bool,
    /// The open form: a new holiday (`Some(None)`) or editing one.
    pub form: Option<Option<i64>>,
    pub date: TextEdit,
    pub name: TextEdit,
    pub optional: bool,
    /// The selected holiday, for the list keys.
    pub cursor: Cursor,
    pub table: TableState,
    /// The open copy-year preview (#102).
    pub copy: Option<CopyHolidays>,
    pub copy_table: TableState,
}

fn kind_label(kind: HolidayKind) -> &'static str {
    match kind {
        HolidayKind::Standard => "Holiday",
        HolidayKind::Optional => "Optional",
    }
}

impl State {
    /// Loads `year`'s holidays.
    pub fn show_holidays(&mut self, year: i32) {
        self.holidays.year = year;
        let loaded = self.db().holidays(year).and_then(|list| {
            let can_copy = list.is_empty() && !self.db().holidays(year - 1)?.is_empty();
            Ok((list, can_copy))
        });
        match loaded {
            Ok((list, can_copy)) => {
                self.holidays.list = list;
                self.holidays.can_copy = can_copy;
            }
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

    pub fn open_copy_holidays(&mut self) {
        if !self.holidays.can_copy {
            return;
        }
        let year = self.holidays.year;
        match self.db().preview_copy_holidays(year) {
            Ok(rows) => {
                self.form_error = None;
                self.holidays.copy = Some(CopyHolidays {
                    year,
                    rows,
                    cursor: Cursor::default(),
                });
                self.holidays.copy_table = TableState::default();
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    pub fn close_copy_holidays(&mut self) {
        self.holidays.copy = None;
        self.form_error = None;
    }

    pub fn finish_copy_holidays(&mut self, tx: &mut Tx) {
        let Some(c) = &self.holidays.copy else {
            return;
        };
        let year = c.year;
        match self.db().copy_holidays(year) {
            Ok(copied) => {
                let n = copied.len();
                self.close_copy_holidays();
                self.show_holidays(year);
                self.holidays.cursor = Cursor::default();
                tx.blur();
                self.toast = Some(Toast::info(format!(
                    "Copied {n} holiday{} from {}. Check festival dates.",
                    if n == 1 { "" } else { "s" },
                    year - 1
                )));
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    fn copy_holidays_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let Some(c) = &mut self.holidays.copy else {
            return;
        };
        if c.cursor.step(cmd, c.rows.len(), 1) {
            let row = c.cursor.row;
            tx.scroll_into_view_in("copy-holiday-table", format!("copy-holiday-{row}"));
        }
    }

    pub fn holiday_escape(&mut self) {
        if self.holidays.copy.is_some() {
            self.close_copy_holidays();
        } else {
            self.close_holiday_form();
        }
    }

    /// The holiday list's keys.
    pub fn holiday_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        if self.holidays.copy.is_some() {
            return self.copy_holidays_key(cmd, tx);
        }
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
            (Cmd::CopyYear, _) => self.open_copy_holidays(),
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
    .date("date", "Date")
    .fit("day", "Day", WEEKDAYS, Align::Start)
    .column("name", "Name", 0.0, Align::Start)
    .fit("kind", "Kind", ["Holiday", "Optional"], Align::Start)
    .cells(|s, i, col| {
        let h = &s.holidays.list[i];
        match col {
            "date" => Cell::text(h.date.to_string()).mono(),
            "day" => Cell::text(h.date.0.format("%a").to_string()).muted(),
            "name" => Cell::text(&h.name),
            _ => Cell::text(kind_label(h.kind)),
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
    .fill()
    .build(s, k)
}

const COPY_TABLE_W: f32 = 960.0;

fn copy_rows(s: &State) -> &[HolidayCopyPreview] {
    s.holidays.copy.as_ref().map_or(&[], |c| c.rows.as_slice())
}

/// The copy-year preview (#102): shifted dates, day of week, name and kind, plus a warning
/// that festival dates shift every year.
fn copy_modal(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(c) = &s.holidays.copy else {
        return;
    };
    let n = c.rows.len();
    let table = DataTable::new(
        "copy-holiday-table",
        (|s| &s.holidays.copy_table, |s| &mut s.holidays.copy_table),
        |s| copy_rows(s).len(),
        |_, i| format!("copy-holiday-{i}"),
    )
    .fit("dates", "Date", [format!("{DATE} → {DATE}")], Align::Start)
    .fit("day", "Day", WEEKDAYS, Align::Start)
    .column("name", "Name", 0.0, Align::Start)
    .fit("kind", "Kind", ["Holiday", "Optional"], Align::Start)
    .cells(|s, i, col| {
        let Some(r) = copy_rows(s).get(i) else {
            return Cell::text("");
        };
        match col {
            "dates" => Cell::text(format!("{} → {}", r.source_date, r.date)).mono(),
            "day" => Cell::text(r.date.0.format("%a").to_string()).muted(),
            "name" => Cell::text(&r.name),
            _ => Cell::text(kind_label(r.kind)),
        }
    })
    .selection(c.cursor.row, |s, i| {
        if let Some(c) = &mut s.holidays.copy {
            c.cursor.row = i;
        }
    })
    .empty("No holidays to copy.")
    .build(s, k);
    let warning = text(
        "Festival dates such as Diwali, Holi and Eid change every year. Check them after copying.",
    )
    .key("copy-holiday-warning")
    .role("alert")
    .font(k.ty.body)
    .color(k.c.danger.fg)
    .wrap()
    .w_full();
    FormModal::new(
        "copy-holidays",
        format!("Copy {}'s holidays to {}", c.year - 1, c.year),
        State::close_copy_holidays,
    )
    .subtitle(format!("{n} holiday{}", if n == 1 { "" } else { "s" }))
    .width(COPY_TABLE_W + 32.0)
    .split()
    .child(
        col()
            .key("copy-holiday-table-box")
            .w(COPY_TABLE_W)
            .child(table),
    )
    .child(warning)
    .save("Copy", State::finish_copy_holidays)
    .hints(crate::keymap::COPY_HOLIDAYS_HINTS)
    .build(s, k, layer);
}

pub fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let h = &s.holidays;
    if let Some(editing) = h.form {
        form_modal(s, k, editing, layer);
    }
    copy_modal(s, k, layer);
    let add = Button::new("Add holiday")
        .variant(ButtonVariant::Contrast)
        .control_size(ControlSize::Large)
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.new_holiday();
            tx.focus("holiday-date", true);
        })
        .build(k)
        .key("add-holiday");
    let mut tools = vec![year_bar(k, "year-bar", h.year, State::show_holidays)];
    if h.can_copy {
        tools.push(
            Button::new(format!("Copy from {}", h.year - 1))
                .variant(ButtonVariant::Neutral)
                .on_press(|s: &mut State| s.open_copy_holidays())
                .build(k)
                .key("copy-holidays"),
        );
    }
    tools.push(add);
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
            tools,
            holiday_table(s, k),
        ));
    crate::widgets::screen(s, "holidays-scroll", page)
}
