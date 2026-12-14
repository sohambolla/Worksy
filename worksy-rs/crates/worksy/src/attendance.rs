//! Attendance by date: every active employee on one day, marking and changing records, quick
//! marks, delete, the change history, and moving through days. The rules live in core.

use rune::{Align, El, TextEdit, Tx, col, row, text};
use rune_kit::glyphs::{CHEVRON_LEFT, CHEVRON_RIGHT};
use rune_kit::{
    Button, ButtonVariant, Cell, Checkbox, Field, IconButton, Kit, Select, TableState, TextInput,
};
use worksy_core::models::{Agency, AttendanceHistory, AttendanceStatus, AttendanceType, Date};
use worksy_core::{CopyPreview, CopySkip, DayKind, DayRow, Mark};

use crate::keymap::{Cmd, Cursor};
use crate::theme::Tone;
use crate::ui::{Action, State, heading, muted};
use crate::widgets::{
    self, Confirm, DataTable, DatePicker, FormModal, Panel, SECOND, Toast, chip, date_picker,
    row_button, row_button_tx, search,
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

/// The agency filter option for every agency.
const ALL: &str = "All agencies";

/// `Fri 4 Dec`, as the copy preview and its toast write a day.
fn short_day(d: Date) -> String {
    d.0.format("%a %-d %b").to_string()
}

fn skip_label(skip: CopySkip) -> &'static str {
    match skip {
        CopySkip::AlreadyMarked => "Already marked",
        CopySkip::Leave => "Leave isn't copied",
        CopySkip::DayOff => "A day off isn't copied",
        CopySkip::JoinedLater => "Joined after that day",
    }
}

/// The open copy preview (#72): the previous working day's marks and which are ticked.
pub struct Copying {
    pub preview: CopyPreview,
    /// One per preview row.
    pub ticked: Vec<bool>,
    pub cursor: Cursor,
}

impl Copying {
    fn ticked_ids(&self) -> Vec<i64> {
        self.preview
            .rows
            .iter()
            .zip(&self.ticked)
            .filter(|(_, t)| **t)
            .map(|(r, _)| r.employee_id)
            .collect()
    }
}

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
    /// The day view's agency filter.
    Agency,
}

pub struct Page {
    pub date: Date,
    pub default: DayKind,
    /// The rows the `/` search keeps.
    pub list: Vec<DayRow>,
    pub query: TextEdit,
    /// The agency filter; `None` is every agency. The copy preview follows it.
    pub agency: Option<i64>,
    /// Active agencies, for the filter.
    pub agencies: Vec<Agency>,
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
    /// The open copy preview.
    pub copy: Option<Copying>,
    pub copy_table: TableState,
    /// Why the shown day can't take a copy; `None` when it can.
    pub copy_blocked: Option<String>,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            date: worksy_core::today(),
            default: DayKind::Working,
            list: Vec::new(),
            query: TextEdit::default(),
            agency: None,
            agencies: Vec::new(),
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
            copy: None,
            copy_table: TableState::default(),
            copy_blocked: None,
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

    fn agency_name(&self, id: Option<i64>) -> Option<&str> {
        let id = id?;
        self.agencies
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.as_str())
    }
}

