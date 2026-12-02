//! The Worksy desktop app.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rune::{App, AppSpec};

#[derive(Parser)]
#[command(version = worksy_core::version(), about = "Worksy attendance and leave. With no command, opens the app.")]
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
    /// Write a timestamped backup to <data folder>/backups, keeping the newest 10
    Backup,
}

mod holidays;
mod agencies;
mod ui;
mod vulkan;
mod widgets;

fn spec() -> AppSpec<ui::State> {
    AppSpec {
        poll: Some(ui::poll),
        ..AppSpec::new(
            "Worksy",
            (1280.0, 800.0),
            || ui::State::new(PathBuf::new(), None),
            ui::view,
        )
    }
}

/// Opens the data dir's database (backing it up first) and runs the window.
fn open_app(data_dir: Option<PathBuf>) -> worksy_core::Result<()> {
    let data_dir = worksy_core::data_dir(data_dir)?;
    let db = worksy_core::start(&data_dir)?;
    rune::set_app_id("worksy");
    // Clap owns the command line, so Rune reads no flags from it.
    App::new(spec())
        .init(move || ui::State::new(data_dir, db))
        .args(Vec::new())
        .run();
    Ok(())
}

fn run(command: Command, data_dir: Option<PathBuf>) -> worksy_core::Result<bool> {
    let data_dir = worksy_core::data_dir(data_dir)?;
    match command {
        Command::Migrate { from, force } => {
            println!("{}", worksy_core::migrate(&from, &data_dir, force)?)
        }
        Command::Backup => println!("backed up to {}", worksy_core::backup(&data_dir)?.display()),
        Command::Doctor => {
            let report = worksy_core::doctor(&data_dir)?;
            println!("{report}");
            let vulkan = vulkan::devices();
            match &vulkan {
                Ok(devices) => println!("ok   vulkan       {}", devices.join(", ")),
                Err(e) => println!("FAIL vulkan       {e}"),
            }
            return Ok(report.healthy() && vulkan.is_ok());
        }
    }
    Ok(true)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Some(command) => run(command, cli.data_dir),
        None => open_app(cli.data_dir).map(|()| true),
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
    use rune::{Env, TextEdit};
    use ui::{Route, Section, State};
    use worksy_core::Db;

    /// Headless element tree of `state`'s window, compared with `src/snapshots/<name>.txt`.
    /// `BLESS=1 cargo test` rewrites the snapshots.
    fn assert_snapshot(name: &str, state: State) {
        let mut rt = App::new(spec())
            .init(move || state)
            .headless_runtime((1280.0, 800.0), Env::new(false, 1.0));
        rt.frame(0.0);
        rt.settle_all();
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
    }

    /// A fresh database with the seeded admin/admin.
    fn fresh_state(dir: &std::path::Path) -> State {
        let db = Db::create(&dir.join("worksy.sqlite")).unwrap();
        db.seed_admin().unwrap();
        State::new(dir.to_path_buf(), Some(db))
    }

    #[test]
    fn app_title() {
        assert_eq!(spec().title, "Worksy");
    }

    #[test]
    fn no_data_screen_when_there_is_no_database() {
        let s = State::new(PathBuf::from("/nowhere"), None);
        assert_eq!(s.route, Route::NoData);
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
    fn forced_change_screen_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = forced_state(tmp.path());
        s.new_password = TextEdit::new("s3cret");
        s.repeat_password = TextEdit::new("other");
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
        s.new_password = TextEdit::new("s3cret");
        s.repeat_password = TextEdit::new("s3cret");
        s.finish_forced_change();
        assert_eq!(s.route, Route::Shell(Section::Dashboard));
        assert!(!s.session.as_ref().unwrap().must_change_password);
        assert!(s.password.text.is_empty(), "login password cleared");
        assert!(s.toast.is_some());

        s.go(Section::Profile);
        assert_eq!(s.profile.as_ref().unwrap().username, "admin");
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
        s.password = TextEdit::new("s3cret");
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
        });
        s.route = Route::Shell(Section::Attendance);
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

        s.holidays.date = TextEdit::new("2026-13-01");
        s.holidays.name = TextEdit::new("Bad");
        s.save_holiday();
        assert_eq!(
            s.form_error.as_deref(),
            Some("Date must be a real date written YYYY-MM-DD")
        );

        // Adding a 2027 holiday shows 2027.
        s.holidays.date = TextEdit::new("2027-01-26");
        s.holidays.name = TextEdit::new("Republic Day");
        s.save_holiday();
        assert_eq!(s.form_error, None);
        assert_eq!(s.holidays.year, 2027);
        assert_eq!(s.holidays.list.len(), 1);
        let id = s.holidays.list[0].id;

        // Rename and move.
        s.edit_holiday(id);
        assert_eq!(s.holidays.date.text, "2027-01-26");
        s.holidays.date = TextEdit::new("2027-01-25");
        s.holidays.name = TextEdit::new("Republic Day (observed)");
        s.save_holiday();
        assert_eq!(s.holidays.editing, None);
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
        s.save_holiday();
        assert_eq!(
            s.form_error.as_deref(),
            Some("2026-01-01 is already a holiday: New Year's Day")
        );
        s.clear_holiday_form();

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
        let mut rt = App::new(spec())
            .init(move || s)
            .headless_runtime((1280.0, 800.0), Env::new(false, 1.0));
        rt.frame(0.0);
        assert!(rt.find("toast").is_some());
        rt.frame(1.0);
        rt.update(|s, _| assert!(s.toast.is_some(), "still up after 1 s"));
        rt.frame(5.0);
        rt.update(|s, _| assert!(s.toast.is_none(), "gone after 4 s"));
    }

    const FIXTURE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../oracle/fixture.sqlite"
    );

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
        s.save_agency_form();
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
        s.save_agency_form();
        assert_eq!(
            s.form_error.as_deref(),
            Some("Leave year months must be from 1 to 12")
        );
        s.agencies.end_month = TextEdit::new("abc");
        s.save_agency_form();
        assert_eq!(
            s.form_error.as_deref(),
            Some("Leave year end month must be a number")
        );
        assert_snapshot("policy_edit", s);
    }

    #[test]
    fn create_agency_then_policy_then_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = agencies_state(tmp.path());
        s.open_agency_form(None);
        s.agencies.name = TextEdit::new(" Acme ");
        s.save_agency_form();
        assert_eq!(s.form_error, None);
        let acme = agency(&s, "Acme");
        assert!(
            matches!(&s.agencies.form, Some(agencies::Form::Policy { agency_id, policy_id: None, .. }) if *agency_id == acme.id),
            "a new agency goes on to its policy"
        );
        s.agencies.leaves_per_month = TextEdit::new("1.5");
        s.save_agency_form();
        assert_eq!(s.agencies.form, None);
        let p = s.db().active_policy(acme.id).unwrap().unwrap();
        assert_eq!(p.leaves_per_month, 1.5);

        // Editing the policy changes it in place.
        s.open_policy_form(&acme);
        s.agencies.carry_forward = false;
        s.save_agency_form();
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
}
