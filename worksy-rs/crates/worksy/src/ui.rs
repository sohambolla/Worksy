//! App state, routes and screens. The UI holds no business rules: it calls the core facade.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use rune::{
    Align, Cx, El, FileDialogOptions, FileDialogResult, ScrollSpec, TextEdit, Tx, col, row, text,
};
use rune_kit::{
    Button, ButtonVariant, Cell, ControlSize, Field, Kit, Sidebar, SidebarRow, Spinner, TableState,
    TextInput,
};
use worksy_core::{DB_FILE, Db, MigrateReport, Profile, Session, Settings, Theme};

use crate::agencies;
use crate::attendance;
use crate::comp_offs;
use crate::dashboard;
use crate::employees;
use crate::flags;
use crate::holidays::{self, Holidays};
use crate::keymap::{self, Overlay, Pending};
use crate::leave;
use crate::monthly;
use crate::search::Search;
use crate::theme;
use crate::widgets::{self, Confirm, DataTable, Toast};

/// Shell sections, one per feature area of spec #1, in sidebar order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Dashboard,
    Attendance,
    Monthly,
    Employees,
    Agencies,
    Leave,
    CompOffs,
    Calendar,
    Flags,
    Exports,
    Profile,
}

impl Section {
    pub const ALL: [Section; 11] = [
        Section::Dashboard,
        Section::Attendance,
        Section::Monthly,
        Section::Employees,
        Section::Agencies,
        Section::Leave,
        Section::CompOffs,
        Section::Calendar,
        Section::Flags,
        Section::Exports,
        Section::Profile,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::Dashboard => "Dashboard",
            Section::Attendance => "Attendance",
            Section::Monthly => "Monthly report",
            Section::Employees => "Employees",
            Section::Agencies => "Agencies & leave policies",
            Section::Leave => "Leave",
            Section::CompOffs => "Comp offs",
            Section::Calendar => "Holidays & weekly offs",
            Section::Flags => "Flags",
            Section::Exports => "Exports",
            Section::Profile => "Profile",
        }
    }

    fn key(self) -> String {
        format!("nav-{self:?}").to_lowercase()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// No database in the data dir yet: import the Windows data or start empty.
    FirstRun,
    /// The database exists but was refused (unknown schema, failed integrity check, ...).
    Refused,
    Login,
    /// The signed-in admin must pick a new password first.
    ForcedChange,
    Shell(Section),
}

/// A first-run import of the Windows data.
pub enum Import {
    /// `worksy_core::migrate` runs on a worker thread; it sends the opened database when done.
    Running(mpsc::Receiver<worksy_core::Result<(MigrateReport, Db)>>),
    Done(MigrateReport),
    Failed(String),
}

/// What a confirm dialog runs when confirmed.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Logout,
    RemoveHoliday(i64),
    /// Delete the agency (id, name).
    DeleteAgency(i64, String),
    /// Delete the employee (id, name).
    DeleteEmployee(i64, String),
    /// Move a resolved flag back to another status.
    SetFlagStatus(i64, worksy_core::models::FlagStatus),
    /// Delete the attendance record (id, employee name).
    DeleteAttendance(i64, String),
}

pub struct State {
    pub data_dir: PathBuf,
    pub db: Option<Db>,
    pub route: Route,
    /// The signed-in admin, in memory only.
    pub session: Option<Session>,
    /// Loaded when the profile page opens.
    pub profile: Option<Profile>,
    pub username: TextEdit,
    /// The login password. Kept until a forced change is done, as its "current password".
    pub password: TextEdit,
    pub current_password: TextEdit,
    pub new_password: TextEdit,
    pub repeat_password: TextEdit,
    /// The open form's error, shown under it.
    pub form_error: Option<String>,
    pub toast: Option<Toast>,
    pub confirm: Option<Confirm>,
    pub holidays: Holidays,
    pub agencies: agencies::Page,
    pub employees: employees::Page,
    pub flags: flags::Page,
    pub attendance: attendance::Page,
    pub leave: leave::Page,
    pub comp_offs: comp_offs::Page,
    pub monthly: monthly::Page,
    /// The open export dialog (#20).
    pub export: crate::export::Page,
    /// The Exports page (#55).
    pub exports: crate::export::Hub,
    pub dashboard: dashboard::Page,
    /// The Ctrl+K search.
    pub search: Search,
    /// Decodes photo previews. Made in `AppSpec::setup`, so `None` until the window runs.
    pub images: Option<rune::ImageCache>,
    /// The first-run import, once started.
    pub import: Option<Import>,
    /// The imported row counts' table.
    pub counts: TableState,
    /// Why the database was refused, on [`Route::Refused`].
    pub refused: Option<String>,
    /// The open help or search overlay.
    pub overlay: Option<Overlay>,
    /// A half-typed key sequence.
    pub pending: Option<Pending>,
    /// UI settings (the zoom), from `settings_file`.
    pub settings: Settings,
    /// Where `settings` are saved. `None` keeps them in memory only (tests, no `$HOME`).
    pub settings_file: Option<PathBuf>,
    /// The window's `[width, height]` in points at the current zoom, as the view last laid it
    /// out (a `Cell`: the view reads it from the layout).
    pub window: std::cell::Cell<[f32; 2]>,
    /// The height of the screen's scrolling body, which its main list fills.
    pub page_h: std::cell::Cell<f32>,
    /// Reduce Motion (the desktop's setting) as the view last saw it: no motion at all (#65).
    pub reduced_motion: std::cell::Cell<bool>,
    /// The section the view last drew, and whether its page rose in: only a page moved to
    /// from another does, never the first one (#65).
    page_shown: std::cell::Cell<Option<(Section, bool)>>,
    /// The sidebar overlay on a narrow window (Ctrl+B).
    pub nav_open: bool,
}

