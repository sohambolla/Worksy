//! The Worksy desktop app.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rune::{AppSpec, Cx, El, col, tok};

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

#[derive(Default)]
struct State;

fn view(_: &State, cx: &mut Cx<State>) -> El {
    col()
        .key("root")
        .w_full()
        .h_full()
        .fill(tok::theme(cx.system_dark()).bg)
}

fn spec() -> AppSpec<State> {
    AppSpec::new("Worksy", (1280.0, 800.0), State::default, view)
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
            return Ok(report.healthy());
        }
    }
    Ok(true)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let Some(command) = cli.command else {
        rune::run(spec());
        return ExitCode::SUCCESS;
    };
    match run(command, cli.data_dir) {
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
    use rune::{App, Env};

    const SNAPSHOT: &str = "src/snapshots/empty_window.txt";

    /// Headless element tree of the empty window. `BLESS=1 cargo test` rewrites the snapshot.
    #[test]
    fn empty_window_tree_matches_snapshot() {
        assert_eq!(spec().title, "Worksy");
        let mut rt = App::new(spec()).headless_runtime((1280.0, 800.0), Env::new(false, 1.0));
        rt.frame(0.0);
        let tree: String = rt
            .elements()
            .iter()
            .map(|e| {
                format!(
                    "{} role={} key={:?} rect={:?} fill={:?}\n",
                    e.path, e.role, e.key, e.rect, e.fill
                )
            })
            .collect();
        let path = format!("{}/{SNAPSHOT}", env!("CARGO_MANIFEST_DIR"));
        if std::env::var_os("BLESS").is_some() {
            std::fs::write(&path, &tree).unwrap();
        }
        assert_eq!(tree, std::fs::read_to_string(&path).unwrap_or_default());
    }
}
