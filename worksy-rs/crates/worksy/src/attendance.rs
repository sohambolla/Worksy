//! Attendance by date: every active employee on one day, marking and changing records, quick
//! marks, delete, the change history, and moving through days. The rules live in core.

use rune::{Align, El, TextEdit, Tx, col, row};
use rune_kit::{Button, ButtonVariant, Cell, Field, Kit, Select, TableState, TextInput};
use worksy_core::models::{AttendanceHistory, AttendanceStatus, AttendanceType, Date};
use worksy_core::{DayKind, DayRow, Mark};

use crate::keymap::{Cmd, Cursor};
use crate::theme::Tone;
use crate::ui::{Action, State, heading, muted};
use crate::widgets::{
    Confirm, DataTable, DatePicker, FormModal, SECOND, Toast, chip, date_picker, panel, row_button,
    row_button_tx, search,
};

/// What the status picker offers.
const STATUSES: [AttendanceStatus; 10] = [
    AttendanceStatus::Present,
    AttendanceStatus::OnSite,
    AttendanceStatus::HalfDay,
    AttendanceStatus::PaidLeave,
    AttendanceStatus::HalfDayPl,
    AttendanceStatus::CompOff,
    AttendanceStatus::HalfDayCo,
    AttendanceStatus::Absent,
    AttendanceStatus::Holiday,
    AttendanceStatus::WeeklyOff,
];

const TYPES: [AttendanceType; 6] = [
    AttendanceType::Office,
    AttendanceType::WorkFromHome,
    AttendanceType::ClientSite,
    AttendanceType::FieldWork,
    AttendanceType::BusinessTravel,
    AttendanceType::Other,
];

const NO_TYPE: &str = "No type";

pub fn status_label(s: AttendanceStatus) -> &'static str {
    match s {
        AttendanceStatus::Present => "Present",
        AttendanceStatus::OnSite => "On site",
        AttendanceStatus::PaidLeave => "Paid leave",
        AttendanceStatus::Absent => "Absent",
        AttendanceStatus::HalfDay => "Half day",
        AttendanceStatus::Holiday => "Holiday",
        AttendanceStatus::WeeklyOff => "Weekly off",
        AttendanceStatus::CompOff => "Comp off",
        AttendanceStatus::HalfDayPl => "HDPL",
        AttendanceStatus::HalfDayCo => "HDCO",
    }
}

/// A status's colour, by name, in the day view, the monthly grid and the dashboard. Paid leave
/// or comp off with loss of pay takes the loss-of-pay colour.
pub fn status_tone(status: AttendanceStatus, loss_of_pay: f64) -> Tone {
    use AttendanceStatus as S;
    let leave = worksy_core::paid_leave_days(status) + worksy_core::comp_off_days(status);
    if leave > 0.0 && loss_of_pay > 0.0 {
        return Tone::LossOfPay;
    }
    match status {
        S::Present => Tone::Present,
        S::OnSite => Tone::OnSite,
        S::HalfDay => Tone::HalfDay,
        S::PaidLeave => Tone::PaidLeave,
        S::HalfDayPl => Tone::HalfDayPl,
        S::CompOff => Tone::CompOff,
        S::HalfDayCo => Tone::HalfDayCo,
        S::WeeklyOff => Tone::WeeklyOff,
        S::Holiday => Tone::Holiday,
        S::Absent => Tone::Absent,
    }
}

fn status_cell(k: &Kit, rec: &worksy_core::models::AttendanceRecord) -> Cell {
    let label = status_label(rec.status);
    let takes = worksy_core::paid_leave_days(rec.status) + worksy_core::comp_off_days(rec.status);
    let label = if takes > 0.0 && rec.loss_of_pay > 0.0 {
        format!("{label} · {} LOP", rec.loss_of_pay)
    } else {
        label.to_owned()
    };
    Cell::el(chip(k, status_tone(rec.status, rec.loss_of_pay), label))
}

/// Every status's label, and the dash of none: what a history's Before and After show.
fn statuses() -> impl Iterator<Item = &'static str> {
    AttendanceStatus::ALL
        .iter()
        .map(|&s| status_label(s))
        .chain(["—"])
}