impl State {
    pub fn new(data_dir: PathBuf, db: Option<Db>) -> State {
        State {
            route: if db.is_some() {
                Route::Login
            } else {
                Route::FirstRun
            },
            data_dir,
            db,
            session: None,
            profile: None,
            username: TextEdit::default(),
            password: TextEdit::default(),
            current_password: TextEdit::default(),
            new_password: TextEdit::default(),
            repeat_password: TextEdit::default(),
            form_error: None,
            toast: None,
            confirm: None,
            holidays: Holidays {
                year: worksy_core::today().year(),
                ..Holidays::default()
            },
            agencies: agencies::Page::default(),
            employees: employees::Page::default(),
            flags: flags::Page::default(),
            attendance: attendance::Page::default(),
            leave: leave::Page {
                year: worksy_core::today().year(),
                ..leave::Page::default()
            },
            comp_offs: comp_offs::Page::default(),
            monthly: monthly::Page::default(),
            export: Default::default(),
            exports: Default::default(),
            dashboard: dashboard::Page::default(),
            search: Search::default(),
            images: None,
            import: None,
            counts: TableState::default(),
            refused: None,
            overlay: None,
            pending: None,
            settings: Settings::default(),
            settings_file: None,
            // The window's first size, so the first frame is already laid out for it.
            window: std::cell::Cell::new([WINDOW.0, WINDOW.1]),
            page_h: std::cell::Cell::new(WINDOW.1 - 2.0 * PAGE_PAD),
            reduced_motion: std::cell::Cell::new(false),
            page_shown: std::cell::Cell::new(None),
            nav_open: false,
        }
    }

    pub fn breakpoint(&self) -> widgets::Breakpoint {
        widgets::Breakpoint::of(self.window.get()[0])
    }

    /// Loads the settings from `file`, which later changes are saved to.
    pub fn with_settings(self, file: Option<PathBuf>) -> State {
        State {
            settings: file.as_deref().map(Settings::load).unwrap_or_default(),
            settings_file: file,
            ..self
        }
    }

    /// Zooms by `steps` × 10% (0 resets to 100%), saves it and toasts the new level.
    pub fn zoom(&mut self, steps: i64) {
        let changed = if steps == 0 {
            self.settings.set_zoom(100)
        } else {
            self.settings.step_zoom(steps)
        };
        if changed
            && let Some(file) = &self.settings_file
            && let Err(e) = self.settings.save(file)
        {
            self.toast = Some(Toast::error(format!("Could not save the zoom: {e}")));
            return;
        }
        self.toast = Some(Toast::info(format!("Zoom {}%", self.settings.zoom)));
    }

    /// Switches the colour theme at once and saves it.
    pub fn set_theme(&mut self, theme: Theme) {
        if self.settings.theme == theme {
            return;
        }
        self.settings.theme = theme;
        if let Some(file) = &self.settings_file
            && let Err(e) = self.settings.save(file)
        {
            self.toast = Some(Toast::error(format!("Could not save the theme: {e}")));
        }
    }

    /// The app could not open the data dir's database; `why` is shown in the window.
    pub fn refused(data_dir: PathBuf, why: String) -> State {
        State {
            route: Route::Refused,
            refused: Some(why),
            ..State::new(data_dir, None)
        }
    }

    /// Imports the Windows data (`from` is the folder or the worksy.sqlite) in the background.
    pub fn import(&mut self, from: PathBuf) {
        let (send, recv) = mpsc::channel();
        let data_dir = self.data_dir.clone();
        std::thread::spawn(move || {
            let result = worksy_core::migrate(&from, &data_dir, false).and_then(|report| {
                let db = worksy_core::start(&data_dir)?.expect("migrate wrote the database");
                Ok((report, db))
            });
            // The receiver is gone only when the app is closing.
            let _ = send.send(result);
        });
        self.import = Some(Import::Running(recv));
    }

