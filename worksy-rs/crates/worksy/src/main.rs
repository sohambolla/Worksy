//! The Worksy desktop app.

use rune::{AppSpec, Cx, El, col, tok};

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

fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("worksy {}", worksy_core::version());
        return;
    }
    rune::run(spec());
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