impl State {
    /// Loads the day, keeping the selected row. Cheap: held Shift+L calls it per repeat.
    pub fn load_day(&mut self) {
        let p = &self.attendance;
        let query = p.query.text.trim().to_lowercase();
        let agency = p.agency;
        let loaded = self.db().attendance_by_date(p.date).and_then(|day| {
            let db = self.db();
            Ok((day, db.agencies("")?, db.copy_blocked(p.date)?))
        });
        match loaded {
            Ok((day, agencies, blocked)) => {
                let p = &mut self.attendance;
                p.default = day.default;
                p.agencies = agencies;
                p.copy_blocked = blocked;
                p.list = day
                    .rows
                    .into_iter()
                    .filter(|r| agency.is_none_or(|a| r.agency_id == a))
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

    pub fn filter_attendance(&mut self, agency: Option<i64>) {
        self.attendance.agency = agency;
        self.attendance.picker = None;
        self.load_day();
    }

    /// Opens the copy preview of the previous working day's marks for the agency filter, or
    /// toasts why the shown day can't take one.
    pub fn open_copy_day(&mut self) {
        let p = &self.attendance;
        if let Some(why) = &p.copy_blocked {
            self.toast = Some(Toast::info(why.clone()));
            return;
        }
        match self.db().copy_preview(p.date, p.agency) {
            Ok(preview) => {
                let ticked = preview.rows.iter().map(|r| r.ticked()).collect();
                self.form_error = None;
                self.attendance.copy = Some(Copying {
                    preview,
                    ticked,
                    cursor: Cursor::default(),
                });
                self.attendance.copy_table = TableState::default();
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    pub fn close_copy_day(&mut self) {
        self.attendance.copy = None;
        self.form_error = None;
    }

    /// Ticks or unticks row `i` of the copy preview; a skipped row stays unticked.
    fn toggle_copy(&mut self, i: usize) {
        if let Some(c) = &mut self.attendance.copy
            && c.preview.rows.get(i).is_some_and(|r| r.skip.is_none())
        {
            c.ticked[i] = !c.ticked[i];
        }
    }

    /// Ticks every row that can be copied.
    fn tick_all_copy(&mut self) {
        if let Some(c) = &mut self.attendance.copy {
            for (t, r) in c.ticked.iter_mut().zip(&c.preview.rows) {
                *t = r.skip.is_none();
            }
        }
    }

    /// Copies the ticked rows in one go, then toasts how many and from when.
    pub fn finish_copy_day(&mut self) {
        let Some(c) = &self.attendance.copy else {
            return;
        };
        let ids = c.ticked_ids();
        if ids.is_empty() {
            self.form_error = Some("Tick at least one row to copy".into());
            return;
        }
        let by = self
            .session
            .as_ref()
            .map_or("admin", |s| s.username.as_str());
        let p = &self.attendance;
        match self.db().copy_previous_day(p.date, p.agency, &ids, by) {
            Ok(report) => {
                self.close_copy_day();
                self.load_day();
                let n = report.copied.len();
                self.toast = Some(Toast::info(format!(
                    "Copied {n} mark{} from {}",
                    if n == 1 { "" } else { "s" },
                    short_day(report.source)
                )));
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    /// The copy preview's keys.
    fn copy_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let Some(c) = &mut self.attendance.copy else {
            return;
        };
        if c.cursor.step(cmd, c.preview.rows.len(), 1) {
            if let Some(r) = c.cursor.pick(&c.preview.rows) {
                tx.scroll_into_view_in("copy-table", format!("copy-{}", r.employee_id));
            }
            return;
        }
        let row = c.cursor.row;
        match cmd {
            Cmd::Toggle => self.toggle_copy(row),
            Cmd::TickAll => self.tick_all_copy(),
            _ => {}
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
        if self.attendance.copy.is_some() {
            return self.copy_key(cmd, tx);
        }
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
            (Cmd::Today, _) => self.show_day(self.db().today()),
            (Cmd::PickDate, _) => {
                let d = p.date;
                p.calendar = DatePicker {
                    open: true,
                    month: (d.year(), chrono::Datelike::month(&d.0)),
                };
            }
            (Cmd::Filter, _) => tx.focus("attendance-search", true),
            (Cmd::CopyDay, _) => self.open_copy_day(),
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

    /// Esc: the copy preview, the date picker, a drop-down, the form, then the history panel.
    pub fn attendance_escape(&mut self) {
        let p = &mut self.attendance;
        if p.copy.is_some() {
            self.close_copy_day();
        } else if p.calendar.open {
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

/// The day bar (#100): on the left, previous and next day as chevron icon buttons round the
/// date picker, which reads Today on today; on the right, Copy previous day. On a narrow
/// window Copy wraps onto its own line and stays right.
fn day_bar(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.attendance;
    let step = |glyph, key: &str, label: &str, by: i64| {
        IconButton::new(glyph)
            .label(label)
            .on_press(move |s: &mut State| s.step_day(by))
            .build(k)
            .key(key)
    };
    let label = if p.date == s.db().today() {
        "Today".to_string()
    } else {
        p.date.0.format("%a %-d %b %Y").to_string()
    };
    let note = match &p.default {
        DayKind::Working => None,
        other => Some(muted(k, "day-kind", default_label(other)).w(240.0)),
    };
    row()
        .key("day-bar")
        .w_full()
        .flex_wrap()
        .gap(8.0)
        .items_center()
        .child(
            row()
                .key("day-nav")
                .gap(8.0)
                .items_center()
                .child(step(&CHEVRON_LEFT, "prev-day", "Previous day", -1))
                .child(date_picker(
                    k,
                    layer,
                    "attendance-date",
                    label,
                    p.date,
                    p.calendar,
                    |s| &mut s.attendance.calendar,
                    State::show_day,
                ))
                .child(step(&CHEVRON_RIGHT, "next-day", "Next day", 1)),
        )
        .children(note)
        .child(
            row().key("day-actions").grow(1.0).justify_end().child(
                Button::new("Copy previous day")
                    .variant(ButtonVariant::Neutral)
                    .disabled(p.copy_blocked.is_some())
                    .help(
                        p.copy_blocked
                            .clone()
                            .unwrap_or_else(|| "Copy the previous working day's marks".into()),
                    )
                    .on_press(State::open_copy_day)
                    .build(k)
                    .key("copy-day"),
            ),
        )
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
    // What this day's record already drew from each ledger: the balances shown include it.
    let rec = p.row(employee_id).and_then(|r| r.record.as_ref());
    let drawn = |days: fn(AttendanceStatus) -> f64| {
        rec.map_or(0.0, |r| (days(r.status) - r.loss_of_pay).max(0.0))
    };
    let pl = match p.balance {
        Some(b) => {
            let lapsed = if b.lapsed > 0.0 {
                format!(" {} day(s) lapsed earlier this leave year.", b.lapsed)
            } else {
                String::new()
            };
            let need = worksy_core::paid_leave_days(p.status);
            Balance {
                key: "paid-leave",
                what: "paid leaves",
                label: "Paid leaves:",
                value: b.balance.to_string(),
                tip: format!(
                    "{} available this leave year. Paid leave past this balance is counted as \
                     loss of pay.{lapsed}",
                    b.balance
                ),
                lop: loss_of_pay(need, b.balance + drawn(worksy_core::paid_leave_days)),
            }
        }
        None => Balance {
            key: "paid-leave",
            what: "paid leaves",
            label: "Paid leaves:",
            value: "none".into(),
            tip: "The agency has no leave policy for this day. Paid leave past this balance is \
                  counted as loss of pay."
                .into(),
            lop: 0.0,
        },
    };
    let co = Balance {
        key: "comp-off",
        what: "comp offs",
        label: "Comp offs:",
        value: p.comp_off.to_string(),
        tip: format!(
            "{} available on this day. Comp off past this balance is counted as loss of pay.",
            p.comp_off
        ),
        lop: loss_of_pay(
            worksy_core::comp_off_days(p.status),
            p.comp_off + drawn(worksy_core::comp_off_days),
        ),
    };
    FormModal::new("attendance-form", name, State::close_attendance_form)
        .subtitle(p.date.0.format("%A, %-d %B %Y").to_string())
        .popups(popups)
        .child(Field::new().label("Status").control(status).build(k))
        .child(Field::new().label("Type").control(kind).build(k))
        .child(Field::new().label("Remarks").control(remarks).build(k))
        .child(
            col()
                .key("form-balances")
                .w_full()
                .gap(4.0)
                .children(balance_lines(k, [pl, co])),
        )
        .save("Save", State::save_attendance_form)
        .build(s, k, layer);
}

/// Days of a status's `need` that `available` doesn't cover: its loss of pay.
fn loss_of_pay(need: f64, available: f64) -> f64 {
    (need - available.max(0.0)).clamp(0.0, need)
}

/// One balance under the form's fields (#79).
struct Balance {
    key: &'static str,
    /// What the info icon is about, for its accessible name.
    what: &'static str,
    label: &'static str,
    value: String,
    tip: String,
    /// The day's loss of pay past the balance.
    lop: f64,
}

/// The balances under the form's fields (#79, #100): rows of one fixed width, each its label on
/// the left and its number and info icon on the right, so the numbers share a right edge and the
/// icons an x. A loss of pay past a balance warns under its row, aligned with the label. The
/// tooltip sits over the balance's full-width block, so it stays inside the modal.
fn balance_lines<const N: usize>(k: &Kit, lines: [Balance; N]) -> [El; N] {
    let number = k.ty.body.features("'tnum' 1");
    let widest = |w: &dyn Fn(&Balance) -> f32| lines.iter().map(w).fold(0.0, f32::max).ceil();
    let label_w = widest(&|b| widgets::text_width(b.label, k.ty.body));
    let value_w = widest(&|b| widgets::text_width(&b.value, number));
    lines.map(|b| {
        let info = widgets::info_icon(
            k,
            &format!("{}-info", b.key),
            format!("About {}", b.what),
            b.tip,
        )
        .help_above()
        .help_anchor(b.key);
        let warning = (b.lop > 0.0).then(|| {
            text(format!("This day will be {} day loss of pay", b.lop))
                .key(format!("{}-lop", b.key))
                .font(k.ty.small)
                .color(k.c.danger.fg)
        });
        col()
            .key(b.key)
            .w_full()
            .items_start()
            .gap(2.0)
            .child(
                row()
                    .key(format!("{}-line", b.key))
                    .gap(8.0)
                    .items_center()
                    .child(
                        text(b.label)
                            .font(k.ty.body)
                            .color(k.c.text_base)
                            .w(label_w),
                    )
                    .child(
                        text(b.value)
                            .key(format!("{}-value", b.key))
                            .font(number)
                            .color(k.c.text_base)
                            .align(Align::End)
                            .w(value_w),
                    )
                    .child(info),
            )
            .children(warning)
    })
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
    // Type and Remarks hide on a narrow window and Remarks shrinks, so the row's Delete
    // stays whole without a sideways scroll at 1280 pt, 200% and 640 pt (#111).
    .low()
    .flex("remarks", "Remarks", 80.0, Align::Start)
    .low()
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
    .actions(232.0, |s, i, k| {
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
    .empty(if p.query.text.trim().is_empty() && p.agency.is_none() {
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

/// The open copy preview's rows, or none.
fn copy_rows(s: &State) -> &[worksy_core::CopyRow] {
    s.attendance
        .copy
        .as_ref()
        .map_or(&[], |c| c.preview.rows.as_slice())
}

/// The copy preview's table width; the dialog is this plus its padding.
const COPY_TABLE_W: f32 = 960.0;

/// The copy preview (#72): the previous working day's marks, a tick per row that can be
/// copied, and the skipped ones greyed out with why.
fn copy_modal(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(c) = &s.attendance.copy else {
        return;
    };
    let source = short_day(c.preview.source);
    let ticked = c.ticked.iter().filter(|&&t| t).count();
    let kit = k.clone();
    let table = DataTable::new(
        "copy-table",
        (
            |s| &s.attendance.copy_table,
            |s| &mut s.attendance.copy_table,
        ),
        |s| copy_rows(s).len(),
        |s, i| format!("copy-{}", copy_rows(s).get(i).map_or(0, |r| r.employee_id)),
    )
    .column("pick", "", 44.0, Align::Center)
    .column("name", "Name", 0.0, Align::Start)
    .column("agency", "Agency", 120.0, Align::Start)
    .low()
    .fit("source", "Source", [&source], Align::End)
    .fit(
        "status",
        "Status",
        AttendanceStatus::ALL.iter().map(|&s| status_label(s)),
        Align::Start,
    )
    .fit(
        "type",
        "Type",
        AttendanceType::ALL.iter().map(|&t| type_label(t)),
        Align::Start,
    )
    .low()
    .column("remarks", "Remarks", 0.0, Align::Start)
    .cells(move |s, i, col| {
        let Some(c) = &s.attendance.copy else {
            return Cell::text("");
        };
        let Some(r) = c.preview.rows.get(i) else {
            return Cell::text("");
        };
        let cell = match (col, r.skip) {
            ("pick", Some(_)) => return Cell::text(""),
            ("pick", None) => {
                return Cell::el(
                    Checkbox::new(c.ticked[i])
                        .label(r.name.clone())
                        .hide_label()
                        .on_toggle(move |s: &mut State| s.toggle_copy(i))
                        .build(&kit)
                        .key("pick"),
                );
            }
            ("name", _) => Cell::text(&r.name),
            ("agency", _) => Cell::text(&r.agency_name),
            ("source", _) => Cell::text(short_day(c.preview.source)),
            ("status", None) => {
                return Cell::el(chip(
                    &kit,
                    status_tone(r.status, 0.0),
                    status_label(r.status),
                ));
            }
            ("status", Some(_)) => Cell::text(status_label(r.status)),
            // The type the copy saves: none takes the status's default (#74).
            ("type", _) => Cell::text(
                worksy_core::resolve_type(r.status, None, r.attendance_type).map_or("", type_label),
            ),
            (_, Some(skip)) => Cell::text(skip_label(skip)),
            _ => Cell::text(r.remarks.clone().unwrap_or_default()),
        };
        if r.skip.is_some() { cell.muted() } else { cell }
    })
    .selection(c.cursor.row, |s, i| {
        if let Some(c) = &mut s.attendance.copy {
            c.cursor.row = i;
        }
    })
    .empty(format!("Nobody was marked on {source}."))
    .build(s, k);
    let scope = s
        .attendance
        .agency_name(s.attendance.agency)
        .map_or(String::new(), |a| format!(" in {a}"));
    let mut modal = FormModal::new(
        "copy-day",
        format!("Copy {source} to {}", short_day(c.preview.target)),
        State::close_copy_day,
    )
    .note(format!(
        "{ticked} of {} mark(s){scope} ticked. Present and On site are ticked; tick Half day \
         and Absent by hand. Existing marks and leave are never copied.",
        c.preview.rows.len()
    ))
    .width(COPY_TABLE_W + 32.0)
    .focus_cancel()
    .child(col().key("copy-table-box").w_full().child(table));
    if ticked > 0 {
        modal = modal.save(format!("Copy {ticked} mark(s)"), |s, _| s.finish_copy_day());
    }
    modal.build(s, k, layer);
}

/// The day view's agency filter.
fn agency_filter(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.attendance;
    let mut names = vec![ALL];
    names.extend(p.agencies.iter().map(|a| a.name.as_str()));
    Select::new("attendance-agency-filter", &names)
        .label("Filter by agency")
        .current(Some(p.agency_name(p.agency).unwrap_or(ALL)))
        .width(200.0)
        .open(p.picker == Some(Picker::Agency))
        .on_toggle(|s: &mut State| {
            let p = &mut s.attendance.picker;
            *p = if *p == Some(Picker::Agency) {
                None
            } else {
                Some(Picker::Agency)
            };
        })
        .on_close(|s: &mut State| s.attendance.picker = None)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            let id = s
                .attendance
                .agencies
                .iter()
                .find(|a| a.name == v)
                .map(|a| a.id);
            s.filter_attendance(id);
        })
        .build(k, layer)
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
    copy_modal(s, k, layer);
    let marked = p.list.iter().filter(|r| r.record.is_some()).count();
    // The date is the day bar's; the panel keeps the live counts.
    page = page.child(
        Panel::new("attendance-panel")
            .count(p.list.len())
            .note(format!("{marked} marked"))
            .centre(vec![
                search(
                    k,
                    "attendance-search",
                    "Search name or agency",
                    &p.query,
                    |s| &mut s.attendance.query,
                    State::load_day,
                ),
                agency_filter(s, k, layer),
            ])
            .actions(vec![crate::widgets::legend(s, k, layer)])
            .build(k, table(s, k)),
    );
    crate::widgets::screen(s, "attendance-scroll", page)
}