    /// Takes a finished import's result. Returns true when it finished.
    pub fn poll_import(&mut self) -> bool {
        let Some(Import::Running(recv)) = &self.import else {
            return false;
        };
        let next = match recv.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                Import::Failed("the import stopped unexpectedly".into())
            }
            Ok(Err(e)) => Import::Failed(e.to_string()),
            Ok(Ok((report, db))) => {
                self.db = Some(db);
                Import::Done(report)
            }
        };
        self.import = Some(next);
        true
    }

    /// After a successful import, on to the login.
    pub fn finish_import(&mut self) {
        self.import = None;
        self.route = Route::Login;
    }

    /// Creates an empty database with the seeded admin and goes to the login.
    pub fn start_empty(&mut self) {
        match worksy_core::start_empty(&self.data_dir) {
            Ok(db) => {
                self.db = Some(db);
                self.import = None;
                self.route = Route::Login;
                self.toast = Some(Toast::info(
                    "Empty database created. Sign in as admin with password admin, then choose your own.",
                ));
            }
            Err(e) => self.import = Some(Import::Failed(e.to_string())),
        }
    }

    pub(crate) fn db(&self) -> &Db {
        self.db
            .as_ref()
            .expect("screens past login have a database")
    }

    fn clear_passwords(&mut self) {
        for f in [
            &mut self.password,
            &mut self.current_password,
            &mut self.new_password,
            &mut self.repeat_password,
        ] {
            f.clear();
        }
    }

    pub fn login(&mut self) {
        match self.db().login(&self.username.text, &self.password.text) {
            Ok(session) => {
                self.form_error = None;
                self.route = if session.must_change_password {
                    Route::ForcedChange
                } else {
                    Route::Shell(Section::Dashboard)
                };
                if !session.must_change_password {
                    self.password.clear();
                }
                let forced = session.must_change_password;
                self.session = Some(session);
                if !forced {
                    self.go(Section::Dashboard);
                }
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    /// Changes the password from `current`, checking the two new entries match.
    fn change_password(&mut self, current: String) -> bool {
        if self.new_password.text != self.repeat_password.text {
            self.form_error = Some("The new passwords do not match".into());
            return false;
        }
        let mut session = self.session.clone().expect("signed in");
        match self
            .db()
            .change_password(&mut session, &current, &self.new_password.text)
        {
            Ok(()) => {
                self.session = Some(session);
                self.form_error = None;
                self.clear_passwords();
                self.toast = Some(Toast::info("Password changed"));
                true
            }
            Err(e) => {
                self.form_error = Some(e.to_string());
                false
            }
        }
    }

    pub fn finish_forced_change(&mut self) {
        if self.change_password(self.password.text.clone()) {
            self.go(Section::Dashboard);
        }
    }

    pub fn change_own_password(&mut self) {
        if self.change_password(self.current_password.text.clone()) {
            self.go(Section::Profile);
        }
    }

    pub fn go(&mut self, section: Section) {
        self.form_error = None;
        self.nav_open = false;
        self.route = Route::Shell(section);
        if section == Section::Dashboard {
            self.dashboard.focus = dashboard::Focus::default();
            self.dashboard.cursor = keymap::Cursor::default();
            self.load_dashboard();
        }
        if section == Section::Calendar {
            self.close_holiday_form();
            self.show_holidays(self.holidays.year);
        }
        if section == Section::Agencies {
            self.agencies.form = None;
            self.agencies.history_of = None;
            self.load_agencies();
        }
        if section == Section::Attendance {
            self.attendance.calendar.open = false;
            self.close_attendance_form();
            self.load_day();
        }
        if section == Section::Employees {
            self.close_employee_form();
            self.close_employee_import();
            self.load_employees();
        }
        if section == Section::Leave {
            self.leave.picker = false;
            self.close_leave_form();
            self.load_leave();
        }
        if section == Section::CompOffs {
            self.close_comp_off_form();
            self.load_comp_offs();
        }
        if section == Section::Monthly {
            self.monthly_escape();
            self.load_month();
        }
        if section == Section::Flags {
            self.close_flag_review();
            self.load_flags();
        }
        if section == Section::Profile {
            let profile = self.session.as_ref().map(|s| self.db().profile(s));
            match profile {
                Some(Ok(p)) => self.profile = Some(p),
                Some(Err(e)) => self.toast = Some(Toast::error(e.to_string())),
                None => {}
            }
        }
    }

    pub fn ask_logout(&mut self) {
        self.confirm = Some(Confirm {
            title: "Log out?".into(),
            body: "You will need your password to sign in again.".into(),
            verb: "Log out".into(),
            action: Action::Logout,
        });
    }

    /// A create or edit form ([`widgets::FormModal`]) is open on the current screen.
    pub fn form_open(&self) -> bool {
        match self.route {
            Route::Shell(Section::Agencies) => self.agencies.form.is_some(),
            Route::Shell(Section::Employees) => self.employees.form.is_some(),
            Route::Shell(Section::Calendar) => self.holidays.form.is_some(),
            Route::Shell(Section::Flags) => self.flags.review.is_some(),
            Route::Shell(Section::Attendance) => self.attendance.form.is_some(),
            Route::Shell(Section::Leave) => self.leave.form.is_some(),
            Route::Shell(Section::CompOffs) => self.comp_offs.form.is_some(),
            _ => false,
        }
    }

    /// A detail table (a ledger or a history) is open over the current screen's list.
    pub fn detail_open(&self) -> bool {
        match self.route {
            Route::Shell(Section::Agencies) => self.agencies.history_of.is_some(),
            Route::Shell(Section::Attendance) => self.attendance.history.is_some(),
            Route::Shell(Section::Leave) => self.leave.ledger.is_some(),
            Route::Shell(Section::CompOffs) => self.comp_offs.employee.is_some(),
            _ => false,
        }
    }

    /// Ctrl+Enter: saves the open form.
    pub fn save_form(&mut self, tx: &mut Tx) {
        match self.route {
            Route::Shell(Section::Agencies) => self.save_agency_form(tx),
            Route::Shell(Section::Employees) => self.save_employee_form(tx),
            Route::Shell(Section::Calendar) => self.save_holiday(tx),
            Route::Shell(Section::Flags) => self.resolve_reviewed_flag(tx),
            Route::Shell(Section::Attendance) => self.save_attendance_form(tx),
            Route::Shell(Section::Leave) => self.save_leave_entry(tx),
            Route::Shell(Section::CompOffs) => self.save_comp_off(tx),
            _ => {}
        }
    }

    pub fn run(&mut self, action: Action) {
        match action {
            Action::Logout => {
                self.session = None;
                self.profile = None;
                self.form_error = None;
                self.clear_passwords();
                self.route = Route::Login;
                self.toast = Some(Toast::info("Logged out"));
            }
            Action::RemoveHoliday(id) => self.remove_holiday(id),
            Action::DeleteAgency(id, name) => self.delete_agency(id, &name),
            Action::DeleteEmployee(id, name) => self.delete_employee(id, &name),
            Action::SetFlagStatus(id, status) => self.apply_flag_status(id, status),
            Action::DeleteAttendance(id, name) => self.delete_attendance(id, &name),
        }
    }
}

/// Frame hook: takes a finished import, times out the toast and a half-typed key sequence.
pub fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let imported = s.poll_import() | keymap::poll(s, now);
    if matches!(s.import, Some(Import::Running(_))) {
        tx.wake_after(Duration::from_millis(100));
    }
    widgets::poll_toast(&mut s.toast, now, tx) || imported
}

/// The window's size when it opens, in points.
pub const WINDOW: (f32, f32) = (1280.0, 800.0);

/// The smallest shell, in view points, before the window scrolls instead of squeezing.
const SHELL_MIN: (f32, f32) = (480.0, 400.0);

/// The page's padding on a wide window.
const PAGE_PAD: f32 = 32.0;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    // Rune's page zoom: text, spacing, icons and hit areas scale together.
    cx.zoom(f32::from(s.settings.zoom) / 100.0);
    // Layout reads settle in the commit that lays out, so the first frame already fits.
    if let Some(size) = cx.layout_size("root") {
        s.window.set(size);
    }
    if let Some([_, h]) = cx.layout_size("page-body") {
        s.page_h.set(h);
    }
    let reduced = cx.is_reduced_motion();
    s.reduced_motion.set(reduced);
    let k = theme::kit(s.settings.theme);
    let t = theme::tokens_of(s.settings.theme);
    let mut layer = Vec::new();
    let body = match s.route {
        Route::FirstRun => first_run(s, &k),
        Route::Refused => refused(s, &k),
        Route::Login => login(s, &k),
        Route::ForcedChange => forced_change(s, &k),
        Route::Shell(section) => shell(s, &k, section, &mut layer),
    };
    let base = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(t.page)
        .scroll_xy()
        .on_layout_tx(resized)
        .child(body);
    crate::export::period_dialog(s, &k, &mut layer);
    crate::export::dialog(s, &k, &mut layer);
    widgets::confirm(s, &k, &mut layer);
    keymap::overlay(s, &k, &mut layer);
    widgets::toast(s, &k, &mut layer);
    // Motion is opt-in (#65): everything lands at once and only what `widgets` animates moves,
    // so nothing runs past `theme::motion::MAX`. Colours change on a short spring, or at once
    // under Reduce Motion.
    let root = rune_kit::root(base, layer).instant_changes();
    if reduced {
        root.motion(rune::Spring::NONE)
            .hover_motion_within(rune::Anim::INSTANT, rune::Anim::INSTANT)
    } else {
        root.motion(theme::motion::MOVE)
    }
}