/// Every label the day's Status column shows: each status's chip, with loss of pay where a
/// status takes leave, and the unmarked row's default.
fn chip_labels(default: &DayKind) -> Vec<String> {
    let mut labels = vec![default_label(default)];
    for &st in AttendanceStatus::ALL {
        let label = status_label(st);
        if worksy_core::paid_leave_days(st) + worksy_core::comp_off_days(st) > 0.0 {
            labels.push(format!("{label} · 0.5 LOP"));
        }
        labels.push(label.to_owned());
    }
    labels
}

fn type_label(t: AttendanceType) -> &'static str {
    match t {
        AttendanceType::Office => "Office",
        AttendanceType::WorkFromHome => "Work from home",
        AttendanceType::ClientSite => "Client site",
        AttendanceType::FieldWork => "Field work",
        AttendanceType::BusinessTravel => "Business travel",
        AttendanceType::Other => "Other",
    }
}

/// What a day is for someone with no record.
fn default_label(kind: &DayKind) -> String {
    match kind {
        DayKind::Working => "Not marked".into(),
        DayKind::WeeklyOff => "Weekly Off".into(),
        DayKind::Holiday(name) => name.clone(),
    }
}

/// An open drop-down in the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    Status,
    Type,
}

pub struct Page {
    pub date: Date,
    pub default: DayKind,
    /// The rows the `/` search keeps.
    pub list: Vec<DayRow>,
    pub query: TextEdit,
    pub calendar: DatePicker,
    /// The employee whose record the form edits.
    pub form: Option<i64>,
    pub status: AttendanceStatus,
    pub kind: Option<AttendanceType>,
    pub remarks: TextEdit,
    pub picker: Option<Picker>,
    /// The form employee's paid-leave balance on `date`; `None` without an active policy.
    pub balance: Option<worksy_core::DayBalance>,
    /// The form employee's comp-off balance on `date`.
    pub comp_off: f64,
    /// The employee whose change history shows, and their changes on `date`.
    pub history: Option<i64>,
    pub changes: Vec<AttendanceHistory>,
    pub history_cursor: Cursor,
    pub cursor: Cursor,
    pub table: TableState,
    pub history_table: TableState,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            date: worksy_core::today(),
            default: DayKind::Working,
            list: Vec::new(),
            query: TextEdit::default(),
            calendar: DatePicker::default(),
            form: None,
            status: AttendanceStatus::Present,
            kind: None,
            remarks: TextEdit::default(),
            picker: None,
            balance: None,
            comp_off: 0.0,
            history: None,
            changes: Vec::new(),
            history_cursor: Cursor::default(),
            cursor: Cursor::default(),
            table: TableState::default(),
            history_table: TableState::default(),
        }
    }
}

impl Page {
    /// Something on the page takes the keys itself: the date picker or a drop-down.
    pub fn popup_open(&self) -> bool {
        self.calendar.open || self.picker.is_some()
    }

    fn row(&self, employee_id: i64) -> Option<&DayRow> {
        self.list.iter().find(|r| r.employee_id == employee_id)
    }
}

