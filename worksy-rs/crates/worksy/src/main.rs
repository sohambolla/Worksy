//! The Worksy desktop app.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rune::{App, AppSpec};

const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (git ",
    env!("WORKSY_GIT_REV"),
    ", rune ",
    env!("WORKSY_RUNE_REV"),
    ")"
);

#[derive(Parser)]
#[command(version = VERSION, about = "Worksy attendance and leave. With no command, opens the app.")]
struct Cli {
    /// Data folder [default: $WORKSY_DATA_DIR, else $XDG_DATA_HOME/worksy]
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Copy the Windows database into the data folder, checking it before and after
    Migrate {
        /// The Windows worksy.sqlite, or the Worksy folder holding it (its backups/ are copied too)
        #[arg(long)]
        from: PathBuf,
        /// Replace an existing database in the data folder (it is backed up first)
        #[arg(long)]
        force: bool,
    },
    /// Check database integrity, foreign keys, schema version and Vulkan
    Doctor,
    /// Replace the database with a backup file, after checking it (the current one is backed up first)
    Restore {
        /// A backup file, e.g. from <data folder>/backups
        file: PathBuf,
    },
    /// Write a timestamped backup to <data folder>/backups, keeping the newest 10
    Backup,
}

mod agencies;
mod attendance;
mod comp_offs;
mod dashboard;
mod employees;
mod export;
mod flags;
mod holidays;
mod keymap;
mod leave;
mod monthly;
mod opening;
mod profile;
mod search;
mod theme;
mod ui;
mod vulkan;
mod widgets;

static FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/JetBrainsMonoNerdFontPropo-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMonoNerdFontPropo-Medium.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMonoNerdFontPropo-SemiBold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMonoNerdFontPropo-Bold.ttf"),
];

fn spec() -> AppSpec<ui::State> {
    AppSpec {
        fonts: FONTS,
        families: (theme::FONT_FAMILY, theme::FONT_FAMILY),
        poll: Some(ui::poll),
        setup: Some(|s, waker| s.images = Some(rune::ImageCache::new(waker))),
        ..AppSpec::new(
            "Worksy",
            ui::WINDOW,
            || ui::State::new(PathBuf::new(), None),
            ui::view,
        )
    }
}

/// The app with its keymap, which sees every key first.
fn app() -> App<ui::State> {
    App::new(spec()).on_key_capture(keymap::on_key)
}

/// The window's first state: the data dir's database opened (backed up first), the first-run
/// screen when there is none, or the refusal when it cannot be opened.
fn initial_state(data_dir: Option<PathBuf>) -> ui::State {
    let started = worksy_core::data_dir(data_dir).map(|dir| {
        let db = worksy_core::start(&dir);
        (dir, db)
    });
    let (dir, why) = match started {
        Ok((dir, Ok(db))) => return ui::State::new(dir, db),
        Ok((dir, Err(e))) => (dir, e),
        Err(e) => (PathBuf::new(), e),
    };
    // Also on stderr, for a launch from a terminal.
    eprintln!("worksy: {why}");
    ui::State::refused(dir, why.to_string())
}

/// Runs the window. Errors show in it, since a launcher shows no terminal.
fn open_app(data_dir: Option<PathBuf>) {
    let state = initial_state(data_dir).with_settings(worksy_core::settings_file());
    rune::set_app_id("worksy");
    // Clap owns the command line, so Rune reads no flags from it.
    app().init(move || state).args(Vec::new()).run();
}

fn format_doctor(
    report: &worksy_core::DoctorReport,
    vulkan: &std::result::Result<Vec<String>, String>,
) -> String {
    let gpu = match vulkan {
        Ok(devices) => format!("ok   vulkan       {}", devices.join(", ")),
        Err(e) => format!("FAIL vulkan       {e}"),
    };
    format!("{report}\n{gpu}\nversion       {VERSION}")
}