/// The window was resized: keep the selected row in view, and drop the sidebar overlay once
/// the sidebar is back.
fn resized(s: &mut State, r: [f32; 4], tx: &mut Tx) {
    if widgets::Breakpoint::of(r[2]) != widgets::Breakpoint::Narrow {
        s.nav_open = false;
    }
    keymap::reveal(s, tx);
}

pub(crate) fn heading(k: &Kit, key: &str, t: impl Into<String>) -> El {
    text(t.into())
        .key(key)
        .font(
            rune::TextStyle {
                size: 20.0,
                ..k.ty.ui_medium
            }
            .lh(28.0),
        )
        .color(k.c.text_base)
}

pub(crate) fn muted(k: &Kit, key: &str, t: impl Into<String>) -> El {
    text(t.into())
        .key(key)
        .font(k.ty.body)
        .color(k.c.text_muted)
        .wrap()
        .w_full()
}

/// A centred column for the pre-shell screens.
fn panel(key: &str, children: Vec<El>) -> El {
    col()
        .key("center")
        .w_full()
        .h_full()
        .center()
        .child(col().key(key).w(360.0).gap(16.0).children(children))
}

pub(crate) fn error_line(s: &State, k: &Kit) -> Option<El> {
    let e = s.form_error.as_ref()?;
    Some(
        text(e.clone())
            .key("form-error")
            .role("alert")
            .font(k.ty.body)
            .color(k.c.danger.fg)
            .wrap()
            .w_full(),
    )
}