impl State {
    /// Loads the day, keeping the selected row. Cheap: held Shift+L calls it per repeat.
    pub fn load_day(&mut self) {
        let p = &self.attendance;
        let query = p.query.text.trim().to_lowercase();
        match self.db().attendance_by_date(p.date) {
            Ok(day) => {
                let p = &mut self.attendance;
                p.default = day.default;
                p.list = day
                    .rows
                    .into_iter()
                    .filter(|r| {
                        query.is_empty()
                            || r.name.to_lowercase().contains(&query)
                            || r.agency_name.to_lowercase().contains(&query)
                    })
                    .collect();
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    /// Shows `date`. An open history panel follows to the same employee's day.
    pub fn show_day(&mut self, date: Date) {
        self.attendance.date = date;
        self.close_attendance_form();
        self.load_day();
        if let Some(id) = self.attendance.history {
            self.show_history(id);
        }
    }

    fn step_day(&mut self, by: i64) {
        let d = self.attendance.date.0 + chrono::TimeDelta::days(by);
        self.show_day(Date(d));
    }

    pub fn open_attendance_form(&mut self, employee_id: i64) {
        let Some(r) = self.attendance.row(employee_id) else {
            return;
        };
        let rec = r.record.as_ref();
        let status = rec.map_or(AttendanceStatus::Present, |r| r.status);
        // Shows the type a save gives: no type takes the status's default (#74).
        let kind = worksy_core::resolve_type(status, None, rec.and_then(|r| r.attendance_type));
        let remarks = rec.and_then(|r| r.remarks.clone()).unwrap_or_default();
        let p = &mut self.attendance;
        p.cursor.select(&p.list, |r| r.employee_id == employee_id);
        (p.status, p.kind, p.remarks) = (status, kind, TextEdit::new(remarks));
        p.form = Some(employee_id);
        p.picker = None;
        self.form_error = None;
        let date = self.attendance.date;
        let balances = self
            .db()
            .paid_leave_balance(employee_id, date)
            .and_then(|pl| Ok((pl, self.db().comp_off_balance(employee_id, date)?)));
        match balances {
            Ok((pl, co)) => (self.attendance.balance, self.attendance.comp_off) = (pl, co),
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    pub fn close_attendance_form(&mut self) {
        self.attendance.form = None;
        self.attendance.picker = None;
        self.form_error = None;
    }

    fn mark(&mut self, m: Mark) -> worksy_core::Result<()> {
        let by = self
            .session
            .as_ref()
            .map_or("admin", |s| s.username.as_str());
        self.db().mark_attendance(self.attendance.date, &[m], by)?;
        self.load_day();
        if let Some(id) = self.attendance.history {
            self.show_history(id);
        }
        Ok(())
    }

    /// Saves the form; the row stays selected and in view, and nothing keeps the focus.
    pub fn save_attendance_form(&mut self, tx: &mut Tx) {
        let Some(employee_id) = self.attendance.form else {
            return;
        };
        let p = &self.attendance;
        let m = Mark {
            employee_id,
            status: p.status,
            attendance_type: p.kind,
            remarks: Some(p.remarks.text.clone()),
        };
        match self.mark(m) {
            Ok(()) => {
                self.close_attendance_form();
                self.toast = Some(Toast::info("Attendance saved"));
                tx.blur();
                let p = &mut self.attendance;
                if p.cursor.select(&p.list, |r| r.employee_id == employee_id) {
                    tx.scroll_into_view_in("attendance-table", format!("att-{employee_id}"));
                }
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    /// Marks the selected row `status`, keeping its type and remarks; core fills in or moves
    /// the default type (#74).
    pub fn quick_mark(&mut self, status: AttendanceStatus) {
        let Some(r) = self.attendance.cursor.pick(&self.attendance.list) else {
            return;
        };
        let rec = r.record.as_ref();
        let m = Mark {
            employee_id: r.employee_id,
            status,
            attendance_type: rec.and_then(|r| r.attendance_type),
            remarks: rec.and_then(|r| r.remarks.clone()),
        };
        if let Err(e) = self.mark(m) {
            self.toast = Some(Toast::error(e.to_string()));
        }
    }

    pub fn ask_delete_attendance(&mut self, employee_id: i64) {
        let Some(r) = self.attendance.row(employee_id) else {
            return;
        };
        let Some(rec) = &r.record else {
            self.toast = Some(Toast::info(format!("{} has no record to delete", r.name)));
            return;
        };
        self.confirm = Some(Confirm {
            title: "Delete attendance?".into(),
            body: format!(
                "Delete {}'s {} on {}? The change history keeps it.",
                r.name,
                status_label(rec.status),
                rec.date
            ),
            verb: "Delete".into(),
            action: Action::DeleteAttendance(rec.id, r.name.clone()),
        });
    }

    pub fn delete_attendance(&mut self, record_id: i64, name: &str) {
        let by = self
            .session
            .as_ref()
            .map_or("admin", |s| s.username.as_str());
        match self.db().delete_attendance(record_id, by) {
            Ok(()) => {
                self.close_attendance_form();
                self.load_day();
                if let Some(id) = self.attendance.history {
                    self.show_history(id);
                }
                self.toast = Some(Toast::info(format!("{name}'s attendance deleted")));
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    /// Opens (or reloads) the history over the list for `employee_id` on the shown date, and
    /// selects their row.
    pub fn show_history(&mut self, employee_id: i64) {
        let p = &mut self.attendance;
        p.cursor.select(&p.list, |r| r.employee_id == employee_id);
        if p.history != Some(employee_id) {
            p.history_cursor = Cursor::default();
        }
        match self
            .db()
            .attendance_history(employee_id, self.attendance.date)
        {
            Ok(h) => (self.attendance.history, self.attendance.changes) = (Some(employee_id), h),
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    /// The day view's keys.
    pub fn attendance_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let p = &mut self.attendance;
        if p.history.is_some() {
            if p.history_cursor.step(cmd, p.changes.len(), 1)
                && let Some(h) = p.history_cursor.pick(&p.changes)
            {
                tx.scroll_into_view_in("history-table", format!("change-{}", h.id));
            }
            return;
        }
        if p.cursor.step(cmd, p.list.len(), 1) {
            if let Some(r) = p.cursor.pick(&p.list) {
                tx.scroll_into_view_in("attendance-table", format!("att-{}", r.employee_id));
            }
            return;
        }
        let selected = p.cursor.pick(&p.list).map(|r| r.employee_id);
        match (cmd, selected) {
            (Cmd::PrevDay, _) => self.step_day(-1),
            (Cmd::NextDay, _) => self.step_day(1),
            (Cmd::Today, _) => self.show_day(worksy_core::today()),
            (Cmd::PickDate, _) => {
                let d = p.date;
                p.calendar = DatePicker {
                    open: true,
                    month: (d.year(), chrono::Datelike::month(&d.0)),
                };
            }
            (Cmd::Filter, _) => tx.focus("attendance-search", true),
            (Cmd::Mark(status), _) => self.quick_mark(status),
            (Cmd::Open, Some(id)) => {
                self.open_attendance_form(id);
                tx.focus("attendance-remarks", true);
            }
            (Cmd::Delete, Some(id)) => self.ask_delete_attendance(id),
            (Cmd::History, Some(id)) => self.show_history(id),
            _ => {}
        }
    }

    /// Esc: the date picker, a drop-down, the form, then the history panel.
    pub fn attendance_escape(&mut self) {
        let p = &mut self.attendance;
        if p.calendar.open {
            p.calendar.open = false;
        } else if p.picker.is_some() {
            p.picker = None;
        } else if p.form.is_some() {
            self.close_attendance_form();
        } else {
            p.history = None;
        }
    }
}

/// Prev/next day, the date picker and Today.
fn day_bar(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.attendance;
    let tool = |label: &str, key: &str, f: fn(&mut State)| {
        Button::new(label)
            .variant(ButtonVariant::Neutral)
            .on_press(f)
            .build(k)
            .key(key)
    };
    let note = match &p.default {
        DayKind::Working => None,
        other => Some(muted(k, "day-kind", default_label(other)).w(240.0)),
    };
    row()
        .key("day-bar")
        .gap(8.0)
        .items_center()
        .child(tool("‹ Previous day", "prev-day", |s| s.step_day(-1)))
        .child(date_picker(
            k,
            layer,
            "attendance-date",
            p.date,
            p.calendar,
            |s| &mut s.attendance.calendar,
            State::show_day,
        ))
        .child(tool("Next day ›", "next-day", |s| s.step_day(1)))
        .child(tool("Today", "today", |s| s.show_day(worksy_core::today())))
        .children(note)
}

fn form_modal(s: &State, k: &Kit, employee_id: i64, layer: &mut Vec<El>) {
    // The drop-downs' lists, drawn over the modal.
    let mut popups = Vec::new();
    let p = &s.attendance;
    let name = p.row(employee_id).map_or("", |r| r.name.as_str());
    let toggle = |which: Picker| {
        move |s: &mut State| {
            let p = &mut s.attendance.picker;
            *p = if *p == Some(which) { None } else { Some(which) };
        }
    };
    let statuses = STATUSES.map(status_label);
    let status = Select::new("attendance-status", &statuses)
        .label("Status")
        .current(Some(status_label(p.status)))
        .fill()
        .open(p.picker == Some(Picker::Status))
        .on_toggle(toggle(Picker::Status))
        .on_close(|s: &mut State| s.attendance.picker = None)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            if let Some(&st) = STATUSES.iter().find(|&&x| status_label(x) == v) {
                let p = &mut s.attendance;
                // Present and On site pre-select their default type (#74).
                p.kind = worksy_core::resolve_type(st, Some(p.status), p.kind);
                p.status = st;
            }
            s.attendance.picker = None;
        })
        .build(k, &mut popups);
    let mut types = vec![NO_TYPE];
    types.extend(TYPES.map(type_label));
    let kind = Select::new("attendance-type", &types)
        .label("Type")
        .current(Some(p.kind.map_or(NO_TYPE, type_label)))
        .fill()
        .open(p.picker == Some(Picker::Type))
        .on_toggle(toggle(Picker::Type))
        .on_close(|s: &mut State| s.attendance.picker = None)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            s.attendance.kind = TYPES.into_iter().find(|&t| type_label(t) == v);
            s.attendance.picker = None;
        })
        .build(k, &mut popups);
    let remarks = TextInput::new(&p.remarks)
        .label("Remarks")
        .width(None)
        .on_edit(|s: &mut State| &mut s.attendance.remarks)
        .on_submit(|s: &mut State, tx: &mut Tx| s.save_attendance_form(tx))
        .build(k)
        .key("attendance-remarks");
    FormModal::new(
        "attendance-form",
        format!("{name} on {}", p.date.0.format("%a %-d %b %Y")),
        State::close_attendance_form,
    )
    .popups(popups)
        .child(muted(
            k,
            "form-balance",
            p.balance.map_or(
                "No paid leave: the agency has no leave policy for this day".into(),
                |b| {
                    let lapsed = if b.lapsed > 0.0 {
                        format!(" {} day(s) lapsed earlier this leave year.", b.lapsed)
                    } else {
                        String::new()
                    };
                    format!(
                        "Paid-leave balance on this day: {} day(s). Leave past it is loss of pay.{lapsed}",
                        b.balance
                    )
                },
            ),
        ))
        .child(muted(
            k,
            "form-comp-off",
            format!(
                "Comp-off balance on this day: {} day(s). Comp off past it is loss of pay.",
                p.comp_off
            ),
        ))
        .child(Field::new().label("Status").control(status).build(k))
        .child(Field::new().label("Type").control(kind).build(k))
        .child(Field::new().label("Remarks").control(remarks).build(k))
        .save("Save", State::save_attendance_form)
        .build(s, k, layer);
}

fn table(s: &State, k: &Kit) -> El {
    let p = &s.attendance;
    let kit = k.clone();
    DataTable::new(
        "attendance-table",
        (|s| &s.attendance.table, |s| &mut s.attendance.table),
        |s| s.attendance.list.len(),
        |s, i| format!("att-{}", s.attendance.list[i].employee_id),
    )
    .column("name", "Name", 0.0, Align::Start)
    .column("agency", "Agency", 140.0, Align::Start)
    .low()
    .fit("status", "Status", chip_labels(&p.default), Align::Start)
    .fit(
        "type",
        "Type",
        AttendanceType::ALL.iter().map(|&t| type_label(t)),
        Align::Start,
    )
    .column("remarks", "Remarks", 0.0, Align::Start)
    .cells(move |s, i, col| {
        let p = &s.attendance;
        let r = &p.list[i];
        let rec = r.record.as_ref();
        match (col, rec) {
            ("name", _) => Cell::text(&r.name),
            ("agency", _) => Cell::text(&r.agency_name),
            ("status", Some(rec)) => status_cell(&kit, rec),
            ("status", None) => Cell::text(default_label(&p.default)).muted(),
            ("type", Some(rec)) => Cell::text(rec.attendance_type.map_or("", type_label)),
            ("remarks", Some(rec)) => Cell::text(rec.remarks.clone().unwrap_or_default()),
            _ => Cell::text(""),
        }
    })
    .actions(210.0, |s, i, k| {
        let r = &s.attendance.list[i];
        let id = r.employee_id;
        let mut b = vec![
            row_button_tx(k, "edit", "Edit", move |s, tx| {
                s.open_attendance_form(id);
                tx.focus("attendance-remarks", true);
            }),
            row_button(k, "history", "History", move |s| s.show_history(id)),
        ];
        if r.record.is_some() {
            b.push(row_button(k, "delete", "Delete", move |s| {
                s.ask_delete_attendance(id)
            }));
        }
        b
    })
    .selection(p.cursor.row, |s, i| s.attendance.cursor.row = i)
    .empty(if p.query.text.trim().is_empty() {
        "No active employees."
    } else {
        "No employees match the search."
    })
    .fill()
    .build(s, k)
}

/// `employee_id`'s changes on the shown day, over the list.
fn history_modal(s: &State, k: &Kit, employee_id: i64, layer: &mut Vec<El>) {
    let p = &s.attendance;
    let name = p.row(employee_id).map_or("", |r| r.name.as_str());
    let status = |x: Option<AttendanceStatus>| x.map_or("—", status_label);
    let table = DataTable::new(
        "history-table",
        (
            |s| &s.attendance.history_table,
            |s| &mut s.attendance.history_table,
        ),
        |s| s.attendance.changes.len(),
        |s, i| format!("change-{}", s.attendance.changes[i].id),
    )
    .fit("when", "When (UTC)", [SECOND], Align::End)
    .fit(
        "action",
        "Action",
        ["Marked", "Changed", "Deleted"],
        Align::Start,
    )
    .low()
    .fit("before", "Before", statuses(), Align::Start)
    .fit("after", "After", statuses(), Align::Start)
    .column("by", "By", 110.0, Align::Start)
    .low()
    .column("remarks", "Remarks", 0.0, Align::Start)
    .cells(move |s, i, col| {
        let h = &s.attendance.changes[i];
        match col {
            "when" => Cell::text(h.created_at.to_string()).mono(),
            "action" => Cell::text(match h.action {
                worksy_core::models::HistoryAction::Marked => "Marked",
                worksy_core::models::HistoryAction::Updated => "Changed",
                worksy_core::models::HistoryAction::Deleted => "Deleted",
            }),
            "before" => Cell::text(status(h.status_before)),
            "after" => Cell::text(status(h.status_after)),
            "by" => Cell::text(h.changed_by.clone().unwrap_or_default()),
            _ => Cell::text(h.remarks.clone().unwrap_or_default()),
        }
    })
    .selection(p.history_cursor.row, |s, i| {
        s.attendance.history_cursor.row = i
    })
    .empty("No changes on this day.")
    .build(s, k);
    FormModal::new(
        "history-panel",
        format!("History: {name}, {} ({})", p.date, p.changes.len()),
        |s| s.attendance.history = None,
    )
    .width(860.0)
    .child(table)
    .build(s, k, layer);
}

pub fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.attendance;
    let mut page = col()
        .key("attendance")
        .w_full()
        .gap(16.0)
        .child(heading(k, "page-title", "Attendance"))
        .child(day_bar(s, k, layer));
    if let Some(id) = p.history {
        history_modal(s, k, id, layer);
    }
    if let Some(id) = p.form {
        form_modal(s, k, id, layer);
    }
    let marked = p.list.iter().filter(|r| r.record.is_some()).count();
    page = page.child(panel(
        k,
        "attendance-panel",
        format!("{} · {marked} marked", p.date.0.format("%A, %-d %B %Y")),
        Some(p.list.len()),
        vec![search(
            k,
            "attendance-search",
            "Search name or agency",
            &p.query,
            |s| &mut s.attendance.query,
            State::load_day,
        )],
        table(s, k),
    ));
    crate::widgets::screen(s, "attendance-scroll", page)
}