fn run(command: Command, data_dir: Option<PathBuf>) -> worksy_core::Result<bool> {
    let data_dir = worksy_core::data_dir(data_dir)?;
    match command {
        Command::Migrate { from, force } => {
            println!("{}", worksy_core::migrate(&from, &data_dir, force)?)
        }
        Command::Restore { file } => println!("{}", worksy_core::restore(&file, &data_dir)?),
        Command::Backup => println!("backed up to {}", worksy_core::backup(&data_dir)?.display()),
        Command::Doctor => {
            let report = worksy_core::doctor(&data_dir)?;
            let vulkan = vulkan::devices();
            println!("{}", format_doctor(&report, &vulkan));
            return Ok(report.healthy() && vulkan.is_ok());
        }
    }
    Ok(true)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Some(command) => run(command, cli.data_dir),
        None => {
            open_app(cli.data_dir);
            Ok(true)
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("worksy: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, FileDialogKind, Runtime, TextEdit};
    use std::collections::BTreeSet;
    use ui::{Import, Route, Section, State};
    use worksy_core::models::{AttendanceStatus, AttendanceType};
    use worksy_core::{DayKind, Db, MigrateReport};

    const FIXTURE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../oracle/fixture.sqlite"
    );

    fn runtime(state: State) -> Runtime<State> {
        runtime_at(state, ui::WINDOW)
    }

    /// A headless window `size` points big.
    fn runtime_at(state: State, size: (f32, f32)) -> Runtime<State> {
        let mut rt = app()
            .init(move || state)
            .headless_runtime(size, Env::new(false, 1.0));
        rt.frame(0.0);
        rt
    }

    /// Clicks the element keyed `key` and draws the next frame at `t`.
    fn click(rt: &mut Runtime<State>, key: &str, t: f64) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no element {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(t);
    }

    fn read<T>(rt: &mut Runtime<State>, f: impl FnOnce(&State) -> T) -> T {
        let mut out = None;
        rt.update(|s, _| out = Some(f(s)));
        out.unwrap()
    }

    /// Headless element tree of `state`'s window, compared with `src/snapshots/<name>.txt`.
    /// `BLESS=1 cargo test` rewrites the snapshots.
    fn assert_snapshot(name: &str, state: State) {
        assert_snapshot_at(name, state, ui::WINDOW);
    }

    /// [`assert_snapshot`] of a `size` window. Returns the runtime for more checks.
    fn assert_snapshot_at(name: &str, mut state: State, size: (f32, f32)) -> Runtime<State> {
        // Lands the dashboard's count-up (#65), which runs on app state, not Rune's clock.
        state.dashboard.intro = None;
        let mut rt = runtime_at(state, size);
        // Lands the entrances (#65) on the next frame.
        rt.settle_all();
        rt.frame(0.0);
        let tree: String = rt
            .elements()
            .iter()
            .map(|e| {
                format!(
                    "{} role={} key={:?} text={:?} rect={:?} fill={:?}\n",
                    e.path, e.role, e.key, e.text, e.rect, e.fill
                )
            })
            .collect();
        let path = format!("{}/src/snapshots/{name}.txt", env!("CARGO_MANIFEST_DIR"));
        if std::env::var_os("BLESS").is_some() {
            std::fs::write(&path, &tree).unwrap();
        }
        assert_eq!(
            tree,
            std::fs::read_to_string(&path).unwrap_or_default(),
            "{name} snapshot"
        );
        rt
    }

    /// A fresh database with the seeded admin/admin.
    fn fresh_state(dir: &std::path::Path) -> State {
        let db = Db::create(&dir.join("worksy.sqlite")).unwrap();
        db.seed_admin().unwrap();
        // The dashboard shows today; pin it so snapshots don't change daily.
        db.set_today(Some("2026-12-03".parse().unwrap()));
        State::new(dir.to_path_buf(), Some(db))
    }

    #[test]
    fn app_title() {
        assert_eq!(spec().title, "Worksy");
    }

    #[test]
    fn first_run_screen_snapshot() {
        let s = State::new(PathBuf::from("/home/admin/.local/share/worksy"), None);
        assert_eq!(s.route, Route::FirstRun);
        assert_snapshot("first_run", s);
    }

    #[test]
    fn import_folder_through_the_dialog_then_sign_in() {
        let tmp = tempfile::tempdir().unwrap();
        let windows = tmp.path().join("windows");
        std::fs::create_dir(&windows).unwrap();
        std::fs::copy(FIXTURE, windows.join("worksy.sqlite")).unwrap();
        let mut rt = runtime(initial_state(Some(tmp.path().join("data"))));
        assert_eq!(read(&mut rt, |s| s.route), Route::FirstRun);

        click(&mut rt, "import-folder", 0.1);
        assert_eq!(
            rt.file_dialog().map(|(kind, _)| kind),
            Some(FileDialogKind::Folder)
        );
        rt.resolve_file_dialog(Some(windows)).unwrap();
        rt.frame(0.2);
        assert!(rt.find("importing").is_some(), "progress shows");

        let mut t = 0.2;
        while rt.find("continue").is_none() {
            assert!(t < 60.0, "import did not finish");
            std::thread::sleep(std::time::Duration::from_millis(20));
            t += 0.1;
            rt.frame(t);
        }
        assert!(rt.find("count-users").is_some(), "row counts show");
        click(&mut rt, "continue", t + 0.1);
        rt.update(|s, _| {
            assert_eq!(s.route, Route::Login);
            s.username = TextEdit::new("admin");
            s.password = TextEdit::new("fixture");
            s.login();
            assert_eq!(s.route, Route::Shell(Section::Dashboard));
        });
    }

    #[test]
    fn failed_import_shows_the_error_and_the_choices_again() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = State::new(tmp.path().join("data"), None);
        s.import(tmp.path().join("empty-folder"));
        while !s.poll_import() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let Some(Import::Failed(e)) = &s.import else {
            panic!("import should fail")
        };
        assert!(e.starts_with("no database at "), "{e}");
        let rt = runtime(s);
        assert!(rt.find("import-error").is_some());
        assert!(rt.find("import-folder").is_some());
    }

    #[test]
    fn imported_screen_snapshot() {
        let mut s = State::new(PathBuf::from("/home/admin/.local/share/worksy"), None);
        s.import = Some(Import::Done(MigrateReport {
            source: PathBuf::from("/home/admin/Worksy/worksy.sqlite"),
            target: PathBuf::from("/home/admin/.local/share/worksy/worksy.sqlite"),
            replaced_backup: None,
            schema_version: 1,
            row_counts: worksy_core::TABLES.iter().map(|&t| (t, 3)).collect(),
            backups_copied: 2,
        }));
        assert_snapshot("first_run_imported", s);
    }

    #[test]
    fn start_empty_goes_to_the_seeded_admin_login() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(initial_state(Some(tmp.path().join("data"))));
        click(&mut rt, "start-empty", 0.1);
        rt.update(|s, _| {
            assert_eq!(s.route, Route::Login);
            assert!(s.toast.is_some());
            s.username = TextEdit::new("admin");
            s.password = TextEdit::new("admin");
            s.login();
            assert_eq!(s.route, Route::ForcedChange);
        });
    }

    #[test]
    fn refused_database_shows_in_the_window() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        std::fs::create_dir(&data).unwrap();
        let db = Db::create(&data.join("worksy.sqlite")).unwrap();
        db.conn().execute("CREATE TABLE stray (x)", []).unwrap();
        drop(db);
        let s = initial_state(Some(data));
        assert_eq!(s.route, Route::Refused);
        assert!(s.refused.as_ref().unwrap().contains("unknown schema"));

        let s = State::refused(
            PathBuf::from("/home/admin/.local/share/worksy"),
            "unknown schema (fingerprint 00ff, user_version 0): this is not a Worksy database Worksy recognizes".into(),
        );
        assert_snapshot("refused", s);
    }

    #[test]
    fn second_instance_and_cli_commands_are_refused_while_open() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("data");
        let report = worksy_core::migrate(std::path::Path::new(FIXTURE), &data, false).unwrap();
        assert!(report.target.is_file());

        let first = initial_state(Some(data.clone()));
        assert_eq!(first.route, Route::Login);

        let second = initial_state(Some(data.clone()));
        assert_eq!(second.route, Route::Refused);
        assert!(
            second
                .refused
                .as_deref()
                .unwrap()
                .contains("another Worksy"),
            "{:?}",
            second.refused
        );

        let err = run(Command::Backup, Some(data.clone())).unwrap_err();
        assert!(
            matches!(err, worksy_core::Error::Refused(ref m) if m.contains("another Worksy")),
            "{err}"
        );
        let err = run(
            Command::Migrate {
                from: PathBuf::from(FIXTURE),
                force: true,
            },
            Some(data.clone()),
        )
        .unwrap_err();
        assert!(
            matches!(err, worksy_core::Error::Refused(ref m) if m.contains("another Worksy")),
            "{err}"
        );

        drop(first);
        assert!(run(Command::Backup, Some(data)).unwrap());
    }

    #[test]
    fn login_screen_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = fresh_state(tmp.path());
        s.username = TextEdit::new("admin");
        s.password = TextEdit::new("wrong");
        s.login();
        assert_eq!(s.route, Route::Login);
        assert_eq!(
            s.form_error.as_deref(),
            Some("Invalid username or password")
        );
        s.password = TextEdit::default();
        assert_snapshot("login", s);
    }

    /// Signs in as the seeded admin, who must change the password.
    fn forced_state(dir: &std::path::Path) -> State {
        let mut s = fresh_state(dir);
        s.username = TextEdit::new("admin");
        s.password = TextEdit::new("admin");
        s.login();
        assert_eq!(s.route, Route::ForcedChange);
        s
    }

    #[test]
    fn login_backoff_shows_cooldown_error_until_elapsed() {
        use std::time::{Duration, Instant};

        let tmp = tempfile::tempdir().unwrap();
        let mut s = fresh_state(tmp.path());
        let now = Instant::now();
        s.db().set_login_now(Some(now));
        s.username = TextEdit::new("admin");
        s.password = TextEdit::new("wrong");

        for _ in 0..6 {
            s.login();
            assert_eq!(s.route, Route::Login);
            assert_eq!(
                s.form_error.as_deref(),
                Some("Invalid username or password")
            );
        }

        // Even with the correct password, the 7th attempt inside the 1s window is blocked.
        s.password = TextEdit::new("admin");
        s.login();
        assert_eq!(s.route, Route::Login);
        assert_eq!(
            s.form_error.as_deref(),
            Some("Too many failed login attempts. Try again in 1 second.")
        );

        s.db().set_login_now(Some(now + Duration::from_secs(1)));
        s.login();
        assert_eq!(s.route, Route::ForcedChange);
        assert!(s.form_error.is_none());
    }

    #[test]
    fn forced_change_screen_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = forced_state(tmp.path());
        s.new_password = TextEdit::new("s3cret12");
        s.repeat_password = TextEdit::new("other123");
        s.finish_forced_change();
        assert_eq!(s.route, Route::ForcedChange);
        assert_eq!(
            s.form_error.as_deref(),
            Some("The new passwords do not match")
        );
        s.new_password = TextEdit::default();
        s.repeat_password = TextEdit::default();
        assert_snapshot("forced_change", s);
    }

    #[test]
    fn forced_change_then_shell_then_logout() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = forced_state(tmp.path());
        s.new_password = TextEdit::new("1234");
        s.repeat_password = TextEdit::new("1234");
        s.finish_forced_change();
        assert_eq!(s.route, Route::ForcedChange);
        assert_eq!(
            s.form_error.as_deref(),
            Some("New password must be at least 8 characters")
        );

        s.new_password = TextEdit::new("s3cret12");
        s.repeat_password = TextEdit::new("s3cret12");
        s.finish_forced_change();
        assert_eq!(s.route, Route::Shell(Section::Dashboard));
        assert!(!s.session.as_ref().unwrap().must_change_password);
        assert!(s.password.text.is_empty(), "login password cleared");
        assert!(s.toast.is_some());

        s.go(Section::Profile);
        assert_eq!(s.profile.account.as_ref().unwrap().username, "admin");
        s.go(Section::Dashboard);

        s.ask_logout();
        let confirm = s.confirm.clone().expect("logout asks first");
        assert_eq!(
            s.route,
            Route::Shell(Section::Dashboard),
            "nothing happens before confirming"
        );
        s.confirm = None;
        s.run(confirm.action);
        assert_eq!(s.route, Route::Login);
        assert!(s.session.is_none());

        s.username = TextEdit::new("admin");
        s.password = TextEdit::new("s3cret12");
        s.login();
        assert_eq!(s.route, Route::Shell(Section::Dashboard));
        s.toast = None;
        assert_snapshot("shell", s);
    }

    #[test]
    fn logout_confirm_dialog_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = fresh_state(tmp.path());
        s.session = Some(worksy_core::Session {
            user_id: 1,
            username: "admin".into(),
            must_change_password: false,
            last_sign_in: None,
        });
        s.route = Route::Shell(Section::Attendance);
        // The day view shows its date; pin it so the snapshot doesn't change daily.
        s.attendance.date = "2026-12-02".parse().unwrap();
        s.ask_logout();
        assert_snapshot("logout_confirm", s);
    }

    /// Signed in on a fresh database, on the holiday screen for 2026.
    fn holiday_state(dir: &std::path::Path) -> State {
        let mut s = fresh_state(dir);
        s.session = Some(worksy_core::Session {
            user_id: 1,
            username: "admin".into(),
            must_change_password: false,
            last_sign_in: None,
        });
        s.holidays.year = 2026;
        s.go(Section::Calendar);
        s
    }

    #[test]
    fn holiday_screen_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let s = holiday_state(tmp.path());
        assert_eq!(s.holidays.list.len(), 25, "seeded 2026 list");
        assert_snapshot("holidays", s);
    }

    #[test]
    fn holiday_add_rename_move_remove() {
        use worksy_core::DayKind;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = holiday_state(tmp.path());
        let date = |t: &str| t.parse().unwrap();

        s.new_holiday();
        s.holidays.date = TextEdit::new("2026-13-01");
        s.holidays.name = TextEdit::new("Bad");
        s.save_holiday(&mut rune::Tx::default());
        assert_eq!(
            s.form_error.as_deref(),
            Some("Date must be a real date written YYYY-MM-DD")
        );

        // Adding a 2027 holiday shows 2027.
        s.holidays.date = TextEdit::new("2027-01-26");
        s.holidays.name = TextEdit::new("Republic Day");
        s.save_holiday(&mut rune::Tx::default());
        assert_eq!(s.form_error, None);
        assert_eq!(s.holidays.year, 2027);
        assert_eq!(s.holidays.list.len(), 1);
        let id = s.holidays.list[0].id;

        // Rename and move.
        s.edit_holiday(id);
        assert_eq!(s.holidays.date.text, "2027-01-26");
        s.holidays.date = TextEdit::new("2027-01-25");
        s.holidays.name = TextEdit::new("Republic Day (observed)");
        s.save_holiday(&mut rune::Tx::default());
        assert_eq!(s.holidays.form, None);
        assert_eq!(s.holidays.list[0].name, "Republic Day (observed)");
        assert_eq!(
            s.db().day_kind(date("2027-01-25")).unwrap(),
            DayKind::Holiday("Republic Day (observed)".into())
        );
        assert_eq!(
            s.db().day_kind(date("2027-01-26")).unwrap(),
            DayKind::Working
        );

        // Moving onto a taken date shows core's refusal.
        s.edit_holiday(id);
        s.holidays.date = TextEdit::new("2026-01-01");
        s.save_holiday(&mut rune::Tx::default());
        assert_eq!(
            s.form_error.as_deref(),
            Some("2026-01-01 is already a holiday: New Year's Day")
        );
        s.close_holiday_form();

        // Remove asks first.
        s.ask_remove_holiday(id);
        let confirm = s.confirm.clone().expect("remove asks first");
        assert_eq!(
            s.holidays.list.len(),
            1,
            "nothing removed before confirming"
        );
        s.confirm = None;
        s.run(confirm.action);
        assert!(s.holidays.list.is_empty());
        assert_eq!(s.db().holidays(2027).unwrap(), []);
    }

    #[test]
    fn toast_closes_itself() {
        let mut s = State::new(PathBuf::from("/nowhere"), None);
        s.toast = Some(widgets::Toast::info("Saved"));
        let mut rt = app()
            .init(move || s)
            .headless_runtime((1280.0, 800.0), Env::new(false, 1.0));
        rt.frame(0.0);
        assert!(rt.find("toast").is_some());
        rt.frame(1.0);
        rt.update(|s, _| assert!(s.toast.is_some(), "still up after 1 s"));
        rt.frame(5.0);
        rt.update(|s, _| assert!(s.toast.is_none(), "gone after 4 s"));
    }

    /// Signed in on a copy of the fixture, on the agencies page.
    fn agencies_state(dir: &std::path::Path) -> State {
        let report = worksy_core::migrate(std::path::Path::new(FIXTURE), dir, false).unwrap();
        let mut s = State::new(dir.to_path_buf(), Some(Db::open(&report.target).unwrap()));
        s.username = TextEdit::new("admin");
        s.password = TextEdit::new("fixture");
        s.login();
        s.go(Section::Agencies);
        s
    }

    fn agency(s: &State, name: &str) -> worksy_core::models::Agency {
        s.agencies
            .agencies
            .iter()
            .find(|a| a.name == name)
            .cloned()
            .unwrap()
    }

    #[test]
    fn agencies_list_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let s = agencies_state(tmp.path());
        assert_eq!(s.agencies.agencies.len(), 4);
        assert_eq!(s.agencies.policies.len(), 7);
        assert_snapshot("agencies", s);
    }

    #[test]
    fn agency_search_filters_the_list() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = agencies_state(tmp.path());
        s.agencies.query = TextEdit::new("cy 9");
        s.load_agencies();
        let names: Vec<_> = s.agencies.agencies.iter().map(|a| &a.name).collect();
        assert_eq!(names, ["Agency 9"]);
    }

    #[test]
    fn agency_edit_screen_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = agencies_state(tmp.path());
        let a = agency(&s, "Agency 3");
        s.open_agency_form(Some(&a));
        assert_eq!(s.agencies.name.text, "Agency 3");
        s.agencies.name = TextEdit::new("Agency 4");
        s.save_agency_form(&mut rune::Tx::default());
        assert_eq!(
            s.form_error.as_deref(),
            Some("Agency \"Agency 4\" already exists")
        );
        assert_snapshot("agency_edit", s);
    }

    #[test]
    fn policy_edit_screen_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = agencies_state(tmp.path());
        let a = agency(&s, "Agency 3");
        s.open_policy_form(&a);
        assert_eq!(s.agencies.leaves_per_month.text, "1.25");
        assert!(s.agencies.carry_forward);
        s.agencies.end_month = TextEdit::new("13");
        s.save_agency_form(&mut rune::Tx::default());
        assert_eq!(
            s.form_error.as_deref(),
            Some("Leave year months must be from 1 to 12")
        );
        s.agencies.end_month = TextEdit::new("abc");
        s.save_agency_form(&mut rune::Tx::default());
        assert_eq!(
            s.form_error.as_deref(),
            Some("Leave year end month must be a number")
        );
        assert_snapshot("policy_edit", s);
    }

    /// Month carry off hides the year rule and the summary says the leave lapses.
    #[test]
    fn policy_month_lapse_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = agencies_state(tmp.path());
        s.open_policy_form(&agency(&s, "Agency 3"));
        s.agencies.month_carry_forward = false;
        s.agencies.carry_forward = false;
        assert_snapshot("policy_month_lapse", s);
    }

    /// p opens the policy in insert mode, Esc leaves the field, Enter saves the carry rules.
    #[test]
    fn policy_carry_rules_by_keyboard() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(agencies_state(tmp.path()));
        press(&mut rt, "j");
        press(&mut rt, "p");
        let id = read(&mut rt, |s| match &s.agencies.form {
            Some(agencies::Form::Policy { agency_id, .. }) => *agency_id,
            other => panic!("p opens the policy: {other:?}"),
        });
        assert!(rt.find("carry-summary").is_some());
        // Insert mode: j types, the selection stays.
        press(&mut rt, "j");
        rt.update(|s, _| {
            assert_eq!(s.agencies.cursor.row, 1);
            assert!(s.agencies.leaves_per_month.text.ends_with('j'));
        });
        press(&mut rt, "Esc");
        assert!(
            read(&mut rt, |s| s.agencies.form.is_some()),
            "Esc leaves the field first"
        );
        rt.update(|s, tx| {
            s.agencies.leaves_per_month = TextEdit::new("1.5");
            s.agencies.max_month_carry_forward = TextEdit::new("2");
            tx.focus("leaves-per-month", true);
        });
        rt.frame(0.05);
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert_eq!(s.agencies.form, None, "saved");
            let p = s.db().active_policy(id).unwrap().unwrap();
            assert_eq!(
                (p.month_carry_forward, p.max_month_carry_forward),
                (true, 2.0)
            );
        });
        press(&mut rt, "p");
        assert_eq!(
            read(&mut rt, |s| s.agencies.max_month_carry_forward.text.clone()),
            "2"
        );
    }

    #[test]
    fn create_agency_then_policy_then_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = agencies_state(tmp.path());
        s.open_agency_form(None);
        s.agencies.name = TextEdit::new(" Acme ");
        s.save_agency_form(&mut rune::Tx::default());
        assert_eq!(s.form_error, None);
        let acme = agency(&s, "Acme");
        assert!(
            matches!(&s.agencies.form, Some(agencies::Form::Policy { agency_id, policy_id: None, .. }) if *agency_id == acme.id),
            "a new agency goes on to its policy"
        );
        s.agencies.leaves_per_month = TextEdit::new("1.5");
        s.save_agency_form(&mut rune::Tx::default());
        assert_eq!(s.agencies.form, None);
        let p = s.db().active_policy(acme.id).unwrap().unwrap();
        assert_eq!(p.leaves_per_month, 1.5);

        // Editing the policy changes it in place.
        s.open_policy_form(&acme);
        s.agencies.carry_forward = false;
        s.save_agency_form(&mut rune::Tx::default());
        let edited = s.db().active_policy(acme.id).unwrap().unwrap();
        assert_eq!((edited.id, edited.carry_forward), (p.id, false));

        s.ask_delete_agency(&acme);
        let confirm = s.confirm.take().expect("delete asks first");
        assert!(s.agencies.agencies.iter().any(|a| a.id == acme.id));
        s.run(confirm.action);
        assert!(s.agencies.agencies.iter().all(|a| a.id != acme.id));

        // An agency with active employees stays, with the reason in a toast.
        s.ask_delete_agency(&agency(&s, "Agency 6"));
        let confirm = s.confirm.take().unwrap();
        s.run(confirm.action);
        assert!(s.toast.as_ref().unwrap().error);
        assert!(s.agencies.agencies.iter().any(|a| a.name == "Agency 6"));
    }

    #[test]
    fn agency_delete_confirm_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = agencies_state(tmp.path());
        s.ask_delete_agency(&agency(&s, "Agency 4"));
        assert_snapshot("agency_delete_confirm", s);
    }

    /// Signed in on a copy of the fixture, on the employees page.
    fn employees_state(dir: &std::path::Path) -> State {
        let mut s = agencies_state(dir);
        s.go(Section::Employees);
        s
    }

    #[test]
    fn employees_list_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let s = employees_state(tmp.path());
        assert_eq!(s.employees.list.len(), 19);
        assert_eq!(s.employees.agencies.len(), 4);
        assert_snapshot("employees", s);
    }

    #[test]
    fn employee_search_and_agency_filter() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = employees_state(tmp.path());
        let names = |s: &State| -> Vec<String> {
            s.employees
                .list
                .iter()
                .map(|l| l.employee.full_name.clone())
                .collect()
        };
        s.filter_employees(Some(3));
        assert_eq!(names(&s), ["Employee 22", "Employee 23"]);
        s.employees.query = TextEdit::new("23");
        s.load_employees();
        assert_eq!(names(&s), ["Employee 23"]);
        s.filter_employees(None);
        s.employees.query = TextEdit::new("employee24@");
        s.load_employees();
        assert_eq!(names(&s), ["Employee 24"]);
    }

    #[test]
    fn employee_edit_screen_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = employees_state(tmp.path());
        let e = s.employees.list[0].clone();
        s.open_employee_form(Some(&e));
        assert_eq!(s.employees.name.text, "Employee 10");
        assert_eq!(s.employees.form_agency, Some(6));
        s.employees.phone = TextEdit::new("12345");
        s.save_employee_form(&mut rune::Tx::default());
        assert_eq!(
            s.form_error.as_deref(),
            Some("phone must contain exactly 10 digits (numbers only)")
        );
        assert_snapshot("employee_edit", s);
    }

    /// Enter opens the selected employee; the payroll details (#69) are typed into their
    /// fields, Enter saves them, and the form shows them again when reopened.
    #[test]
    fn employee_details_by_keyboard() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(employees_state(tmp.path()));
        press(&mut rt, "Enter");
        let id = read(&mut rt, |s| s.employees.form.flatten()).expect("Enter edits");
        for (field, keys) in [
            ("employee-code", "88"),
            ("employee-department", "TLS"),
            ("employee-designation", "SDE"),
        ] {
            rt.update(|_, tx| tx.focus(field, true));
            rt.frame(0.05);
            for k in keys.chars() {
                press(&mut rt, &k.to_string());
            }
        }
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert_eq!(s.employees.form, None, "saved");
            let e = s.db().all::<worksy_core::models::Employee>().unwrap();
            let e = e.iter().find(|e| e.id == id).unwrap();
            assert_eq!(
                (
                    e.employee_code.as_deref(),
                    e.department.as_deref(),
                    e.designation.as_deref(),
                    e.project_code.as_deref()
                ),
                (Some("88"), Some("TLS"), Some("SDE"), None)
            );
        });
        press(&mut rt, "Enter");
        assert_eq!(
            read(&mut rt, |s| (
                s.employees.code.text.clone(),
                s.employees.project.text.clone()
            )),
            ("88".to_string(), String::new())
        );
    }

    #[test]
    fn new_employee_form_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = employees_state(tmp.path());
        s.open_employee_form(None);
        assert_eq!(s.employees.form_agency, Some(3), "the first agency");
        s.employees.joined = TextEdit::new("2026-12-01");
        assert_snapshot("employee_new", s);
    }

    #[test]
    fn employee_delete_confirm_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = employees_state(tmp.path());
        let e = s.employees.list[0].clone();
        s.ask_delete_employee(&e);
        s.employees.exit_date = TextEdit::new("2026-12-01");
        assert_snapshot("employee_delete_confirm", s);
    }

    #[test]
    fn photo_from_the_file_dialog() {
        let tmp = tempfile::tempdir().unwrap();
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize(2048, 0);
        let small = tmp.path().join("small.png");
        std::fs::write(&small, &png).unwrap();
        png.resize(worksy_core::PHOTO_MAX_BYTES, 0);
        let big = tmp.path().join("big.png");
        std::fs::write(&big, &png).unwrap();

        let mut s = employees_state(&tmp.path().join("data"));
        let e = s.employees.list[0].clone();
        s.open_employee_form(Some(&e));
        let mut rt = runtime(s);
        // Let the modal's entrance finish before clicking in it.
        rt.frame(1.0);
        click(&mut rt, "choose-photo", 1.1);
        assert_eq!(
            rt.file_dialog().map(|(kind, _)| kind),
            Some(FileDialogKind::Open)
        );
        rt.resolve_file_dialog(Some(big)).unwrap();
        rt.frame(1.2);
        rt.update(|s, _| {
            assert_eq!(
                s.form_error.as_deref(),
                Some("Profile images must be smaller than 100 KB.")
            );
            assert!(s.employees.photo.is_empty());
        });

        click(&mut rt, "choose-photo", 1.3);
        rt.resolve_file_dialog(Some(small)).unwrap();
        rt.frame(1.4);
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert!(s.employees.photo.starts_with("data:image/png;base64,"));
            assert!(s.employees.preview.is_some(), "the preview loads");
            s.save_employee_form(&mut rune::Tx::default());
            assert_eq!(s.form_error, None);
            let saved = &s.employees.list[0].employee;
            assert_eq!(saved.id, e.employee.id);
            assert!(
                saved
                    .profile_photo
                    .as_deref()
                    .unwrap()
                    .starts_with("data:image/png")
            );
        });
    }

    #[test]
    fn employee_transfer_start_afresh_is_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(employees_state(tmp.path()));
        let (emp_id, other) = read(&mut rt, |s| {
            let e = &s.employees.list[0].employee;
            let o = s.employees.agencies.iter().find(|a| a.id != e.agency_id);
            (e.id, o.unwrap().id)
        });
        press(&mut rt, "t");
        assert!(rt.find("transfer-mode-note").is_some());
        rt.update(|s, _| {
            assert!(!s.employees.transfer_afresh);
            s.employees.transfer_agency = Some(other);
            s.employees.transfer_date = TextEdit::new("2026-11-16");
            s.employees.transfer_afresh = true;
        });
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            let h = s.db().agency_history(emp_id).unwrap();
            assert_eq!(
                h.last().unwrap().transfer_mode,
                worksy_core::models::TransferMode::StartAfresh
            );
        });
    }

    #[test]
    fn employee_transfer_by_keyboard_and_edit_form() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(employees_state(tmp.path()));

        // Press `t` to open the Transfer modal on the selected employee.
        let (emp_id, from_agency, other_agency) = read(&mut rt, |s| {
            let e = &s.employees.list[0].employee;
            let other = s
                .employees
                .agencies
                .iter()
                .find(|a| a.id != e.agency_id)
                .unwrap()
                .id;
            (e.id, e.agency_id, other)
        });
        press(&mut rt, "t");
        assert!(read(&mut rt, |s| s.employees.transfer.is_some()));
        assert!(rt.find("employee-transfer-dialog").is_some());
        rt.update(|s, _| {
            s.employees.transfer_agency = Some(other_agency);
            s.employees.transfer_date = TextEdit::new("2026-11-16");
        });
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert!(s.employees.transfer.is_none());
            let h = s.db().agency_history(emp_id).unwrap();
            assert_eq!(h.len(), 2);
            assert_eq!(h[0].agency_id, from_agency);
            assert_eq!(h[1].agency_id, other_agency);
            assert_eq!(h[1].effective_from.to_string(), "2026-11-16");
            // The dialog defaults to Carry over (#142).
            assert_eq!(
                h[1].transfer_mode,
                worksy_core::models::TransferMode::CarryOver
            );
            // Monthly report splits 15 days / 15 days in November 2026.
            let a_rep = s
                .db()
                .monthly_report(2026, 11, &worksy_core::Scope::Agencies(vec![from_agency]))
                .unwrap();
            let b_rep = s
                .db()
                .monthly_report(2026, 11, &worksy_core::Scope::Agencies(vec![other_agency]))
                .unwrap();
            assert_eq!(
                a_rep
                    .rows
                    .iter()
                    .find(|r| r.employee_id == emp_id)
                    .unwrap()
                    .total_days,
                15.0
            );
            assert_eq!(
                b_rep
                    .rows
                    .iter()
                    .find(|r| r.employee_id == emp_id)
                    .unwrap()
                    .total_days,
                15.0
            );
        });

        // Changing agency inside Edit employee reveals transfer date + carry-over note and saves atomically.
        press(&mut rt, "j");
        press(&mut rt, "e");
        let (second_id, second_from, second_to) = read(&mut rt, |s| {
            let id = s.employees.form.flatten().unwrap();
            let orig = s.employees.original_agency.unwrap();
            let to = s
                .employees
                .agencies
                .iter()
                .find(|a| a.id != orig)
                .unwrap()
                .id;
            (id, orig, to)
        });
        assert!(rt.find("employee-transfer-date").is_none());
        rt.update(|s, _| {
            s.employees.form_agency = Some(second_to);
            s.employees.transfer_date = TextEdit::new("2026-11-16");
        });
        rt.frame(0.1);
        assert!(rt.find("employee-transfer-date").is_some());
        assert!(rt.find("transfer-mode-note").is_some());
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert!(s.employees.form.is_none());
            let h = s.db().agency_history(second_id).unwrap();
            assert_eq!(h.len(), 2);
            assert_eq!((h[0].agency_id, h[1].agency_id), (second_from, second_to));
        });
    }

    #[test]
    fn employee_keys_new_fill_save_move_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(employees_state(tmp.path()));

        press(&mut rt, "n");
        assert!(read(&mut rt, |s| s.employees.form == Some(None)));
        for c in "Asha Rao".chars() {
            press(&mut rt, &c.to_string());
        }
        rt.update(|s, _| {
            assert_eq!(s.employees.name.text, "Asha Rao", "n opens in insert mode");
            s.employees.email = TextEdit::new("asha@example.com");
            s.employees.phone = TextEdit::new("9123456780");
        });
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert_eq!(s.employees.form, None, "saved");
            assert_eq!(
                s.employees.created.as_deref(),
                Some(
                    "Asha Rao can sign in as asharao, with their phone number as the first password."
                )
            );
            assert!(
                s.employees
                    .list
                    .iter()
                    .any(|l| l.employee.full_name == "Asha Rao")
            );
        });
        assert!(rt.find("created-note").is_some(), "the username shows");

        press(&mut rt, "Esc");
        press(&mut rt, "j");
        press(&mut rt, "j");
        press(&mut rt, "k");
        assert_eq!(read(&mut rt, |s| s.employees.cursor.row), 1);
        press(&mut rt, "d");
        press(&mut rt, "d");
        let (asked, want) = read(&mut rt, |s| {
            (
                s.employees.deactivate.clone(),
                s.employees.list[1].employee.id,
            )
        });
        let Some((id, _)) = asked else {
            panic!("dd prompts for exit date: {asked:?}")
        };
        assert_eq!(id, want);
        rt.update(|s, _| s.employees.exit_date = TextEdit::new("2026-11-10"));
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert!(s.employees.deactivate.is_none());
            assert!(s.employees.list.iter().all(|l| l.employee.id != id));
            let row = s
                .db()
                .all::<worksy_core::models::Employee>()
                .unwrap()
                .into_iter()
                .find(|e| e.id == id)
                .unwrap();
            assert!(!row.active);
            assert_eq!(row.exit_date, Some("2026-11-10".parse().unwrap()));
        });

        // f cycles to Inactive; the deactivated employee shows up and r + y reactivates them.
        press(&mut rt, "f");
        assert_eq!(
            read(&mut rt, |s| s.employees.status),
            employees::StatusFilter::Inactive
        );
        rt.update(|s, _| {
            assert!(
                s.employees
                    .cursor
                    .select(&s.employees.list, |l| l.employee.id == id)
            );
        });
        press(&mut rt, "r");
        let reactivating = read(&mut rt, |s| s.confirm.as_ref().map(|c| c.action.clone()));
        assert_eq!(
            reactivating,
            Some(ui::Action::ReactivateEmployee(
                id,
                read(&mut rt, |s| s.employees.list[s.employees.cursor.row]
                    .employee
                    .full_name
                    .clone())
            ))
        );
        press(&mut rt, "y");
        rt.update(|s, _| {
            assert!(s.confirm.is_none());
            assert!(s.employees.list.iter().all(|l| l.employee.id != id));
            let row = s
                .db()
                .all::<worksy_core::models::Employee>()
                .unwrap()
                .into_iter()
                .find(|e| e.id == id)
                .unwrap();
            assert!(row.active);
            assert_eq!(row.exit_date, None);
        });
        // Cycle back to Active (Inactive -> All -> Active).
        press(&mut rt, "f");
        press(&mut rt, "f");
        assert_eq!(
            read(&mut rt, |s| s.employees.status),
            employees::StatusFilter::Active
        );

        // e edits the selected row; Esc leaves the field, then closes the form.
        press(&mut rt, "e");
        assert!(read(&mut rt, |s| matches!(s.employees.form, Some(Some(_)))));
        press(&mut rt, "Esc");
        press(&mut rt, "Esc");
        assert!(read(&mut rt, |s| s.employees.form.is_none()));
    }

    #[test]
    fn agency_filter_key_opens_the_drop_down() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(employees_state(tmp.path()));
        press(&mut rt, "a");
        assert_eq!(
            read(&mut rt, |s| s.employees.picker),
            Some(employees::Picker::Filter)
        );
        // List keys are off while it is open; Esc closes it.
        press(&mut rt, "j");
        assert_eq!(read(&mut rt, |s| s.employees.cursor.row), 0);
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.employees.picker), None);
        // `/` searches; typing filters live.
        press(&mut rt, "/");
        for c in "24".chars() {
            press(&mut rt, &c.to_string());
        }
        assert_eq!(read(&mut rt, |s| s.employees.list.len()), 1);
    }

    /// Signed in on a copy of the fixture with two more flags (the fixture has one, resolved),
    /// on the flags page.
    fn flags_state(dir: &std::path::Path) -> State {
        let mut s = agencies_state(dir);
        for (emp, date, created) in [
            (2, "2026-11-20", "2026-11-21 09:00:00"),
            (3, "2026-11-22", "2026-11-23 09:00:00"),
        ] {
            s.db()
                .conn()
                .execute(
                    "INSERT INTO attendance_flags (employee_id, date, reason, created_at) \
                     VALUES (?1, ?2, 'Was at the client site', ?3)",
                    (emp, date, created),
                )
                .unwrap();
        }
        s.go(Section::Flags);
        s
    }

    #[test]
    fn flags_list_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let s = flags_state(tmp.path());
        assert_eq!(s.flags.list.len(), 3);
        assert_eq!((s.flags.counts.open, s.flags.counts.resolved), (2, 1));
        assert_snapshot("flags", s);
    }

    #[test]
    fn flags_empty_filter_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = flags_state(tmp.path());
        s.filter_flags(Some(worksy_core::models::FlagStatus::UnderReview));
        assert!(s.flags.list.is_empty());
        assert_snapshot("flags_empty", s);
    }

    #[test]
    fn flag_review_form_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = flags_state(tmp.path());
        let f = s.flags.list[0].clone();
        s.open_flag_review(&f);
        assert_snapshot("flag_review", s);
    }

    #[test]
    fn flag_keys_filter_review_resolve_and_reopen() {
        use worksy_core::models::FlagStatus::{Open, Resolved, UnderReview};
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(flags_state(tmp.path()));
        let status = |rt: &mut Runtime<State>, i: usize| read(rt, |s| s.flags.list[i].flag.status);

        // u on the newest flag; the counts follow.
        press(&mut rt, "u");
        assert_eq!(status(&mut rt, 0), UnderReview);
        assert_eq!(read(&mut rt, |s| s.flags.counts.under_review), 1);

        // e opens the review in insert mode; Enter in the note resolves with it.
        press(&mut rt, "j");
        press(&mut rt, "e");
        for c in "ok".chars() {
            press(&mut rt, &c.to_string());
        }
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            let f = &s.flags.list[1].flag;
            assert_eq!(f.status, Resolved);
            assert_eq!(f.resolution_note.as_deref(), Some("ok"));
            assert_eq!(f.resolved_by.as_deref(), Some("admin"));
            assert!(f.resolved_at.is_some());
            assert_eq!(s.flags.review, None, "the form closes");
        });

        // Reopening a resolved flag asks first.
        press(&mut rt, "o");
        assert!(read(&mut rt, |s| matches!(
            s.confirm.as_ref().map(|c| &c.action),
            Some(ui::Action::SetFlagStatus(_, Open))
        )));
        press(&mut rt, "y");
        assert_eq!(status(&mut rt, 1), Open);

        // f steps the filter: all → open → under review → resolved → all.
        press(&mut rt, "f");
        rt.update(|s, _| {
            assert_eq!(s.flags.filter, Some(Open));
            assert!(s.flags.list.iter().all(|l| l.flag.status == Open));
            assert_eq!(s.flags.list.len(), 1);
        });
        for _ in 0..3 {
            press(&mut rt, "f");
        }
        assert_eq!(
            read(&mut rt, |s| (s.flags.filter, s.flags.list.len())),
            (None, 3)
        );
        // No creating or deleting flags.
        press(&mut rt, "n");
        press(&mut rt, "d");
        press(&mut rt, "d");
        assert!(read(&mut rt, |s| s.confirm.is_none() && s.flags.review.is_none()));
    }

    /// An import workbook: two good rows and two bad ones (missing name, unknown agency ID).
    fn import_xlsx(dir: &std::path::Path) -> PathBuf {
        let mut wb = rust_xlsxwriter::Workbook::new();
        let sheet = wb.add_worksheet().set_name("Employees").unwrap();
        let rows: [[&str; 5]; 5] = [
            [
                "Full Name",
                "Email",
                "Phone",
                "Agency ID",
                "Date of Joining",
            ],
            [
                "Asha Rao",
                "asha@example.com",
                "9123456780",
                "3",
                "2026-11-02",
            ],
            ["", "nobody@example.com", "9123456781", "3", "2026-11-02"],
            [
                "Ravi Kumar",
                "ravi@example.com",
                "9123456782",
                "999",
                "02/11/2026",
            ],
            [
                "Meera Das",
                "meera@example.com",
                "9123456783",
                "4",
                "02/11/2026",
            ],
        ];
        for (r, row) in (0u32..).zip(rows) {
            for (c, v) in (0u16..).zip(row) {
                if !v.is_empty() {
                    sheet.write_string(r, c, v).unwrap();
                }
            }
        }
        let path = dir.join("people.xlsx");
        wb.save(&path).unwrap();
        path
    }

    #[test]
    fn employee_import_preview_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let file = import_xlsx(tmp.path());
        let mut s = employees_state(&tmp.path().join("data"));
        s.preview_employee_import(Ok(Some(file)));
        let imp = s.employees.import.as_ref().expect("the dialog opens");
        assert_eq!((imp.report.created(), imp.report.errors().len()), (2, 2));
        assert_eq!(s.employees.list.len(), 19, "a preview saves nothing");
        assert_snapshot("employee_import_preview", s);
    }

    #[test]
    fn employee_import_and_template_by_keyboard() {
        let tmp = tempfile::tempdir().unwrap();
        let file = import_xlsx(tmp.path());
        let mut rt = runtime(employees_state(&tmp.path().join("data")));

        // T saves the template through the save dialog.
        press(&mut rt, "T");
        assert_eq!(
            rt.file_dialog()
                .map(|(kind, o)| (kind, o.file_name.clone())),
            Some((
                FileDialogKind::Save,
                Some("worksy-employee-import-template.xlsx".into())
            ))
        );
        let template = tmp.path().join("template.xlsx");
        rt.resolve_file_dialog(Some(template.clone())).unwrap();
        rt.frame(0.1);
        assert_eq!(
            std::fs::read(&template).unwrap(),
            worksy_core::employee_import_template().unwrap()
        );

        // I picks a workbook and previews it; j/G move, Esc cancels.
        press(&mut rt, "I");
        assert_eq!(
            rt.file_dialog().map(|(kind, _)| kind),
            Some(FileDialogKind::Open)
        );
        rt.resolve_file_dialog(Some(file.clone())).unwrap();
        rt.frame(0.1);
        press(&mut rt, "j");
        assert_eq!(
            read(&mut rt, |s| s
                .employees
                .import
                .as_ref()
                .map(|i| i.cursor.row)),
            Some(1)
        );
        press(&mut rt, "G");
        assert_eq!(
            read(&mut rt, |s| s
                .employees
                .import
                .as_ref()
                .map(|i| i.cursor.row)),
            Some(3)
        );
        assert_eq!(
            read(&mut rt, |s| s.employees.cursor.row),
            0,
            "the list stays"
        );
        press(&mut rt, "Esc");
        assert!(read(&mut rt, |s| s.employees.import.is_none()));
        assert_eq!(read(&mut rt, |s| s.employees.list.len()), 19);

        // Again, and y imports the OK rows; the dialog then shows the result.
        press(&mut rt, "I");
        rt.resolve_file_dialog(Some(file)).unwrap();
        rt.frame(0.2);
        press(&mut rt, "y");
        rt.update(|s, _| {
            let imp = s.employees.import.as_ref().expect("the result shows");
            assert!(imp.done);
            assert_eq!(
                imp.report.errors(),
                [(3, "Full Name is required."), (4, "Agency not found")]
            );
            assert_eq!(s.employees.list.len(), 21);
            assert_eq!(
                s.toast.as_ref().map(|t| t.text.as_str()),
                Some("Imported 2 employee(s); 2 row(s) skipped")
            );
        });
        assert!(rt.find("form-save").is_none(), "nothing left to import");
        press(&mut rt, "y");
        assert!(
            read(&mut rt, |s| s.employees.import.is_none()),
            "y closes it"
        );
    }

    /// Presses the key `name` names in the keymap (`j`, `G`, `Esc`, `Ctrl+K`) and draws a
    /// frame 50 ms later.
    fn press(rt: &mut Runtime<State>, name: &str) {
        rt.key(key_event(name));
        rt.frame(0.05);
    }

    /// The key event for a key's name in `press`.
    fn key_event(name: &str) -> rune::KeyEvent {
        use rune::{Key, KeyEvent, Mods};
        match name {
            "Esc" => KeyEvent::from(Key::Escape),
            "Enter" => KeyEvent::from(Key::Enter),
            "←" => KeyEvent::from(Key::Left),
            "→" => KeyEvent::from(Key::Right),
            "↑" => KeyEvent::from(Key::Up),
            "↓" => KeyEvent::from(Key::Down),
            "PgUp" => KeyEvent::from(Key::PageUp),
            "PgDn" => KeyEvent::from(Key::PageDown),
            "Space" => KeyEvent {
                key: Key::Text(" ".into()),
                mods: Mods::default(),
            },
            "Ctrl+Enter" => KeyEvent {
                key: Key::Enter,
                mods: Mods {
                    cmd: true,
                    ctrl: true,
                    ..Mods::default()
                },
            },
            chord if chord.starts_with("Ctrl+") => KeyEvent {
                key: Key::Command(chord[5..].to_ascii_lowercase().chars().next().unwrap()),
                mods: Mods {
                    cmd: true,
                    ctrl: true,
                    ..Mods::default()
                },
            },
            c => KeyEvent {
                key: Key::Text(c.into()),
                mods: Mods {
                    shift: c.chars().all(|c| c.is_ascii_uppercase() || c == '?'),
                    ..Mods::default()
                },
            },
        }
    }

    fn signed_in(dir: &std::path::Path, section: Section) -> State {
        let mut s = fresh_state(dir);
        s.session = Some(worksy_core::Session {
            user_id: 1,
            username: "admin".into(),
            must_change_password: false,
            last_sign_in: None,
        });
        s.go(section);
        s
    }

    /// One state per screen (and first-run step) there is.
    fn every_screen(dir: &std::path::Path) -> Vec<State> {
        let mut screens = vec![
            State::new(dir.join("none"), None),
            State::refused(dir.join("none"), "unknown schema".into()),
            fresh_state(&dir.join("login")),
            forced_state(&dir.join("forced")),
        ];
        let mut done = State::new(dir.join("none"), None);
        done.import = Some(Import::Done(MigrateReport {
            source: PathBuf::from("/w/worksy.sqlite"),
            target: PathBuf::from("/l/worksy.sqlite"),
            replaced_backup: None,
            schema_version: 1,
            row_counts: vec![],
            backups_copied: 0,
        }));
        screens.push(done);
        for (i, section) in Section::ALL.into_iter().enumerate() {
            let d = dir.join(format!("shell-{i}"));
            std::fs::create_dir_all(&d).unwrap();
            screens.push(signed_in(&d, section));
        }
        screens
    }

    #[test]
    fn no_two_actions_on_a_screen_share_a_key() {
        let tmp = tempfile::tempdir().unwrap();
        for dir in ["login", "forced"] {
            std::fs::create_dir(tmp.path().join(dir)).unwrap();
        }
        for mut s in every_screen(tmp.path()) {
            let what = format!("{:?}", s.route);
            keymap::tests::assert_no_clash(&what, &keymap::active(&s));
            s.confirm = Some(widgets::Confirm {
                title: String::new(),
                body: String::new(),
                verb: String::new(),
                action: ui::Action::Logout,
            });
            keymap::tests::assert_no_clash("dialog", &keymap::active(&s));
            // #80: the month picker and the code legend.
            s.confirm = None;
            s.monthly.month_picker.open = true;
            keymap::tests::assert_no_clash("month picker", &keymap::active(&s));
            s.monthly.month_picker.open = false;
            s.legend = true;
            keymap::tests::assert_no_clash("legend", &keymap::active(&s));
        }
    }

    #[test]
    fn help_lists_every_action_on_the_screen() {
        let tmp = tempfile::tempdir().unwrap();
        for dir in ["login", "forced"] {
            std::fs::create_dir(tmp.path().join(dir)).unwrap();
        }
        for s in every_screen(tmp.path()) {
            let what = format!("{:?}", s.route);
            let want: Vec<_> = keymap::screen_bindings(&s)
                .into_iter()
                .map(|b| (b.keys_label(), b.label))
                .collect();
            let mut rt = runtime(s);
            press(&mut rt, "?");
            rt.settle_all();
            let shown: Vec<String> = rt
                .elements()
                .iter()
                .filter_map(|e| e.text.clone())
                .collect();
            for (keys, label) in want {
                assert!(shown.contains(&keys), "{what}: help lacks {keys}");
                assert!(
                    shown.iter().any(|t| t == label),
                    "{what}: help lacks {label}"
                );
            }
            press(&mut rt, "Esc");
            assert_eq!(
                read(&mut rt, |s| s.overlay),
                None,
                "{what}: Esc closes help"
            );
        }
    }

    /// One list screen's edit flow (#61): how its form opens, its first field, and its rows.
    struct Flow {
        what: &'static str,
        state: fn(&std::path::Path) -> State,
        table: &'static str,
        dialog: &'static str,
        /// The row's button that opens the same form, when it has one.
        button: Option<&'static str>,
        /// Typed into the first field, then read back.
        typed: &'static str,
        field: fn(&State) -> String,
        /// Makes the form valid again after the typing.
        fix: fn(&mut State),
        /// The selected row and its record's id.
        selected: fn(&State) -> (usize, i64),
        /// The row's key in the table.
        row_key: fn(&State, usize) -> String,
        query: fn(&State) -> String,
    }

    fn flows() -> Vec<Flow> {
        fn attendance(d: &std::path::Path) -> State {
            attendance_state(d, "2026-11-11")
        }
        fn comp_offs(d: &std::path::Path) -> State {
            let mut s = agencies_state(d);
            s.go(Section::CompOffs);
            s
        }
        vec![
            Flow {
                what: "agencies",
                state: agencies_state,
                table: "agency-table",
                dialog: "agency-form-dialog",
                button: Some("edit"),
                typed: "X",
                field: |s| s.agencies.name.text.clone(),
                fix: |_| {},
                selected: |s| {
                    (
                        s.agencies.cursor.row,
                        s.agencies.agencies[s.agencies.cursor.row].id,
                    )
                },
                row_key: |s, i| format!("agency-{}", s.agencies.agencies[i].id),
                query: |s| s.agencies.query.text.clone(),
            },
            Flow {
                what: "employees",
                state: employees_state,
                table: "employee-table",
                dialog: "employee-form-dialog",
                button: Some("edit"),
                typed: "X",
                field: |s| s.employees.name.text.clone(),
                fix: |_| {},
                selected: |s| {
                    let p = &s.employees;
                    (p.cursor.row, p.list[p.cursor.row].employee.id)
                },
                row_key: |s, i| format!("employee-{}", s.employees.list[i].employee.id),
                query: |s| s.employees.query.text.clone(),
            },
            Flow {
                what: "holidays",
                state: holiday_state,
                table: "holiday-table",
                dialog: "holiday-form-dialog",
                button: Some("edit"),
                typed: "9",
                field: |s| s.holidays.date.text.clone(),
                fix: |s| {
                    let t = s.holidays.date.text.clone();
                    s.holidays.date = TextEdit::new(&t[..t.len() - 1]);
                },
                selected: |s| {
                    (
                        s.holidays.cursor.row,
                        s.holidays.list[s.holidays.cursor.row].id,
                    )
                },
                row_key: |s, i| format!("holiday-{}", s.holidays.list[i].id),
                query: |_| String::new(),
            },
            Flow {
                what: "attendance",
                state: attendance,
                table: "attendance-table",
                dialog: "attendance-form-dialog",
                button: Some("edit"),
                typed: "X",
                field: |s| s.attendance.remarks.text.clone(),
                fix: |_| {},
                selected: |s| {
                    let p = &s.attendance;
                    (p.cursor.row, p.list[p.cursor.row].employee_id)
                },
                row_key: |s, i| format!("att-{}", s.attendance.list[i].employee_id),
                query: |s| s.attendance.query.text.clone(),
            },
            Flow {
                what: "flags",
                state: flags_state,
                table: "flag-table",
                dialog: "flag-form-dialog",
                button: Some("review"),
                typed: "X",
                field: |s| s.flags.note.text.clone(),
                fix: |_| {},
                selected: |s| (s.flags.cursor.row, s.flags.list[s.flags.cursor.row].flag.id),
                row_key: |s, i| format!("flag-{}", s.flags.list[i].flag.id),
                query: |_| String::new(),
            },
            // Enter opens the ledger and the history here; `n` opens the entry form.
            Flow {
                what: "leave",
                state: leave_state,
                table: "leave-table",
                dialog: "leave-form-dialog",
                button: None,
                typed: "1",
                field: |s| s.leave.amount.text.clone(),
                fix: |s| s.leave.reason = TextEdit::new("Test"),
                selected: |s| {
                    (
                        s.leave.cursor.row,
                        s.leave.list[s.leave.cursor.row].employee_id,
                    )
                },
                row_key: |s, i| format!("leave-{}", s.leave.list[i].employee_id),
                query: |s| s.leave.query.text.clone(),
            },
            Flow {
                what: "comp offs",
                state: comp_offs,
                table: "comp-off-table",
                dialog: "comp-off-form-dialog",
                button: None,
                typed: "1",
                field: |s| s.comp_offs.days.text.clone(),
                fix: |s| s.comp_offs.note = TextEdit::new("Test"),
                selected: |s| {
                    let p = &s.comp_offs;
                    (p.cursor.row, p.list[p.cursor.row].employee_id)
                },
                row_key: |s, i| format!("co-{}", s.comp_offs.list[i].employee_id),
                query: |s| s.comp_offs.query.text.clone(),
            },
        ]
    }

    /// On every list screen (#61): j selects a row, Enter (or `e`, or `n` where Enter opens a
    /// ledger) opens the form in a modal without moving the table, focus is in the first
    /// field, Enter there saves, and the same row stays selected with the list keys working.
    #[test]
    fn keyboard_edit_flow_on_every_list_screen() {
        let tmp = tempfile::tempdir().unwrap();
        for f in flows() {
            let keys: &[&str] = if f.button.is_some() {
                &["Enter", "e"]
            } else {
                &["n"]
            };
            for &key in keys {
                let what = format!("{} {key}", f.what);
                let dir = tmp.path().join(what.replace(' ', "-"));
                std::fs::create_dir(&dir).unwrap();
                let mut rt = runtime((f.state)(&dir));
                press(&mut rt, "j");
                rt.settle_all();
                let (row, id) = read(&mut rt, f.selected);
                assert_eq!(row, 1, "{what}: j selects");
                let query = read(&mut rt, f.query);
                let table = rt.presented(f.table).unwrap().0;

                press(&mut rt, key);
                rt.settle_all();
                assert!(read(&mut rt, |s| s.form_open()), "{what}: the form opens");
                assert!(rt.presented(f.dialog).is_some(), "{what}: in its modal");
                assert!(
                    rt.elements().iter().any(|e| e.backdrop_blur > 0.0),
                    "{what}: the page behind blurs"
                );
                assert_eq!(
                    rt.presented(f.table).unwrap().0,
                    table,
                    "{what}: table moved"
                );
                let before = read(&mut rt, f.field);
                press(&mut rt, f.typed);
                assert_eq!(
                    read(&mut rt, f.field),
                    format!("{before}{}", f.typed),
                    "{what}: the first field has the focus"
                );
                rt.update(|s, _| (f.fix)(s));
                press(&mut rt, "Enter");
                rt.settle_all();
                rt.update(|s, _| {
                    assert_eq!(s.form_error, None, "{what}");
                    assert!(!s.form_open(), "{what}: Enter saves");
                });
                assert!(rt.find(f.dialog).is_none(), "{what}: the modal closes");
                assert_eq!(read(&mut rt, f.selected), (1, id), "{what}: same row");

                press(&mut rt, "k");
                assert_eq!(read(&mut rt, f.selected).0, 0, "{what}: k moves");
                press(&mut rt, "j");
                assert_eq!(read(&mut rt, f.selected).0, 1, "{what}: j moves");
                assert_eq!(read(&mut rt, f.query), query, "{what}: nothing typed");
            }
        }
    }

    /// Ctrl+Enter saves from inside a field; Esc leaves the field for Save, so Enter saves too.
    #[test]
    fn form_saves_with_ctrl_enter_and_after_esc() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(agencies_state(tmp.path()));
        let name = |rt: &mut Runtime<State>| {
            read(rt, |s| {
                let p = &s.agencies;
                p.cursor.pick(&p.agencies).unwrap().name.clone()
            })
        };
        let before = name(&mut rt);
        press(&mut rt, "Enter");
        press(&mut rt, "X");
        press(&mut rt, "Ctrl+Enter");
        assert!(!read(&mut rt, |s| s.form_open()), "Ctrl+Enter saves");
        assert_eq!(name(&mut rt), format!("{before}X"));

        press(&mut rt, "Enter");
        press(&mut rt, "Y");
        press(&mut rt, "Esc");
        assert!(
            read(&mut rt, |s| s.form_open()),
            "Esc only leaves the field"
        );
        press(&mut rt, "Enter");
        assert!(!read(&mut rt, |s| s.form_open()), "Enter on Save saves");
        assert_eq!(name(&mut rt), format!("{before}XY"));
    }

    /// A click on a row's Edit selects the row and opens its form; once closed with Esc
    /// (leave the field, then close), the clicked button keeps no hold on Enter: Enter opens
    /// the selected row's form again (#61).
    #[test]
    fn row_edit_button_then_esc_then_enter() {
        let tmp = tempfile::tempdir().unwrap();
        for f in flows() {
            let Some(button) = f.button else { continue };
            let dir = tmp.path().join(f.what);
            std::fs::create_dir(&dir).unwrap();
            let mut rt = runtime((f.state)(&dir));
            rt.settle_all();
            let row = read(&mut rt, |s| (f.row_key)(s, 1));
            click(&mut rt, &format!("{row}/actions/buttons/{button}"), 1.0);
            rt.settle_all();
            assert!(read(&mut rt, |s| s.form_open()), "{}: click opens", f.what);
            let (i, id) = read(&mut rt, f.selected);
            assert_eq!(i, 1, "{}: the clicked row is selected", f.what);
            press(&mut rt, "Esc");
            press(&mut rt, "Esc");
            rt.settle_all();
            assert!(
                !read(&mut rt, |s| s.form_open()),
                "{}: Esc Esc closes",
                f.what
            );
            press(&mut rt, "Enter");
            rt.settle_all();
            assert!(
                read(&mut rt, |s| s.form_open()),
                "{}: Enter edits again",
                f.what
            );
            assert_eq!(read(&mut rt, f.selected), (1, id), "{}", f.what);
        }
    }

    /// The ledger and the histories open over the list (#61): the list keeps its place and
    /// height, j/k move in the detail table, and Esc goes back to the same row.
    #[test]
    fn detail_tables_open_over_the_list() {
        let tmp = tempfile::tempdir().unwrap();
        type Detail = (
            &'static str,
            fn(&std::path::Path) -> State,
            &'static str,
            &'static str,
            &'static str,
            fn(&State) -> (bool, usize, usize),
        );
        fn attendance(d: &std::path::Path) -> State {
            attendance_state(d, "2026-11-11")
        }
        fn comp_offs(d: &std::path::Path) -> State {
            let mut s = comp_off_state(d);
            s.go(Section::CompOffs);
            s
        }
        // (screen, state, key, list table, modal, (open, rows, detail cursor))
        let details: [Detail; 4] = [
            (
                "leave",
                leave_state,
                "Enter",
                "leave-table",
                "ledger-panel-dialog",
                |s| {
                    let p = &s.leave;
                    (p.ledger.is_some(), p.rows.len(), p.ledger_cursor.row)
                },
            ),
            (
                "comp offs",
                comp_offs,
                "Enter",
                "comp-off-table",
                "comp-off-history-panel-dialog",
                |s| {
                    let p = &s.comp_offs;
                    (p.employee.is_some(), p.history.len(), p.history_cursor.row)
                },
            ),
            (
                "attendance",
                attendance,
                "v",
                "attendance-table",
                "history-panel-dialog",
                |s| {
                    let p = &s.attendance;
                    (p.history.is_some(), p.changes.len(), p.history_cursor.row)
                },
            ),
            (
                "agencies",
                agencies_state,
                "v",
                "agency-table",
                "policy-history-dialog",
                |s| {
                    let p = &s.agencies;
                    (
                        p.history_of.is_some(),
                        p.history_rows.len(),
                        p.history_cursor.row,
                    )
                },
            ),
        ];
        for (what, state, key, table, modal, detail) in details {
            let dir = tmp.path().join(what.replace(' ', "-"));
            std::fs::create_dir(&dir).unwrap();
            let mut rt = runtime(state(&dir));
            rt.settle_all();
            let main_row = |rt: &mut Runtime<State>| {
                read(rt, |s| match s.route {
                    Route::Shell(Section::Leave) => s.leave.cursor.row,
                    Route::Shell(Section::CompOffs) => s.comp_offs.cursor.row,
                    Route::Shell(Section::Attendance) => s.attendance.cursor.row,
                    _ => s.agencies.cursor.row,
                })
            };
            let before = rt.presented(table).unwrap().0;
            press(&mut rt, key);
            rt.settle_all();
            assert!(read(&mut rt, detail).0, "{what}: opens");
            assert!(rt.presented(modal).is_some(), "{what}: over the list");
            assert_eq!(
                rt.presented(table).unwrap().0,
                before,
                "{what}: list unmoved"
            );
            let (_, rows, _) = read(&mut rt, detail);
            press(&mut rt, "j");
            assert_eq!(
                read(&mut rt, detail).2,
                1.min(rows.saturating_sub(1)),
                "{what}: j"
            );
            assert_eq!(main_row(&mut rt), 0, "{what}: the list stays put");
            press(&mut rt, "k");
            assert_eq!(read(&mut rt, detail).2, 0, "{what}: k");
            press(&mut rt, "Esc");
            assert!(!read(&mut rt, detail).0, "{what}: Esc closes");
            assert_eq!(main_row(&mut rt), 0, "{what}: back on the row");
            press(&mut rt, "j");
            assert_eq!(main_row(&mut rt), 1, "{what}: list keys again");
        }
    }

    #[test]
    fn help_overlay_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = agencies_state(tmp.path());
        s.overlay = Some(keymap::Overlay::Help);
        assert_snapshot("help_agencies", s);
    }

    /// At 100%, 200% and 300% (an 800, 400 and 267 point tall window) `?` on Attendance stays in the
    /// window, and j/k, Ctrl+D/U, gg and G scroll its list so the last row comes into view.
    #[test]
    fn help_fits_the_window_and_scrolls() {
        let tmp = tempfile::tempdir().unwrap();
        for zoom in [100u16, 200, 300] {
            let dir = tmp.path().join(zoom.to_string());
            std::fs::create_dir(&dir).unwrap();
            let mut s = attendance_state(&dir, "2026-11-11");
            s.settings.zoom = zoom;
            let scale = 100.0 / f32::from(zoom);
            let (w, h) = (1280.0 * scale, 800.0 * scale);
            let mut rt = runtime(s);
            press(&mut rt, "?");
            // Past the dialog's entrance (#65).
            rt.settle_all();
            rt.frame(0.0);
            let rect = |rt: &Runtime<State>, key: &str| rt.presented(key).unwrap().0;
            let inside =
                |r: [f32; 4], o: [f32; 4]| r[1] >= o[1] - 0.5 && r[1] + r[3] <= o[1] + o[3] + 0.5;
            let dialog = rect(&rt, "help-dialog");
            assert!(
                inside(dialog, [0.0, 0.0, w, h]) && dialog[0] + dialog[2] <= w + 0.5,
                "{zoom}%: {dialog:?} outside {w}×{h}"
            );
            let view = rect(&rt, "help-scroll");
            let last = rt
                .elements()
                .iter()
                .filter_map(|e| e.key.clone())
                .filter_map(|k| Some((k.strip_prefix("help-")?.parse::<usize>().ok()?, k)))
                .max()
                .unwrap()
                .1;
            let top = |rt: &Runtime<State>| rect(rt, "help-list")[1];
            let start = top(&rt);
            assert!(
                !inside(rect(&rt, &last), view),
                "{zoom}%: list fits already"
            );

            press(&mut rt, "j");
            rt.settle_all();
            assert!(top(&rt) < start, "{zoom}%: j scrolls down");
            press(&mut rt, "k");
            rt.settle_all();
            assert!((top(&rt) - start).abs() < 0.5, "{zoom}%: k scrolls back");
            press(&mut rt, "Ctrl+D");
            rt.settle_all();
            let half = start - top(&rt);
            assert!((half - view[3] / 2.0).abs() < 1.0, "{zoom}%: Ctrl+D {half}");
            press(&mut rt, "Ctrl+U");
            rt.settle_all();
            assert!(
                (top(&rt) - start).abs() < 0.5,
                "{zoom}%: Ctrl+U scrolls back"
            );

            press(&mut rt, "G");
            rt.settle_all();
            assert!(inside(rect(&rt, &last), view), "{zoom}%: G shows {last}");
            press(&mut rt, "g");
            press(&mut rt, "g");
            rt.settle_all();
            assert!(
                (top(&rt) - start).abs() < 0.5,
                "{zoom}%: gg back to the top"
            );
            press(&mut rt, "?");
            assert_eq!(read(&mut rt, |s| s.overlay), None, "{zoom}%: ? closes");
        }
    }

    #[test]
    fn keys_move_sections_rows_and_delete_through_the_confirm() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(agencies_state(tmp.path()));
        let route = |rt: &mut Runtime<State>| read(rt, |s| s.route);

        press(&mut rt, "J");
        assert_eq!(route(&mut rt), Route::Shell(Section::Leave));
        press(&mut rt, "K");
        press(&mut rt, "K");
        assert_eq!(route(&mut rt), Route::Shell(Section::Employees));
        press(&mut rt, "J");
        assert_eq!(route(&mut rt), Route::Shell(Section::Agencies));
        // Wraps both ways.
        rt.update(|s, _| s.go(Section::Profile));
        press(&mut rt, "J");
        assert_eq!(route(&mut rt), Route::Shell(Section::Dashboard));
        press(&mut rt, "K");
        assert_eq!(route(&mut rt), Route::Shell(Section::Profile));
        rt.update(|s, _| s.go(Section::Agencies));

        press(&mut rt, "j");
        press(&mut rt, "j");
        press(&mut rt, "k");
        assert_eq!(read(&mut rt, |s| s.agencies.cursor.row), 1);
        press(&mut rt, "G");
        assert_eq!(read(&mut rt, |s| s.agencies.cursor.row), 3);
        press(&mut rt, "g");
        assert!(
            rt.find("pending-keys").is_some(),
            "g waits for its next key"
        );
        press(&mut rt, "g");
        assert!(read(&mut rt, |s| s.pending.is_none()));
        assert_eq!(read(&mut rt, |s| s.agencies.cursor.row), 0);
        press(&mut rt, "j");

        press(&mut rt, "d");
        press(&mut rt, "d");
        let asked = read(&mut rt, |s| s.confirm.as_ref().map(|c| c.action.clone()));
        let Some(ui::Action::DeleteAgency(id, name)) = asked else {
            panic!("dd asks first: {asked:?}")
        };
        assert_eq!(name, "Agency 4");
        // Shortcuts behind the dialog are off.
        press(&mut rt, "j");
        assert_eq!(read(&mut rt, |s| s.agencies.cursor.row), 1);
        press(&mut rt, "y");
        rt.update(|s, _| {
            assert!(s.confirm.is_none());
            assert!(s.agencies.agencies.iter().all(|a| a.id != id), "deleted");
        });

        // Esc cancels the next one.
        press(&mut rt, "d");
        press(&mut rt, "d");
        assert!(read(&mut rt, |s| s.confirm.is_some()));
        press(&mut rt, "Esc");
        assert!(read(&mut rt, |s| s.confirm.is_none()));
        assert_eq!(read(&mut rt, |s| s.agencies.agencies.len()), 3);
    }

    #[test]
    fn a_sequence_times_out_after_a_second() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(agencies_state(tmp.path()));
        press(&mut rt, "d");
        assert!(rt.find("pending-keys").is_some());
        rt.frame(1.2);
        assert!(rt.find("pending-keys").is_none(), "the indicator goes");
        press(&mut rt, "d");
        assert!(
            read(&mut rt, |s| s.confirm.is_none()),
            "a late d starts over"
        );
    }

    #[test]
    fn a_text_field_is_insert_mode() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(agencies_state(tmp.path()));
        press(&mut rt, "/");
        for c in ["9", "j", "J", "d", "d"] {
            press(&mut rt, c);
        }
        rt.update(|s, _| {
            assert_eq!(s.agencies.query.text, "9jJdd", "letters type");
            assert_eq!(s.route, Route::Shell(Section::Agencies));
            assert!(s.confirm.is_none() && s.pending.is_none());
        });
        // Ctrl chords still work.
        press(&mut rt, "Ctrl+K");
        assert_eq!(read(&mut rt, |s| s.overlay), Some(keymap::Overlay::Search));
        // The search field types; Esc leaves it, Esc again closes the search.
        press(&mut rt, "j");
        assert_eq!(read(&mut rt, |s| s.search.query.text.clone()), "j");
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.overlay), Some(keymap::Overlay::Search));
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.overlay), None);

        // Esc leaves the field; keys are shortcuts again.
        rt.update(|s, _| {
            s.agencies.query = TextEdit::new("");
            s.load_agencies();
        });
        press(&mut rt, "/");
        press(&mut rt, "Esc");
        press(&mut rt, "j");
        rt.update(|s, _| {
            assert_eq!(s.agencies.query.text, "");
            assert_eq!(s.agencies.cursor.row, 1);
        });

        // n opens the form in insert mode; Esc leaves the field, Esc again closes the form.
        press(&mut rt, "n");
        press(&mut rt, "A");
        rt.update(|s, _| assert_eq!(s.agencies.name.text, "A"));
        press(&mut rt, "Esc");
        assert!(read(&mut rt, |s| s.agencies.form.is_some()));
        press(&mut rt, "Esc");
        assert!(read(&mut rt, |s| s.agencies.form.is_none()));
    }

    #[test]
    fn holiday_keys() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(holiday_state(tmp.path()));
        press(&mut rt, "L");
        assert_eq!(read(&mut rt, |s| s.holidays.year), 2027);
        press(&mut rt, "H");
        press(&mut rt, "j");
        press(&mut rt, "e");
        rt.update(|s, _| {
            assert_eq!(s.holidays.year, 2026);
            assert_eq!(s.holidays.form, Some(Some(s.holidays.list[1].id)));
        });
        press(&mut rt, "Esc");
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.holidays.form), None);
        press(&mut rt, "d");
        press(&mut rt, "d");
        let asked = read(&mut rt, |s| {
            s.confirm
                .as_ref()
                .map(|c| (c.action.clone(), s.holidays.list[1].id))
        });
        let Some((ui::Action::RemoveHoliday(id), want)) = asked else {
            panic!("dd asks first")
        };
        assert_eq!(id, want);
    }

    #[test]
    fn empty_table_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = holiday_state(tmp.path());
        s.show_holidays(2031);
        assert!(s.holidays.list.is_empty());
        assert_snapshot("holidays_empty", s);
    }

    /// #102: go to 2027, check the button visibility rules, open the preview with C, verify its
    /// dates, cancel with Esc (nothing saved), reopen, press Enter to copy, and verify the copied
    /// list, toast, and hidden button.
    #[test]
    fn copy_holidays_by_keyboard() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(holiday_state(tmp.path()));

        // 2026 already has holidays: button is hidden and C does nothing.
        assert!(rt.find("copy-holidays").is_none());
        press(&mut rt, "C");
        assert!(read(&mut rt, |s| s.holidays.copy.is_none()));

        // 2028 is empty and 2027 is empty: button is hidden and C does nothing.
        press(&mut rt, "L");
        press(&mut rt, "L");
        assert_eq!(read(&mut rt, |s| s.holidays.year), 2028);
        assert!(rt.find("copy-holidays").is_none());
        press(&mut rt, "C");
        assert!(read(&mut rt, |s| s.holidays.copy.is_none()));

        // Back to 2027: empty year, 2026 has holidays -> button shows.
        press(&mut rt, "H");
        assert_eq!(read(&mut rt, |s| s.holidays.year), 2027);
        assert!(rt.find("copy-holidays").is_some());
        assert_eq!(
            rt.elements()
                .iter()
                .find(|e| e.path.ends_with("/copy-holidays/label"))
                .and_then(|e| e.text.as_deref()),
            Some("Copy from 2026")
        );

        // C opens the preview; Esc cancels without saving anything.
        press(&mut rt, "C");
        assert!(rt.find("copy-holidays-dialog").is_some());
        rt.update(|s, _| {
            keymap::tests::assert_no_clash("copy holidays", &keymap::active(s));
            let c = s.holidays.copy.as_ref().expect("preview open");
            assert_eq!(c.year, 2027);
            assert_eq!(c.rows.len(), 25);
            assert_eq!(c.rows[0].source_date.to_string(), "2026-01-01");
            assert_eq!(c.rows[0].date.to_string(), "2027-01-01");
            assert_eq!(c.rows[3].source_date.to_string(), "2026-01-26");
            assert_eq!(c.rows[3].date.to_string(), "2027-01-26");
        });
        let row0_texts: Vec<String> = rt
            .elements()
            .iter()
            .filter(|e| e.path.contains("/copy-holiday-0/"))
            .filter_map(|e| e.text.clone())
            .collect();
        assert!(
            row0_texts.iter().any(|t| t == "2026-01-01 → 2027-01-01"),
            "{row0_texts:?}"
        );
        assert!(row0_texts.iter().any(|t| t == "Fri"), "{row0_texts:?}");
        assert!(
            row0_texts.iter().any(|t| t == "New Year's Day"),
            "{row0_texts:?}"
        );
        assert!(row0_texts.iter().any(|t| t == "Holiday"), "{row0_texts:?}");

        press(&mut rt, "j");
        assert_eq!(
            read(&mut rt, |s| s.holidays.copy.as_ref().unwrap().cursor.row),
            1
        );
        press(&mut rt, "Esc");
        rt.update(|s, _| {
            assert!(s.holidays.copy.is_none());
            assert!(s.holidays.list.is_empty());
            assert!(s.db().holidays(2027).unwrap().is_empty());
        });

        // Reopen, focus Cancel and press Enter -> cancels without saving.
        press(&mut rt, "C");
        assert!(rt.find("copy-holidays-dialog").is_some());
        rt.update(|_, tx| tx.focus("form-cancel", false));
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert!(s.holidays.copy.is_none());
            assert!(s.db().holidays(2027).unwrap().is_empty());
        });

        // Reopen and press Enter -> copies all 25 holidays, updates the list, hides the button.
        press(&mut rt, "C");
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert!(s.holidays.copy.is_none());
            assert_eq!(s.holidays.list.len(), 25);
            assert_eq!(s.holidays.list[0].date.to_string(), "2027-01-01");
            assert_eq!(s.holidays.list[0].name, "New Year's Day");
            assert_eq!(s.holidays.list[24].date.to_string(), "2027-12-25");
            assert_eq!(s.holidays.list[24].name, "Christmas");
            assert!(!s.holidays.can_copy);
        });
        assert_eq!(
            toast_text(&mut rt).as_deref(),
            Some("Copied 25 holidays from 2026. Check festival dates.")
        );
        assert!(rt.find("copy-holidays").is_none());

        // Copied holidays can be edited as usual.
        press(&mut rt, "e");
        assert!(read(&mut rt, |s| s.holidays.form.is_some()));
        press(&mut rt, "Esc");
        press(&mut rt, "Esc");
    }

    /// #102: snapshots of the empty 2027 year with the Copy from 2026 button, the preview modal,
    /// and the list after copying, in Mocha and Latte.
    #[test]
    fn copy_holidays_snapshots() {
        use worksy_core::Theme;
        let tmp = tempfile::tempdir().unwrap();
        for theme in [Theme::Mocha, Theme::Latte] {
            let suffix = if theme == Theme::Latte { "_latte" } else { "" };
            let state_for = |step: &str| {
                let dir = tmp.path().join(format!("{theme:?}-{step}"));
                std::fs::create_dir(&dir).unwrap();
                let mut s = holiday_state(&dir);
                s.settings.theme = theme;
                s.show_holidays(2027);
                s
            };

            let s = state_for("empty");
            assert!(s.holidays.list.is_empty());
            assert!(s.holidays.can_copy);
            let rt = assert_snapshot_at(&format!("holidays_copy_empty{suffix}"), s, ui::WINDOW);
            assert!(rt.find("copy-holidays").is_some());

            let mut s = state_for("preview");
            s.open_copy_holidays();
            let rt = assert_snapshot_at(&format!("holidays_copy_preview{suffix}"), s, ui::WINDOW);
            assert!(
                rt.elements().iter().any(|e| e.backdrop_blur > 0.0),
                "preview blurs the page behind it"
            );
            assert_eq!(
                element(&rt, "modal-title").text.as_deref(),
                Some("Copy 2026's holidays to 2027")
            );
            assert_eq!(
                element(&rt, "modal-subtitle").text.as_deref(),
                Some("25 holidays")
            );
            assert_eq!(
                element(&rt, "copy-holiday-warning").text.as_deref(),
                Some(
                    "Festival dates such as Diwali, Holi and Eid change every year. Check them after copying."
                )
            );
            assert!(rt.find("form-keys").is_some(), "key-hint row shown");
            let panel = element(&rt, "copy-holidays-dialog").rect;
            let cancel = element(&rt, "form-cancel").rect;
            let copy = element(&rt, "form-save").rect;
            assert!(
                (cancel[0] - panel[0] - 16.0).abs() < 1.0,
                "Cancel {cancel:?} not at left of {panel:?}"
            );
            assert!(
                (panel[0] + panel[2] - (copy[0] + copy[2]) - 16.0).abs() < 1.0,
                "Copy {copy:?} not at right of {panel:?}"
            );

            let mut s = state_for("copied");
            s.open_copy_holidays();
            s.finish_copy_holidays(&mut rune::Tx::default());
            assert_eq!(s.holidays.list.len(), 25);
            let rt = assert_snapshot_at(&format!("holidays_copied{suffix}"), s, ui::WINDOW);
            assert!(rt.find("copy-holidays").is_none());
        }
    }

    /// j/k, G and gg move the highlighted row, scrolling it into the table's view; a click on
    /// a row moves the keymap's selection too.
    #[test]
    fn table_selection_follows_keys_and_clicks() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(holiday_state(tmp.path()));
        let selected = Some(theme::tokens_of(worksy_core::Theme::Mocha).selected);
        let row = |rt: &mut Runtime<State>, i: usize| {
            let id = read(rt, |s| s.holidays.list[i].id);
            format!("holiday-{id}")
        };
        // The row's look once its motion has run: the selection's highlight (#65) over the row.
        let fill = |rt: &mut Runtime<State>, key: &str, t: f64| {
            rt.frame(t);
            let els = rt.elements();
            let mark = format!("/{key}/highlight/selection");
            els.iter()
                .find(|e| e.path.ends_with(&mark))
                .or_else(|| els.iter().find(|e| e.key.as_deref() == Some(key)))
                .map(|e| e.fill)
        };

        press(&mut rt, "j");
        press(&mut rt, "j");
        let (first, third) = (row(&mut rt, 0), row(&mut rt, 2));
        assert_eq!(fill(&mut rt, &third, 1.0), selected);
        assert_ne!(fill(&mut rt, &first, 1.0), selected);

        // 25 rows, 12 in view: G scrolls the last one in under the header.
        press(&mut rt, "G");
        assert_eq!(read(&mut rt, |s| s.holidays.cursor.row), 24);
        let last = row(&mut rt, 24);
        assert_eq!(fill(&mut rt, &last, 2.0), selected);
        rt.settle_all();
        let table = rt.presented("holiday-table").unwrap().0;
        let shown = rt.presented(&last).expect("last row mounted").0;
        assert!(shown[1] >= table[1] && shown[1] + shown[3] <= table[1] + table[3] + 0.5);

        press(&mut rt, "g");
        press(&mut rt, "g");
        rt.settle_all();
        let second = row(&mut rt, 1);
        click(&mut rt, &second, 3.0);
        assert_eq!(read(&mut rt, |s| s.holidays.cursor.row), 1);
        rt.pointer_move(0.0, 0.0);
        assert_eq!(fill(&mut rt, &second, 4.0), selected);
    }

    #[test]
    fn shell_at_150_percent_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = signed_in(tmp.path(), Section::Dashboard);
        s.settings.zoom = 150;
        assert_snapshot("shell_150", s);
    }

    fn zoom(rt: &mut Runtime<State>) -> u16 {
        read(rt, |s| s.settings.zoom)
    }

    fn toast_text(rt: &mut Runtime<State>) -> Option<String> {
        read(rt, |s| s.toast.as_ref().map(|t| t.text.clone()))
    }

    #[test]
    fn zoom_keys_work_everywhere_save_and_restore() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("config/worksy/settings.toml");
        let s = agencies_state(&tmp.path().join("data")).with_settings(Some(file.clone()));
        let mut rt = runtime(s);
        assert_eq!(zoom(&mut rt), 100);
        assert!(!file.exists(), "nothing written until the zoom changes");

        press(&mut rt, "Ctrl+=");
        assert_eq!(zoom(&mut rt), 110);
        assert_eq!(rt.zoom(), 1.1, "Rune's page zoom follows");
        assert_eq!(toast_text(&mut rt).as_deref(), Some("Zoom 110%"));
        assert!(rt.find("toast").is_some());

        // In a text field (insert mode) the chords still zoom and type nothing.
        press(&mut rt, "/");
        press(&mut rt, "Ctrl++");
        press(&mut rt, "Ctrl++");
        press(&mut rt, "Ctrl+-");
        assert_eq!(zoom(&mut rt), 120);
        assert_eq!(read(&mut rt, |s| s.agencies.query.text.clone()), "");
        press(&mut rt, "Esc");

        // Over a dialog too.
        press(&mut rt, "?");
        press(&mut rt, "Ctrl+0");
        assert_eq!(zoom(&mut rt), 100);
        assert_eq!(read(&mut rt, |s| s.overlay), Some(keymap::Overlay::Help));
        press(&mut rt, "Esc");

        for _ in 0..5 {
            press(&mut rt, "Ctrl+=");
        }
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("zoom = 150")
        );
        let restored = State::new(PathBuf::new(), None).with_settings(Some(file));
        assert_eq!(restored.settings.zoom, 150);
        assert_eq!(runtime(restored).zoom(), 1.5);
    }

    #[test]
    fn profile_zoom_control() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.toml");
        let s = signed_in(tmp.path(), Section::Profile).with_settings(Some(file));
        let mut rt = runtime(s);
        click(&mut rt, "zoom-in", 0.1);
        assert_eq!(zoom(&mut rt), 110);
        rt.settle_all();
        click(&mut rt, "zoom-in", 0.2);
        assert_eq!(zoom(&mut rt), 120, "hit areas follow the zoom");
        click(&mut rt, "zoom-out", 0.3);
        assert_eq!(zoom(&mut rt), 110);
        click(&mut rt, "zoom-reset", 0.4);
        assert_eq!(zoom(&mut rt), 100);
        assert_eq!(toast_text(&mut rt).as_deref(), Some("Zoom 100%"));
    }

    /// #138: the System option follows the desktop's light/dark setting live, saves as
    /// `theme = "system"`, comes back after a restart and fits at 100%, 200% and 640 pt.
    #[test]
    fn profile_system_theme_follows_the_desktop() {
        use worksy_core::Theme;
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.toml");
        let s = signed_in(tmp.path(), Section::Profile).with_settings(Some(file.clone()));
        let mut rt = runtime(s);
        let page = |rt: &Runtime<State>| element(rt, "root").fill;
        click(&mut rt, "theme-system", 1.0);
        rt.frame(2.0);
        assert!(read(&mut rt, |s| s.settings.system_theme));
        // Headless desktops are light until told otherwise.
        assert_eq!(
            page(&rt),
            theme::palette(Theme::Latte).base,
            "light desktop"
        );
        rt.set_system_dark(true);
        rt.frame(3.0);
        assert_eq!(page(&rt), theme::palette(Theme::Mocha).base, "dark desktop");
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("theme = \"system\"")
        );
        // Picking a flavour leaves System; the file says so.
        click(&mut rt, "theme-frappe", 4.0);
        assert!(!read(&mut rt, |s| s.settings.system_theme));
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("theme = \"frappe\"")
        );
        click(&mut rt, "theme-system", 5.0);
        // Restart: System is still chosen. The picker row fits whole at each size.
        for (zoom, size) in [
            (100u16, ui::WINDOW),
            (200, ui::WINDOW),
            (100, (640.0, 800.0)),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let mut s = signed_in(dir.path(), Section::Profile).with_settings(Some(file.clone()));
            assert!(s.settings.system_theme);
            s.settings.zoom = zoom;
            let rt = runtime_at(s, size);
            let row = element(&rt, "theme-row").rect;
            let sys = element(&rt, "theme-system").rect;
            assert!(
                sys[0] >= row[0] && sys[0] + sys[2] <= row[0] + row[2] + 0.5,
                "{zoom}% {size:?}"
            );
        }
    }

    /// #57: Profile's picker switches the flavour live, saves it, and a restart keeps it.
    #[test]
    fn profile_theme_picker_applies_saves_and_restores() {
        use worksy_core::Theme;
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.toml");
        let s = signed_in(tmp.path(), Section::Profile).with_settings(Some(file.clone()));
        let mut rt = runtime(s);
        let page = |rt: &Runtime<State>| element(rt, "root").fill;
        assert_eq!(
            page(&rt),
            theme::palette(Theme::Mocha).base,
            "Mocha by default"
        );
        for (i, flavour) in [Theme::Latte, Theme::Frappe, Theme::Macchiato]
            .into_iter()
            .enumerate()
        {
            let t = (i + 1) as f64;
            click(&mut rt, &format!("theme-{}", flavour.as_str()), t);
            // Past the colours' transition.
            rt.frame(t + 0.9);
            assert_eq!(read(&mut rt, |s| s.settings.theme), flavour);
            assert_eq!(page(&rt), theme::palette(flavour).base, "{flavour:?} live");
            // The chosen flavour sits pressed in; the others stand raised in the page colour.
            let pressed = theme::kit(flavour).c.pressed;
            for other in Theme::ALL {
                let fill = element(&rt, &format!("theme-{}", other.as_str())).fill;
                let want = if other == flavour {
                    pressed
                } else {
                    theme::palette(flavour).base
                };
                assert_eq!(fill, want, "{other:?} with {flavour:?} chosen");
            }
        }
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("theme = \"macchiato\"")
        );
        let restored = State::new(PathBuf::new(), None).with_settings(Some(file));
        assert_eq!(restored.settings.theme, Theme::Macchiato);
        let rt = runtime(restored);
        assert_eq!(page(&rt), theme::palette(Theme::Macchiato).base);
    }

    /// At 300% on a 1280×800 window (427×267 view points) every screen still lays out, and
    /// the window scrolls to what doesn't fit; at 50% nothing reaches past the window.
    #[test]
    fn layout_holds_at_both_ends() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = signed_in(tmp.path(), Section::Profile);
        s.settings.zoom = 50;
        let rt = runtime(s);
        let rects: Vec<_> = rt.elements().iter().map(|e| e.rect).collect();
        assert!(
            rects
                .iter()
                .all(|r| r[0] + r[2] <= 2560.5 && r[1] + r[3] <= 1600.5)
        );

        let big = tmp.path().join("big");
        std::fs::create_dir(&big).unwrap();
        let mut s = signed_in(&big, Section::Profile);
        s.settings.zoom = 300;
        let mut rt = runtime(s);
        rt.settle_all();
        // The bottom of the profile page: off screen until the window scrolls.
        let shown = |rt: &Runtime<State>| {
            let r = rt.presented("show-shortcuts").unwrap().0;
            r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= 427.0 && r[1] + r[3] <= 267.0
        };
        assert!(!shown(&rt));
        // Inner viewports scroll first, as in a browser; a few turns of the wheel get there.
        for turn in 0..6 {
            let (dx, dy) = if turn % 2 == 0 {
                (0.0, -2000.0)
            } else {
                (-2000.0, 0.0)
            };
            rt.wheel_xy(380.0, 150.0, dx, dy);
            for i in 0..8 {
                rt.frame(f64::from(turn + 1) + f64::from(i) / 120.0);
            }
        }
        rt.settle_all();
        assert!(
            shown(&rt),
            "scrolled into view: {:?}",
            rt.presented("show-shortcuts")
        );
        click(&mut rt, "show-shortcuts", 6.0);
        assert_eq!(read(&mut rt, |s| s.overlay), Some(keymap::Overlay::Help));
    }

    #[test]
    fn login_keys() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(fresh_state(tmp.path()));
        press(&mut rt, "i");
        for c in "admin".chars() {
            press(&mut rt, &c.to_string());
        }
        assert_eq!(read(&mut rt, |s| s.username.text.clone()), "admin");
    }
    /// Signed in on a copy of the fixture, on the attendance of `date`.
    fn attendance_state(dir: &std::path::Path, date: &str) -> State {
        let mut s = agencies_state(dir);
        s.go(Section::Attendance);
        s.show_day(date.parse().unwrap());
        s
    }

    fn status_of(s: &State, employee_id: i64) -> Option<AttendanceStatus> {
        let r = s
            .attendance
            .list
            .iter()
            .find(|r| r.employee_id == employee_id);
        r.and_then(|r| r.record.as_ref()).map(|r| r.status)
    }

    #[test]
    fn attendance_day_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let s = attendance_state(tmp.path(), "2026-11-11");
        assert_eq!(s.attendance.list.len(), 19);
        assert_snapshot("attendance", s);
    }

    #[test]
    fn unmarked_weekly_off_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let s = attendance_state(tmp.path(), "2026-12-13");
        assert!(s.attendance.list.iter().all(|r| r.record.is_none()));
        assert_snapshot("attendance_weekly_off", s);
    }

    #[test]
    fn attendance_history_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = attendance_state(tmp.path(), "2026-11-11");
        s.show_history(24);
        assert_eq!(s.attendance.changes.len(), 7);
        assert_snapshot("attendance_history", s);
    }

    #[test]
    fn date_picker_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = attendance_state(tmp.path(), "2026-11-11");
        s.attendance.calendar = widgets::DatePicker {
            open: true,
            month: (2026, 11),
        };
        assert_snapshot("attendance_date_picker", s);
    }

    /// The day bar (#100): the date button reads Today on today and the date on any other day,
    /// with a calendar glyph before it. No Today button; Copy previous day sits at the right
    /// end. Mocha and Latte.
    #[test]
    fn day_bar_snapshots() {
        let tmp = tempfile::tempdir().unwrap();
        for theme in [worksy_core::Theme::Mocha, worksy_core::Theme::Latte] {
            for (date, want) in [("2026-11-11", "Today"), ("2026-11-10", "Tue 10 Nov 2026")] {
                let dir = tmp.path().join(format!("{theme:?}-{date}"));
                std::fs::create_dir(&dir).unwrap();
                let mut s = attendance_state(&dir, date);
                s.db().set_today(Some("2026-11-11".parse().unwrap()));
                s.settings.theme = theme;
                let which = if want == "Today" { "today" } else { "date" };
                let name = format!("attendance_day_bar_{which}_{theme:?}").to_lowercase();
                let rt = assert_snapshot_at(&name, s, ui::WINDOW);
                assert_eq!(element(&rt, "picker-label").text.as_deref(), Some(want));
                assert_eq!(
                    element(&rt, "calendar-glyph").text.as_deref(),
                    Some(widgets::CALENDAR_GLYPH)
                );
                assert!(rt.find("today").is_none(), "no Today button");
                let (bar, copy) = (element(&rt, "day-bar").rect, element(&rt, "copy-day").rect);
                assert!(
                    (copy[0] + copy[2] - (bar[0] + bar[2])).abs() < 1.0,
                    "{name}: Copy {copy:?} not at the right of {bar:?}"
                );
            }
        }
    }

    /// The day bar by keyboard (#100): on today the date button reads Today; `L` steps to the
    /// next day and it reads the date; `t` brings back Today. The chevrons step days, and a
    /// click on the date button still opens the date picker.
    #[test]
    fn day_bar_label_follows_the_day() {
        let tmp = tempfile::tempdir().unwrap();
        let s = attendance_state(tmp.path(), "2026-11-11");
        s.db().set_today(Some("2026-11-11".parse().unwrap()));
        let mut rt = runtime(s);
        rt.settle_all();
        rt.frame(0.0);
        let label = |rt: &Runtime<State>| element(rt, "picker-label").text;
        assert_eq!(label(&rt).as_deref(), Some("Today"));
        press(&mut rt, "L");
        assert_eq!(label(&rt).as_deref(), Some("Thu 12 Nov 2026"));
        press(&mut rt, "t");
        assert_eq!(label(&rt).as_deref(), Some("Today"));
        click(&mut rt, "prev-day", 0.2);
        assert_eq!(label(&rt).as_deref(), Some("Tue 10 Nov 2026"));
        click(&mut rt, "next-day", 0.3);
        assert_eq!(label(&rt).as_deref(), Some("Today"));
        click(&mut rt, "attendance-date-button", 0.4);
        assert!(read(&mut rt, |s| s.attendance.calendar.open));
    }

    /// The day bar's layout (#100) at 100% and 200% zoom and on a 640 pt wide window: Copy
    /// previous day stays at the bar's right end, and its controls don't overlap.
    #[test]
    fn day_bar_keeps_copy_at_the_right() {
        let tmp = tempfile::tempdir().unwrap();
        for (zoom, size) in [
            (100u16, ui::WINDOW),
            (200, ui::WINDOW),
            (100, (640.0, 800.0)),
        ] {
            let dir = tmp.path().join(format!("{zoom}-{}", size.0));
            std::fs::create_dir(&dir).unwrap();
            let mut s = attendance_state(&dir, "2026-11-10");
            s.settings.zoom = zoom;
            let mut rt = runtime_at(s, size);
            rt.settle_all();
            rt.frame(0.0);
            let case = format!("{zoom}% {}", size.0);
            let r = |key: &str| element(&rt, key).rect;
            let (bar, copy) = (r("day-bar"), r("copy-day"));
            assert!(
                (copy[0] + copy[2] - (bar[0] + bar[2])).abs() < 1.0,
                "{case}: Copy {copy:?} not at the right of {bar:?}"
            );
            let keys = ["prev-day", "attendance-date-button", "next-day", "copy-day"];
            for w in keys.windows(2) {
                let (a, b) = (r(w[0]), r(w[1]));
                let same_line = (a[1] - b[1]).abs() < 1.0;
                assert!(
                    !same_line || a[0] + a[2] <= b[0] + 0.5,
                    "{case}: {} {a:?} overlaps {} {b:?}",
                    w[0],
                    w[1]
                );
            }
        }
    }

    #[test]
    fn date_picker_pages_months_and_picks_a_day() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(attendance_state(tmp.path(), "2026-11-11"));
        click(&mut rt, "attendance-date-button", 0.1);
        assert!(read(&mut rt, |s| s.attendance.calendar.open));
        // #135: the paging buttons are vector icons, never ‹ › font glyphs.
        let els = rt.elements();
        for key in ["prev-month", "next-month"] {
            assert!(
                els.iter().any(|e| e.path.ends_with(&format!("{key}/icon"))),
                "{key} has no icon"
            );
        }
        assert!(
            !els.iter()
                .any(|e| matches!(e.text.as_deref(), Some("‹" | "›"))),
            "chevron font glyphs"
        );
        click(&mut rt, "next-month", 0.2);
        click(&mut rt, "next-month", 0.3);
        assert_eq!(read(&mut rt, |s| s.attendance.calendar.month), (2027, 1));
        click(&mut rt, "day-26", 0.4);
        rt.update(|s, _| {
            assert!(!s.attendance.calendar.open);
            assert_eq!(s.attendance.date.to_string(), "2027-01-26");
            assert_eq!(
                s.attendance.default,
                DayKind::Working,
                "no 2027 holidays yet"
            );
        });
        // D opens it from the keyboard; list keys are off while it is open; Esc closes it.
        press(&mut rt, "D");
        assert!(read(&mut rt, |s| s.attendance.calendar.open));
        press(&mut rt, "j");
        assert_eq!(read(&mut rt, |s| s.attendance.cursor.row), 0);
        press(&mut rt, "Esc");
        assert!(read(&mut rt, |s| !s.attendance.calendar.open));
    }

    /// #74: p on an unmarked row shows Type = Office in the day view; o moves it to Client
    /// site; in the edit form, choosing Present pre-selects Office.
    #[test]
    fn quick_mark_present_shows_type_office() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(attendance_state(tmp.path(), "2026-12-03"));
        let id = read(&mut rt, |s| s.attendance.list[0].employee_id);
        assert_eq!(read(&mut rt, |s| status_of(s, id)), None, "unmarked");
        let row_texts = |rt: &mut Runtime<State>| -> Vec<String> {
            let row = format!("/rows/att-{id}/");
            rt.elements()
                .iter()
                .filter(|e| e.path.contains(&row))
                .filter_map(|e| e.text.clone())
                .collect()
        };
        press(&mut rt, "p");
        let texts = row_texts(&mut rt);
        assert!(texts.iter().any(|t| t == "Office"), "{texts:?}");
        press(&mut rt, "o");
        let texts = row_texts(&mut rt);
        assert!(texts.iter().any(|t| t == "Client site"), "{texts:?}");

        // The form shows On site with Client site; choosing Present pre-selects Office.
        press(&mut rt, "e");
        press(&mut rt, "Esc");
        assert_eq!(
            read(&mut rt, |s| s.attendance.kind),
            Some(AttendanceType::ClientSite)
        );
        click(&mut rt, "attendance-status-trigger", 0.1);
        rt.settle_all();
        click(
            &mut rt,
            "attendance-status-scroll-area/scroll/rows/option0",
            0.2,
        );
        rt.update(|s, _| {
            assert_eq!(s.attendance.status, AttendanceStatus::Present);
            assert_eq!(s.attendance.kind, Some(AttendanceType::Office));
        });
    }

    /// The day view driven by the keyboard: move days, quick-mark, edit, history, delete.
    #[test]
    fn attendance_keys_mark_edit_history_delete_and_move_days() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(attendance_state(tmp.path(), "2026-12-03"));
        let date = |rt: &mut Runtime<State>| read(rt, |s| s.attendance.date.to_string());

        press(&mut rt, "L");
        assert_eq!(date(&mut rt), "2026-12-04");
        press(&mut rt, "→");
        press(&mut rt, "H");
        press(&mut rt, "←");
        assert_eq!(date(&mut rt), "2026-12-03");

        // Quick marks on the selected (second) row.
        press(&mut rt, "j");
        let id = read(&mut rt, |s| s.attendance.list[1].employee_id);
        press(&mut rt, "p");
        assert_eq!(
            read(&mut rt, |s| status_of(s, id)),
            Some(AttendanceStatus::Present)
        );
        press(&mut rt, "o");
        assert_eq!(
            read(&mut rt, |s| status_of(s, id)),
            Some(AttendanceStatus::OnSite)
        );
        press(&mut rt, "w");
        press(&mut rt, "h");
        assert_eq!(
            read(&mut rt, |s| status_of(s, id)),
            Some(AttendanceStatus::HalfDay)
        );
        press(&mut rt, "a");
        assert_eq!(
            read(&mut rt, |s| status_of(s, id)),
            Some(AttendanceStatus::Absent)
        );

        // e opens the form in insert mode on the remarks; letters type, Enter saves.
        press(&mut rt, "e");
        assert_eq!(read(&mut rt, |s| s.attendance.form), Some(id));
        for c in "late".chars() {
            press(&mut rt, &c.to_string());
        }
        rt.update(|s, _| {
            assert_eq!(
                status_of(s, id),
                Some(AttendanceStatus::Absent),
                "a typed, not marked"
            );
            s.attendance.kind = Some(AttendanceType::FieldWork);
        });
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert_eq!(s.attendance.form, None, "saved");
            let r = s.attendance.list[1].record.as_ref().unwrap();
            assert_eq!(r.remarks.as_deref(), Some("late"));
            assert_eq!(r.attendance_type, Some(AttendanceType::FieldWork));
        });
        press(&mut rt, "Esc");

        // v shows the history: one MARKED, five UPDATED.
        press(&mut rt, "v");
        rt.update(|s, _| {
            assert_eq!(s.attendance.history, Some(id));
            let actions: Vec<_> = s.attendance.changes.iter().map(|h| h.action).collect();
            use worksy_core::models::HistoryAction::*;
            assert_eq!(
                actions,
                [Marked, Updated, Updated, Updated, Updated, Updated]
            );
        });
        assert!(rt.find("history-panel-dialog").is_some());
        // j moves in the history, Esc goes back to the row.
        press(&mut rt, "j");
        assert_eq!(read(&mut rt, |s| s.attendance.history_cursor.row), 1);
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.attendance.history), None);

        // dd asks first; y deletes; the history keeps the deletion.
        press(&mut rt, "d");
        press(&mut rt, "d");
        let asked = read(&mut rt, |s| s.confirm.as_ref().map(|c| c.action.clone()));
        assert!(
            matches!(asked, Some(ui::Action::DeleteAttendance(..))),
            "{asked:?}"
        );
        press(&mut rt, "y");
        assert_eq!(read(&mut rt, |s| status_of(s, id)), None);
        press(&mut rt, "v");
        assert_eq!(read(&mut rt, |s| s.attendance.changes.len()), 7);
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.attendance.history), None);

        // `/` searches; t goes to today.
        press(&mut rt, "/");
        for c in "employee 2".chars() {
            press(&mut rt, &c.to_string());
        }
        assert_eq!(read(&mut rt, |s| s.attendance.list.len()), 3, "22, 23, 24");
        press(&mut rt, "Esc");
        press(&mut rt, "t");
        assert_eq!(date(&mut rt), worksy_core::today().to_string());
    }

    /// Mon 30 Nov with its marks cleared, today pinned after it: it copies from Fri 27 Nov
    /// (#72). Employee 5 keeps an Absent mark on the Monday.
    fn copy_state(dir: &std::path::Path) -> State {
        let mut s = attendance_state(dir, "2026-11-30");
        let db = s.db();
        db.set_today(Some("2026-12-03".parse().unwrap()));
        db.conn()
            .execute(
                "DELETE FROM attendance_records WHERE date = '2026-11-30'",
                [],
            )
            .unwrap();
        let m = worksy_core::Mark {
            employee_id: 5,
            status: AttendanceStatus::Absent,
            attendance_type: None,
            remarks: None,
        };
        db.mark_attendance("2026-11-30".parse().unwrap(), &[m], "admin")
            .unwrap();
        s.show_day("2026-11-30".parse().unwrap());
        s
    }

    #[test]
    fn copy_day_preview_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = copy_state(tmp.path());
        s.open_copy_day();
        let c = s.attendance.copy.as_ref().expect("the preview opens");
        assert_eq!(c.preview.source.to_string(), "2026-11-27");
        assert_eq!(c.preview.rows.len(), 19);
        assert!(
            c.preview
                .rows
                .iter()
                .any(|r| r.skip == Some(worksy_core::CopySkip::AlreadyMarked)),
            "employee 5 is listed greyed out"
        );
        assert_snapshot("attendance_copy_day", s);
    }

    /// #134: a modal's table keeps its own viewport key (`{table}/{key}/viewport`), so its flex
    /// columns size to the modal and not to the page's table behind it.
    #[test]
    fn modal_tables_have_their_own_viewport_key() {
        let viewport = |s: State, table: &str| {
            let mut rt = runtime_at(s, ui::WINDOW);
            rt.settle_all();
            rt.frame(0.0);
            let paths: Vec<String> = rt
                .elements()
                .into_iter()
                .map(|e| e.path)
                .filter(|p| p.contains(&format!("/{table}/")) && p.ends_with("/viewport"))
                .collect();
            assert!(!paths.is_empty(), "{table}: no viewport");
            paths
        };
        let tmp = tempfile::tempdir().unwrap();
        let mut s = copy_state(tmp.path());
        s.open_copy_day();
        for p in viewport(s, "copy-table") {
            assert!(p.ends_with("/copy-table/attendance-copy/viewport"), "{p}");
        }
        let tmp = tempfile::tempdir().unwrap();
        let mut s = holiday_state(tmp.path());
        s.show_holidays(2027);
        s.open_copy_holidays();
        for p in viewport(s, "copy-holiday-table") {
            assert!(
                p.ends_with("/copy-holiday-table/holidays-copy/viewport"),
                "{p}"
            );
        }
        let tmp = tempfile::tempdir().unwrap();
        let mut s = copy_state(tmp.path());
        s.show_history(5);
        for p in viewport(s, "history-table") {
            assert!(
                p.ends_with("/history-table/attendance-history/viewport"),
                "{p}"
            );
        }
    }

    /// #72: Shift+Y previews, j moves, x unticks, y copies; the toast says how many, and the
    /// marks show in the day view with their history rows.
    #[test]
    fn copy_day_by_keyboard() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(copy_state(tmp.path()));
        assert!(rt.find("copy-day").is_some(), "the day bar has the button");
        press(&mut rt, "Y");
        let (ticked, second) = read(&mut rt, |s| {
            let c = s.attendance.copy.as_ref().expect("Y opens the preview");
            (
                c.ticked.iter().filter(|&&t| t).count(),
                c.preview.rows[1].clone(),
            )
        });
        assert!(rt.find("copy-day-dialog").is_some());
        assert!(second.ticked(), "{second:?}");
        press(&mut rt, "j");
        press(&mut rt, "x");
        rt.update(|s, _| {
            let c = s.attendance.copy.as_ref().unwrap();
            assert_eq!(c.cursor.row, 1);
            assert!(!c.ticked[1], "x unticks the selected row");
        });
        press(&mut rt, "y");
        assert!(read(&mut rt, |s| s.attendance.copy.is_none()));
        assert_eq!(
            toast_text(&mut rt).as_deref(),
            Some(format!("Copied {} marks from Fri 27 Nov", ticked - 1).as_str())
        );
        rt.update(|s, _| {
            assert_eq!(
                status_of(s, second.employee_id),
                None,
                "unticked, not copied"
            );
            assert_eq!(status_of(s, 5), Some(AttendanceStatus::Absent), "kept");
            let copied: Vec<_> = s
                .attendance
                .list
                .iter()
                .filter(|r| r.employee_id != 5 && r.record.is_some())
                .collect();
            assert_eq!(copied.len(), ticked - 1);
            for r in copied {
                let h = s
                    .db()
                    .attendance_history(r.employee_id, s.attendance.date)
                    .unwrap();
                let last = h.last().unwrap();
                assert_eq!(last.action, worksy_core::models::HistoryAction::Marked);
                assert_eq!(last.changed_by.as_deref(), Some("admin"));
            }
        });
        // The marks show in the day view's rows.
        let id = read(&mut rt, |s| {
            s.attendance
                .list
                .iter()
                .find(|r| r.employee_id != 5 && r.record.is_some())
                .unwrap()
                .employee_id
        });
        let row = format!("/rows/att-{id}/");
        let texts: Vec<String> = rt
            .elements()
            .iter()
            .filter(|e| e.path.contains(&row))
            .filter_map(|e| e.text.clone())
            .collect();
        assert!(
            texts.iter().any(|t| t == "Present" || t == "On site"),
            "{texts:?}"
        );

        // Esc cancels; a weekly off can't take a copy.
        press(&mut rt, "Y");
        press(&mut rt, "Esc");
        assert!(read(&mut rt, |s| s.attendance.copy.is_none()));
        press(&mut rt, "H");
        assert_eq!(
            read(&mut rt, |s| s.attendance.date.to_string()),
            "2026-11-29"
        );
        press(&mut rt, "Y");
        assert!(read(&mut rt, |s| s.attendance.copy.is_none()));
        assert_eq!(toast_text(&mut rt).as_deref(), Some("Not on a weekly off"));
    }

    /// #72: the agency filter limits the day view and the copy; a tick per agency's rows.
    #[test]
    fn copy_day_follows_the_agency_filter() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(copy_state(tmp.path()));
        rt.update(|s, _| s.filter_attendance(Some(3)));
        assert_eq!(read(&mut rt, |s| s.attendance.list.len()), 2);
        press(&mut rt, "Y");
        assert_eq!(
            read(&mut rt, |s| s
                .attendance
                .copy
                .as_ref()
                .unwrap()
                .preview
                .rows
                .len()),
            2
        );
        // a ticks all, y copies both.
        press(&mut rt, "a");
        press(&mut rt, "y");
        assert_eq!(
            toast_text(&mut rt).as_deref(),
            Some("Copied 2 marks from Fri 27 Nov")
        );
        rt.update(|s, _| s.filter_attendance(None));
        let marked = read(&mut rt, |s| {
            s.attendance
                .list
                .iter()
                .filter(|r| r.record.is_some())
                .count()
        });
        assert_eq!(marked, 3, "agency 3's two, and employee 5");
    }

    /// #136: when employees come from different source dates, the preview lists each employee's
    /// source date, uses a neutral heading/note, and toasts accurately.
    #[test]
    fn copy_day_mixed_source_dates_show_in_preview_and_toast() {
        let tmp = tempfile::tempdir().unwrap();
        let s = copy_state(tmp.path());
        let db = s.db();
        db.mark_attendance(
            "2026-11-26".parse().unwrap(),
            &[worksy_core::Mark {
                employee_id: 22,
                status: AttendanceStatus::OnSite,
                attendance_type: None,
                remarks: Some("early".into()),
            }],
            "admin",
        )
        .unwrap();
        db.mark_attendance(
            "2026-11-27".parse().unwrap(),
            &[worksy_core::Mark {
                employee_id: 22,
                status: AttendanceStatus::WeeklyOff,
                attendance_type: None,
                remarks: None,
            }],
            "admin",
        )
        .unwrap();

        let mut rt = runtime(s);
        rt.update(|s, _| s.filter_attendance(Some(3)));
        press(&mut rt, "Y");

        let title = rt
            .elements()
            .iter()
            .find(|e| e.path.ends_with("/copy-day-dialog/header/modal-title"))
            .and_then(|e| e.text.clone());
        assert_eq!(
            title.as_deref(),
            Some("Copy previous working day to Mon 30 Nov")
        );
        let note = rt
            .elements()
            .iter()
            .find(|e| e.path.ends_with("/modal-note"))
            .and_then(|e| e.text.clone())
            .unwrap_or_default();
        assert!(
            note.contains("across multiple source dates (see Source)"),
            "{note}"
        );

        let cell_text = |rt: &mut Runtime<State>, emp_id: i64| -> Vec<String> {
            let prefix = format!("/rows/copy-{emp_id}/source/");
            rt.elements()
                .iter()
                .filter(|e| e.path.contains(&prefix))
                .filter_map(|e| e.text.clone())
                .collect()
        };
        assert_eq!(cell_text(&mut rt, 22), vec!["Thu 26 Nov"]);
        assert_eq!(cell_text(&mut rt, 23), vec!["Fri 27 Nov"]);

        // Copy both: toast says previous working days.
        press(&mut rt, "y");
        assert_eq!(
            toast_text(&mut rt).as_deref(),
            Some("Copied 2 marks from previous working days")
        );
        rt.update(|s, _| {
            assert_eq!(status_of(s, 22), Some(AttendanceStatus::OnSite));
            assert_eq!(status_of(s, 23), Some(AttendanceStatus::Present));
        });

        // Clear Mon 30 for agency 3, copy only employee 22 -> toast names Thu 26 Nov.
        rt.update(|s, _| {
            s.db()
                .conn()
                .execute(
                    "DELETE FROM attendance_records WHERE date = '2026-11-30' AND employee_id IN (22, 23)",
                    [],
                )
                .unwrap();
            s.show_day("2026-11-30".parse().unwrap());
        });
        press(&mut rt, "Y");
        press(&mut rt, "j");
        press(&mut rt, "x");
        press(&mut rt, "y");
        assert_eq!(
            toast_text(&mut rt).as_deref(),
            Some("Copied 1 mark from Thu 26 Nov")
        );

        // Give employee 23 WeeklyOff on Fri 27 too -> all filtered rows share Thu 26 Nov.
        rt.update(|s, _| {
            let db = s.db();
            db.mark_attendance(
                "2026-11-27".parse().unwrap(),
                &[worksy_core::Mark {
                    employee_id: 23,
                    status: AttendanceStatus::WeeklyOff,
                    attendance_type: None,
                    remarks: None,
                }],
                "admin",
            )
            .unwrap();
            db.conn()
                .execute(
                    "DELETE FROM attendance_records WHERE date = '2026-11-30' AND employee_id IN (22, 23)",
                    [],
                )
                .unwrap();
            s.show_day("2026-11-30".parse().unwrap());
        });
        press(&mut rt, "Y");
        let shared_title = rt
            .elements()
            .iter()
            .find(|e| e.path.ends_with("/copy-day-dialog/header/modal-title"))
            .and_then(|e| e.text.clone());
        assert_eq!(
            shared_title.as_deref(),
            Some("Copy Thu 26 Nov to Mon 30 Nov")
        );
        press(&mut rt, "y");
        assert_eq!(
            toast_text(&mut rt).as_deref(),
            Some("Copied 2 marks from Thu 26 Nov")
        );
    }

    /// The record of `employee_id` on the shown day: (status, loss of pay).
    fn lop_of(s: &State, employee_id: i64) -> Option<(AttendanceStatus, f64)> {
        let r = s
            .attendance
            .list
            .iter()
            .find(|r| r.employee_id == employee_id);
        r.and_then(|r| r.record.as_ref())
            .map(|r| (r.status, r.loss_of_pay))
    }

    /// Spends employee 24's balance with a manual deduction before 2026-11-11.
    fn drain_balance(s: &State) {
        s.db()
            .conn()
            .execute(
                "INSERT INTO leave_transactions (employee_id, type, amount, date, year) \
                 VALUES (24, 'DEDUCTION', -100, '2026-11-02', 2026)",
                [],
            )
            .unwrap();
    }

    /// Quick keys switch paid leave, HDPL and half day; the ledger and loss of pay follow.
    #[test]
    fn paid_leave_quick_keys_reconcile() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(attendance_state(tmp.path(), "2026-11-11"));
        rt.update(|s, _| {
            s.attendance.cursor.row = s
                .attendance
                .list
                .iter()
                .position(|r| r.employee_id == 24)
                .unwrap();
        });
        let balance = |rt: &mut Runtime<State>| {
            read(rt, |s| {
                s.db()
                    .paid_leave_balance(24, "2026-11-11".parse().unwrap())
                    .unwrap()
                    .unwrap()
                    .balance
            })
        };
        let start = balance(&mut rt);
        press(&mut rt, "P");
        assert_eq!(
            read(&mut rt, |s| lop_of(s, 24)),
            Some((AttendanceStatus::HalfDayPl, 0.0))
        );
        assert_eq!(
            balance(&mut rt),
            start + 0.5,
            "PL -> HDPL refunds half a day"
        );
        press(&mut rt, "h");
        assert_eq!(
            read(&mut rt, |s| lop_of(s, 24)),
            Some((AttendanceStatus::HalfDay, 0.5))
        );
        assert_eq!(balance(&mut rt), start + 1.0);
        press(&mut rt, "l");
        assert_eq!(
            read(&mut rt, |s| lop_of(s, 24)),
            Some((AttendanceStatus::PaidLeave, 0.0))
        );
        assert_eq!(balance(&mut rt), start);

        // With no balance left, paid leave is saved as loss of pay, not refused.
        rt.update(|s, _| drain_balance(s));
        press(&mut rt, "h");
        press(&mut rt, "l");
        rt.update(|s, _| {
            assert_eq!(lop_of(s, 24), Some((AttendanceStatus::PaidLeave, 1.0)));
            assert!(s.toast.is_none(), "{:?}", s.toast.as_ref().map(|t| &t.text));
        });
        press(&mut rt, "e");
        rt.update(|s, _| {
            assert_eq!(s.attendance.form, Some(24));
            assert!(s.attendance.balance.unwrap().balance < 0.0);
        });
    }

    /// Paid leave past the balance shows its loss of pay; HDPL has its own code and colour.
    #[test]
    fn attendance_paid_leave_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = attendance_state(tmp.path(), "2026-11-11");
        let by_day = |status| worksy_core::Mark {
            employee_id: 23,
            status,
            attendance_type: None,
            remarks: None,
        };
        s.db()
            .mark_attendance(
                "2026-11-11".parse().unwrap(),
                &[by_day(AttendanceStatus::HalfDayPl)],
                "admin",
            )
            .unwrap();
        drain_balance(&s);
        s.db()
            .mark_attendance(
                "2026-11-11".parse().unwrap(),
                &[worksy_core::Mark {
                    employee_id: 24,
                    ..by_day(AttendanceStatus::PaidLeave)
                }],
                "admin",
            )
            .unwrap();
        s.show_day("2026-11-11".parse().unwrap());
        assert_eq!(
            lop_of(&s, 23).map(|(st, _)| st),
            Some(AttendanceStatus::HalfDayPl)
        );
        s.open_attendance_form(24);
        assert_snapshot("attendance_paid_leave", s);
    }

    /// Holding Shift+L: each repeat reloads one day, quickly.
    #[test]
    fn held_shift_l_keeps_up() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(attendance_state(tmp.path(), "2026-01-01"));
        let start = std::time::Instant::now();
        for _ in 0..60 {
            press(&mut rt, "L");
        }
        let per_key = start.elapsed() / 60;
        assert_eq!(
            read(&mut rt, |s| s.attendance.date.to_string()),
            "2026-03-02"
        );
        eprintln!("Shift+L: {per_key:?} per key");
        assert!(
            per_key < std::time::Duration::from_millis(250),
            "{per_key:?} per key"
        );
    }

    /// Signed in on a copy of the fixture, today pinned to 2026-12-02, on the 2026 leave.
    fn leave_state(dir: &std::path::Path) -> State {
        let mut s = agencies_state(dir);
        s.db().set_today(Some("2026-12-02".parse().unwrap()));
        s.leave.year = 2026;
        s.go(Section::Leave);
        s
    }

    /// An opening-balance workbook: two good rows, one already imported, one unknown name.
    fn opening_xlsx(dir: &std::path::Path) -> PathBuf {
        let mut wb = rust_xlsxwriter::Workbook::new();
        let sheet = wb.add_worksheet().set_name("Balances").unwrap();
        let rows = [
            ("Employee 3", 4.25),
            ("Employee 4", 0.0),
            ("Employee 8", 2.0),
            ("Nobody", 1.0),
        ];
        sheet.write_string(0, 0, "Full Name").unwrap();
        sheet.write_string(0, 1, "Leave Balance (Days)").unwrap();
        for (r, (name, days)) in (1u32..).zip(rows) {
            sheet.write_string(r, 0, name).unwrap();
            sheet.write_number(r, 1, days).unwrap();
        }
        let path = dir.join("balances.xlsx");
        wb.save(&path).unwrap();
        path
    }

    #[test]
    fn opening_balance_preview_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let file = opening_xlsx(tmp.path());
        let mut s = leave_state(&tmp.path().join("data"));
        let before = balance_of(&s, 3);
        s.preview_opening_import(Ok(Some(file)));
        let p = s.leave.opening.as_ref().unwrap().preview.as_ref().unwrap();
        assert_eq!((p.valid_rows(), p.error_count()), (2, 2));
        s.load_leave();
        assert_eq!(balance_of(&s, 3), before, "a preview saves nothing");
        assert_snapshot("opening_balance_preview", s);
    }

    #[test]
    fn opening_balance_import_by_keyboard() {
        let tmp = tempfile::tempdir().unwrap();
        let file = opening_xlsx(tmp.path());
        let mut rt = runtime(leave_state(&tmp.path().join("data")));

        // T saves the template through the save dialog.
        press(&mut rt, "T");
        assert_eq!(
            rt.file_dialog()
                .map(|(kind, o)| (kind, o.file_name.clone())),
            Some((
                FileDialogKind::Save,
                Some("worksy-opening-balance-template.xlsx".into())
            ))
        );
        let template = tmp.path().join("template.xlsx");
        rt.resolve_file_dialog(Some(template.clone())).unwrap();
        rt.frame(0.1);
        let want = read(&mut rt, |s| s.db().opening_balance_template().unwrap());
        assert_eq!(std::fs::read(&template).unwrap(), want);

        // O previews; j/G move; Esc cancels and nothing is written.
        let opening =
            |rt: &mut Runtime<State>| read(rt, |s| s.leave.opening.as_ref().map(|i| i.cursor.row));
        press(&mut rt, "O");
        assert_eq!(
            rt.file_dialog().map(|(kind, _)| kind),
            Some(FileDialogKind::Open)
        );
        rt.resolve_file_dialog(Some(file.clone())).unwrap();
        rt.frame(0.1);
        press(&mut rt, "j");
        assert_eq!(opening(&mut rt), Some(1));
        press(&mut rt, "G");
        assert_eq!(opening(&mut rt), Some(3));
        press(&mut rt, "Esc");
        assert_eq!(opening(&mut rt), None);

        // A date in the future is refused in the dialog; Enter previews again.
        press(&mut rt, "O");
        rt.resolve_file_dialog(Some(file)).unwrap();
        rt.frame(0.2);
        rt.update(|s, tx| {
            s.leave.opening.as_mut().unwrap().as_of = TextEdit::new("2026-12-09");
            tx.focus("opening-as-of", true);
        });
        rt.frame(0.3);
        press(&mut rt, "y");
        assert_eq!(
            read(&mut rt, |s| s
                .leave
                .opening
                .as_ref()
                .unwrap()
                .as_of
                .text
                .clone()),
            "2026-12-09y",
            "y types while the field has focus"
        );
        press(&mut rt, "Enter");
        assert_eq!(
            read(&mut rt, |s| s.leave.opening.as_ref().unwrap().error.clone()),
            Some("Choose a valid balance date in YYYY-MM-DD format.".into())
        );
        rt.update(|s, tx| {
            s.leave.opening.as_mut().unwrap().as_of = TextEdit::new("2026-11-30");
            tx.focus("opening-as-of", true);
        });
        rt.frame(0.4);
        press(&mut rt, "Enter");
        assert_eq!(
            read(&mut rt, |s| s
                .leave
                .opening
                .as_ref()
                .unwrap()
                .preview
                .as_ref()
                .map(|p| p.as_of.to_string())),
            Some("2026-11-30".into())
        );
        press(&mut rt, "Esc");
        assert!(
            read(&mut rt, |s| s.leave.opening.is_some()),
            "the first Esc leaves the field"
        );

        // y imports the OK rows as of the previewed date; y again closes.
        press(&mut rt, "y");
        rt.update(|s, _| {
            let imp = s.leave.opening.as_ref().expect("the result shows");
            assert!(imp.done);
            assert_eq!(
                s.toast.as_ref().map(|t| t.text.as_str()),
                Some("Imported 2 opening balance(s) as of 2026-11-30")
            );
            let on = |id| {
                s.db()
                    .paid_leave_balance(id, "2026-11-30".parse().unwrap())
                    .unwrap()
                    .unwrap()
                    .balance
            };
            assert_eq!((on(3), on(4)), (4.25, 0.0));
        });
        assert!(rt.find("form-save").is_none(), "nothing left to import");
        press(&mut rt, "y");
        assert_eq!(opening(&mut rt), None, "y closes it");
    }

    fn balance_of(s: &State, id: i64) -> f64 {
        s.leave
            .list
            .iter()
            .find(|b| b.employee_id == id)
            .unwrap()
            .available
    }

    #[test]
    fn leave_balances_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let s = leave_state(tmp.path());
        assert_eq!(s.leave.list.len(), 19);
        assert_snapshot("leave", s);
    }

    #[test]
    fn leave_ledger_and_form_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = leave_state(tmp.path());
        s.open_ledger(24);
        s.open_leave_form(24);
        s.leave.date = TextEdit::new("2026-12-02");
        assert!(!s.leave.rows.is_empty());
        assert_snapshot("leave_ledger", s);
    }

    /// Lapsed leave (#24) shows in the year balance and as "Lapsed" rows in the ledger.
    #[test]
    fn leave_page_shows_lapses() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = leave_state(tmp.path());
        let before = balance_of(&s, 24);
        // Employee 24's agency stops carrying leave between months (from the start).
        s.db()
            .conn()
            .execute(
                "UPDATE agency_leave_policies SET month_carry_forward = 0, carry_forward = 0 \
                 WHERE active = 1 AND agency_id = (SELECT agency_id FROM employees WHERE id = 24)",
                [],
            )
            .unwrap();
        s.open_ledger(24);
        let b = s.leave.list.iter().find(|b| b.employee_id == 24).unwrap();
        assert!(b.lapsed > 0.0, "{b:?}");
        assert!(b.available < before);
        assert!(
            s.leave
                .rows
                .iter()
                .any(|t| t.kind == worksy_core::models::LeaveTransactionType::Lapse)
        );
        let mut rt = runtime(s);
        rt.settle_all();
        let lapsed_rows = rt
            .elements()
            .iter()
            .filter(|e| e.text.as_deref() == Some("Lapsed"))
            .count();
        assert!(
            lapsed_rows >= 2,
            "the column header and at least one ledger row"
        );
    }

    /// Search, open a ledger, credit by keyboard, move years, initialize, filter, close.
    #[test]
    fn leave_keys_search_ledger_credit_years() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(leave_state(tmp.path()));
        let before = read(&mut rt, |s| balance_of(s, 24));

        // The ledger opens over the list, which keeps its place and its full height.
        press(&mut rt, "G");
        rt.settle_all();
        let table = rt.presented("leave-table").unwrap().0;
        press(&mut rt, "e");
        rt.settle_all();
        let ledger = rt
            .presented("ledger-panel-dialog")
            .expect("the ledger shows")
            .0;
        assert!(
            ledger[1] >= 0.0 && ledger[1] + ledger[3] <= 800.5,
            "{ledger:?}"
        );
        assert_eq!(rt.presented("leave-table").unwrap().0, table);
        // j moves in the ledger, not the list; Esc goes back to the row.
        let row = read(&mut rt, |s| s.leave.cursor.row);
        press(&mut rt, "j");
        assert_eq!(read(&mut rt, |s| s.leave.cursor.row), row);
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.leave.ledger), None);
        assert_eq!(read(&mut rt, |s| s.leave.cursor.row), row);

        press(&mut rt, "/");
        for c in "Employee 24".chars() {
            press(&mut rt, &c.to_string());
        }
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.leave.list.len()), 1, "/ searches");
        press(&mut rt, "e");
        assert_eq!(read(&mut rt, |s| s.leave.ledger), Some(24));
        press(&mut rt, "Esc");

        // n opens the form in insert mode on the amount.
        press(&mut rt, "n");
        press(&mut rt, "2");
        rt.update(|s, _| {
            assert_eq!(s.leave.form, Some((24, leave::Entry::Credit)));
            assert_eq!(s.leave.amount.text, "2");
            s.leave.date = TextEdit::new("2026-12-01");
        });
        press(&mut rt, "Enter");
        assert_eq!(
            read(&mut rt, |s| s.form_error.clone()),
            Some("Give a reason for the leave entry".into())
        );
        rt.update(|s, _| s.leave.reason = TextEdit::new("Worked a holiday"));
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert_eq!(s.leave.form, None, "saved");
            assert_eq!(balance_of(s, 24), before + 2.0, "the balance follows");
            let rows = s.db().leave_ledger(24, 2026).unwrap();
            assert!(
                rows.iter()
                    .any(|t| t.remarks.as_deref() == Some("Worked a holiday")),
                "{rows:?}"
            );
            assert_eq!(
                s.toast.as_ref().map(|t| t.text.clone()).as_deref(),
                Some("Credit of 2 day(s) saved for Employee 24")
            );
        });

        press(&mut rt, "L");
        assert_eq!(read(&mut rt, |s| s.leave.year), 2027);
        press(&mut rt, "H");
        press(&mut rt, "H");
        assert_eq!(read(&mut rt, |s| s.leave.year), 2025);
        press(&mut rt, "t");
        assert_eq!(read(&mut rt, |s| s.leave.year), worksy_core::today().year());
        rt.update(|s, _| s.show_leave_year(2026));
        press(&mut rt, "I");
        assert_eq!(
            read(&mut rt, |s| s.toast.as_ref().map(|t| t.text.clone())).as_deref(),
            Some("0 monthly accrual(s) written for Employee 24")
        );
        assert_eq!(
            read(&mut rt, |s| s.leave.ledger),
            Some(24),
            "I shows the ledger"
        );
        press(&mut rt, "Esc");
        press(&mut rt, "a");
        assert!(read(&mut rt, |s| s.leave.picker));
        press(&mut rt, "Esc");
        assert!(!read(&mut rt, |s| s.leave.picker));
        press(&mut rt, "Enter");
        assert_eq!(
            read(&mut rt, |s| s.leave.ledger),
            Some(24),
            "Enter opens it"
        );
        press(&mut rt, "Esc");
        assert_eq!(
            read(&mut rt, |s| s.leave.ledger),
            None,
            "Esc closes the ledger"
        );
    }

    /// Signed in on a copy of the fixture, on comp offs, with employee 3 credited 1.5 days on
    /// 2026-11-20 and taking comp off on 2026-11-27, and employee 4 taking HDCO with no balance
    /// that day.
    fn comp_off_state(dir: &std::path::Path) -> State {
        let mut s = agencies_state(dir);
        let db = s.db();
        db.credit_comp_off(
            3,
            "2026-11-20".parse().unwrap(),
            1.5,
            "Worked Sunday",
            "admin",
        )
        .unwrap();
        let mark = |employee_id, status| worksy_core::Mark {
            employee_id,
            status,
            attendance_type: None,
            remarks: None,
        };
        db.mark_attendance(
            "2026-11-27".parse().unwrap(),
            &[
                mark(3, AttendanceStatus::CompOff),
                mark(4, AttendanceStatus::HalfDayCo),
            ],
            "admin",
        )
        .unwrap();
        s.go(Section::CompOffs);
        s
    }

    fn comp_off_row(s: &State, employee_id: i64) -> usize {
        s.comp_offs
            .list
            .iter()
            .position(|b| b.employee_id == employee_id)
            .unwrap()
    }

    #[test]
    fn comp_offs_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = comp_off_state(tmp.path());
        let row = comp_off_row(&s, 3);
        assert_eq!(s.comp_offs.list[row].balance, 0.5);
        s.show_comp_off_history(3);
        assert_eq!(s.comp_offs.history.len(), 2);
        assert_snapshot("comp_offs", s);
    }

    #[test]
    fn comp_off_adjust_form_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = comp_off_state(tmp.path());
        s.open_comp_off_form(3, comp_offs::Entry::Adjust);
        s.comp_offs.date = TextEdit::new("2026-11-30");
        assert_snapshot("comp_off_adjust", s);
    }

    /// Comp off and HDCO have their own codes and colours; past the balance they show their
    /// loss of pay. The form shows the comp-off balance.
    #[test]
    fn attendance_comp_off_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = comp_off_state(tmp.path());
        s.go(Section::Attendance);
        s.show_day("2026-11-27".parse().unwrap());
        assert_eq!(lop_of(&s, 3), Some((AttendanceStatus::CompOff, 0.0)));
        assert_eq!(lop_of(&s, 4), Some((AttendanceStatus::HalfDayCo, 0.5)));
        s.open_attendance_form(3);
        assert_eq!(s.attendance.comp_off, 0.5);
        assert_snapshot("attendance_comp_off", s);
    }

    /// The edit modal (#79): the name centred as the heading, the long date centred under it,
    /// then Status, Type and Remarks, and the balances below Remarks, left-aligned.
    #[test]
    fn attendance_edit_heading_and_balances() {
        let tmp = tempfile::tempdir().unwrap();
        for theme in [worksy_core::Theme::Mocha, worksy_core::Theme::Latte] {
            let dir = tmp.path().join(format!("{theme:?}"));
            std::fs::create_dir(&dir).unwrap();
            let mut s = attendance_state(&dir, "2026-11-11");
            s.settings.theme = theme;
            s.open_attendance_form(23);
            assert_eq!(s.attendance.status, AttendanceStatus::HalfDay);
            let name = format!("attendance_edit_{theme:?}").to_lowercase();
            let rt = assert_snapshot_at(&name, s, ui::WINDOW);
            let panel = element(&rt, "attendance-form-dialog").rect;
            let centre = |r: [f32; 4]| r[0] + r[2] / 2.0;
            for key in ["modal-title", "modal-subtitle"] {
                let r = element(&rt, key).rect;
                assert!(
                    (centre(r) - centre(panel)).abs() < 1.0,
                    "{theme:?}: {key} {r:?} not centred in {panel:?}"
                );
            }
            assert_eq!(
                element(&rt, "modal-subtitle").text.as_deref(),
                Some("Wednesday, 11 November 2026")
            );
            let remarks = element(&rt, "attendance-remarks").rect;
            let mut last = remarks[1] + remarks[3];
            for key in ["paid-leave-line", "comp-off-line"] {
                let r = element(&rt, key).rect;
                assert!(r[1] >= last - 0.5, "{theme:?}: {key} not below Remarks");
                assert!(
                    (r[0] - remarks[0]).abs() < 1.0,
                    "{theme:?}: {key} not left-aligned"
                );
                last = r[1] + r[3];
            }
        }
    }

    /// Focusing an info icon shows its tooltip, a wrapped box inside the modal and the window,
    /// at 100% and 200% zoom and on a 640 pt wide window (#79).
    #[test]
    fn balance_tooltips_stay_inside_the_modal() {
        let tmp = tempfile::tempdir().unwrap();
        for (zoom, size) in [
            (100u16, ui::WINDOW),
            (200, ui::WINDOW),
            (100, (640.0, 800.0)),
        ] {
            let dir = tmp.path().join(format!("{zoom}-{}", size.0));
            std::fs::create_dir(&dir).unwrap();
            let mut s = attendance_state(&dir, "2026-11-11");
            s.settings.zoom = zoom;
            s.open_attendance_form(23);
            let scale = 100.0 / f32::from(zoom);
            let (w, h) = (size.0 * scale, size.1 * scale);
            let mut rt = runtime_at(s, size);
            rt.settle_all();
            rt.frame(0.0);
            for (icon, words) in [
                ("paid-leave-info", "Paid leave past this balance"),
                ("comp-off-info", "Comp off past this balance"),
            ] {
                rt.update(|_, tx| tx.focus(icon, true));
                rt.frame(0.0);
                rt.settle_all();
                rt.frame(0.0);
                let (text, r) = rt
                    .help_tooltip()
                    .map(|(t, r)| (t.to_string(), r))
                    .unwrap_or_else(|| panic!("{zoom}% {w}: no tooltip on {icon}"));
                assert!(text.contains(words), "{icon}: {text}");
                let panel = rt.presented("attendance-form-dialog").unwrap().0;
                let inside = |r: [f32; 4], o: [f32; 4]| {
                    r[0] >= o[0] - 0.5
                        && r[1] >= o[1] - 0.5
                        && r[0] + r[2] <= o[0] + o[2] + 0.5
                        && r[1] + r[3] <= o[1] + o[3] + 0.5
                };
                assert!(
                    inside(r, [0.0, 0.0, w, h]),
                    "{zoom}% {w}: {icon} tooltip {r:?} leaves the window"
                );
                assert!(
                    inside(r, panel),
                    "{zoom}% {w}: {icon} tooltip {r:?} leaves the modal {panel:?}"
                );
                assert!(r[3] > 30.0, "{icon}: {text:?} wraps onto lines: {r:?}");
            }
        }
    }

    /// The balance rows (#100): both one width, the numbers' right edges and the info icons'
    /// x the same, the icon at the row's end, in Mocha and Latte and with balances of
    /// different digit counts. A loss-of-pay warning sits under its row, at the label's x.
    #[test]
    fn balance_rows_line_up() {
        let tmp = tempfile::tempdir().unwrap();
        for theme in [worksy_core::Theme::Mocha, worksy_core::Theme::Latte] {
            for (pl, co) in [(None, 0.0), (Some(14.5), 0.0), (Some(0.0), 14.5)] {
                let dir = tmp.path().join(format!("{theme:?}-{pl:?}-{co}"));
                std::fs::create_dir(&dir).unwrap();
                let mut s = attendance_state(&dir, "2026-11-11");
                s.settings.theme = theme;
                s.open_attendance_form(23);
                if let Some(v) = pl {
                    s.attendance
                        .balance
                        .as_mut()
                        .expect("a leave policy")
                        .balance = v;
                    s.attendance.comp_off = co;
                    s.attendance.status = AttendanceStatus::CompOff;
                }
                let mut rt = runtime(s);
                rt.settle_all();
                rt.frame(0.0);
                let r = |key: &str| element(&rt, key).rect;
                let right = |r: [f32; 4]| r[0] + r[2];
                let case = format!("{theme:?} {pl:?}/{co}");
                let (a, b) = (r("paid-leave-line"), r("comp-off-line"));
                assert!((a[2] - b[2]).abs() < 0.5, "{case}: widths {a:?} {b:?}");
                assert!((a[0] - b[0]).abs() < 0.5, "{case}: x {a:?} {b:?}");
                let (va, vb) = (r("paid-leave-value"), r("comp-off-value"));
                assert!(
                    (right(va) - right(vb)).abs() < 0.5,
                    "{case}: numbers {va:?} {vb:?}"
                );
                let (ia, ib) = (r("paid-leave-info"), r("comp-off-info"));
                assert!((ia[0] - ib[0]).abs() < 0.5, "{case}: icons {ia:?} {ib:?}");
                assert!(
                    (right(ia) - right(a)).abs() < 0.5,
                    "{case}: icon not at the end"
                );
                assert!(ia[0] >= right(va) - 0.5, "{case}: icon before the number");
                if let Some(v) = pl {
                    assert_eq!(element(&rt, "paid-leave-value").text, Some(v.to_string()));
                    assert_eq!(element(&rt, "comp-off-value").text, Some(co.to_string()));
                }
                if co == 0.0 && pl.is_some() {
                    let lop = r("comp-off-lop");
                    assert!(
                        lop[1] >= right([b[1], 0.0, b[3], 0.0]) - 0.5,
                        "{case}: lop above"
                    );
                    assert!((lop[0] - b[0]).abs() < 0.5, "{case}: lop not at the label");
                }
            }
        }
    }

    /// The info icons by keyboard and pointer (#100): Tab from Remarks reaches the paid-leave
    /// icon, then the comp-off one, each showing its tooltip; hovering an icon shows it too.
    #[test]
    fn info_icons_show_tooltips_by_tab_and_hover() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = attendance_state(tmp.path(), "2026-11-11");
        s.open_attendance_form(23);
        let mut rt = runtime(s);
        rt.settle_all();
        rt.frame(0.0);
        rt.update(|_, tx| tx.focus("attendance-remarks", true));
        rt.frame(0.0);
        let tip = |rt: &mut Runtime<State>| {
            rt.settle_all();
            rt.frame(0.0);
            rt.help_tooltip().map(|(t, _)| t.to_string())
        };
        for (icon, words) in [
            ("paid-leave-info", "Paid leave past this balance"),
            ("comp-off-info", "Comp off past this balance"),
        ] {
            let mut tabs = 0;
            while !element(&rt, icon).focused {
                rt.key(rune::KeyEvent::from(rune::Key::Tab));
                rt.frame(0.05);
                tabs += 1;
                assert!(tabs < 6, "Tab never reaches {icon}");
            }
            let text = tip(&mut rt).unwrap_or_else(|| panic!("no tooltip on {icon} by Tab"));
            assert!(text.contains(words), "{icon}: {text}");
        }
        rt.update(|_, tx| tx.focus("attendance-remarks", false));
        rt.frame(0.0);
        let r = element(&rt, "paid-leave-info").rect;
        rt.pointer_move(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.frame(0.05);
        let text = tip(&mut rt).expect("no tooltip on hover");
        assert!(text.contains("Paid leave past this balance"), "{text}");
    }

    /// A status past its balance says what the day will cost (#79): Comp off with none left
    /// is a day's loss of pay; HDCO already marked with none covers 0.5; an existing comp off
    /// within its balance warns nothing.
    #[test]
    fn comp_off_past_the_balance_warns_loss_of_pay() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = comp_off_state(tmp.path());
        s.go(Section::Attendance);
        s.show_day("2026-11-11".parse().unwrap());
        s.open_attendance_form(23);
        assert_eq!(s.attendance.comp_off, 0.0);
        let mut rt = runtime(s);
        assert!(rt.find("comp-off-lop").is_none());
        rt.update(|s, _| s.attendance.status = AttendanceStatus::CompOff);
        rt.frame(0.0);
        assert_eq!(
            element(&rt, "comp-off-lop").text.as_deref(),
            Some("This day will be 1 day loss of pay")
        );
        assert!(rt.find("paid-leave-lop").is_none());

        rt.update(|s, _| {
            s.show_day("2026-11-27".parse().unwrap());
            s.open_attendance_form(4);
        });
        rt.frame(0.0);
        assert_eq!(
            element(&rt, "comp-off-lop").text.as_deref(),
            Some("This day will be 0.5 day loss of pay")
        );
        rt.update(|s, _| s.open_attendance_form(3));
        rt.frame(0.0);
        assert!(rt.find("comp-off-lop").is_none(), "3 has 1.5 for the day");
    }

    /// The keyboard: credit on the comp-off screen, take it with `C` and `c` on the day view,
    /// then a refused adjustment, and Esc out.
    #[test]
    fn comp_off_keys_credit_mark_and_adjust() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = agencies_state(tmp.path());
        s.go(Section::CompOffs);
        let mut rt = runtime(s);
        let row = read(&mut rt, |s| comp_off_row(s, 3));
        press(&mut rt, "g");
        press(&mut rt, "g");
        for _ in 0..row {
            press(&mut rt, "j");
        }
        press(&mut rt, "n");
        assert_eq!(
            read(&mut rt, |s| s.comp_offs.form),
            Some((3, comp_offs::Entry::Credit))
        );
        // n opens in insert mode: keys type into the days field.
        press(&mut rt, "5");
        rt.update(|s, _| {
            assert_eq!(s.comp_offs.days.text.chars().last(), Some('5'));
            s.comp_offs.days = TextEdit::new("1");
            s.comp_offs.note = TextEdit::new("Worked Sunday");
        });
        // Let the modal's entrance finish before clicking Save.
        rt.frame(1.0);
        click(&mut rt, "form-save", 1.1);
        let today = worksy_core::today();
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert_eq!(s.comp_offs.form, None, "saved");
            assert_eq!(s.comp_offs.list[comp_off_row(s, 3)].balance, 1.0);
            assert_eq!(s.db().comp_off_history(3).unwrap().len(), 1);
        });
        for _ in 0..5 {
            press(&mut rt, "K");
        }
        press(&mut rt, "t");
        rt.update(|s, _| {
            assert_eq!(s.route, Route::Shell(Section::Attendance));
            assert_eq!(s.attendance.date, today);
            s.attendance.cursor.row = s
                .attendance
                .list
                .iter()
                .position(|r| r.employee_id == 3)
                .unwrap();
        });
        press(&mut rt, "C");
        assert_eq!(
            read(&mut rt, |s| lop_of(s, 3)),
            Some((AttendanceStatus::HalfDayCo, 0.0))
        );
        press(&mut rt, "c");
        assert_eq!(
            read(&mut rt, |s| lop_of(s, 3)),
            Some((AttendanceStatus::CompOff, 0.0))
        );
        let balance =
            |rt: &mut Runtime<State>| read(rt, |s| s.db().comp_off_balance(3, today).unwrap());
        assert_eq!(balance(&mut rt), 0.0);

        for _ in 0..5 {
            press(&mut rt, "J");
        }
        assert_eq!(read(&mut rt, |s| s.route), Route::Shell(Section::CompOffs));
        press(&mut rt, "Enter");
        // The credit, HDCO's half day, then the other half when it became comp off.
        assert_eq!(read(&mut rt, |s| s.comp_offs.history.len()), 3);
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.comp_offs.employee), None);
        let adjust = |rt: &mut Runtime<State>, days: &str, t: f64| {
            press(rt, "a");
            rt.update(|s, _| {
                assert_eq!(s.comp_offs.form, Some((3, comp_offs::Entry::Adjust)));
                s.comp_offs.days = TextEdit::new(days);
                s.comp_offs.note = TextEdit::new("Credited by mistake");
            });
            // Lay the form out before clicking its button.
            rt.frame(t);
            click(rt, "form-save", t + 0.05);
        };
        adjust(&mut rt, "-2", 0.2);
        rt.update(|s, _| {
            assert_eq!(
                s.form_error.as_deref(),
                Some("That leaves Employee 3's comp-off balance below 0 (-1)")
            );
        });
        assert_eq!(
            read(&mut rt, |s| s.db().comp_off_history(3).unwrap().len()),
            3,
            "nothing written"
        );
        // Esc closes the form.
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.comp_offs.form), None);

        // Taking the whole credit back uncovers the day: it becomes loss of pay.
        adjust(&mut rt, "-1", 0.3);
        rt.update(|s, _| {
            assert_eq!(s.form_error, None);
            assert_eq!(s.comp_offs.form, None);
            assert_eq!(s.comp_offs.list[comp_off_row(s, 3)].balance, 0.0);
            let day = s.db().attendance_by_date(today).unwrap();
            let r = day.rows.iter().find(|r| r.employee_id == 3).unwrap();
            assert_eq!(r.record.as_ref().unwrap().loss_of_pay, 1.0);
        });
        // Enter opens the history again; Esc closes it.
        press(&mut rt, "Enter");
        assert_eq!(read(&mut rt, |s| s.comp_offs.employee), Some(3));
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.comp_offs.employee), None);
    }

    /// Signed in on a copy of the fixture, on the monthly grid for November 2026.
    fn monthly_state(dir: &std::path::Path) -> State {
        let mut s = agencies_state(dir);
        s.go(Section::Monthly);
        s.show_month(2026, 11);
        s
    }

    /// The grid row of the first active employee (rows are by name; some have left).
    fn first_active(s: &State) -> usize {
        let active: Vec<i64> = s
            .db()
            .employees("", None)
            .unwrap()
            .iter()
            .map(|e| e.employee.id)
            .collect();
        s.monthly
            .rows
            .iter()
            .position(|r| active.contains(&r.employee_id))
            .unwrap()
    }

    #[test]
    fn monthly_grid_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let s = monthly_state(tmp.path());
        // 19 active, and 4 deactivated during November (up to the day they left).
        assert_eq!(s.monthly.rows.len(), 23);
        assert_eq!(s.monthly.calendar.len(), 30);
        assert_snapshot("monthly", s);
    }

    #[test]
    fn monthly_grid_at_200_percent_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = monthly_state(tmp.path());
        s.settings.zoom = 200;
        assert_snapshot("monthly_200", s);
    }

    /// The name column and the date header stay put while the body scrolls both ways.
    #[test]
    fn monthly_grid_freezes_the_header_row_and_name_columns() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(monthly_state(tmp.path()));
        rt.settle_all();
        let at = |rt: &Runtime<State>, key: &str| {
            rt.presented(key).unwrap_or_else(|| panic!("no {key}")).0
        };
        let first = read(&mut rt, |s| s.monthly.rows[0].employee_id);
        let name = format!("emp-{first}/name");
        let (name0, day0) = (at(&rt, &name), at(&rt, &format!("emp-{first}/d1")));
        // Far right and down: the last day and the totals come into view.
        for _ in 0..8 {
            press(&mut rt, "l");
        }
        for _ in 0..30 {
            press(&mut rt, "l");
        }
        press(&mut rt, "G");
        rt.settle_all();
        let last = read(&mut rt, |s| s.monthly.rows.last().unwrap().employee_id);
        let cell = at(&rt, &format!("emp-{last}/d30"));
        let lname = at(&rt, &format!("emp-{last}/name"));
        assert_eq!(lname[0], name0[0], "the name column stays on the left");
        assert!(
            cell[0] > lname[0] + lname[2] - 0.5,
            "the day is right of it"
        );
        assert!(
            at(&rt, &format!("emp-{last}/d1"))[0] < day0[0],
            "the days scrolled left"
        );
        let header = at(&rt, "monthly-table");
        assert!(lname[1] > header[1], "rows stay under the header");
    }

    /// In a 1280×800 window at 100% and 200% (640 points wide), in Mocha and Latte, every day
    /// header ("Thu" over "3"), name and agency (when shown) shows whole: each text's laid-out
    /// width is its full measured width. Day headers centre both lines (#114).
    #[test]
    fn monthly_grid_headers_and_names_fit_their_columns() {
        let k = theme::kit(worksy_core::Theme::Mocha);
        let header = rune_kit::TableStyle::from_kit(&k).header_font;
        let runs = [100u16, 200].map(|z| {
            [
                (z, worksy_core::Theme::Mocha),
                (z, worksy_core::Theme::Latte),
            ]
        });
        for (zoom, flavour) in runs.into_iter().flatten() {
            let tmp = tempfile::tempdir().unwrap();
            let mut s = monthly_state(tmp.path());
            s.settings.zoom = zoom;
            s.settings.theme = flavour;
            let mut rt = runtime(s);
            rt.settle_all();
            // Zoom scales the window's logical size down, so widths stay in 100% points.
            let (mut days, mut names) = (0, 0);
            for e in rt.elements() {
                let Some(t) = &e.text else { continue };
                if !e.path.contains("/monthly-table/") {
                    continue;
                }
                let day_header = e.path.contains("/header/d") && e.path.ends_with("/title");
                let in_header = e.path.contains("/header/");
                let name = !in_header && (e.path.contains("/agency/") || e.path.contains("/name/"));
                if !(day_header || name) {
                    continue;
                }
                let font = if in_header { header } else { k.ty.body };
                let full = rune::text::measure(t, &[], font, None).0;
                assert!(
                    e.rect[2] >= full - 0.5,
                    "{t:?} cut off at {zoom}%: {} of {full} points",
                    e.rect[2]
                );
                if day_header {
                    // Both lines centred in the column (#114): the title spans its header's
                    // content box and centres each line in it.
                    let head = rt
                        .elements()
                        .into_iter()
                        .find(|h| {
                            h.key.as_deref() == Some("day-head")
                                && e.path.starts_with(&format!("{}/", h.path))
                        })
                        .unwrap();
                    let mid = |r: [f32; 4]| r[0] + r[2] / 2.0;
                    assert!(
                        e.wrap && !e.text_cut && (mid(e.rect) - mid(head.rect)).abs() < 0.5,
                        "{t:?} centred at {zoom}%: {:?} in {:?}",
                        e.rect,
                        head.rect
                    );
                    let weekday = t.split('\n').next().unwrap();
                    assert!(
                        ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].contains(&weekday),
                        "{t:?}: the weekday's three letters above the date"
                    );
                    days += 1;
                } else {
                    names += 1;
                }
            }
            assert_eq!(days, 30, "every day header checked at {zoom}%");
            // At 200% the window is 640 × 400 points: narrow, so the low-priority Agency is
            // hidden, and short, so the table is down to its few rows.
            let least = if zoom == 100 { 2 * 12 } else { 3 };
            assert!(names >= least, "names and agencies checked at {zoom}%");
        }
    }

    /// The fixed-format cells (`DataTable::fit` and `date` columns: dates, numbers, phones,
    /// codes, and their headers) `rt` shows that cut their text: an ellipsis, or text wider
    /// than its cell. Returns them and every `(table, column)` with a cell checked.
    fn cut_cells(rt: &Runtime<State>) -> (Vec<String>, BTreeSet<(String, String)>) {
        let fitted = widgets::FITTED.with(|f| f.borrow().clone());
        let els = rt.elements();
        let (mut cut, mut seen) = (Vec::new(), BTreeSet::new());
        for e in &els {
            let (Some(t), Some([w, _])) = (&e.text, e.text_size) else {
                continue;
            };
            if t.is_empty() || e.exiting {
                continue;
            }
            // Its cell: the nearest gridcell or column header above it.
            let mut up = e.parent;
            let cell = loop {
                let Some(i) = up else { break None };
                if matches!(els[i].role, "gridcell" | "columnheader") {
                    break Some(&els[i]);
                }
                up = els[i].parent;
            };
            let Some(cell) = cell else { continue };
            let Some(col) = cell.key.as_deref() else {
                continue;
            };
            let Some((table, _)) = fitted
                .iter()
                .find(|(table, c)| c == col && cell.path.contains(&format!("/{table}/")))
            else {
                continue;
            };
            seen.insert((table.clone(), col.to_owned()));
            let [cx, _, cw, _] = cell.rect;
            let inside = e.rect[0] >= cx - 0.5 && e.rect[0] + w <= cx + cw + 0.5;
            if e.text_cut || w > e.rect[2] + 0.5 || !inside {
                cut.push(format!(
                    "{table}/{col} {t:?}: {w} points in {:?}, cell {:?}, cut {}",
                    e.rect, cell.rect, e.text_cut
                ));
            }
        }
        (cut, seen)
    }

    /// #73: on every list screen, its detail panels and the Ctrl+K and copy-day dialogs, in a
    /// 1280×800 window at 100% and 200%, every date, number, phone and code cell shows its
    /// full text: no ellipsis, and its text within its cell.
    #[test]
    fn fixed_format_cells_never_cut_off() {
        type Open = fn(&std::path::Path) -> State;
        let screens: [(&str, Open); 16] = [
            ("dashboard", dashboard_state),
            ("attendance", |d| attendance_state(d, "2026-11-11")),
            ("attendance history", |d| {
                let mut s = attendance_state(d, "2026-11-11");
                s.show_history(24);
                s
            }),
            ("copy preview", |d| {
                let mut s = copy_state(d);
                s.open_copy_day();
                s
            }),
            ("monthly", monthly_state),
            ("employees", employees_state),
            ("agencies", agencies_state),
            ("policy history", |d| {
                let mut s = agencies_state(d);
                let id = s.agencies.agencies[0].id;
                s.show_policy_history(id);
                s
            }),
            ("leave", leave_state),
            ("leave ledger", |d| {
                let mut s = leave_state(d);
                s.open_ledger(24);
                s
            }),
            ("comp offs", comp_off_state),
            ("comp-off history", |d| {
                let mut s = comp_off_state(d);
                s.show_comp_off_history(3);
                s
            }),
            ("holidays", |d| {
                let mut s = agencies_state(d);
                s.holidays.year = 2026;
                s.go(Section::Calendar);
                s
            }),
            ("flags", flags_state),
            ("exports", exports_state),
            ("search", |d| {
                let mut s = dashboard_state(d);
                s.search.query = TextEdit::new("le");
                s.update_search();
                s.overlay = Some(keymap::Overlay::Search);
                s
            }),
        ];
        let mut checked = 0;
        for zoom in [100u16, 200] {
            for (name, open) in screens {
                let tmp = tempfile::tempdir().unwrap();
                let mut s = open(tmp.path());
                s.settings.zoom = zoom;
                let mut rt = runtime(s);
                rt.settle_all();
                // Only the columns of the settled layout, not of the first frame's.
                widgets::FITTED.with(|f| f.borrow_mut().clear());
                rt.invalidate();
                rt.frame(1.0);
                rt.settle_all();
                let (cut, seen) = cut_cells(&rt);
                assert!(cut.is_empty(), "{name} at {zoom}%:\n{}", cut.join("\n"));
                let fitted = widgets::FITTED.with(|f| f.borrow().clone());
                assert_eq!(
                    seen, fitted,
                    "{name} at {zoom}%: every fitted column checked"
                );
                // At 200% the window is narrow: low-priority columns (Employees' Phone) hide.
                assert!(
                    zoom == 200 || name == "exports" || !seen.is_empty(),
                    "{name} at {zoom}%: no fixed-format column"
                );
                checked += seen.len();
            }
        }
        eprintln!("{checked} fixed-format columns checked");
    }

    /// #111, with #73's sizes: in a 1280×800 window at 100% and 200% and a 640 pt wide one,
    /// every Attendance row's Edit, History and Delete show whole inside the table, with no
    /// sideways scroll. By keyboard: j to a marked row, then d d asks to delete it.
    #[test]
    fn attendance_row_buttons_never_cut_off() {
        for (mode, size, zoom) in [
            ("100%", ui::WINDOW, 100u16),
            ("200%", ui::WINDOW, 200u16),
            ("640pt", (640.0, 800.0), 100u16),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let mut s = attendance_state(tmp.path(), "2026-11-11");
            s.settings.zoom = zoom;
            let mut rt = runtime_at(s, size);
            rt.settle_all();
            rt.frame(0.0);
            let els = rt.elements();
            let view = els
                .iter()
                .find(|e| e.path.ends_with("/attendance-table/table/viewport"))
                .expect("attendance table");
            let [vx, _, vw, _] = view.rect;
            let mut deletes = 0;
            for e in &els {
                let Some((_, key)) = e.path.rsplit_once("/actions/buttons/") else {
                    continue;
                };
                if key.contains('/') || e.exiting {
                    continue;
                }
                let [x, _, w, _] = e.rect;
                assert!(
                    x >= vx - 0.5 && x + w <= vx + vw + 0.5,
                    "{mode}: {} at {:?}, table {:?}",
                    e.path,
                    e.rect,
                    view.rect
                );
                deletes += usize::from(key == "delete");
            }
            assert!(deletes > 0, "{mode}: a marked row shows Delete");

            let marked = read(&mut rt, |s| {
                s.attendance.list.iter().position(|r| r.record.is_some())
            })
            .unwrap();
            for _ in 0..marked {
                press(&mut rt, "j");
            }
            press(&mut rt, "d");
            press(&mut rt, "d");
            let asked = read(&mut rt, |s| s.confirm.as_ref().map(|c| c.action.clone()));
            assert!(
                matches!(asked, Some(ui::Action::DeleteAttendance(..))),
                "{mode}: dd asks first: {asked:?}"
            );
        }
    }

    /// #73 by keyboard at 200%: search an employee, open their ledger with e, step through it
    /// with j; every date and day count in it shows whole.
    #[test]
    fn ledger_by_keyboard_shows_whole_dates_at_200_percent() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = leave_state(tmp.path());
        s.settings.zoom = 200;
        let mut rt = runtime(s);
        press(&mut rt, "/");
        for c in "Employee 24".chars() {
            press(&mut rt, &c.to_string());
        }
        press(&mut rt, "Esc");
        widgets::FITTED.with(|f| f.borrow_mut().clear());
        press(&mut rt, "e");
        press(&mut rt, "j");
        // Lands the dialog's pop (#65) on the next frame.
        rt.settle_all();
        rt.frame(0.0);
        assert_eq!(read(&mut rt, |s| s.leave.ledger), Some(24));
        assert_eq!(read(&mut rt, |s| s.leave.ledger_cursor.row), 1);
        let (cut, seen) = cut_cells(&rt);
        assert!(cut.is_empty(), "{}", cut.join("\n"));
        for col in ["date", "amount"] {
            assert!(
                seen.contains(&("ledger-table".into(), col.into())),
                "ledger {col} checked: {seen:?}"
            );
        }
    }

    /// Today's column and the weekly-off and holiday columns are shaded, apart from working
    /// days and from each other in every flavour.
    #[test]
    fn monthly_grid_shades_today_and_days_off() {
        for flavour in worksy_core::Theme::ALL {
            let t = theme::tokens_of(flavour);
            let shades = [t.today, t.off_day, t.selected, theme::NONE];
            for (i, a) in shades.iter().enumerate() {
                for b in &shades[i + 1..] {
                    assert_ne!(a, b, "{flavour:?}");
                }
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let mut s = monthly_state(tmp.path());
        s.db().set_today(Some("2026-11-18".parse().unwrap()));
        s.db()
            .add_holiday(
                "2026-11-26".parse().unwrap(),
                "Founders Day",
                worksy_core::models::HolidayKind::Standard,
            )
            .unwrap();
        s.load_month();
        let off = s
            .monthly
            .calendar
            .iter()
            .position(|d| *d != DayKind::Working)
            .unwrap();
        let working = (0..30)
            .find(|&d| d != 17 && s.monthly.calendar[d] == DayKind::Working)
            .unwrap();
        // Off the cursor's row, so the selection doesn't cover the shade.
        let id = s.monthly.rows[1].employee_id;
        let mut rt = runtime(s);
        rt.settle_all();
        let t = theme::tokens_of(worksy_core::Theme::Mocha);
        let fill = |day: usize| {
            let key = format!("/emp-{id}/d{}/cell", day + 1);
            let e = rt.elements().into_iter().find(|e| e.path.ends_with(&key));
            e.unwrap_or_else(|| panic!("no {key}")).fill
        };
        assert_eq!(fill(17), t.today);
        assert_eq!(fill(off), t.off_day);
        assert_eq!(fill(working), theme::NONE);
        // Their headers carry the same shade, edge to edge (#114); a working day's has none.
        let holiday = 25;
        assert!(read(&mut rt, |s| matches!(
            s.monthly.calendar[holiday],
            DayKind::Holiday(_)
        )));
        let els = rt.elements();
        let head = |day: usize| {
            let at = format!("/header/d{}", day + 1);
            let shade = els.iter().find(|e| {
                e.path.contains(&format!("{at}/")) && e.key.as_deref() == Some("head-column")
            });
            let cell = els.iter().find(|e| e.path.ends_with(&at)).unwrap();
            shade.map(|e| {
                let (r, h) = (e.rect, cell.rect);
                assert!(
                    (0..4).all(|i| (r[i] - h[i]).abs() < 0.5),
                    "d{}: shade {r:?} covers the header {h:?}",
                    day + 1
                );
                e.fill
            })
        };
        assert_eq!(head(17), Some(t.today));
        assert_eq!(head(off), Some(t.off_day));
        assert_eq!(head(holiday), Some(t.off_day));
        assert_eq!(head(working), None);
    }

    /// #78: after l l j the crosshair is on row 1, day 3, in a dark flavour and in Latte: the
    /// row's band and its frozen cells' (the Name in bold), the column's tint in every row and
    /// nowhere else, and the intersection's stronger tint with its 2 pt accent border. Frozen
    /// cells keep their row's stripe under it.
    #[test]
    fn crosshair_after_l_l_j() {
        for flavour in [worksy_core::Theme::Mocha, worksy_core::Theme::Latte] {
            let tmp = tempfile::tempdir().unwrap();
            let mut s = monthly_state(tmp.path());
            s.settings.theme = flavour;
            let ids: Vec<i64> = s.monthly.rows.iter().map(|r| r.employee_id).collect();
            let mut rt = runtime(s);
            for key in ["l", "l", "j"] {
                press(&mut rt, key);
            }
            rt.settle_all();
            rt.frame(0.0);
            assert_eq!(
                read(&mut rt, |s| s.monthly.cursor),
                keymap::Cursor { row: 1, col: 2 }
            );
            let t = theme::tokens_of(flavour);
            let els = rt.elements();
            let keyed = |k: &str| -> Vec<&rune::ElementInfo> {
                els.iter()
                    .filter(|e| e.key.as_deref() == Some(k) && !e.exiting)
                    .collect()
            };
            let row = |i: usize| format!("/emp-{}/", ids[i]);
            let what = format!("{flavour:?}");

            let bands = keyed("selection");
            assert_eq!(
                bands.len(),
                3,
                "{what}: the row's band and two frozen cells'"
            );
            for b in &bands {
                assert!(b.path.contains(&row(1)), "{what}: {} off the row", b.path);
                assert_eq!(b.fill, t.selected, "{what}: {}", b.path);
            }

            // A shaded day in the row (Sunday the 1st) carries its own part of the band.
            let tints = keyed("row-tint");
            let sunday = tints
                .iter()
                .find(|e| e.path.contains(&format!("{}d1/", row(1))))
                .expect("the row's band over Sunday's shade");
            assert_eq!(sunday.fill, t.select(t.off_day), "{what}");
            assert!(tints.iter().all(|e| e.path.contains(&row(1))), "{what}");

            let columns = keyed("column");
            let drawn = (0..ids.len())
                .filter(|&i| {
                    let at = format!("/emp-{}", ids[i]);
                    els.iter().any(|e| e.path.ends_with(&at) && e.role == "row")
                })
                .count();
            assert!(drawn > 3, "{what}: rows drawn");
            assert_eq!(
                columns.len(),
                drawn - 1,
                "{what}: a column tint in each other row drawn"
            );
            for (i, &id) in ids.iter().enumerate() {
                let at = format!("/emp-{id}/d3/");
                let Some(c) = columns.iter().find(|c| c.path.contains(&at)) else {
                    continue;
                };
                let under = if i % 2 == 1 { t.stripe } else { t.row };
                assert_eq!(c.fill, t.select(under), "{what}: {}", c.path);
            }
            assert!(columns.iter().all(|c| c.path.contains("/d3/")), "{what}");

            let cross = keyed("cross");
            assert_eq!(cross.len(), 1, "{what}: one intersection");
            let x = cross[0];
            assert!(
                x.path.contains(&format!("{}d3/", row(1))),
                "{what}: {}",
                x.path
            );
            assert_eq!(x.fill, t.cross(t.stripe), "{what}");
            // Rune reports a border's colour only when it has width; the width itself
            // (theme::LINE, 2 pt) isn't in the headless tree.
            assert_eq!(x.border_color, Some(t.accent), "{what}: the accent border");
            assert!(x.radius > 0.0, "{what}: rounded");

            let frozen = |i: usize| {
                let at = format!("{}name/frozen", row(i));
                els.iter().find(|e| e.path.ends_with(&at)).unwrap()
            };
            assert_eq!(
                frozen(0).fill,
                t.row,
                "{what}: frozen cells keep the rows' fill"
            );
            assert_eq!(frozen(1).fill, t.stripe, "{what}: and their stripes");
            assert_eq!(frozen(2).fill, t.row, "{what}");
            let weight = |i: usize| {
                let at = format!("{}name/", row(i));
                let name = els
                    .iter()
                    .find(|e| e.path.contains(&at) && e.role == "text");
                name.unwrap().text_style.as_ref().unwrap().weight
            };
            assert!(weight(1) > weight(0), "{what}: the selected Name is bold");
        }
    }

    /// #78: a single click on a grid cell moves the crosshair there and stays on the grid; a
    /// double click opens that employee on that day in the day view, as Enter does.
    #[test]
    fn crosshair_click_moves_double_click_opens() {
        let tmp = tempfile::tempdir().unwrap();
        let s = monthly_state(tmp.path());
        let row = first_active(&s);
        let id = s.monthly.rows[row].employee_id;
        let mut rt = runtime(s);
        rt.settle_all();
        rt.frame(0.0);
        let at = format!("/emp-{id}/d5/cell");
        let r = rt
            .elements()
            .into_iter()
            .find(|e| e.path.ends_with(&at))
            .unwrap_or_else(|| panic!("no {at}"))
            .visible;
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.05);
        assert_eq!(
            read(&mut rt, |s| (s.route, s.monthly.cursor)),
            (
                Route::Shell(Section::Monthly),
                keymap::Cursor { row, col: 4 }
            ),
            "a click moves the crosshair only"
        );
        rt.frame(1.0);
        for _ in 0..2 {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
        }
        rt.frame(0.05);
        assert_eq!(
            read(&mut rt, |s| s.route),
            Route::Shell(Section::Attendance)
        );
        assert_eq!(
            read(&mut rt, |s| (
                s.attendance.date.to_string(),
                s.attendance.form
            )),
            ("2026-11-05".to_owned(), Some(id)),
            "a double click opens the day"
        );
    }

    /// #78: the crosshair's cell scrolls into view, whole and clear of the frozen Name and
    /// Agency: out to the last day, back across the frozen boundary, and to the first day.
    #[test]
    fn crosshair_cell_scrolls_into_view() {
        let tmp = tempfile::tempdir().unwrap();
        let s = monthly_state(tmp.path());
        let (id, days) = (s.monthly.rows[0].employee_id, s.monthly.calendar.len());
        let mut rt = runtime(s);
        let check = |rt: &mut Runtime<State>, what: &str| {
            rt.settle_all();
            rt.frame(0.0);
            let day = read(rt, |s| s.monthly.cursor.col);
            let els = rt.elements();
            let at = |col: &str| {
                let at = format!("/emp-{id}/{col}");
                els.iter()
                    .find(|e| e.path.ends_with(&at))
                    .unwrap_or_else(|| panic!("{what}: no {at}"))
            };
            let cell = at(&format!("d{}", day + 1));
            let frozen = at("agency").visible;
            let (v, r) = (cell.visible, cell.rect);
            assert!(
                (0..4).all(|i| (v[i] - r[i]).abs() < 0.5),
                "{what}: day {} cut off: {r:?} shows {v:?}",
                day + 1
            );
            assert!(
                r[0] >= frozen[0] + frozen[2] - 0.5,
                "{what}: day {} at {r:?} under the frozen columns ending at {}",
                day + 1,
                frozen[0] + frozen[2]
            );
        };
        check(&mut rt, "the first day");
        for _ in 1..days {
            press(&mut rt, "l");
        }
        assert_eq!(read(&mut rt, |s| s.monthly.cursor.col), days - 1);
        check(&mut rt, "the last day");
        for _ in 0..days / 2 {
            press(&mut rt, "h");
        }
        check(&mut rt, "back halfway");
        for _ in 0..days {
            press(&mut rt, "←");
        }
        assert_eq!(read(&mut rt, |s| s.monthly.cursor.col), 0);
        check(&mut rt, "back to the first day");
    }

    /// #95: the crosshair's day header carries the column's tint (as over a plain row), edge
    /// to edge, in a dark flavour and in Latte; only that header, and it follows
    /// l, h, the arrows and a click. The header keeps its role, label and rule.
    #[test]
    fn crosshair_tints_its_day_header() {
        for flavour in [worksy_core::Theme::Mocha, worksy_core::Theme::Latte] {
            let what = format!("{flavour:?}");
            let tmp = tempfile::tempdir().unwrap();
            let mut s = monthly_state(tmp.path());
            s.settings.theme = flavour;
            let id = s.monthly.rows[0].employee_id;
            let t = theme::tokens_of(flavour);
            let mut rt = runtime(s);
            let tinted = |rt: &mut Runtime<State>, day: usize, how: &str| {
                rt.settle_all();
                rt.frame(0.0);
                assert_eq!(read(rt, |s| s.monthly.cursor.col), day - 1, "{what} {how}");
                let els = rt.elements();
                let tints: Vec<_> = els
                    .iter()
                    .filter(|e| e.key.as_deref() == Some("head-tint") && !e.exiting)
                    .collect();
                assert_eq!(tints.len(), 1, "{what} {how}: one tinted header");
                let at = format!("/header/d{day}/");
                assert!(
                    tints[0].path.contains(&at),
                    "{what} {how}: {}",
                    tints[0].path
                );
                // As over a plain row, over a shade too (#114).
                assert_eq!(tints[0].fill, t.select(t.row), "{what} {how}");
                let head = els
                    .iter()
                    .find(|e| e.path.ends_with(&format!("/header/d{day}")))
                    .unwrap();
                assert_eq!(head.role, "columnheader", "{what} {how}");
                let (r, h) = (tints[0].rect, head.rect);
                assert!(
                    (0..4).all(|i| (r[i] - h[i]).abs() < 0.5),
                    "{what} {how}: tint {r:?} covers the header {h:?}"
                );
                assert!(
                    els.iter()
                        .any(|e| e.path.ends_with(&format!("/header/d{day}/rule"))),
                    "{what} {how}: the column rule stays"
                );
                let a11y = rt.accessibility_json().to_string();
                let label = read(rt, |s| {
                    monthly::day_title(worksy_core::models::Date(
                        chrono::NaiveDate::from_ymd_opt(s.monthly.year, s.monthly.month, 1)
                            .unwrap()
                            + chrono::TimeDelta::days(day as i64 - 1),
                    ))
                });
                assert_eq!(
                    a11y.matches(&format!("\"{}\"", label.replace('\n', "\\n")))
                        .count(),
                    1,
                    "{what} {how}: the header is read once, by its label"
                );
            };
            tinted(&mut rt, 1, "at the start");
            press(&mut rt, "l");
            press(&mut rt, "l");
            tinted(&mut rt, 3, "after l l");
            press(&mut rt, "h");
            tinted(&mut rt, 2, "after h");
            // Mid-slide, the header's tint is where the body's column tint is.
            rt.key(key_event("→"));
            rt.frame(0.0);
            rt.frame(0.05);
            let x = |key: &str| {
                let e = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some(key));
                e.unwrap_or_else(|| panic!("{what}: no {key}")).rect[0]
            };
            let (head, column) = (x("head-tint"), x("column"));
            assert!((head - column).abs() < 0.5, "{what}: {head} vs {column}");
            tinted(&mut rt, 3, "after →");
            press(&mut rt, "←");
            tinted(&mut rt, 2, "after ←");
            let at = format!("/emp-{id}/d5/cell");
            let r = rt
                .elements()
                .into_iter()
                .find(|e| e.path.ends_with(&at))
                .unwrap_or_else(|| panic!("no {at}"))
                .visible;
            let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.05);
            tinted(&mut rt, 5, "after a click");
        }
    }

    #[test]
    fn monthly_keys_move_change_month_filter_and_open_the_day() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(monthly_state(tmp.path()));
        let month = |rt: &mut Runtime<State>| read(rt, |s| (s.monthly.year, s.monthly.month));
        let cursor = |rt: &mut Runtime<State>| read(rt, |s| s.monthly.cursor);

        press(&mut rt, "L");
        assert_eq!(month(&mut rt), (2026, 12));
        press(&mut rt, "H");
        press(&mut rt, "H");
        assert_eq!(month(&mut rt), (2026, 10));
        press(&mut rt, "t");
        let today = worksy_core::today();
        assert_eq!(
            month(&mut rt),
            (today.year(), chrono::Datelike::month(&today.0))
        );
        rt.update(|s, _| s.show_month(2026, 11));
        rt.frame(0.1);

        // h/j/k/l move between cells, gg/G between the first and last rows.
        for key in ["j", "j", "k", "l", "l", "l", "h"] {
            press(&mut rt, key);
        }
        assert_eq!(cursor(&mut rt), keymap::Cursor { row: 1, col: 2 });
        press(&mut rt, "G");
        assert_eq!(cursor(&mut rt).row, 22);
        press(&mut rt, "g");
        press(&mut rt, "g");
        assert_eq!(cursor(&mut rt).row, 0);

        // a opens the agency filter; Esc closes it.
        press(&mut rt, "a");
        assert!(read(&mut rt, |s| s.monthly.picker));
        press(&mut rt, "Esc");
        assert!(!read(&mut rt, |s| s.monthly.picker));
        let agency = read(&mut rt, |s| s.monthly.rows[0].agency_id);
        rt.update(|s, _| s.filter_month(Some(agency)));
        rt.frame(0.2);
        assert!(read(&mut rt, |s| s
            .monthly
            .rows
            .iter()
            .all(|r| r.agency_id == agency)));

        // D opens the month picker; Esc closes it.
        press(&mut rt, "D");
        assert!(read(&mut rt, |s| s.monthly.month_picker.open));
        press(&mut rt, "Esc");
        assert!(!read(&mut rt, |s| s.monthly.month_picker.open));

        // Enter opens the 11th in the day view, with the edit form for that employee.
        rt.update(|s, _| s.filter_month(None));
        rt.frame(0.3);
        let row = read(&mut rt, first_active);
        for _ in 0..row {
            press(&mut rt, "j");
        }
        for _ in 0..8 {
            press(&mut rt, "l");
        }
        let id = read(&mut rt, |s| s.monthly.rows[row].employee_id);
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.route, Route::Shell(Section::Attendance));
            assert_eq!(s.attendance.date.to_string(), "2026-11-11");
            assert_eq!(s.attendance.form, Some(id));
        });
    }

    /// #80: the month picker closed and open, and the code legend open, in Mocha and Latte.
    #[test]
    fn month_picker_and_legend_snapshots() {
        use worksy_core::Theme;
        for flavour in [Theme::Mocha, Theme::Latte] {
            let suffix = match flavour {
                Theme::Mocha => String::new(),
                f => format!("_{}", f.as_str()),
            };
            let state = || {
                let tmp = tempfile::tempdir().unwrap();
                let mut s = monthly_state(tmp.path());
                s.settings.theme = flavour;
                (tmp, s)
            };
            // Mocha's closed picker is the `monthly` snapshot.
            if flavour != Theme::Mocha {
                assert_snapshot(&format!("monthly{suffix}"), state().1);
            }
            let (_tmp, mut s) = state();
            s.monthly.month_picker = monthly::MonthPicker {
                open: true,
                year: 2026,
                month: 12,
            };
            assert_snapshot(&format!("monthly_month_picker{suffix}"), s);
            let (_tmp, mut s) = state();
            s.legend = true;
            assert_snapshot(&format!("monthly_legend{suffix}"), s);
        }
        let tmp = tempfile::tempdir().unwrap();
        let mut s = attendance_state(tmp.path(), "2026-11-11");
        s.legend = true;
        assert_snapshot("attendance_legend", s);
    }

    /// #80: D opens the month picker; the arrows move, H/L change the year, Enter shows the
    /// month in the grid. Then i opens the code legend and Esc closes it. `?` lists the keys.
    #[test]
    fn month_picker_and_legend_by_keyboard() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(monthly_state(tmp.path()));
        let month = |rt: &mut Runtime<State>| read(rt, |s| (s.monthly.year, s.monthly.month));
        let picker = |rt: &mut Runtime<State>| read(rt, |s| s.monthly.month_picker);

        press(&mut rt, "D");
        assert!(picker(&mut rt).open);
        assert!(rt.find("monthly-month-content").is_some(), "the grid shows");
        assert_eq!((picker(&mut rt).year, picker(&mut rt).month), (2026, 11));
        // → to December, ↓ a row of three on to March 2027, H back a year, ← to February.
        for key in ["→", "↓", "H", "←"] {
            press(&mut rt, key);
        }
        assert_eq!((picker(&mut rt).year, picker(&mut rt).month), (2026, 2));
        assert_eq!(month(&mut rt), (2026, 11), "nothing shows until Enter");
        // j/k move the highlight too, not the grid's row.
        press(&mut rt, "j");
        assert_eq!(picker(&mut rt).month, 5);
        press(&mut rt, "k");
        assert_eq!(read(&mut rt, |s| s.monthly.cursor.row), 0);
        press(&mut rt, "L");
        press(&mut rt, "Enter");
        assert_eq!(month(&mut rt), (2027, 2));
        assert!(!picker(&mut rt).open);
        rt.frame(0.5);
        assert!(rt.find("monthly-month-content").is_none());
        assert_eq!(read(&mut rt, |s| s.monthly.calendar.len()), 28);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("February 2027")),
            "the trigger names the month"
        );
        // Shift+H/L and t still work.
        press(&mut rt, "H");
        assert_eq!(month(&mut rt), (2027, 1));
        press(&mut rt, "L");
        assert_eq!(month(&mut rt), (2027, 2));

        // Esc closes the picker without changing the month.
        press(&mut rt, "D");
        press(&mut rt, "→");
        press(&mut rt, "Esc");
        assert!(!picker(&mut rt).open);
        assert_eq!(month(&mut rt), (2027, 2));

        // i opens the legend; Esc closes it; i toggles it too.
        press(&mut rt, "i");
        assert!(read(&mut rt, |s| s.legend));
        assert!(rt.find("legend-content").is_some());
        press(&mut rt, "j");
        assert_eq!(read(&mut rt, |s| s.monthly.cursor.row), 0, "grid keys off");
        press(&mut rt, "Esc");
        assert!(!read(&mut rt, |s| s.legend));
        press(&mut rt, "i");
        press(&mut rt, "i");
        assert!(!read(&mut rt, |s| s.legend));

        // `?` lists the picker's and the legend's keys.
        press(&mut rt, "?");
        rt.settle_all();
        rt.frame(1.0);
        let shown: Vec<String> = rt
            .elements()
            .iter()
            .filter_map(|e| e.text.clone())
            .collect();
        for label in [
            "Show what the codes mean",
            "Show the highlighted month",
            "Previous year",
            "Close what the codes mean",
        ] {
            assert!(shown.iter().any(|t| t == label), "? lacks {label}");
        }
        press(&mut rt, "Esc");

        // The same on the day view.
        rt.update(|s, _| s.go(Section::Attendance));
        rt.frame(2.0);
        press(&mut rt, "i");
        assert!(read(&mut rt, |s| s.legend));
        assert!(rt.find("legend-content").is_some());
        press(&mut rt, "Esc");
        assert!(!read(&mut rt, |s| s.legend));
    }

    /// #107: Monthly has no This month button. Another month, another section and back shows
    /// the database's this month; `t` still jumps to it and `?` lists it.
    #[test]
    fn monthly_resets_to_this_month_on_return() {
        let tmp = tempfile::tempdir().unwrap();
        let s = monthly_state(tmp.path());
        s.db().set_today(Some("2026-12-02".parse().unwrap()));
        let mut rt = runtime(s);
        rt.settle_all();
        rt.frame(0.0);
        assert!(rt.find("this-month").is_none(), "no This month button");
        let month = |rt: &mut Runtime<State>| read(rt, |s| (s.monthly.year, s.monthly.month));
        press(&mut rt, "H");
        press(&mut rt, "H");
        assert_eq!(month(&mut rt), (2026, 9));
        // Another section and back.
        rt.update(|s, _| s.go(Section::Employees));
        rt.frame(0.1);
        rt.update(|s, _| s.go(Section::Monthly));
        rt.frame(0.2);
        assert_eq!(month(&mut rt), (2026, 12), "back on this month");
        // Staying on the report keeps the month.
        press(&mut rt, "L");
        rt.update(|s, _| s.go(Section::Monthly));
        assert_eq!(month(&mut rt), (2027, 1));
        press(&mut rt, "t");
        assert_eq!(month(&mut rt), (2026, 12), "t");
        rt.update(|s, _| keymap::tests::assert_no_clash("monthly", &keymap::active(s)));
        press(&mut rt, "?");
        rt.settle_all();
        rt.frame(1.0);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("This month")),
            "? lists t"
        );
    }

    /// #107: Employees, Leave and Monthly in Mocha and Latte, and their panels' slots: the
    /// count left, search and filters centred, actions right. #117: file actions in a footer on
    /// the page under the panel, outside its raised box and lined up with its edges. At 100%,
    /// 200% and 640 pt, in Mocha and Latte, the slots never overlap, every control is in its slot
    /// and the footer stays in the window over a long table.
    #[test]
    fn panels_count_centre_actions_and_footer() {
        use worksy_core::Theme;
        type Open = fn(&std::path::Path) -> State;
        /// Each control's key and the panel slot it sits in.
        type Slots = &'static [(&'static str, &'static str)];
        let screens: [(&str, &str, Open, Slots); 3] = [
            (
                "employees",
                "employee-panel",
                employees_state,
                &[
                    ("employee-search", "panel-centre"),
                    ("employee-agency-filter-trigger", "panel-centre"),
                    ("employee-status-filter-trigger", "panel-centre"),
                    ("add-employee", "panel-tools"),
                    ("import-employees", "panel-files"),
                    ("employee-export", "panel-files"),
                    ("import-template", "panel-templates"),
                ],
            ),
            (
                "leave",
                "leave-panel",
                leave_state,
                &[
                    ("leave-search", "panel-centre"),
                    ("leave-agency-filter-trigger", "panel-centre"),
                    ("leave-year-bar", "panel-centre"),
                    ("opening-import", "panel-files"),
                    ("leave-export", "panel-files"),
                    ("opening-template", "panel-templates"),
                ],
            ),
            (
                "monthly",
                "monthly-panel",
                monthly_state,
                &[
                    ("monthly-search", "panel-centre"),
                    ("monthly-agency-filter-trigger", "panel-centre"),
                    ("legend-button", "panel-tools"),
                    ("monthly-export", "panel-files"),
                ],
            ),
        ];
        for (name, panel, open, slots) in screens {
            let tmp = tempfile::tempdir().unwrap();
            let mut s = open(&tmp.path().join("latte"));
            s.settings.theme = Theme::Latte;
            assert_snapshot(&format!("{name}_latte"), s);
            for (mode, size, zoom, theme) in [
                ("100%", ui::WINDOW, 100u16, Theme::Mocha),
                ("200%", ui::WINDOW, 200u16, Theme::Mocha),
                ("640pt", (640.0, 1080.0), 100u16, Theme::Mocha),
                ("100% latte", ui::WINDOW, 100u16, Theme::Latte),
                ("200% latte", ui::WINDOW, 200u16, Theme::Latte),
                ("640pt latte", (640.0, 1080.0), 100u16, Theme::Latte),
            ] {
                let what = format!("{name} {mode}");
                let mut s = open(&tmp.path().join(mode));
                s.settings.zoom = zoom;
                s.settings.theme = theme;
                let mut rt = runtime_at(s, size);
                rt.settle_all();
                rt.frame(0.0);
                for (key, slot) in slots {
                    let e = element(&rt, key);
                    assert!(
                        e.path.contains(&format!("/{slot}/")),
                        "{what}: {key} not in {slot}: {}",
                        e.path
                    );
                }
                let count = element(&rt, "panel-count");
                assert!(count.path.contains("/panel-info/"), "{what}");
                assert!(
                    rt.find("opening-tools").is_none(),
                    "{what}: nothing above the panel"
                );
                let rect = |key: &str| element(&rt, key).rect;
                let overlap = |a: [f32; 4], b: [f32; 4]| {
                    a[0] < b[0] + b[2] - 0.5
                        && b[0] < a[0] + a[2] - 0.5
                        && a[1] < b[1] + b[3] - 0.5
                        && b[1] < a[1] + a[3] - 0.5
                };
                // No two controls (nor the count) overlap.
                let mut keys: Vec<&str> = slots.iter().map(|(k, _)| *k).collect();
                keys.push("panel-count");
                for (i, a) in keys.iter().enumerate() {
                    for b in &keys[i + 1..] {
                        let (ra, rb) = (rect(a), rect(b));
                        assert!(!overlap(ra, rb), "{what}: {a} {ra:?} over {b} {rb:?}");
                    }
                }
                let (table, footer) = (rect("table"), rect(widgets::FOOTER));
                assert!(
                    footer[1] >= table[1] + table[3],
                    "{what}: footer {footer:?} not under the table {table:?}"
                );
                // #117: the footer is on the page under the raised panel, not inside it, lined
                // up with the panel's left and right edges.
                let (p, foot) = (element(&rt, panel), element(&rt, widgets::FOOTER));
                let p = p.rect;
                assert!(
                    !foot.path.contains(&format!("/{panel}/")),
                    "{what}: footer inside {panel}: {}",
                    foot.path
                );
                assert!(
                    footer[1] >= p[1] + p[3] + theme::PANEL_FOOTER_GAP - 0.5,
                    "{what}: footer {footer:?} not under {panel} {p:?}"
                );
                let (files, templates) = (rect("panel-files"), rect("panel-templates"));
                assert!(
                    (footer[0] - p[0]).abs() < 0.5 && (files[0] - p[0]).abs() < 0.5,
                    "{what}: footer {footer:?} not at {panel}'s left edge {p:?}"
                );
                let right = |r: [f32; 4]| r[0] + r[2];
                assert!(
                    (right(footer) - right(p)).abs() < 0.5
                        && (right(templates) - right(p)).abs() < 0.5,
                    "{what}: footer {footer:?} not at {panel}'s right edge {p:?}"
                );
                // A long table (19 rows) scrolls inside the panel; the footer stays in the window.
                assert!(
                    footer[1] + footer[3] <= size.1 + 0.5,
                    "{what}: footer {footer:?} below the window"
                );
                if mode == "100%" {
                    let content = rt
                        .elements()
                        .into_iter()
                        .find(|e| {
                            e.path.contains(&format!("/{panel}/"))
                                && e.key.as_deref() == Some("content")
                        })
                        .map(|e| e.rect);
                    if let Some(content) = content {
                        assert!(
                            content[3] > table[3],
                            "{what}: table {table:?} shows every row; want a long one"
                        );
                    }
                    // On one line, the centre sits midway between the info and the actions.
                    let (info, centre, tools) = (
                        rect("panel-info"),
                        rect("panel-centre"),
                        rect("panel-tools"),
                    );
                    let left = centre[0] - (info[0] + info[2]);
                    let right = tools[0] - (centre[0] + centre[2]);
                    let cy = |r: [f32; 4]| r[1] + r[3] / 2.0;
                    assert!(
                        (cy(info) - cy(centre)).abs() < 1.0 && (cy(tools) - cy(centre)).abs() < 1.0,
                        "{what}: not one line"
                    );
                    assert!(
                        (left - right).abs() < 1.0,
                        "{what}: centre {centre:?} not midway between {info:?} and {tools:?}"
                    );
                    assert!(
                        files[0] < templates[0],
                        "{what}: files left, templates right"
                    );
                }
            }
        }
    }

    /// #80: the picker and the legend by pointer: the trigger, ‹ ›, a month; the help button,
    /// and a click outside to close.
    #[test]
    fn month_picker_and_legend_by_pointer() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(monthly_state(tmp.path()));
        click(&mut rt, "monthly-month-button", 0.1);
        assert!(read(&mut rt, |s| s.monthly.month_picker.open));
        // Past its pop-in: a surface still at no opacity takes no presses.
        rt.frame(0.4);
        click(&mut rt, "next-year", 0.45);
        click(&mut rt, "month-3", 0.5);
        assert_eq!(
            read(&mut rt, |s| (s.monthly.year, s.monthly.month)),
            (2027, 3)
        );
        assert!(!read(&mut rt, |s| s.monthly.month_picker.open));
        click(&mut rt, "prev-month", 0.6);
        assert_eq!(
            read(&mut rt, |s| (s.monthly.year, s.monthly.month)),
            (2027, 2)
        );
        click(&mut rt, "next-month", 0.7);
        // #107: no This month button; t does it.
        assert!(rt.find("this-month").is_none());
        press(&mut rt, "t");
        let today = read(&mut rt, |s| s.db().today());
        assert_eq!(
            read(&mut rt, |s| (s.monthly.year, s.monthly.month)),
            (today.year(), chrono::Datelike::month(&today.0))
        );

        click(&mut rt, "legend-button", 0.9);
        rt.frame(1.3);
        assert!(read(&mut rt, |s| s.legend));
        // The help button sits round at the panel's top right; Export… is in its footer (#107).
        let help = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("legend-button"))
            .unwrap();
        assert!(help.path.contains("/panel-tools/"), "{}", help.path);
        assert!(
            (help.rect[2] - help.rect[3]).abs() < 0.5,
            "round: {:?}",
            help.rect
        );
        let export = element(&rt, "monthly-export");
        assert!(export.path.contains("/panel-files/"), "{}", export.path);
        assert!(
            export.rect[1] > help.rect[1] + help.rect[3],
            "under the grid"
        );
        click(&mut rt, "legend-scrim", 1.4);
        assert!(!read(&mut rt, |s| s.legend));
    }

    /// #80 follow-up: on the grid and the day view, at 100% and 200% zoom and in a 640 pt
    /// window, the help button sits in the panel's toolbar above the table, never over it, and
    /// its legend opens anchored to it (under it, or over it on a short window), inside the
    /// window.
    #[test]
    fn help_button_sits_in_the_toolbar_and_its_legend_fits() {
        fn attendance(d: &std::path::Path) -> State {
            attendance_state(d, "2026-11-11")
        }
        type Screen = (
            &'static str,
            fn(&std::path::Path) -> State,
            &'static str,
            &'static str,
        );
        let screens: [Screen; 2] = [
            ("monthly", monthly_state, "monthly-panel", "monthly-table"),
            (
                "attendance",
                attendance,
                "attendance-panel",
                "attendance-table",
            ),
        ];
        for (what, make, panel, table) in screens {
            for (zoom, size) in [(100, ui::WINDOW), (200, ui::WINDOW), (100, (640.0, 800.0))] {
                let how = format!("{what} at {zoom}% in {size:?}");
                let tmp = tempfile::tempdir().unwrap();
                let mut s = make(tmp.path());
                s.settings.zoom = zoom;
                let mut rt = runtime_at(s, size);
                press(&mut rt, "i");
                rt.settle_all();
                rt.frame(1.0);
                let els = rt.elements();
                let get = |key: &str| {
                    els.iter()
                        .find(|e| e.key.as_deref() == Some(key))
                        .unwrap_or_else(|| panic!("{how}: no {key}"))
                };
                let window = els.iter().map(|e| e.rect).fold([0.0f32; 2], |w, r| {
                    if r[0] == 0.0 && r[1] == 0.0 {
                        [w[0].max(r[2]), w[1].max(r[3])]
                    } else {
                        w
                    }
                });
                let help = get("legend-button");
                assert!(
                    help.path.contains(&format!("/{panel}/")),
                    "{how}: {}",
                    help.path
                );
                let t = get(table).rect;
                let b = help.rect;
                assert!(
                    b[1] + b[3] <= t[1] + 0.5,
                    "{how}: the button {b:?} is over the table {t:?}"
                );
                let c = get("legend-content").rect;
                assert!(
                    c[0] >= -0.5
                        && c[1] >= -0.5
                        && c[0] + c[2] <= window[0] + 0.5
                        && c[1] + c[3] <= window[1] + 0.5,
                    "{how}: the legend {c:?} leaves the window {window:?}"
                );
                // Under the button, or over it when the window has no room below.
                assert!(
                    c[1] >= b[1] + b[3] - 0.5 || c[1] + c[3] <= b[1] + 0.5,
                    "{how}: the legend {c:?} covers its button {b:?}"
                );
                assert!(
                    (c[0] + c[2] - (b[0] + b[2])).abs() < 1.0 || c[0] + c[2] >= window[0] - 16.0,
                    "{how}: the legend lines up with its button's right edge"
                );
            }
        }
    }

    /// #80: the legend's chips are the grid's chips: the same widget, the same colours.
    #[test]
    fn legend_chips_match_the_grid() {
        use std::collections::BTreeMap;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = monthly_state(tmp.path());
        s.legend = true;
        let mut rt = runtime(s);
        rt.settle_all();
        rt.frame(1.0);
        let els = rt.elements();
        // Each chip's code and fill, in the grid and in the legend.
        let chips = |inside: &str| -> BTreeMap<String, rune::Color> {
            els.iter()
                .filter(|e| e.key.as_deref() == Some("chip") && e.path.contains(inside))
                .filter_map(|c| {
                    let label = els.iter().find(|t| {
                        t.path.starts_with(&format!("{}/", c.path)) && t.text.is_some()
                    })?;
                    Some((label.text.clone()?, c.fill))
                })
                .collect()
        };
        let grid = chips("/monthly-table/");
        let legend = chips("/legend-content/");
        for code in ["P", "A", "WO", "HO", "–"] {
            assert_eq!(legend.get(code), grid.get(code), "{code}");
            assert!(grid.contains_key(code), "the fixture's November has {code}");
        }
        for code in [
            "P", "OS", "H", "HDPL", "HDCO", "PL", "CO", "WO", "HO", "A", "–",
        ] {
            assert!(legend.contains_key(code), "the legend lacks {code}");
        }
        let shown: Vec<_> = els.iter().filter_map(|e| e.text.as_deref()).collect();
        for rule in [
            "Red leave is loss of pay",
            "– not marked counts as absent",
            "Payable = Total − Absent",
        ] {
            assert!(shown.contains(&rule), "the legend lacks \"{rule}\"");
        }
        assert!(
            !shown.iter().any(|t| t.starts_with("P present")),
            "the paragraph under the title is gone"
        );
    }

    /// #80: the picker and the legend pop in by `theme::motion` and land within 200 ms;
    /// under Reduce Motion they come and go at once.
    #[test]
    fn month_picker_and_legend_motion() {
        for reduced in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let mut rt = runtime(monthly_state(tmp.path()));
            if reduced {
                rt.update(|s, _| s.set_reduced_motion(true));
            }
            rt.settle_all();
            rt.frame(0.0);
            for (key, content) in [
                ("D", "monthly-month-content"),
                ("Esc", "monthly-month-content"),
                ("i", "legend-content"),
                ("Esc", "legend-content"),
            ] {
                rt.key(key_event(key));
                rt.frame(0.0);
                rt.frame(0.05);
                let a = pose(&rt);
                let e = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some(content));
                if reduced {
                    assert!(a.iter().all(|e| !e.5), "{key}: something is leaving");
                    rt.frame(0.1);
                    poses_match(&a, &pose(&rt)).unwrap_or_else(|e| panic!("{key} moves:\n{e}"));
                } else {
                    let e = e.expect("open, or still leaving");
                    assert!(e.opacity < 1.0, "{key}: {content} fades");
                    rt.frame(theme::motion::MAX - 0.05);
                    let a = pose(&rt);
                    rt.settle_all();
                    rt.frame(0.0);
                    poses_match(&a, &pose(&rt))
                        .unwrap_or_else(|e| panic!("{key} still moves at 200 ms:\n{e}"));
                }
            }
        }
    }

    /// Changing a day in the day view shows in the grid's cell and totals.
    #[test]
    fn a_day_marked_in_the_day_view_shows_in_the_grid() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = monthly_state(tmp.path());
        let row = first_active(&s);
        let r = s.monthly.rows[row].clone();
        let unmarked = r
            .days
            .iter()
            .position(|d| *d == worksy_core::ReportDay::Unmarked);
        // Mark a working day absent (or, if all are marked, the 2nd) through the day view.
        let day = unmarked.unwrap_or(1);
        s.open_grid_day(row, day);
        s.attendance.status = AttendanceStatus::Absent;
        s.save_attendance_form(&mut rune::Tx::default());
        s.go(Section::Monthly);
        // Coming back shows this month (#107); the marked day is November's.
        s.show_month(2026, 11);
        let after = &s.monthly.rows[row];
        assert!(matches!(
            &after.days[day],
            worksy_core::ReportDay::Record(rec) if rec.status == AttendanceStatus::Absent
        ));
        assert_eq!(after.payable_days(), after.total_days - after.count.absent);
    }

    #[test]
    fn export_dialog_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = monthly_state(tmp.path());
        s.open_attendance_export();
        assert!(s.export.unmarked > 0, "November has unmarked days");
        assert_snapshot("export_all", s);
    }

    #[test]
    fn export_employees_scope_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = monthly_state(tmp.path());
        s.open_attendance_export();
        s.export.picker.set_kind(export::Kind::Employees);
        let id = s.export.picker.employees[1].id;
        s.export.picker.toggle(id);
        assert_snapshot("export_employees", s);
    }

    /// x opens the export, s changes the scope, j/x pick rows, y saves through the save
    /// dialog with the month and scope in the file name.
    #[test]
    fn export_by_keyboard() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(monthly_state(&tmp.path().join("data")));
        press(&mut rt, "x");
        assert_eq!(
            read(&mut rt, |s| s.export.what),
            Some(export::What::Attendance(2026, 11))
        );
        rt.update(|s, _| keymap::tests::assert_no_clash("export", &keymap::active(s)));

        // All employees warns about the unmarked days before anything is saved.
        assert!(rt.find("export-unmarked").is_some());

        // s twice: Employees. y with nothing picked asks for a pick.
        press(&mut rt, "s");
        press(&mut rt, "s");
        assert_eq!(
            read(&mut rt, |s| s.export.picker.kind),
            export::Kind::Employees
        );
        press(&mut rt, "y");
        assert!(rt.file_dialog().is_none());
        assert!(rt.find("export-error").is_some());

        // j x picks the 2nd employee; j x the 3rd; x again unpicks it.
        press(&mut rt, "j");
        press(&mut rt, "x");
        press(&mut rt, "j");
        press(&mut rt, "x");
        press(&mut rt, "x");
        let (one, name) = read(&mut rt, |s| {
            let c = &s.export.picker.employees[1];
            (c.id, c.name.clone())
        });
        assert_eq!(
            read(&mut rt, |s| s.export.picker.scope()),
            Some(worksy_core::Scope::Employees(vec![one]))
        );

        // y builds it and opens the save dialog with the suggested name.
        press(&mut rt, "y");
        let file_name = format!(
            "attendance_2026-11_{}.xlsx",
            name.to_lowercase().replace(' ', "-")
        );
        assert_eq!(
            rt.file_dialog()
                .map(|(kind, o)| (kind, o.file_name.clone())),
            Some((FileDialogKind::Save, Some(file_name)))
        );
        let out = tmp.path().join("out.xlsx");
        rt.resolve_file_dialog(Some(out.clone())).unwrap();
        rt.frame(0.1);
        let want = read(&mut rt, |s| {
            s.db()
                .attendance_export(2026, 11, &worksy_core::Scope::Employees(vec![one]))
                .unwrap()
                .xlsx
        });
        // The workbook's timestamp differs; its cells don't.
        let cells = |xlsx: Vec<u8>| {
            use calamine::Reader;
            let mut wb = calamine::Xlsx::new(std::io::Cursor::new(xlsx)).unwrap();
            let name = wb.sheet_names()[0].clone();
            wb.worksheet_range(&name).unwrap()
        };
        let got = cells(std::fs::read(&out).unwrap());
        assert_eq!(got.height(), 2, "the header and the one employee");
        assert_eq!(got, cells(want));
        assert_eq!(read(&mut rt, |s| s.export.what), None, "saving closes it");
        assert!(toast_text(&mut rt).unwrap().starts_with("Exported to"));

        // f switches to the internal grid (#69): one sheet, one row per employee.
        press(&mut rt, "x");
        assert_eq!(
            read(&mut rt, |s| s.export.layout),
            export::Layout::Payroll,
            "payroll is the default"
        );
        press(&mut rt, "f");
        assert_eq!(read(&mut rt, |s| s.export.layout), export::Layout::Grid);
        press(&mut rt, "y");
        let grid = tmp.path().join("grid.xlsx");
        rt.resolve_file_dialog(Some(grid.clone())).unwrap();
        rt.frame(0.2);
        {
            use calamine::Reader;
            let xlsx = std::fs::read(&grid).unwrap();
            let wb = calamine::Xlsx::new(std::io::Cursor::new(xlsx)).unwrap();
            assert_eq!(wb.sheet_names(), ["Attendance 2026-11"]);
        }
        // The next export starts on payroll again; f only changes attendance.
        press(&mut rt, "x");
        assert_eq!(read(&mut rt, |s| s.export.layout), export::Layout::Payroll);
        press(&mut rt, "Esc");
        rt.update(|s, _| s.open_export(export::What::Employees));
        rt.frame(0.3);
        press(&mut rt, "f");
        assert_eq!(read(&mut rt, |s| s.export.layout), export::Layout::Payroll);
        assert!(rt.find("export-layout").is_none());

        // Esc cancels.
        press(&mut rt, "Esc");
        assert_eq!(read(&mut rt, |s| s.export.what), None);
    }

    /// Signed in on the Exports page: attendance starts at November 2026, leave at 2026.
    fn exports_state(dir: &std::path::Path) -> State {
        let mut s = monthly_state(dir);
        s.leave.year = 2026;
        s.go(Section::Exports);
        s
    }

    /// #106: in Mocha and Latte, each row's Export… is a filled button, not a ghost one.
    #[test]
    fn exports_page_snapshot() {
        use worksy_core::Theme;
        for (theme, name) in [(Theme::Mocha, "exports"), (Theme::Latte, "exports_latte")] {
            let tmp = tempfile::tempdir().unwrap();
            let mut s = exports_state(tmp.path());
            s.settings.theme = theme;
            let rt = assert_snapshot_at(name, s, ui::WINDOW);
            let buttons: Vec<_> = rt
                .elements()
                .into_iter()
                .filter(|e| e.key.as_deref() == Some("export") && e.path.contains("/rows/"))
                .collect();
            assert_eq!(buttons.len(), 5, "{name}: one per row");
            let table = element(&rt, "table").fill;
            for b in buttons {
                // Opaque and unlike the table behind it. On the selected row, whose fill is the
                // button's, the button's shadow outline shows it.
                assert!(
                    b.fill.a > 0.5 && b.fill != table,
                    "{name}: {} has no fill",
                    b.path
                );
            }
        }
    }

    /// #106: clicking a row's Export… or Enter on the selected row opens that row's export, and
    /// a Tab-focused Export… opens with Enter.
    #[test]
    fn exports_row_button_click_and_enter() {
        use export::What;
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(exports_state(&tmp.path().join("data")));
        rt.settle_all();
        rt.frame(0.0);
        let row_button = |rt: &Runtime<State>, i: usize| {
            let e = rt
                .elements()
                .into_iter()
                .find(|e| {
                    e.key.as_deref() == Some("export") && e.path.contains(&format!("/export-{i}/"))
                })
                .unwrap_or_else(|| panic!("no Export… on row {i}"));
            (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0)
        };
        let close = |rt: &mut Runtime<State>| {
            press(rt, "Esc");
            rt.settle_all();
            rt.frame(0.3);
            assert_eq!(read(rt, |s| (s.exports.ask, s.export.what)), (None, None));
        };

        // Click: Leave asks its year, Employees opens straight away.
        let (x, y) = row_button(&rt, 2);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        assert_eq!(read(&mut rt, |s| s.exports.ask), Some(What::Leave(2026)));
        close(&mut rt);
        let (x, y) = row_button(&rt, 1);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        assert_eq!(read(&mut rt, |s| s.export.what), Some(What::Employees));
        close(&mut rt);

        // Enter on the selected row.
        rt.update(|s, _| s.exports.cursor.row = 3);
        press(&mut rt, "Enter");
        assert_eq!(read(&mut rt, |s| s.export.what), Some(What::CompOff));
        close(&mut rt);

        // Tab to an Export… button, then Enter presses it.
        let focused = |rt: &mut Runtime<State>| {
            let mut f = None;
            rt.update(|_, tx| f = tx.focused().map(str::to_owned));
            f
        };
        for _ in 0..30 {
            if focused(&mut rt).as_deref() == Some("export") {
                break;
            }
            rt.key(rune::KeyEvent::from(rune::Key::Tab));
            rt.frame(0.05);
        }
        assert_eq!(
            focused(&mut rt).as_deref(),
            Some("export"),
            "Tab reaches Export…"
        );
        press(&mut rt, "Enter");
        assert!(
            read(&mut rt, |s| s.exports.ask.is_some()
                || s.export.what.is_some()),
            "Enter on a focused Export… opens it"
        );
    }

    /// The month, year and scope steps of an export (#81), in `theme`.
    fn export_steps(
        dir: &std::path::Path,
        theme: worksy_core::Theme,
    ) -> [(&'static str, State); 3] {
        let state = |step: &str| {
            let dir = dir.join(format!("{theme:?}-{step}"));
            std::fs::create_dir(&dir).unwrap();
            let mut s = exports_state(&dir);
            s.settings.theme = theme;
            s
        };
        let mut month = state("month");
        month.pick_export(0);
        let mut year = state("year");
        year.pick_export(2);
        let mut scope = state("scope");
        scope.pick_export(0);
        scope.continue_export();
        [
            ("export_period", month),
            ("export_period_year", year),
            ("export_scope", scope),
        ]
    }

    /// #81: each step blurs the page behind it, with Cancel at the bottom left and Continue or
    /// Export at the bottom right.
    #[test]
    fn export_dialogs_snapshots_blur_and_buttons() {
        use worksy_core::Theme;
        let tmp = tempfile::tempdir().unwrap();
        for theme in [Theme::Mocha, Theme::Latte] {
            for (name, s) in export_steps(tmp.path(), theme) {
                let suffix = if theme == Theme::Latte { "_latte" } else { "" };
                let rt = assert_snapshot_at(&format!("{name}{suffix}"), s, ui::WINDOW);
                let what = format!("{name}{suffix}");
                assert!(
                    rt.elements().iter().any(|e| e.backdrop_blur > 0.0),
                    "{what}: the page behind blurs"
                );
                let key = if name == "export_scope" {
                    "export-dialog"
                } else {
                    "export-period-dialog"
                };
                let panel = element(&rt, key).rect;
                let cancel = element(&rt, "form-cancel").rect;
                let go = element(&rt, "form-save").rect;
                assert!(
                    (cancel[0] - panel[0] - 16.0).abs() < 1.0,
                    "{what}: Cancel {cancel:?} not at the left of {panel:?}"
                );
                assert!(
                    (panel[0] + panel[2] - (go[0] + go[2]) - 16.0).abs() < 1.0,
                    "{what}: the primary {go:?} not at the right of {panel:?}"
                );
                if name != "export_scope" {
                    assert_eq!(
                        element(&rt, "modal-title").text.as_deref(),
                        Some(if name == "export_period" {
                            "Pick the month to export"
                        } else {
                            "Pick the year to export"
                        })
                    );
                    assert_eq!(
                        element(&rt, "modal-subtitle").text.as_deref(),
                        Some("Then choose who to export")
                    );
                }
            }
        }
    }

    /// #81: Enter on Attendance, pick a month, Enter, everyone, Enter, and the saved file is
    /// the payroll format.
    #[test]
    fn attendance_export_with_enter_saves_payroll() {
        use export::What;
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(exports_state(&tmp.path().join("data")));
        let ask = |rt: &mut Runtime<State>| read(rt, |s| s.exports.ask);
        press(&mut rt, "Enter");
        assert_eq!(
            ask(&mut rt),
            Some(What::Attendance(2026, 11)),
            "the Monthly report's month"
        );
        for (key, month) in [("←", 10), ("←", 9), ("→", 10), ("H", 9), ("L", 10)] {
            press(&mut rt, key);
            assert_eq!(ask(&mut rt), Some(What::Attendance(2026, month)), "{key}");
        }
        press(&mut rt, "Enter");
        assert_eq!(
            read(&mut rt, |s| (s.export.what, s.export.picker.kind)),
            (Some(What::Attendance(2026, 10)), export::Kind::All)
        );
        press(&mut rt, "Enter");
        let want = read(&mut rt, |s| {
            s.db()
                .attendance_export(2026, 10, &worksy_core::Scope::All)
                .unwrap()
        });
        assert_eq!(
            rt.file_dialog().map(|(_, o)| o.file_name.clone()),
            Some(Some(want.file_name.clone()))
        );
        let out = tmp.path().join("out.xlsx");
        rt.resolve_file_dialog(Some(out.clone())).unwrap();
        rt.frame(0.1);
        use calamine::Reader;
        let mut wb: calamine::Xlsx<_> = calamine::open_workbook(&out).unwrap();
        let mut want = calamine::Xlsx::new(std::io::Cursor::new(want.xlsx)).unwrap();
        assert_eq!(wb.sheet_names()[0], "Summary", "payroll");
        assert_eq!(wb.sheet_names(), want.sheet_names());
        for n in wb.sheet_names() {
            assert_eq!(
                wb.worksheet_range(&n).unwrap(),
                want.worksheet_range(&n).unwrap()
            );
        }
    }

    /// #81: the dropdown picks a month, Esc closes its list before the dialog, and Enter on a
    /// focused Cancel cancels.
    #[test]
    fn export_period_dropdown_and_cancel() {
        use export::What;
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(exports_state(&tmp.path().join("data")));
        let ask = |rt: &mut Runtime<State>| read(rt, |s| s.exports.ask);
        press(&mut rt, "Enter");
        rt.settle_all();
        rt.frame(0.05);
        let trigger = |rt: &Runtime<State>| element_by_role(rt, "combobox");
        let (x, y) = trigger(&rt);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        assert!(read(&mut rt, |s| s.exports.picking));
        rt.update(|s, _| keymap::tests::assert_no_clash("period list", &keymap::active(s)));
        press(&mut rt, "Esc");
        assert!(!read(&mut rt, |s| s.exports.picking));
        assert!(ask(&mut rt).is_some(), "the dialog stays");

        // By keyboard: Shift+Tab to Cancel, again to the field, Space opens it. Down from the
        // current month (the list is newest first) is the month before.
        let back = || {
            let mut ev = rune::KeyEvent::from(rune::Key::Tab);
            ev.mods.shift = true;
            ev
        };
        press(&mut rt, "Esc");
        press(&mut rt, "Enter");
        rt.key(back());
        rt.key(back());
        rt.frame(0.2);
        press(&mut rt, "Space");
        assert!(read(&mut rt, |s| s.exports.picking), "Space opens the list");
        press(&mut rt, "↓");
        press(&mut rt, "Enter");
        assert_eq!(ask(&mut rt), Some(What::Attendance(2026, 10)));
        assert!(!read(&mut rt, |s| s.exports.picking));
        press(&mut rt, "Enter");
        assert_eq!(
            read(&mut rt, |s| s.export.what),
            Some(What::Attendance(2026, 10)),
            "Enter continues after picking"
        );
        press(&mut rt, "Esc");

        // Shift+Tab from Continue is Cancel.
        rt.settle_all();
        rt.frame(0.25);
        press(&mut rt, "Enter");
        rt.settle_all();
        rt.frame(0.25);
        rt.key(back());
        rt.frame(0.3);
        rt.update(|_, tx| assert_eq!(tx.focused(), Some("form-cancel")));
        press(&mut rt, "Enter");
        assert_eq!(
            read(&mut rt, |s| (s.exports.ask, s.export.what)),
            (None, None)
        );
    }

    /// The centre of the first element with `role`.
    fn element_by_role(rt: &Runtime<State>, role: &str) -> (f32, f32) {
        let r = rt
            .elements()
            .into_iter()
            .find(|e| e.role == role && !e.exiting)
            .unwrap_or_else(|| panic!("no {role}"))
            .rect;
        (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
    }

    /// Every export starts from the Exports page by keyboard (attendance and leave after their
    /// month or year) and saves the workbook its screen's Export… builds.
    #[test]
    fn exports_page_by_keyboard() {
        use export::What;
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(exports_state(&tmp.path().join("data")));
        rt.update(|s, _| keymap::tests::assert_no_clash("exports page", &keymap::active(s)));
        // Every sheet's cells: the workbook's timestamp differs, its cells don't.
        let cells = |xlsx: Vec<u8>| {
            use calamine::Reader;
            let mut wb = calamine::Xlsx::new(std::io::Cursor::new(xlsx)).unwrap();
            wb.sheet_names()
                .into_iter()
                .map(|n| wb.worksheet_range(&n).unwrap())
                .collect::<Vec<_>>()
        };
        let all = [
            What::Attendance(2026, 10),
            What::Employees,
            What::Leave(2027),
            What::CompOff,
            What::Flags,
        ];
        for (i, what) in all.into_iter().enumerate() {
            if i > 0 {
                press(&mut rt, "j");
            }
            press(&mut rt, if i % 2 == 0 { "x" } else { "Enter" });
            match what {
                What::Attendance(..) => {
                    assert_eq!(
                        read(&mut rt, |s| s.exports.ask),
                        Some(What::Attendance(2026, 11)),
                        "the grid's month first"
                    );
                    rt.update(|s, _| keymap::tests::assert_no_clash("period", &keymap::active(s)));
                    press(&mut rt, "H");
                    press(&mut rt, "y");
                }
                What::Leave(_) => {
                    assert_eq!(read(&mut rt, |s| s.exports.ask), Some(What::Leave(2026)));
                    press(&mut rt, "L");
                    press(&mut rt, "y");
                }
                _ => assert_eq!(read(&mut rt, |s| s.exports.ask), None),
            }
            assert_eq!(read(&mut rt, |s| s.export.what), Some(what));
            press(&mut rt, "y");
            let want = read(&mut rt, |s| {
                let (db, all) = (s.db(), &worksy_core::Scope::All);
                match what {
                    What::Attendance(y, m) => db.attendance_export(y, m, all),
                    What::Employees => db.employee_export(all),
                    What::Leave(y) => db.leave_export(y, all),
                    What::CompOff => db.comp_off_export(all),
                    What::Flags => db.flag_export(all),
                }
                .unwrap()
            });
            assert_eq!(
                rt.file_dialog()
                    .map(|(kind, o)| (kind, o.file_name.clone())),
                Some((FileDialogKind::Save, Some(want.file_name.clone())))
            );
            let out = tmp.path().join(&want.file_name);
            rt.resolve_file_dialog(Some(out.clone())).unwrap();
            rt.frame(0.1);
            assert_eq!(
                cells(std::fs::read(&out).unwrap()),
                cells(want.xlsx),
                "{what:?}"
            );
            assert_eq!(read(&mut rt, |s| s.export.what), None, "saving closes it");
        }

        // Esc cancels the month step.
        press(&mut rt, "g");
        press(&mut rt, "g");
        press(&mut rt, "x");
        assert!(rt.find("export-period-dialog").is_some());
        press(&mut rt, "Esc");
        assert_eq!(
            read(&mut rt, |s| (s.exports.ask, s.export.what)),
            (None, None)
        );
    }

    /// Signed in on the fixture's dashboard for 2026-12-02, with two records deleted, an open
    /// flag and half a comp-off day left for employee 3.
    fn dashboard_state(dir: &std::path::Path) -> State {
        let mut s = agencies_state(dir);
        let db = s.db();
        db.set_today(Some("2026-12-02".parse().unwrap()));
        let day = db
            .attendance_by_date("2026-12-02".parse().unwrap())
            .unwrap();
        for r in day.rows.iter().filter_map(|r| r.record.as_ref()).take(2) {
            db.delete_attendance(r.id, "admin").unwrap();
        }
        db.conn()
            .execute(
                "INSERT INTO attendance_flags (employee_id, date, reason, created_at, updated_at) \
                 VALUES (5, '2026-12-01', 'Left early', '2026-12-01 18:00:00', '2026-12-01 18:00:00')",
                [],
            )
            .unwrap();
        db.credit_comp_off(3, "2026-11-20".parse().unwrap(), 0.5, "Overtime", "admin")
            .unwrap();
        s.go(Section::Dashboard);
        s
    }

    #[test]
    fn dashboard_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let s = dashboard_state(tmp.path());
        let d = s.dashboard.data.as_ref().unwrap();
        assert_eq!(d.unmarked.len(), 2);
        assert_eq!(d.open_flags.len(), 1);
        assert!(d.low.iter().any(|l| l.employee_id == 3 && l.low_comp_off()));
        assert_snapshot("dashboard", s);
    }

    /// The fixture's dashboard with today pinned to `date`.
    fn dashboard_on(dir: &std::path::Path, date: &str) -> State {
        let mut s = agencies_state(dir);
        s.db().set_today(Some(date.parse().unwrap()));
        s.go(Section::Dashboard);
        s
    }

    /// #56: nothing marked yet (a Thursday), everyone marked, and a Sunday. The partly marked
    /// day is [`dashboard_snapshot`].
    #[test]
    fn dashboard_day_snapshots() {
        for (name, date) in [
            ("dashboard_nothing_marked", "2026-12-03"),
            ("dashboard_fully_marked", "2026-12-01"),
            ("dashboard_weekly_off", "2026-12-06"),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let s = dashboard_on(tmp.path(), date);
            let d = s.dashboard.data.clone().unwrap();
            let rt = assert_snapshot_at(name, s, ui::WINDOW);
            let text = |key: &str| {
                rt.elements()
                    .iter()
                    .find(|e| e.path.ends_with(key) && e.role == "text")
                    .and_then(|e| e.text.clone())
            };
            match date {
                "2026-12-03" => {
                    assert!(d.by_status.is_empty());
                    assert_eq!(
                        text("overview-note").as_deref(),
                        Some("19 employees not marked yet")
                    );
                    assert!(rt.find("mark-now").is_some());
                    assert!(rt.find("status-bar").is_none(), "nothing to break down");
                    assert_eq!(d.attendance_percent(), Some(0.0));
                }
                "2026-12-01" => {
                    assert!(d.unmarked.is_empty());
                    assert!(rt.find("mark-now").is_none());
                    assert!(rt.find("status-bar").is_some());
                    // Every group is in the legend, empty ones too.
                    assert!(rt.find("legend-Holiday").is_some());
                }
                _ => {
                    assert_eq!(
                        text("overview-note").as_deref(),
                        Some("Today is a weekly off.")
                    );
                    assert_eq!(d.attendance_percent(), None);
                    assert!(rt.find("mark-now").is_none());
                }
            }
        }
    }

    /// #56: every header button, tile and card goes to its screen by key and by click; the
    /// attendance ones to today's day view.
    #[test]
    fn dashboard_tiles_and_buttons_by_keyboard() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(dashboard_state(tmp.path()));
        let today: worksy_core::models::Date = "2026-12-02".parse().unwrap();
        let mut t = 0.1;
        let mut check = |rt: &mut Runtime<State>, what: &str, want: Section| {
            rt.update(|s, _| {
                assert_eq!(s.route, Route::Shell(want), "{what}");
                if want == Section::Attendance {
                    assert_eq!(s.attendance.date, today, "{what}");
                    assert_eq!(s.attendance.form, None, "{what}");
                }
                // Back for the next one, the day view on another date.
                s.attendance.date = "2026-11-11".parse().unwrap();
                s.go(Section::Dashboard);
            });
            t += 0.1;
            rt.frame(t);
        };
        let to = [
            ("m", "mark-attendance", Section::Attendance),
            ("c", "open-calendar", Section::Calendar),
            ("1", "tile-employees", Section::Employees),
            ("2", "tile-agencies", Section::Agencies),
            ("3", "tile-attendance", Section::Attendance),
            ("4", "tile-flags", Section::Flags),
            ("l", "card-leave", Section::Leave),
            ("x", "card-exports", Section::Exports),
        ];
        for (key, _, want) in to {
            press(&mut rt, key);
            check(&mut rt, key, want);
        }
        for (_, el, want) in to
            .into_iter()
            .chain([("", "mark-now", Section::Attendance)])
        {
            rt.update(|_, tx| tx.scroll_into_view_in("dashboard-scroll", el));
            // Lands the page's rise (#65) first: the button has not been drawn yet.
            rt.settle_all();
            rt.frame(0.0);
            click(&mut rt, el, 0.1);
            check(&mut rt, el, want);
        }
    }

    /// The heading's rule (#79 follow-up): a short one-line subtitle is centred under the
    /// title; a longer note is left-aligned at the top of the body, in line with the fields.
    #[test]
    fn long_notes_sit_left_at_the_top_of_the_body() {
        type Open = fn(&std::path::Path) -> State;
        let cases: [(&str, Open); 3] = [
            ("copy-day", |d| {
                let mut s = copy_state(d);
                s.open_copy_day();
                s
            }),
            ("export", |d| {
                let mut s = monthly_state(d);
                s.open_attendance_export();
                s
            }),
            ("confirm", |d| {
                let mut s = attendance_state(d, "2026-11-11");
                s.ask_delete_attendance(23);
                s
            }),
        ];
        let tmp = tempfile::tempdir().unwrap();
        for (key, open) in cases {
            let dir = tmp.path().join(key);
            std::fs::create_dir(&dir).unwrap();
            let mut rt = runtime(open(&dir));
            rt.settle_all();
            rt.frame(0.0);
            let panel = element(&rt, &format!("{key}-dialog")).rect;
            let note = element(&rt, "modal-note");
            assert!(
                note.path.contains(&format!("{key}-dialog/body/")),
                "{key}: {}",
                note.path
            );
            assert!(
                (note.rect[0] - (panel[0] + 16.0)).abs() < 0.5,
                "{key}: note {:?} not at the body's left in {panel:?}",
                note.rect
            );
            assert!(rt.find("modal-subtitle").is_none(), "{key}: no subtitle");
            let title = element(&rt, "modal-title").rect;
            assert!(
                note.rect[1] >= title[1] + title[3],
                "{key}: note under the title"
            );
        }
    }

    /// Confirm, search and `?` open on the shared centred heading too (#79 follow-up); search
    /// and `?` keep their close button, which closes them.
    #[test]
    fn confirm_search_and_help_use_the_centred_header() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = attendance_state(tmp.path(), "2026-11-11");
        s.ask_delete_attendance(23);
        let mut rt = runtime(s);
        let centred = |rt: &mut Runtime<State>, key: &str| {
            rt.settle_all();
            rt.frame(0.0);
            let panel = element(rt, &format!("{key}-dialog")).rect;
            let title = element(rt, "modal-title");
            assert!(
                title.path.contains(&format!("{key}-dialog/header")),
                "{}",
                title.path
            );
            let mid = |r: [f32; 4]| r[0] + r[2] / 2.0;
            assert!(
                (mid(title.rect) - mid(panel)).abs() < 1.0,
                "{key}: title not centred"
            );
        };
        centred(&mut rt, "confirm");
        assert!(
            rt.find("confirm-dialog/header/close").is_none(),
            "confirm says no with Cancel"
        );
        click(&mut rt, "confirm-cancel", 0.0);
        for (key, overlay) in [
            ("search", keymap::Overlay::Search),
            ("help", keymap::Overlay::Help),
        ] {
            rt.update(move |s, _| s.overlay = Some(overlay));
            rt.frame(0.0);
            centred(&mut rt, key);
            click(&mut rt, &format!("{key}-dialog/header/close"), 0.0);
            assert_eq!(read(&mut rt, |s| s.overlay), None, "{key}: × closes it");
        }
    }
    #[test]
    fn search_overlay_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = dashboard_state(tmp.path());
        s.search.query = TextEdit::new("le");
        s.update_search();
        s.overlay = Some(keymap::Overlay::Search);
        assert!(s.search.found.len() > 2);
        assert_snapshot("search", s);
    }

    /// #75: in the search field, ↓ ↓ ↑ moves the selection and Enter opens the second result,
    /// with no Esc first; PgDn/PgUp move a page and stop at the ends.
    #[test]
    fn search_arrows_move_while_typing() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(dashboard_state(tmp.path()));
        press(&mut rt, "Ctrl+K");
        press(&mut rt, "e");
        let (found, typing) = read(&mut rt, |s| {
            (s.search.found.clone(), s.search.query.text.clone())
        });
        assert_eq!(typing, "e");
        let page = read(&mut rt, search::visible_rows);
        assert!(found.len() > page + 1, "{} results", found.len());
        let row = |rt: &mut Runtime<State>| read(rt, |s| s.search.cursor.row);
        press(&mut rt, "PgDn");
        assert_eq!(row(&mut rt), page);
        press(&mut rt, "PgDn");
        assert_eq!(row(&mut rt), (2 * page).min(found.len() - 1));
        press(&mut rt, "PgUp");
        press(&mut rt, "PgUp");
        assert_eq!(row(&mut rt), 0);
        press(&mut rt, "↑");
        assert_eq!(row(&mut rt), 0, "stops at the top, as the lists do");
        for k in ["↓", "↓", "↑"] {
            press(&mut rt, k);
        }
        assert_eq!(row(&mut rt), 1);
        assert_eq!(
            read(&mut rt, |s| s.search.query.text.clone()),
            "e",
            "the arrows typed nothing"
        );
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.overlay, None);
            match found[1].jump {
                search::Jump::Screen(x) => assert_eq!(s.route, Route::Shell(x)),
                search::Jump::Employee(id) => assert_eq!(
                    s.employees
                        .cursor
                        .pick(&s.employees.list)
                        .unwrap()
                        .employee
                        .id,
                    id
                ),
                search::Jump::Agency(id) => {
                    assert_eq!(s.agencies.cursor.pick(&s.agencies.agencies).unwrap().id, id)
                }
                other => panic!("search never finds {other:?}"),
            }
        });
    }

    /// #75: outside the search, ↑/↓ in a text field are the field's: the list doesn't move.
    #[test]
    fn arrows_stay_with_other_text_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(agencies_state(tmp.path()));
        press(&mut rt, "/");
        for k in ["↓", "↓", "PgDn", "↑"] {
            press(&mut rt, k);
        }
        rt.update(|s, _| {
            assert_eq!(s.agencies.cursor.row, 0);
            assert_eq!(s.agencies.query.text, "");
        });
    }

    /// #75: the search's hint row is one line inside the dialog's padding at 100%, 200% and
    /// 300%, in a 1280 and a 640 point wide window, dropping hints rather than wrapping.
    #[test]
    fn search_hints_fit_on_one_line() {
        let tmp = tempfile::tempdir().unwrap();
        for width in [1280.0, 640.0] {
            for zoom in [100u16, 200, 300] {
                let dir = tmp.path().join(format!("{width}-{zoom}"));
                std::fs::create_dir(&dir).unwrap();
                let mut s = dashboard_state(&dir);
                s.settings.zoom = zoom;
                let mut rt = runtime_at(s, (width, 800.0));
                press(&mut rt, "Ctrl+K");
                // Lands the dialog's pop (#65) on the next frame.
                rt.settle_all();
                rt.frame(0.0);
                let at = |key: &str| rt.presented(key).unwrap().0;
                let (body, hints) = (at("search-body"), at("search-keys"));
                let field = at("search-query");
                let what = format!("{width}pt at {zoom}%");
                let shown: Vec<_> = rt
                    .elements()
                    .iter()
                    .filter(|e| {
                        e.path.contains("/search-keys/")
                            && e.key.as_deref().is_some_and(|k| k.starts_with("hint-"))
                    })
                    .map(|e| e.rect)
                    .collect();
                assert!(!shown.is_empty(), "{what}: ↑↓ select at least");
                if (width, zoom) == (1280.0, 100) {
                    assert_eq!(shown.len(), keymap::SEARCH_HINTS.len(), "every hint fits");
                }
                // The field's edges are the body's padding.
                for r in &shown {
                    assert!(
                        r[0] >= field[0] - 0.5 && r[0] + r[2] <= field[0] + field[2] + 0.5,
                        "{what}: {r:?} outside {field:?}"
                    );
                    assert!(
                        (r[1] - shown[0][1]).abs() < 0.5,
                        "{what}: {r:?} on another line"
                    );
                }
                assert!(hints[3] <= 16.5, "{what}: {hints:?} is one line");
                assert!(
                    hints[1] + hints[3] <= body[1] + body[3] + 0.5,
                    "{what}: {hints:?} below {body:?}"
                );
                // The dialog, hint row included, stays in the window: the table gives up rows.
                let scale = 100.0 / f32::from(zoom);
                let dialog = at("search-dialog");
                assert!(
                    dialog[1] >= -0.5 && dialog[1] + dialog[3] <= 800.0 * scale + 0.5,
                    "{what}: {dialog:?} outside the window"
                );
                assert!(
                    hints[1] + hints[3] <= dialog[1] + dialog[3] - 15.5,
                    "{what}: {hints:?} not inside {dialog:?}'s padding"
                );
            }
        }
    }

    /// The dashboard's counts are the day view's and the flag page's; its keys and Ctrl+K jump
    /// to the screen that deals with a row.
    #[test]
    fn dashboard_and_search_by_keyboard() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(dashboard_state(tmp.path()));
        let (unmarked, by_status, flags) = read(&mut rt, |s| {
            let d = s.dashboard.data.clone().unwrap();
            (d.unmarked, d.by_status, d.flags)
        });

        // j then Enter: today's attendance form for the second unmarked employee.
        press(&mut rt, "j");
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.route, Route::Shell(Section::Attendance));
            assert_eq!(s.attendance.date, "2026-12-02".parse().unwrap());
            assert_eq!(s.attendance.form, Some(unmarked[1].employee_id));
            // The same counts as the day view.
            let l = &s.attendance.list;
            assert_eq!(
                l.iter().filter(|r| r.record.is_none()).count(),
                unmarked.len()
            );
            for (status, n) in &by_status {
                let got = l
                    .iter()
                    .filter(|r| r.record.as_ref().is_some_and(|r| r.status == *status))
                    .count();
                assert_eq!(got, *n, "{status:?}");
            }
        });

        // f to the flag panel, Enter reviews the flag.
        press(&mut rt, "Esc");
        press(&mut rt, "Esc");
        rt.update(|s, _| s.go(Section::Dashboard));
        rt.frame(0.1);
        press(&mut rt, "f");
        assert_eq!(
            read(&mut rt, |s| s.dashboard.focus),
            dashboard::Focus::Flags
        );
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.route, Route::Shell(Section::Flags));
            assert_eq!(s.flags.counts, flags);
            let id = s.flags.cursor.pick(&s.flags.list).unwrap().flag.id;
            assert_eq!(s.flags.review, Some(id));
        });

        // f again to the low balances: employee 3's comp-off history.
        press(&mut rt, "Esc");
        press(&mut rt, "Esc");
        rt.update(|s, _| s.go(Section::Dashboard));
        rt.frame(0.2);
        let row = read(&mut rt, |s| {
            let d = s.dashboard.data.as_ref().unwrap();
            d.low.iter().position(|l| l.employee_id == 3).unwrap()
        });
        press(&mut rt, "f");
        press(&mut rt, "f");
        for _ in 0..row {
            press(&mut rt, "j");
        }
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            let low_pl = s.route == Route::Shell(Section::Leave);
            if low_pl {
                assert_eq!(s.leave.ledger, Some(3));
            } else {
                assert_eq!(s.route, Route::Shell(Section::CompOffs));
                assert_eq!(s.comp_offs.employee, Some(3));
            }
        });
        // The ledger or history is a modal: Esc before the search.
        press(&mut rt, "Esc");

        // Ctrl+K: type an employee's name, Enter selects them on the employee page.
        let (id, name) = read(&mut rt, |s| {
            let e = s.db().employees("", None).unwrap().pop().unwrap().employee;
            (e.id, e.full_name)
        });
        press(&mut rt, "Ctrl+K");
        for c in name.chars().filter(|c| !c.is_whitespace()) {
            press(&mut rt, &c.to_string());
        }
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.overlay, None);
            assert_eq!(s.route, Route::Shell(Section::Employees));
            let e = s.employees.cursor.pick(&s.employees.list).unwrap();
            assert_eq!(e.employee.id, id);
        });

        // An agency, picked with Ctrl+N past the screens that also match.
        let agency = read(&mut rt, |s| s.db().agencies("").unwrap().remove(0));
        press(&mut rt, "Ctrl+K");
        for c in agency.name.chars().filter(|c| !c.is_whitespace()) {
            press(&mut rt, &c.to_string());
        }
        let at = read(&mut rt, |s| {
            s.search
                .found
                .iter()
                .position(|f| f.jump == search::Jump::Agency(agency.id))
                .unwrap()
        });
        for _ in 0..at {
            press(&mut rt, "Ctrl+N");
        }
        press(&mut rt, "Enter");
        rt.update(|s, _| {
            assert_eq!(s.route, Route::Shell(Section::Agencies));
            assert_eq!(
                s.agencies.cursor.pick(&s.agencies.agencies).unwrap().id,
                agency.id
            );
        });

        // A screen, by a few of its letters; Esc, then j/k and Enter work too.
        press(&mut rt, "Ctrl+K");
        for c in ["f", "l", "g"] {
            press(&mut rt, c);
        }
        press(&mut rt, "Esc");
        press(&mut rt, "G");
        press(&mut rt, "g");
        press(&mut rt, "g");
        press(&mut rt, "Enter");
        assert_eq!(read(&mut rt, |s| s.route), Route::Shell(Section::Flags));
    }

    /// Unmarked days after today are blank in the grid, not highlighted as unmarked.
    #[test]
    fn unmarked_future_days_are_blank() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = monthly_state(tmp.path());
        s.db().set_today(Some("2026-11-18".parse().unwrap()));
        s.load_month();
        let row = first_active(&s);
        let id = s.monthly.rows[row].employee_id;
        // The fixture has records up to the 30th; its unmarked days after the 18th are future.
        let days = &s.monthly.rows[row].days;
        let future = (18..days.len())
            .find(|&d| days[d] == worksy_core::ReportDay::Future)
            .expect("an unmarked day after the 18th");
        let past = 0;
        assert!(matches!(days[past], worksy_core::ReportDay::Calendar(_)));
        let mut rt = runtime(s);
        rt.settle_all();
        let cell = |rt: &Runtime<State>, day: usize| {
            let at = format!("emp-{id}/d{}/cell/", day + 1);
            rt.elements()
                .iter()
                .find(|e| e.path.contains(&at) && e.role == "text")
                .map(|e| e.text.clone())
        };
        let fill = |rt: &Runtime<State>, day: usize| {
            let at = format!("emp-{id}/d{}/cell", day + 1);
            rt.elements()
                .iter()
                .find(|e| e.path.ends_with(&at))
                .map(|e| e.fill)
        };
        assert_eq!(cell(&rt, future), None, "no chip");
        // No unmarked highlight; a weekly off or holiday keeps its column's shade.
        let t = theme::tokens_of(worksy_core::Theme::Mocha);
        let f = fill(&rt, future).unwrap();
        assert!(f.a == 0.0 || f == t.off_day, "not highlighted: {f:?}");
        // A past day shows its code.
        assert!(matches!(cell(&rt, past), Some(Some(code)) if !code.is_empty()));
    }

    /// #57: PNGs of every screen in every flavour at 100% and 200% zoom, for the PR, in
    /// `$SHOTS`: `SHOTS=/tmp/shots cargo test -p worksy screenshots -- --ignored`. Needs a GPU.
    #[test]
    #[ignore]
    fn screenshots() {
        use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
        use worksy_core::Theme;
        let out = PathBuf::from(std::env::var_os("SHOTS").expect("SHOTS=<folder>"));
        std::fs::create_dir_all(&out).unwrap();
        type Make = fn(&std::path::Path) -> State;
        let screens: [(&str, Make); 14] = [
            ("login", fresh_state),
            ("dashboard", dashboard_state),
            ("attendance", |d| attendance_state(d, "2026-11-11")),
            ("attendance-edit", |d| {
                let mut s = attendance_state(d, "2026-11-11");
                s.open_attendance_form(23);
                s.attendance.status = AttendanceStatus::CompOff;
                s
            }),
            ("monthly", monthly_state),
            ("employees", employees_state),
            ("agencies", agencies_state),
            ("leave", leave_state),
            ("comp-offs", comp_off_state),
            ("holidays", holiday_state),
            ("flags", flags_state),
            ("exports", exports_state),
            ("profile", profile_state),
            ("search", |d| {
                let mut s = dashboard_state(d);
                s.search.query = TextEdit::new("le");
                s.update_search();
                s.overlay = Some(keymap::Overlay::Search);
                s
            }),
        ];
        let gpu = Gpu::headless();
        let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        let (w, h) = ui::WINDOW;
        let target = Offscreen::new(&gpu.device, w as u32, h as u32);
        for flavour in Theme::ALL {
            for zoom in [100u16, 200] {
                for (name, make) in screens {
                    let tmp = tempfile::tempdir().unwrap();
                    let mut s = make(tmp.path());
                    s.settings.theme = flavour;
                    s.settings.zoom = zoom;
                    let mut rt = runtime(s);
                    rt.settle_all();
                    rt.frame(5.0);
                    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt);
                    let file = out.join(format!("{}-{zoom}-{name}.png", flavour.as_str()));
                    write_png(&file, w as u32, h as u32, &target.read(&gpu.device)).unwrap();
                }
            }
        }
    }

    /// Window sizes tiling WMs give (#62): full HD, a half and a third tile, and a short strip.
    const TILES: [(&str, (f32, f32)); 4] = [
        ("1920", (1920.0, 1080.0)),
        ("half", (960.0, 1080.0)),
        ("third", (640.0, 1080.0)),
        ("short", (1280.0, 400.0)),
    ];

    /// The responsive screens: snapshot name, state, main table and its panel.
    type Screen = (
        &'static str,
        fn(&std::path::Path) -> State,
        &'static str,
        &'static str,
    );
    const RESPONSIVE: [Screen; 4] = [
        (
            "attendance",
            |d| attendance_state(d, "2026-11-11"),
            "attendance-table",
            "attendance-panel",
        ),
        (
            "employees",
            employees_state,
            "employee-table",
            "employee-panel",
        ),
        ("leave", leave_state, "leave-table", "leave-panel"),
        ("monthly", monthly_state, "monthly-table", "monthly-panel"),
    ];

    fn element(rt: &Runtime<State>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .unwrap_or_else(|| panic!("no element {key}"))
    }

    /// Nothing draws outside the window: an element is inside its nearest clipping ancestor
    /// (sideways too, unless that one scrolls sideways), and one with none is inside the window.
    fn assert_inside_window(rt: &Runtime<State>, (w, h): (f32, f32), what: &str) {
        let els = rt.elements();
        let clips: Vec<_> = els
            .iter()
            .filter(|e| e.clips && e.key.as_deref() != Some("root"))
            .collect();
        for e in els
            .iter()
            .filter(|e| !e.exiting && e.rect[2] * e.rect[3] > 0.0)
        {
            let r = e.rect;
            let clip = clips
                .iter()
                .filter(|c| e.path.starts_with(&format!("{}/", c.path)))
                .max_by_key(|c| c.path.len());
            let (o, sideways_only) = match clip {
                None => ([0.0, 0.0, w, h], false),
                Some(c) if c.scroll_axes[0] => continue,
                Some(c) => (c.rect, c.scroll_axes[1]),
            };
            let x_in = r[0] >= o[0] - 0.5 && r[0] + r[2] <= o[0] + o[2] + 0.5;
            let y_in = sideways_only || (r[1] >= o[1] - 0.5 && r[1] + r[3] <= o[1] + o[3] + 0.5);
            assert!(x_in && y_in, "{what}: {} {r:?} outside {o:?}", e.path);
        }
    }

    /// The main table spans its panel, and either shows every row or reaches the panel's
    /// bottom: no empty space under it while rows are hidden.
    fn assert_table_fills(rt: &Runtime<State>, table: &str, panel: &str, what: &str) {
        let (t, p) = (element(rt, table).rect, element(rt, panel).rect);
        let table_path = element(rt, table).path;
        const PAD: f32 = 16.0;
        assert!(
            (t[0] + t[2] - (p[0] + p[2] - PAD)).abs() < 1.0,
            "{what}: {table} {t:?} short of {panel}'s right edge {p:?}"
        );
        let content = rt
            .elements()
            .into_iter()
            .find(|e| e.path.starts_with(&table_path) && e.key.as_deref() == Some("content"))
            .unwrap()
            .rect;
        // + the table's line-wide padding each side.
        let full = content[3] + 2.0 * theme::LINE;
        // The panel always ends just under its table.
        assert!(
            (t[1] + t[3] - (p[1] + p[3] - PAD)).abs() < 1.0,
            "{what}: {panel} {p:?} runs on past {table} {t:?}"
        );
        // A footer sits on the page under the panel (#117); the panel then reaches it.
        let end = rt
            .find(widgets::FOOTER)
            .map(|_| element(rt, widgets::FOOTER).rect)
            .filter(|f| f[1] >= p[1] + p[3])
            .map_or(p, |f| {
                assert!(
                    (f[1] - (p[1] + p[3] + theme::PANEL_FOOTER_GAP)).abs() < 1.0,
                    "{what}: footer {f:?} not just under {panel} {p:?}"
                );
                f
            });
        if full > t[3] + 0.5 {
            // Rows hidden: the panel (and its footer) reaches the page's bottom, or past it when
            // the table is down to its few rows and the page scrolls.
            let body = element(rt, "page-body").rect;
            assert!(
                end[1] + end[3] > body[1] + body[3] - widgets::DEPTH_ROOM - 1.0,
                "{what}: rows hidden but {panel} {p:?} stops above the page's bottom {body:?}"
            );
        } else {
            assert!(
                (t[3] - full).abs() < 1.0,
                "{what}: {table} {t:?} taller than its rows"
            );
        }
    }

    /// #62: Attendance, Employees, Leave and the Monthly report at a full-HD window, half and
    /// third tiles and a short strip: snapshots, nothing outside the window, tables filling.
    #[test]
    fn responsive_layout_at_tile_sizes() {
        let tmp = tempfile::tempdir().unwrap();
        for (screen, state, table, panel) in RESPONSIVE {
            for (tile, size) in TILES {
                let what = format!("{screen} {tile}");
                let dir = tmp.path().join(&what);
                std::fs::create_dir(&dir).unwrap();
                let rt = assert_snapshot_at(&format!("{screen}_{tile}"), state(&dir), size);
                assert_inside_window(&rt, size, &what);
                assert_table_fills(&rt, table, panel, &what);
            }
        }
    }

    /// Below 800 points the sidebar is an overlay: Ctrl+B or Space e opens it, Esc, the scrim
    /// or picking a section closes it. Wider, it is always there.
    #[test]
    fn narrow_sidebar_toggles() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime_at(employees_state(tmp.path()), (640.0, 1080.0));
        rt.settle_all();
        let shown = |rt: &Runtime<State>| rt.find("nav-attendance").is_some();
        assert!(!shown(&rt) && rt.find("nav-toggle").is_some());
        press(&mut rt, "Ctrl+B");
        rt.settle_all();
        assert!(shown(&rt), "Ctrl+B opens it");
        assert_inside_window(&rt, (640.0, 1080.0), "overlay");
        press(&mut rt, "Esc");
        rt.settle_all();
        assert!(!shown(&rt), "Esc closes it");
        press(&mut rt, "Space");
        press(&mut rt, "e");
        rt.settle_all();
        assert!(shown(&rt), "Space e opens it");
        click(&mut rt, "nav-attendance", 1.0);
        rt.settle_all();
        assert!(!shown(&rt), "picking a section closes it");
        assert_eq!(
            read(&mut rt, |s| s.route),
            Route::Shell(Section::Attendance)
        );
        click(&mut rt, "nav-toggle", 2.0);
        rt.settle_all();
        assert!(shown(&rt), "the toggle opens it");
        rt.set_viewport((1280.0, 1080.0), 1.0);
        rt.frame(3.0);
        rt.settle_all();
        assert!(
            shown(&rt) && rt.find("nav-toggle").is_none(),
            "wide: a plain sidebar"
        );
    }

    /// Low-priority columns go below 1200 points; the edit form still has their values.
    #[test]
    fn medium_hides_low_priority_columns() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime_at(employees_state(tmp.path()), (960.0, 1080.0));
        rt.settle_all();
        let titles = |rt: &Runtime<State>| -> Vec<String> {
            rt.elements().into_iter().filter_map(|e| e.text).collect()
        };
        assert!(!titles(&rt).iter().any(|t| t == "Email" || t == "Phone"));
        press(&mut rt, "Enter");
        rt.settle_all();
        assert!(
            rt.find("employee-email").is_some(),
            "the form keeps the email"
        );
        press(&mut rt, "Esc");
        press(&mut rt, "Esc");
        rt.set_viewport((1920.0, 1080.0), 1.0);
        rt.frame(1.0);
        rt.settle_all();
        assert!(titles(&rt).iter().any(|t| t == "Email"));
    }

    /// Resizing from 1920 to a 640 third tile and back keeps the selected row in view, on
    /// every list that fills the window.
    #[test]
    fn resize_keeps_the_selected_row_in_view() {
        let tmp = tempfile::tempdir().unwrap();
        for (screen, state, table, _) in RESPONSIVE {
            let dir = tmp.path().join(screen);
            std::fs::create_dir(&dir).unwrap();
            let mut rt = runtime_at(state(&dir), (1920.0, 1080.0));
            rt.settle_all();
            press(&mut rt, "G");
            rt.settle_all();
            let selected = read(&mut rt, |s| match screen {
                "attendance" => format!("att-{}", s.attendance.list.last().unwrap().employee_id),
                "employees" => format!("employee-{}", s.employees.list.last().unwrap().employee.id),
                "leave" => format!("leave-{}", s.leave.list.last().unwrap().employee_id),
                _ => format!("emp-{}", s.monthly.rows.last().unwrap().employee_id),
            });
            let in_view = |rt: &Runtime<State>| {
                let t = element(rt, table).path;
                let view = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.path.starts_with(&t) && e.key.as_deref() == Some("viewport"))
                    .unwrap()
                    .rect;
                let r = rt
                    .presented(&selected)
                    .unwrap_or_else(|| panic!("{screen}: no {selected}"))
                    .0;
                r[1] >= view[1] - 0.5 && r[1] + r[3] <= view[1] + view[3] + 0.5
            };
            assert!(in_view(&rt), "{screen}: G shows the last row");
            for (i, size) in [(640.0, 1080.0), (640.0, 500.0), (1920.0, 1080.0)]
                .into_iter()
                .enumerate()
            {
                rt.set_viewport(size, 1.0);
                for f in 0..30 {
                    rt.frame(1.0 + i as f64 + f64::from(f) / 60.0);
                }
                rt.settle_all();
                assert!(in_view(&rt), "{screen}: last row out of view at {size:?}");
            }
        }
    }

    /// The actions the motion tests run (#65): sections, rows, a form, the help, a confirm,
    /// the search, a toast, and back through three sections to the dashboard's first load.
    const MOTION_KEYS: [&str; 25] = [
        "J", "K", "j", "j", "G", "n", "Esc", "Esc", "e", "Esc", "Esc", "?", "Esc", "d", "d", "Esc",
        "Ctrl+k", "Esc", "Esc", "Ctrl+=", "Ctrl+0", "K", "K", "K", "K",
    ];

    /// The motion tests' start: agencies, on a day with marks to fill the attendance bar, with
    /// the dashboard not loaded yet.
    fn motion_state(dir: &std::path::Path) -> State {
        let mut s = agencies_state(dir);
        s.db().set_today(Some("2026-12-02".parse().unwrap()));
        s.dashboard.data = None;
        s
    }

    /// Every element's place, fill, opacity and scale, whether it is leaving, and its text.
    type Pose = Vec<(String, [f32; 4], [f32; 4], f32, f32, bool, Option<String>)>;

    fn pose(rt: &Runtime<State>) -> Pose {
        rt.elements()
            .iter()
            .map(|e| {
                let c = e.fill;
                (
                    e.path.clone(),
                    e.rect,
                    [c.r, c.g, c.b, c.a],
                    e.opacity,
                    e.scale,
                    e.exiting,
                    e.text.clone(),
                )
            })
            .collect()
    }

    /// The same elements, each within half a point and 1% of the other's look.
    fn poses_match(a: &Pose, b: &Pose) -> Result<(), String> {
        if a.len() != b.len() {
            return Err(format!("{} elements, then {}", a.len(), b.len()));
        }
        let near = |p: &[f32], q: &[f32], d: f32| p.iter().zip(q).all(|(p, q)| (p - q).abs() <= d);
        for (x, y) in a.iter().zip(b) {
            if x.0 != y.0
                || !near(&x.1, &y.1, 0.5)
                || !near(&x.2, &y.2, 0.01)
                || !near(&[x.3, x.4], &[y.3, y.4], 0.01)
                || x.5 != y.5
                || x.6 != y.6
            {
                return Err(format!("{x:?}\nthen {y:?}"));
            }
        }
        Ok(())
    }

    /// Reduce Motion (#65), from the desktop or from Profile's switch (#64): after any action
    /// every element is already where it lands, and nothing is leaving. The dashboard's KPIs
    /// and attendance bar show in full on its first load, and the toast closes at once.
    #[test]
    fn reduced_motion_runs_no_animation() {
        for desktop in [true, false] {
            let how = if desktop {
                "the desktop"
            } else {
                "Profile's switch"
            };
            let tmp = tempfile::tempdir().unwrap();
            let mut rt = runtime(motion_state(tmp.path()));
            if desktop {
                rt.set_system_reduced_motion(true);
            } else {
                rt.update(|s, _| s.set_reduced_motion(true));
            }
            rt.settle_all();
            rt.frame(0.0);
            let still = |rt: &mut Runtime<State>, what: &str| {
                let a = pose(rt);
                rt.frame(0.05);
                if let Err(e) = poses_match(&a, &pose(rt)) {
                    panic!("reduced by {how}, after {what} something still moves:\n{e}");
                }
                assert!(
                    a.iter().all(|e| !e.5),
                    "reduced by {how}, after {what} something is leaving"
                );
            };
            for name in MOTION_KEYS {
                rt.key(key_event(name));
                rt.frame(0.0);
                still(&mut rt, name);
            }
            assert_eq!(read(&mut rt, |s| s.route), Route::Shell(Section::Dashboard));
            assert!(rt.find("status-bar").is_some() && rt.find("bar-rest").is_none());
            assert!(rt.find("toast").is_some());
            rt.frame(5.0);
            still(&mut rt, "the toast's timeout");
            assert!(rt.find("toast").is_none());
        }
    }

    /// Without Reduce Motion things move (#65), and 200 ms after any action everything is
    /// where it lands, so no key waits on an animation; the dashboard's count-up by
    /// [`theme::motion::COUNT`] (#84).
    #[test]
    fn motion_lands_within_200_ms() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(motion_state(tmp.path()));
        rt.settle_all();
        rt.frame(0.0);
        let mut moved = Vec::new();
        for name in MOTION_KEYS {
            rt.key(key_event(name));
            rt.frame(0.0);
            rt.frame(0.05);
            let dashboard = read(&mut rt, |s| {
                (s.route == Route::Shell(Section::Dashboard))
                    .then(|| s.dashboard.data.as_ref().unwrap().day.rows.len())
            });
            let shown = |key: &str| element(&rt, key);
            match name {
                "K" if let Some(employees) = dashboard => {
                    moved.push(shown("tile-value").text != Some(employees.to_string()));
                    moved.push(rt.find("bar-rest").is_some());
                }
                "J" => moved.push(shown("leave-scroll").opacity < 1.0),
                "n" => moved.push(shown("agency-form-dialog").opacity < 1.0),
                "Ctrl+=" => moved.push(shown("toast").opacity < 1.0),
                "j" => {
                    let mark = rt
                        .elements()
                        .into_iter()
                        .find(|e| e.key.as_deref() == Some("selection"))
                        .expect("the selected row's highlight");
                    moved.push(mark.rect[1] < mark.target[1]);
                }
                _ => {}
            }
            // The dashboard's first load counts up for longer (#84).
            let lands = if read(&mut rt, |s| s.dashboard.intro.is_some()) {
                theme::motion::COUNT
            } else {
                theme::motion::MAX
            };
            rt.frame(lands - 0.05);
            let a = pose(&rt);
            rt.settle_all();
            rt.frame(0.0);
            if let Err(e) = poses_match(&a, &pose(&rt)) {
                panic!("{name} still moves at 200 ms:\n{e}");
            }
        }
        assert_eq!(
            moved, [true; 7],
            "the page, the row twice, the form, the toast, the KPIs and the bar move"
        );
        // The toast fades out when it times out, and is gone by 200 ms.
        while read(&mut rt, |s| s.toast.is_some()) {
            rt.frame(0.01);
        }
        let toast = |rt: &Runtime<State>| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("toast"))
        };
        assert!(toast(&rt).is_some_and(|e| e.exiting && e.opacity > 0.0));
        rt.frame(theme::motion::MAX);
        assert!(toast(&rt).is_none());
    }

    /// #84: the dashboard's first load after a sign-in counts up for [`theme::motion::COUNT`],
    /// still going at 500 ms, while keys act at once. Leaving the page lands it, coming back
    /// shows the final values, and the next sign-in counts up again.
    #[test]
    fn dashboard_counts_up_once_per_sign_in() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(motion_state(tmp.path()));
        rt.settle_all();
        let total = |rt: &mut Runtime<State>| {
            read(rt, |s| {
                s.dashboard
                    .data
                    .as_ref()
                    .unwrap()
                    .day
                    .rows
                    .len()
                    .to_string()
            })
        };
        let value = |rt: &Runtime<State>| element(rt, "tile-value").text.unwrap();
        let counting = |rt: &mut Runtime<State>| read(rt, |s| s.dashboard.intro.is_some());
        rt.update(|s, _| s.go(Section::Dashboard));
        rt.frame(0.0);
        rt.frame(0.5);
        assert!(counting(&mut rt), "still counting at 500 ms");
        assert_ne!(value(&rt), total(&mut rt));
        press(&mut rt, "f");
        assert_eq!(
            read(&mut rt, |s| s.dashboard.focus),
            dashboard::Focus::Flags,
            "a key acts at once"
        );
        assert!(counting(&mut rt), "and the count goes on");
        rt.frame(theme::motion::COUNT);
        assert!(!counting(&mut rt));
        assert_eq!(value(&rt), total(&mut rt));

        press(&mut rt, "J");
        press(&mut rt, "K");
        assert!(!counting(&mut rt), "once per sign-in");

        rt.update(|s, _| {
            s.run(ui::Action::Logout);
            s.username = TextEdit::new("admin");
            s.password = TextEdit::new("fixture");
            s.login();
        });
        rt.frame(0.0);
        rt.frame(0.3);
        assert!(counting(&mut rt), "the next sign-in counts up again");
        press(&mut rt, "J");
        assert!(!counting(&mut rt), "leaving the page lands it");
        press(&mut rt, "K");
        assert!(!counting(&mut rt));
        assert_eq!(value(&rt), total(&mut rt), "back: the final values");
    }

    /// Holding j moves the selection, and its sliding highlight (#65), without falling behind:
    /// on a plain list and on the monthly grid with its frozen cells' highlights (#84).
    #[test]
    fn held_j_keeps_up() {
        let tmp = tempfile::tempdir().unwrap();
        // What, the state, how many j and where the selection is.
        type List = (
            &'static str,
            fn(&std::path::Path) -> State,
            u32,
            fn(&State) -> usize,
        );
        let lists: [List; 2] = [
            ("j", holiday_state, 24, |s| s.holidays.cursor.row),
            ("monthly j", monthly_state, 22, |s| s.monthly.cursor.row),
        ];
        for (what, state, n, row) in lists {
            let dir = tmp.path().join(what);
            std::fs::create_dir(&dir).unwrap();
            let mut rt = runtime(state(&dir));
            let start = std::time::Instant::now();
            for _ in 0..n {
                press(&mut rt, "j");
            }
            let per_key = start.elapsed() / n;
            assert_eq!(read(&mut rt, row), n as usize, "{what}");
            eprintln!("{what}: {per_key:?} per key");
            assert!(
                per_key < std::time::Duration::from_millis(250),
                "{what}: {per_key:?} per key"
            );
        }
    }

    /// Films `rt` as PNG frames at 60 fps into `$FRAMES`, for a GIF
    /// (`ffmpeg -framerate 60 -i $FRAMES/%04d.png out.gif`): after `lead` seconds, each key
    /// then `hold` seconds; "" holds with no key, and "skip" lets `hold` pass unfilmed. Needs a
    /// GPU.
    fn film(rt: &mut Runtime<State>, lead: f64, script: &[(&str, f64)]) {
        use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
        let out = PathBuf::from(std::env::var_os("FRAMES").expect("FRAMES=<folder>"));
        std::fs::create_dir_all(&out).unwrap();
        let gpu = Gpu::headless();
        let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        let (w, h) = ui::WINDOW;
        let target = Offscreen::new(&gpu.device, w as u32, h as u32);
        let mut n = 0;
        let mut shoot = |rt: &mut Runtime<State>, seconds: f64| {
            for _ in 0..(seconds * 60.0).round() as usize {
                rt.frame(1.0 / 60.0);
                renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, rt);
                let file = out.join(format!("{n:04}.png"));
                write_png(&file, w as u32, h as u32, &target.read(&gpu.device)).unwrap();
                n += 1;
            }
        };
        shoot(rt, lead);
        for &(key, hold) in script {
            match key {
                "skip" => {
                    rt.frame(hold);
                    continue;
                }
                "" => {}
                key => rt.key(key_event(key)),
            }
            shoot(rt, hold);
        }
    }

    /// Renders the main transitions (#65), the dashboard's first load last, into `$FRAMES`
    /// (see [`film`]).
    #[test]
    #[ignore = "needs a GPU; writes PNGs"]
    fn motion_frames() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(motion_state(tmp.path()));
        rt.settle_all();
        film(
            &mut rt,
            0.4,
            &[
                ("j", 0.25),
                ("j", 0.25),
                ("j", 0.25),
                ("k", 0.4),
                ("J", 0.5),
                ("K", 0.5),
                ("e", 0.6),
                ("Esc", 0.15),
                ("Esc", 0.5),
                ("Ctrl+=", 0.6),
                ("Ctrl+0", 0.6),
                ("skip", 3.8),
                ("", 0.6),
                // Back to the dashboard's first load: its KPIs count up and its bar fills in.
                ("K", 0.3),
                ("K", 0.3),
                ("K", 0.3),
                ("K", 1.4),
            ],
        );
    }

    /// The monthly grid's highlight (#84) moving down and up, then with the days scrolled
    /// under the frozen Name and Agency, into `$FRAMES` (see [`film`]).
    #[test]
    #[ignore = "needs a GPU; writes PNGs"]
    fn monthly_frames() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(monthly_state(tmp.path()));
        rt.settle_all();
        let mut script = vec![("j", 0.3), ("j", 0.3), ("j", 0.3), ("k", 0.3), ("k", 0.4)];
        script.extend([("l", 0.02); 25]);
        script.extend([("", 0.3), ("j", 0.3), ("j", 0.3), ("k", 0.5)]);
        film(&mut rt, 0.3, &script);
    }

    /// The dashboard's first load after a sign-in (#84): its KPIs count up and its bar fills
    /// in, into `$FRAMES` (see [`film`]).
    #[test]
    #[ignore = "needs a GPU; writes PNGs"]
    fn dashboard_frames() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(motion_state(tmp.path()));
        rt.settle_all();
        rt.update(|s, _| s.go(Section::Dashboard));
        film(&mut rt, 1.5, &[]);
    }

    /// #64: the profile page with what changes between runs (times, paths, the build) pinned.
    fn profile_state(dir: &std::path::Path) -> State {
        let mut s = signed_in(dir, Section::Profile);
        let a = s.profile.account.as_mut().unwrap();
        a.updated_at = "2026-12-01 09:00:00".parse().unwrap();
        a.last_sign_in = Some("2026-12-02 08:30:00".parse().unwrap());
        let i = s.profile.info.as_mut().unwrap();
        i.data_dir = "/home/admin/.local/share/worksy".into();
        i.last_backup = Some("Thu 3 Dec 07:15".into());
        i.version = env!("CARGO_PKG_VERSION").into();
        s
    }

    /// #64, #101: the profile page in Mocha, at 100% and at 200% zoom.
    #[test]
    fn profile_snapshots() {
        let tmp = tempfile::tempdir().unwrap();
        let s = profile_state(tmp.path());
        assert_eq!(s.settings.theme, worksy_core::Theme::Mocha);
        let rt = assert_snapshot_at("profile", s, ui::WINDOW);
        for card in ["account", "appearance", "data", "about", "keyboard"] {
            assert!(rt.find(&format!("{card}-card")).is_some(), "{card} card");
        }
        assert!(rt.find("about-version").is_some(), "about version");
        assert!(rt.find("about-authors").is_some(), "about authors");
        assert!(rt.find("about-git").is_none(), "no git revision line");
        assert!(rt.find("about-rune").is_none(), "no rune revision line");
        assert!(rt.find("records-employees").is_some(), "record counts");

        let big = tmp.path().join("200");
        std::fs::create_dir(&big).unwrap();
        let mut s = profile_state(&big);
        s.settings.zoom = 200;
        assert_snapshot_at("profile_200", s, ui::WINDOW);
    }

    #[test]
    fn version_and_doctor_report_revisions() {
        use clap::CommandFactory;
        let ver = Cli::command().render_version().to_string();
        assert!(ver.contains(worksy_core::version()), "{ver}");
        assert!(ver.contains(env!("WORKSY_GIT_REV")), "{ver}");
        assert!(ver.contains(env!("WORKSY_RUNE_REV")), "{ver}");

        let tmp = tempfile::tempdir().unwrap();
        let db = Db::create(&tmp.path().join("worksy.sqlite")).unwrap();
        drop(db);
        let report = worksy_core::doctor(tmp.path()).unwrap();
        let out = format_doctor(&report, &Ok(vec!["Test GPU".into()]));
        assert!(out.contains(worksy_core::version()), "{out}");
        assert!(out.contains(env!("WORKSY_GIT_REV")), "{out}");
        assert!(out.contains(env!("WORKSY_RUNE_REV")), "{out}");
    }

    /// #64: the profile page by keyboard alone. j/k move between the cards and Enter runs each
    /// card's action: the password modal, the next theme, a backup, a copy and the shortcuts.
    #[test]
    fn profile_keyboard_flow() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.toml");
        let s = signed_in(tmp.path(), Section::Profile).with_settings(Some(file.clone()));
        let mut rt = runtime(s);
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);
        let card = |rt: &mut Runtime<State>| read(rt, |s| s.profile.cursor.row);
        let typ = |rt: &mut Runtime<State>, t: &str| {
            for c in t.chars() {
                press(rt, &c.to_string());
            }
        };

        // Account: Enter opens the modal on its first field; Ctrl+Enter saves.
        assert_eq!(card(&mut rt), 0);
        assert!(
            rt.find("card-hint").is_some(),
            "the selected card says what Enter does"
        );
        press(&mut rt, "Enter");
        assert!(read(&mut rt, |s| s.form_open()), "password modal open");
        typ(&mut rt, "admin");
        press(&mut rt, "Esc");
        press(&mut rt, "Esc");
        assert!(!read(&mut rt, |s| s.form_open()), "Esc twice cancels");
        assert_eq!(read(&mut rt, |s| s.current_password.text.clone()), "");
        press(&mut rt, "Enter");
        typ(&mut rt, "admin");
        rt.update(|s, _| {
            s.new_password = TextEdit::new("s3cret12");
            s.repeat_password = TextEdit::new("s3cret12");
        });
        press(&mut rt, "Ctrl+Enter");
        assert!(!read(&mut rt, |s| s.form_open()), "saved and closed");
        assert_eq!(toast_text(&mut rt).as_deref(), Some("Password changed"));
        read(&mut rt, |s| s.db().login("admin", "s3cret12").unwrap());
        let shown = read(&mut rt, |s| s.profile.account.as_ref().unwrap().updated_at);
        let stored = read(&mut rt, |s| {
            s.db().all::<worksy_core::models::User>().unwrap()[0].updated_at
        });
        assert_eq!(shown, stored, "the page shows the new change time");

        // Appearance: the next flavour, saved.
        press(&mut rt, "j");
        assert_eq!(card(&mut rt), 1);
        press(&mut rt, "Enter");
        assert_eq!(
            read(&mut rt, |s| s.settings.theme),
            worksy_core::Theme::Macchiato
        );
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("theme = \"macchiato\"")
        );

        // Data: Enter backs up, and the page shows its time.
        press(&mut rt, "j");
        let before = std::fs::read_dir(tmp.path().join("backups")).map_or(0, |d| d.count());
        press(&mut rt, "Enter");
        let after = std::fs::read_dir(tmp.path().join("backups"))
            .unwrap()
            .count();
        assert_eq!(after, before + 1, "a new backup file");
        let shown = read(&mut rt, |s| {
            s.profile.info.as_ref().unwrap().last_backup.clone()
        });
        let want = crate::profile::local(worksy_core::last_backup(tmp.path()).unwrap());
        assert_eq!(shown.as_deref(), Some(want.as_str()));
        assert!(toast_text(&mut rt).unwrap().starts_with("Backed up to "));

        // About: Enter copies the build details.
        press(&mut rt, "j");
        press(&mut rt, "Enter");
        let copied = clipboard.text().expect("copied").to_string();
        assert!(
            copied.starts_with(&format!("Worksy {} (git ", env!("CARGO_PKG_VERSION"))),
            "{copied}"
        );
        assert!(copied.contains(env!("WORKSY_GIT_REV")), "{copied}");
        assert!(copied.contains(env!("WORKSY_RUNE_REV")), "{copied}");

        // Keyboard: Enter shows the shortcuts, which list the page's own keys.
        press(&mut rt, "j");
        press(&mut rt, "j");
        assert_eq!(card(&mut rt), 4, "j stops at the last card");
        press(&mut rt, "Enter");
        assert_eq!(read(&mut rt, |s| s.overlay), Some(keymap::Overlay::Help));
        let labels: Vec<String> = rt
            .elements()
            .iter()
            .filter_map(|e| e.text.clone())
            .collect();
        for l in ["Next card", "Previous card", "Use the selected card"] {
            assert!(labels.iter().any(|t| t == l), "? lists {l}");
        }
        press(&mut rt, "Esc");
        press(&mut rt, "k");
        assert_eq!(card(&mut rt), 3);
    }

    /// #64: the data folder's buttons, and reduced motion saved and restored.
    #[test]
    fn profile_data_buttons_and_reduced_motion() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.toml");
        let s = signed_in(tmp.path(), Section::Profile).with_settings(Some(file.clone()));
        // Taller than WINDOW: the theme picker wraps to two rows (#138), pushing Data down.
        let mut rt = runtime_at(s, (ui::WINDOW.0, ui::WINDOW.1 + 100.0));
        let clipboard = rune::clipboard::memory();
        rt.use_clipboard(&clipboard);

        click(&mut rt, "copy-data-dir", 0.1);
        assert_eq!(
            clipboard.text().map(|t| t.to_string()),
            Some(tmp.path().display().to_string())
        );
        click(&mut rt, "open-data-dir", 0.2);
        let asked: Vec<_> = rt
            .take_path_requests()
            .into_iter()
            .map(|r| r.path)
            .collect();
        assert_eq!(asked, [tmp.path().to_path_buf()]);
        click(&mut rt, "back-up-now", 0.3);
        assert!(read(&mut rt, |s| s
            .profile
            .info
            .as_ref()
            .unwrap()
            .last_backup
            .is_some()));

        assert!(!read(&mut rt, |s| s.settings.reduced_motion));
        click(&mut rt, "reduced-motion", 0.4);
        assert!(read(&mut rt, |s| s.settings.reduced_motion));
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("reduced_motion = true")
        );
        let restored = State::new(PathBuf::new(), None).with_settings(Some(file));
        assert!(restored.settings.reduced_motion, "kept across a restart");
    }

    /// Steps through `key` on `table` frame by frame (#84). On every frame each part of the
    /// selected row's `parts`-piece highlight (the row's own and each frozen cell's) stays inside that row
    /// and they share one top and height, so the frozen and scrolling columns move as one row,
    /// and every text in the table is drawn over them. On the monthly grid (#78) the same holds
    /// for the crosshair: the shaded days' parts of the row's band and the intersection move
    /// level with it, each column tint stays inside its own cell, all in one column at one left and width.
    /// Returns whether any of it moved.
    fn step_highlight(rt: &mut Runtime<State>, table: &str, key: &str, parts: usize) -> bool {
        let area = |a: [f32; 4], b: [f32; 4]| {
            let w = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
            let h = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
            w.max(0.0) * h.max(0.0)
        };
        // The row and the row's child (a cell, or the row's highlight) an element is in.
        let cell = |p: &str| {
            let rest = &p[p.find("/rows/")? + 6..];
            let mut parts = rest.split('/');
            Some((parts.next()?.to_owned(), parts.next()?.to_owned()))
        };
        let mut moved = false;
        rt.key(key_event(key));
        rt.frame(0.0);
        for f in 0..=15 {
            let what = format!("{table}, {key}, frame {f}");
            let els = rt.elements();
            let root = element(rt, table).path;
            let mine: Vec<_> = els
                .iter()
                .filter(|e| !e.exiting && e.path.starts_with(&format!("{root}/")))
                .collect();
            let header = mine
                .iter()
                .find(|e| e.key.as_deref() == Some("header"))
                .expect("the header row")
                .rect;
            let rows: Vec<_> = mine.iter().filter(|e| e.role == "row").collect();
            let marks: Vec<_> = mine
                .iter()
                .filter(|e| e.key.as_deref() == Some("selection"))
                .collect();
            assert_eq!(marks.len(), parts, "{what}: the highlight's parts");
            let tint = |k: &str| -> Vec<&&rune::ElementInfo> {
                mine.iter()
                    .filter(|e| e.key.as_deref() == Some(k))
                    .collect()
            };
            let (columns, cross) = (tint("column"), tint("cross"));
            assert!(cross.len() <= 1, "{what}: {} intersections", cross.len());
            // Each tint inside the grid cell it is drawn in, never over the header.
            for m in columns.iter().chain(&cross) {
                let v = m.visible;
                moved |= m.rect != m.target;
                if v[2] * v[3] < 0.5 {
                    continue;
                }
                let home = &m.path[..m.path.find("/cell/").expect("in a day cell")];
                let cell = mine.iter().find(|e| e.path == home).expect("its cell");
                assert!(
                    area(cell.rect, v) > v[2] * v[3] - 0.5,
                    "{what}: {} at {v:?} outside its cell {:?}",
                    m.path,
                    cell.rect
                );
                assert!(area(header, v) < 0.5, "{what}: {} over the header", m.path);
            }
            let day = |p: &str| cell(p).map(|c| c.1);
            if let Some(first) = columns.first() {
                for c in &columns {
                    let (a, b) = (c.visible, first.visible);
                    assert_eq!(day(&c.path), day(&first.path), "{what}: one column");
                    assert!(
                        (a[0] - b[0]).abs() < 0.5 && (a[2] - b[2]).abs() < 0.5,
                        "{what}: {} at {a:?}, {} at {b:?}: not one column",
                        c.path,
                        first.path
                    );
                }
            }
            let shaded = tint("row-tint");
            for m in marks.iter().chain(&cross).chain(&shaded) {
                let v = m.visible;
                if v[2] * v[3] < 0.5 {
                    continue;
                }
                let over: Vec<_> = rows
                    .iter()
                    .filter(|r| area(r.visible, v) > 0.5)
                    .map(|r| r.path.as_str())
                    .collect();
                assert!(
                    over.len() == 1 && m.path.starts_with(&format!("{}/", over[0])),
                    "{what}: {} at {v:?} over rows {over:?}",
                    m.path
                );
                assert!(area(header, v) < 0.5, "{what}: {} over the header", m.path);
                let first = marks[0].visible;
                assert!(
                    (v[1] - first[1]).abs() < 0.5 && (v[3] - first[3]).abs() < 0.5,
                    "{what}: {} at {v:?}, {} at {first:?}: not one row",
                    m.path,
                    marks[0].path
                );
                moved |= m.rect != m.target;
            }
            for t in mine.iter().filter(|e| e.role == "text") {
                let v = t.visible;
                if v[2] * v[3] < 0.5 {
                    continue;
                }
                let at = rt.elements_at(v[0] + v[2] / 2.0, v[1] + v[3] / 2.0);
                let text = at
                    .iter()
                    .position(|p| p.path() == t.path)
                    .unwrap_or_else(|| panic!("{what}: {} {:?} not drawn", t.path, t.text));
                let above = &at[..text];
                // Under a frozen cell: hidden by it, as it should be.
                let mine = cell(&t.path);
                if above.iter().any(|p| {
                    cell(p.path()).is_some_and(|c| Some(&c) != mine.as_ref() && c.1 != "highlight")
                }) {
                    continue;
                }
                assert!(
                    above.iter().all(|p| !matches!(
                        p.key(),
                        Some("selection" | "row-tint" | "column" | "cross")
                    )),
                    "{what}: {:?} in {:?} under the highlight",
                    t.text,
                    mine
                );
            }
            rt.frame(1.0 / 60.0);
        }
        moved
    }

    /// #84: the selected row's highlight slides under the cells and inside its row, on the
    /// monthly grid with its frozen Name and Agency, scrolled sideways too, and on a plain table.
    /// #78: on the grid j and k, and h and l, move the crosshair the same way.
    #[test]
    fn highlight_slides_inside_its_row() {
        let tmp = tempfile::tempdir().unwrap();
        let mut rt = runtime(monthly_state(tmp.path()));
        rt.settle_all();
        rt.frame(0.0);
        for key in ["j", "j", "k", "l", "l", "h"] {
            assert!(
                step_highlight(&mut rt, "monthly-table", key, 3),
                "{key} slides"
            );
        }
        // Far enough right that the days scroll under the frozen columns.
        for _ in 0..25 {
            press(&mut rt, "l");
        }
        rt.settle_all();
        let stuck = rt
            .elements()
            .into_iter()
            .any(|e| e.key.as_deref() == Some("name") && e.stuck > 0.0);
        assert!(stuck, "the grid scrolled under its frozen columns");
        for key in ["j", "k", "l", "h"] {
            assert!(
                step_highlight(&mut rt, "monthly-table", key, 3),
                "{key} slides"
            );
        }

        let plain = tmp.path().join("plain");
        std::fs::create_dir(&plain).unwrap();
        let mut rt = runtime(employees_state(&plain));
        rt.settle_all();
        rt.frame(0.0);
        for key in ["j", "j", "k"] {
            assert!(
                step_highlight(&mut rt, "employee-table", key, 1),
                "{key} slides"
            );
        }
    }

    #[test]
    fn every_screen_uses_embedded_font_and_never_clips_ui_text() {
        type Open = fn(&std::path::Path) -> State;
        let screens: [(&str, Open); 35] = [
            ("first_run", |d| State::new(d.to_path_buf(), None)),
            ("refused", |d| {
                State::refused(d.to_path_buf(), "Database corrupt".into())
            }),
            ("login", fresh_state),
            ("forced_change", forced_state),
            ("dashboard", dashboard_state),
            ("attendance", |d| attendance_state(d, "2026-11-11")),
            ("attendance_legend", |d| {
                let mut s = attendance_state(d, "2026-11-11");
                s.legend = true;
                s
            }),
            ("attendance_edit", |d| {
                let mut s = attendance_state(d, "2026-11-11");
                let id = s.attendance.list[0].employee_id;
                s.open_attendance_form(id);
                s
            }),
            ("attendance_history", |d| {
                let mut s = attendance_state(d, "2026-11-11");
                s.show_history(24);
                s
            }),
            ("copy_day", |d| {
                let mut s = copy_state(d);
                s.open_copy_day();
                s
            }),
            ("monthly", monthly_state),
            ("monthly_picker", |d| {
                let mut s = monthly_state(d);
                s.monthly.month_picker.open = true;
                s.monthly.month_picker.year = 2026;
                s
            }),
            ("monthly_legend", |d| {
                let mut s = monthly_state(d);
                s.legend = true;
                s
            }),
            ("employees", employees_state),
            ("employees_inactive", |d| {
                let mut s = employees_state(d);
                s.set_employee_status(employees::StatusFilter::Inactive);
                s
            }),
            ("employee_edit", |d| {
                let mut s = employees_state(d);
                let first = s.employees.list[0].clone();
                s.open_employee_form(Some(&first));
                s
            }),
            ("employee_deactivate", |d| {
                let mut s = employees_state(d);
                let first = s.employees.list[0].clone();
                s.ask_delete_employee(&first);
                s.employees.exit_date = TextEdit::new("2026-12-01");
                s
            }),
            ("employee_transfer", |d| {
                let mut s = employees_state(d);
                let first = s.employees.list[0].clone();
                s.open_transfer_form(&first);
                s.employees.transfer_date = TextEdit::new("2026-11-16");
                s
            }),
            ("agencies", agencies_state),
            ("agency_edit", |d| {
                let mut s = agencies_state(d);
                let first = s.agencies.agencies[0].clone();
                s.open_agency_form(Some(&first));
                s
            }),
            ("agency_policy", |d| {
                let mut s = agencies_state(d);
                let first = s.agencies.agencies[0].clone();
                s.open_policy_form(&first);
                s
            }),
            ("agency_history", |d| {
                let mut s = agencies_state(d);
                let id = s.agencies.agencies[0].id;
                s.show_policy_history(id);
                s
            }),
            ("leave", leave_state),
            ("leave_ledger", |d| {
                let mut s = leave_state(d);
                s.open_ledger(24);
                s
            }),
            ("leave_form", |d| {
                let mut s = leave_state(d);
                s.open_leave_form(24);
                s
            }),
            ("comp_offs", comp_off_state),
            ("comp_off_form", |d| {
                let mut s = comp_off_state(d);
                s.open_comp_off_form(3, comp_offs::Entry::Adjust);
                s
            }),
            ("comp_off_history", |d| {
                let mut s = comp_off_state(d);
                s.show_comp_off_history(3);
                s
            }),
            ("holidays", holiday_state),
            ("holiday_form", |d| {
                let mut s = holiday_state(d);
                s.new_holiday();
                s
            }),
            ("copy_holidays", |d| {
                let mut s = holiday_state(d);
                s.show_holidays(2027);
                s.open_copy_holidays();
                s
            }),
            ("flags", flags_state),
            ("flag_review", |d| {
                let mut s = flags_state(d);
                let f = s.flags.list[0].clone();
                s.open_flag_review(&f);
                s
            }),
            ("exports", exports_state),
            ("profile", profile_state),
        ];
        let mut issues = Vec::new();
        for (mode, size, zoom) in [
            ("100%", ui::WINDOW, 100u16),
            ("200%", ui::WINDOW, 200u16),
            ("960pt", (960.0, 1080.0), 100u16),
            ("640pt", (640.0, 1080.0), 100u16),
        ] {
            for (name, open) in screens {
                let tmp = tempfile::tempdir().unwrap();
                let mut s = open(tmp.path());
                s.settings.zoom = zoom;
                s.dashboard.intro = None;
                let mut rt = runtime_at(s, size);
                rt.settle_all();
                rt.frame(0.0);
                let logical = (
                    size.0 * 100.0 / f32::from(zoom),
                    size.1 * 100.0 / f32::from(zoom),
                );
                if let Err(err) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    assert_inside_window(&rt, logical, &format!("{name} {mode}"));
                })) {
                    let msg = err
                        .downcast_ref::<String>()
                        .map(String::as_str)
                        .or_else(|| err.downcast_ref::<&str>().copied())
                        .unwrap_or("outside window");
                    issues.push(format!("OUTSIDE {msg}"));
                }
                for e in rt.elements() {
                    if e.exiting {
                        continue;
                    }
                    if let Some(ts) = &e.text_style {
                        assert_eq!(
                            ts.family.as_deref(),
                            Some(theme::FONT_FAMILY),
                            "{name} {mode}: {} {:?} used font {:?}",
                            e.path,
                            e.text,
                            ts.family
                        );
                        let is_row = e.path.contains("/rows/")
                            && !(e.path.contains("/exports-table/") && e.path.contains("/name/"));
                        let overflow = e
                            .text_size
                            .is_some_and(|[tw, _]| !e.wrap && tw > e.rect[2] + 0.5);
                        if (e.text_cut || overflow) && !is_row {
                            issues.push(format!(
                                "CLIP {name} {mode}: {} text={:?} rect={:?} text_size={:?} cut={}",
                                e.path, e.text, e.rect, e.text_size, e.text_cut
                            ));
                        }
                        let wrapped = e.text_size.is_some_and(|[_, th]| th > ts.line_height * 1.4);
                        if wrapped
                            && !e.path.contains("/header/d")
                            && (!e.wrap || e.path.contains("/nav/"))
                        {
                            issues.push(format!(
                                "WRAP {name} {mode}: {} text={:?} rect={:?} text_size={:?} lh={} wrap={}",
                                e.path, e.text, e.rect, e.text_size, ts.line_height, e.wrap
                            ));
                        }
                    }
                }
            }
        }
        // Check ? help overlay (on widest key screen: attendance, monthly, leave, employees), Ctrl+K search, export dialogs, and nav overlay.
        for (name, build) in [
            (
                "help_attendance",
                (|d: &std::path::Path| {
                    let mut s = attendance_state(d, "2026-11-11");
                    s.overlay = Some(keymap::Overlay::Help);
                    s
                }) as Open,
            ),
            ("help_monthly", |d| {
                let mut s = monthly_state(d);
                s.overlay = Some(keymap::Overlay::Help);
                s
            }),
            ("search", |d| {
                let mut s = dashboard_state(d);
                s.search.query = TextEdit::new("");
                s.update_search();
                s.overlay = Some(keymap::Overlay::Search);
                s
            }),
            ("export_all", |d| {
                let mut s = monthly_state(d);
                s.open_export(export::What::Attendance(2026, 11));
                s
            }),
            ("export_period", |d| {
                let mut s = exports_state(d);
                s.pick_export(0);
                s
            }),
            ("nav_overlay", |d| {
                let mut s = attendance_state(d, "2026-11-11");
                s.nav_open = true;
                s
            }),
            ("profile_password", |d| {
                let mut s = profile_state(d);
                s.profile.password = true;
                s
            }),
        ] {
            for (mode, size, zoom) in [
                ("100%", ui::WINDOW, 100u16),
                ("200%", ui::WINDOW, 200u16),
                ("640pt", (640.0, 1080.0), 100u16),
            ] {
                let tmp = tempfile::tempdir().unwrap();
                let mut s = build(tmp.path());
                s.settings.zoom = zoom;
                let mut rt = runtime_at(s, size);
                rt.settle_all();
                rt.frame(0.0);
                let logical = (
                    size.0 * 100.0 / f32::from(zoom),
                    size.1 * 100.0 / f32::from(zoom),
                );
                if let Err(err) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    assert_inside_window(&rt, logical, &format!("{name} {mode}"));
                })) {
                    let msg = err
                        .downcast_ref::<String>()
                        .map(String::as_str)
                        .or_else(|| err.downcast_ref::<&str>().copied())
                        .unwrap_or("outside window");
                    issues.push(format!("OUTSIDE {msg}"));
                }
                for e in rt.elements() {
                    if e.exiting {
                        continue;
                    }
                    if let Some(ts) = &e.text_style {
                        assert_eq!(
                            ts.family.as_deref(),
                            Some(theme::FONT_FAMILY),
                            "{name} {mode}: {} {:?} used font {:?}",
                            e.path,
                            e.text,
                            ts.family
                        );
                        let is_row = e.path.contains("/rows/")
                            && !(name == "search" && e.path.contains("/name/"));
                        let overflow = e
                            .text_size
                            .is_some_and(|[tw, _]| !e.wrap && tw > e.rect[2] + 0.5);
                        if (e.text_cut || overflow) && !is_row {
                            issues.push(format!(
                                "CLIP {name} {mode}: {} text={:?} rect={:?} text_size={:?} cut={}",
                                e.path, e.text, e.rect, e.text_size, e.text_cut
                            ));
                        }
                        let wrapped = e.text_size.is_some_and(|[_, th]| th > ts.line_height * 1.4);
                        if wrapped
                            && !e.path.contains("/header/d")
                            && (!e.wrap
                                || e.path.contains("/nav/")
                                || (e.path.contains("/help-") && !e.path.ends_with("/label")))
                        {
                            issues.push(format!(
                                "WRAP {name} {mode}: {} text={:?} rect={:?} text_size={:?} lh={} wrap={}",
                                e.path, e.text, e.rect, e.text_size, ts.line_height, e.wrap
                            ));
                        }
                    }
                }
            }
        }
        if !issues.is_empty() {
            panic!("UI text issues:\n{}", issues.join("\n"));
        }
    }

    #[test]
    fn bundled_font_renders_ui_glyphs_without_system_fonts() {
        use rune::TextStyle;
        use rune::text::{FontConfig, TextLayout, TextSystem, resolved_family_of};

        let mut ts = TextSystem::with_config(
            FontConfig::new()
                .fonts(FONTS)
                .families(theme::FONT_FAMILY, theme::FONT_FAMILY)
                .bundled_fonts(false)
                .system_fonts(false),
        );
        // With #100's info icon and calendar glyph, from the font's Nerd Font icons.
        let sample = format!(
            "↑ ↓ ‹ › – · — … → ← × − + P OS H HDPL HDCO PL CO WO HO A {} {}",
            widgets::INFO_GLYPH,
            widgets::CALENDAR_GLYPH
        );
        for weight in [400.0, 500.0, 600.0, 700.0] {
            let style = TextStyle::new(14.0, weight);
            let layout = ts.layout_rich(&sample, &[], style, 1.0, None);
            let mut glyphs = 0usize;
            for line in layout.lines() {
                for item in line.items() {
                    if let rune::text::parley::PositionedLayoutItem::GlyphRun(gr) = item {
                        for g in gr.glyphs() {
                            assert_ne!(g.id, 0, "missing glyph (.notdef) at weight {weight}");
                            glyphs += 1;
                        }
                    }
                }
            }
            assert!(glyphs > 0);
            assert_eq!(
                resolved_family_of(&TextLayout::Single(layout)).as_deref(),
                Some(theme::FONT_FAMILY),
                "weight {weight} resolved outside bundled font"
            );
            // #111: Propo keeps the digits fixed-width, so table numbers still line up.
            let digits = ts.layout_rich("0123456789", &[], style, 1.0, None);
            let mut advances = Vec::new();
            for line in digits.lines() {
                for item in line.items() {
                    if let rune::text::parley::PositionedLayoutItem::GlyphRun(gr) = item {
                        advances.extend(gr.glyphs().map(|g| g.advance));
                    }
                }
            }
            assert_eq!(advances.len(), 10);
            assert!(
                advances.iter().all(|&a| a == advances[0]),
                "digits differ in width at weight {weight}: {advances:?}"
            );
        }
    }
}