fn password_field(
    k: &Kit,
    key: &str,
    label: &str,
    edit: &TextEdit,
    lens: fn(&mut State) -> &mut TextEdit,
    submit: fn(&mut State),
) -> El {
    Field::new()
        .label(label)
        .control(
            TextInput::new(edit)
                .label(label)
                .secure()
                .width(None)
                .on_edit(lens)
                .on_submit(move |s: &mut State, _: &mut Tx| submit(s))
                .build(k)
                .key(key),
        )
        .build(k)
}

/// Asks for the Windows data with a native folder (`folder`) or file dialog, then imports it.
pub(crate) fn pick_import(tx: &mut Tx, folder: bool) {
    let answer = |s: &mut State, picked: FileDialogResult, _: &mut Tx| match picked {
        Ok(Some(from)) => s.import(from),
        Ok(None) => {}
        Err(e) => s.import = Some(Import::Failed(e.to_string())),
    };
    let options = FileDialogOptions {
        title: "Import Windows Worksy data".into(),
        ..Default::default()
    };
    if folder {
        tx.open_folder(options, answer);
    } else {
        tx.open_file(options.filter("Worksy database", &["sqlite"]), answer);
    }
}

fn first_run(s: &State, k: &Kit) -> El {
    let mut children = vec![heading(k, "title", "Welcome to Worksy")];
    if !matches!(s.import, Some(Import::Done(_))) {
        children.push(muted(
            k,
            "where",
            format!("There is no database in {} yet.", s.data_dir.display()),
        ));
    }
    match &s.import {
        Some(Import::Running(_)) => {
            children.push(
                row()
                    .key("importing")
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(Spinner::new().build(k))
                    .child(muted(
                        k,
                        "importing-text",
                        "Importing and checking your data…",
                    )),
            );
            return panel("first-run", children);
        }
        Some(Import::Done(report)) => {
            children.push(muted(
                k,
                "imported",
                format!(
                    "Imported {} into {}. Schema version {}; integrity and foreign keys ok; {} backup file(s) copied.",
                    report.source.display(),
                    report.target.display(),
                    report.schema_version,
                    report.backups_copied
                ),
            ));
            fn counts(s: &State) -> &[(&'static str, i64)] {
                match &s.import {
                    Some(Import::Done(r)) => &r.row_counts,
                    _ => &[],
                }
            }
            let counts = DataTable::new(
                "row-counts",
                (|s| &s.counts, |s| &mut s.counts),
                |s| counts(s).len(),
                |s, i| format!("count-{}", counts(s)[i].0),
            )
            .column("table", "Table", 0.0, Align::Start)
            .column("rows", "Rows", 90.0, Align::End)
            .cells(|s, i, col| {
                let (table, n) = counts(s)[i];
                match col {
                    "table" => Cell::text(table),
                    _ => Cell::text(n.to_string()).mono(),
                }
            })
            .build(s, k);
            children.push(counts);
            children.push(
                Button::new("Continue to sign in")
                    .variant(ButtonVariant::Contrast)
                    .control_size(ControlSize::Large)
                    .on_press(|s: &mut State| s.finish_import())
                    .build(k)
                    .key("continue"),
            );
            return panel("first-run", children);
        }
        Some(Import::Failed(e)) => children.push(
            text(e.clone())
                .key("import-error")
                .role("alert")
                .font(k.ty.body)
                .color(k.c.danger.fg)
                .wrap()
                .w_full(),
        ),
        None => {}
    }
    children.extend([
        muted(
            k,
            "import-how",
            "Copy your Windows Worksy folder to this machine and pick it. Its worksy.sqlite is copied and checked; the original is never changed.",
        ),
        Button::new("Import Windows folder…")
            .variant(ButtonVariant::Contrast)
            .control_size(ControlSize::Large)
            .on_press_tx(|_: &mut State, tx: &mut Tx| pick_import(tx, true))
            .build(k)
            .key("import-folder"),
        Button::new("Import a worksy.sqlite file…")
            .on_press_tx(|_: &mut State, tx: &mut Tx| pick_import(tx, false))
            .build(k)
            .key("import-file"),
        muted(
            k,
            "empty-how",
            "No Windows data? Start with an empty database and the admin account admin / admin.",
        ),
        Button::new("Start empty")
            .variant(ButtonVariant::Neutral)
            .on_press(|s: &mut State| s.start_empty())
            .build(k)
            .key("start-empty"),
    ]);
    panel("first-run", children)
}

fn refused(s: &State, k: &Kit) -> El {
    let mut children = vec![heading(k, "title", "Worksy cannot open its database")];
    children.extend(s.refused.as_ref().map(|why| {
        text(why.clone())
            .key("why")
            .role("alert")
            .font(k.ty.body)
            .color(k.c.danger.fg)
            .wrap()
            .w_full()
    }));
    if !s.data_dir.as_os_str().is_empty() {
        children.push(muted(
            k,
            "where",
            format!("Database: {}", s.data_dir.join(DB_FILE).display()),
        ));
    }
    children.push(muted(
        k,
        "how",
        "Run `worksy doctor` in a terminal for a full check, then start Worksy again.",
    ));
    panel("refused", children)
}

fn login(s: &State, k: &Kit) -> El {
    let mut children = vec![
        heading(k, "title", "Worksy"),
        muted(k, "subtitle", "Sign in with your admin account."),
        Field::new()
            .label("Username")
            .control(
                TextInput::new(&s.username)
                    .label("Username")
                    .width(None)
                    .on_edit(|s: &mut State| &mut s.username)
                    .on_submit(|s: &mut State, _: &mut Tx| s.login())
                    .build(k)
                    .key("username"),
            )
            .build(k),
        password_field(
            k,
            "password",
            "Password",
            &s.password,
            |s| &mut s.password,
            State::login,
        ),
    ];
    children.extend(error_line(s, k));
    children.push(
        Button::new("Sign in")
            .variant(ButtonVariant::Contrast)
            .control_size(ControlSize::Large)
            .on_press(|s: &mut State| s.login())
            .build(k)
            .key("sign-in"),
    );
    panel("login", children)
}

fn forced_change(s: &State, k: &Kit) -> El {
    let mut children = vec![
        heading(k, "title", "Choose a new password"),
        muted(
            k,
            "subtitle",
            "You are signed in with a temporary password. Pick your own to continue.",
        ),
        password_field(
            k,
            "new-password",
            "New password",
            &s.new_password,
            |s| &mut s.new_password,
            State::finish_forced_change,
        ),
        password_field(
            k,
            "repeat-password",
            "Repeat new password",
            &s.repeat_password,
            |s| &mut s.repeat_password,
            State::finish_forced_change,
        ),
    ];
    children.extend(error_line(s, k));
    children.push(
        Button::new("Save password")
            .variant(ButtonVariant::Contrast)
            .control_size(ControlSize::Large)
            .on_press(|s: &mut State| s.finish_forced_change())
            .build(k)
            .key("save-password"),
    );
    panel("forced-change", children)
}

fn shell(s: &State, k: &Kit, current: Section, layer: &mut Vec<El>) -> El {
    let mut nav = Sidebar::new()
        .label("Sections")
        .header_padding(16.0, 8.0)
        .header(
            row()
                .key("brand-row")
                .w_full()
                .child(
                    text("Worksy")
                        .key("brand")
                        .font(k.ty.ui_medium)
                        .color(k.c.text_base)
                        .grow(1.0),
                )
                .children(keymap::pending(s, k)),
        );
    let t = theme::tokens(k);
    for section in Section::ALL {
        let mut item = SidebarRow::new(section.title())
            .selected(section == current)
            .on_select(move |s: &mut State, _: &mut Tx| s.go(section))
            .build(k)
            .key(section.key())
            // Its own highlight spring would outlast `theme::motion::MAX`.
            .motion(widgets::spring(s));
        // The active section stands raised off the sidebar.
        if section == current {
            item = item.fill(t.page);
            for sh in t.raised_small() {
                item = item.box_shadow(sh);
            }
        }
        nav = nav.child(item);
    }
    let user = s.session.as_ref().map_or("", |u| u.username.as_str());
    nav = nav.footer(
        row()
            .key("account")
            .w_full()
            .items_center()
            .gap(8.0)
            .child(
                text(user.to_owned())
                    .key("user")
                    .font(k.ty.ui)
                    .color(k.c.text_muted)
                    .grow(1.0),
            )
            .child(
                Button::new("Log out")
                    .variant(ButtonVariant::Ghost)
                    .on_press(|s: &mut State| s.ask_logout())
                    .build(k)
                    .key("logout"),
            ),
    );
    let page = match current {
        Section::Profile => col()
            .key("profile-scroll")
            .w_full()
            .h_full()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .padding(widgets::DEPTH_ROOM)
            .child(profile(s, k)),
        Section::Calendar => holidays::page(s, k, layer),
        Section::Agencies => agencies::page(s, k, layer),
        Section::Employees => employees::page(s, k, layer),
        Section::Flags => flags::page(s, k, layer),
        Section::Attendance => attendance::page(s, k, layer),
        Section::Leave => leave::page(s, k, layer),
        Section::CompOffs => comp_offs::page(s, k, layer),
        Section::Monthly => monthly::page(s, k, layer),
        Section::Dashboard => dashboard::page(s, k),
        Section::Exports => crate::export::page(s, k),
    };
    // Each section's page is keyed apart, so one moved to fades up as it mounts (#65). Its
    // sequence stays the same while it shows: a changed one would replay.
    let rises = match s.page_shown.get() {
        Some((shown, rises)) if shown == current => rises,
        shown => shown.is_some(),
    };
    s.page_shown.set(Some((current, rises)));
    let page = if rises {
        widgets::entrance(s, page, theme::motion::rise())
    } else {
        page
    };
    let bp = s.breakpoint();
    let pad = match bp {
        widgets::Breakpoint::Wide => PAGE_PAD,
        widgets::Breakpoint::Medium => 24.0,
        widgets::Breakpoint::Narrow => 16.0,
    };
    let nav = col()
        .key("nav")
        .w(if bp == widgets::Breakpoint::Wide {
            232.0
        } else {
            192.0
        })
        .h_full()
        .fill(t.sidebar)
        .child(nav.build(k));
    let mut page_col = col()
        .key("page")
        // Basis 0: a wide table scrolls inside the page instead of widening it.
        .w(0.0)
        .grow(1.0)
        .h_full()
        // Past this the window scrolls instead of squeezing (300% on a small window).
        .min_w(SHELL_MIN.0)
        .min_h(SHELL_MIN.1)
        // The page's own scroll container pads the rest (widgets::DEPTH_ROOM).
        .padding(pad - widgets::DEPTH_ROOM)
        .gap(8.0);
    let mut shell = row().key("shell").w_full().h_full().min_h(SHELL_MIN.1);
    if bp == widgets::Breakpoint::Narrow {
        page_col = page_col.child(
            row()
                .key("nav-bar")
                .px(widgets::DEPTH_ROOM)
                .pt(widgets::DEPTH_ROOM)
                .child(
                    Button::new("Sections")
                        .variant(ButtonVariant::Neutral)
                        .on_press(|s: &mut State| s.nav_open = !s.nav_open)
                        .build(k)
                        .key("nav-toggle"),
                ),
        );
        if s.nav_open {
            layer.push(
                row()
                    .key("nav-overlay")
                    .absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .child(nav)
                    .child(
                        rune::el()
                            .key("nav-scrim")
                            .grow(1.0)
                            .h_full()
                            .fill(k.c.scrim)
                            .on_press(|s: &mut State| s.nav_open = false)
                            .a11y_hidden(),
                    ),
            );
        }
    } else {
        shell = shell.child(nav);
    }
    shell.child(
        page_col.child(
            col()
                .key("page-body")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(page),
        ),
    )
}

fn profile(s: &State, k: &Kit) -> El {
    let mut page =
        col()
            .key("profile")
            .w(420.0)
            .gap(16.0)
            .child(heading(k, "page-title", "Profile"));
    if let Some(p) = &s.profile {
        let line = |key: &str, label: &str, value: String| {
            row()
                .key(key)
                .gap(8.0)
                .child(
                    text(label.to_owned())
                        .font(k.ty.body)
                        .color(k.c.text_muted)
                        .w(120.0),
                )
                .child(text(value).font(k.ty.body).color(k.c.text_base))
        };
        page = page
            .child(line("profile-username", "Username", p.username.clone()))
            .child(line("profile-role", "Role", p.role.as_str().to_owned()))
            .child(line(
                "profile-created",
                "Created",
                format!("{} UTC", p.created_at),
            ))
            .child(line(
                "profile-updated",
                "Last changed",
                format!("{} UTC", p.updated_at),
            ));
        if let Some(name) = &p.employee_name {
            page = page.child(line("profile-employee", "Employee", name.clone()));
        }
    }
    page = page
        .child(
            text("Change password")
                .key("change-title")
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .mt(16.0),
        )
        .child(password_field(
            k,
            "current-password",
            "Current password",
            &s.current_password,
            |s| &mut s.current_password,
            State::change_own_password,
        ))
        .child(password_field(
            k,
            "new-password",
            "New password",
            &s.new_password,
            |s| &mut s.new_password,
            State::change_own_password,
        ))
        .child(password_field(
            k,
            "repeat-password",
            "Repeat new password",
            &s.repeat_password,
            |s| &mut s.repeat_password,
            State::change_own_password,
        ));
    if let Some(e) = error_line(s, k) {
        page = page.child(e);
    }
    page.child(
        Button::new("Change password")
            .on_press(|s: &mut State| s.change_own_password())
            .build(k)
            .key("change-password"),
    )
    .child(zoom_control(s, k))
    .child(theme_picker(s, k))
}

/// Profile's theme picker: each Catppuccin flavour with a swatch of its colours. Picking one
/// applies it at once and saves it.
fn theme_picker(s: &State, k: &Kit) -> El {
    let t = theme::tokens(k);
    let option = |flavour: Theme| {
        let p = theme::colours(flavour);
        let accent = theme::tokens_of(flavour).accent;
        let on = flavour == s.settings.theme;
        let swatch = row().key("swatch").gap(3.0).children(
            [p.base, p.surface1, p.text, accent, p.green, p.peach, p.red].map(|c| {
                rune::el()
                    .size(10.0, 10.0)
                    .radius(5.0)
                    .fill(c)
                    .border(1.0, t.border)
            }),
        );
        let mut b = Button::new(theme::name(flavour))
            .variant(if on {
                ButtonVariant::Ghost
            } else {
                ButtonVariant::Neutral
            })
            .pressed(on)
            .label_with(move |font, ink| {
                row()
                    .gap(8.0)
                    .items_center()
                    .child(swatch)
                    .child(text(theme::name(flavour)).font(font).color(ink))
            })
            .on_press(move |s: &mut State| s.set_theme(flavour))
            .build(k)
            .key(format!("theme-{}", flavour.as_str()));
        // The chosen flavour sits pressed in.
        if on {
            for sh in t.inset() {
                b = b.box_shadow(sh);
            }
        }
        b
    };
    col()
        .key("theme")
        .gap(8.0)
        .mt(16.0)
        .child(
            text("Theme")
                .key("theme-title")
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(
            row()
                .key("theme-row")
                .flex_wrap()
                .gap(12.0)
                .children(Theme::ALL.map(option)),
        )
}

/// Profile's zoom buttons, the same as Ctrl+- / Ctrl+0 / Ctrl+=.
fn zoom_control(s: &State, k: &Kit) -> El {
    let button = |label: &str, key: &str, steps: i64| {
        Button::new(label)
            .variant(ButtonVariant::Neutral)
            .on_press(move |s: &mut State| s.zoom(steps))
            .build(k)
            .key(key)
    };
    col()
        .key("zoom")
        .gap(8.0)
        .mt(16.0)
        .child(
            text("Zoom")
                .key("zoom-title")
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(
            row()
                .key("zoom-row")
                .gap(8.0)
                .items_center()
                .child(button("Zoom out", "zoom-out", -1))
                .child(
                    text(format!("{}%", s.settings.zoom))
                        .key("zoom-level")
                        .font(k.ty.body)
                        .color(k.c.text_base)
                        .w(48.0),
                )
                .child(button("Zoom in", "zoom-in", 1))
                .child(button("Reset", "zoom-reset", 0)),
        )
        .child(muted(
            k,
            "zoom-keys",
            "Ctrl+= zooms in, Ctrl+- out, Ctrl+0 resets.",
        ))
}
