//! The dashboard: today's attendance by status, who is still unmarked, open flags and low
//! balances, one panel each. Enter on a row jumps to the screen that deals with it.

use rune::{Align, El, ScrollSpec, Tx, col};
use rune_kit::{Cell, Kit, TableState};
use worksy_core::Dashboard;

use crate::attendance::{status_label, status_tone};
use crate::keymap::{Cmd, Cursor};
use crate::search::Jump;
use crate::theme::Tone;
use crate::ui::{State, heading};
use crate::widgets::{DAYS, DataTable, Toast, chip, panel, row_button_tx};

/// The panels j/k/Enter work in, in page order; `f` moves between them.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    #[default]
    Unmarked,
    Flags,
    Low,
}

const FOCI: [Focus; 3] = [Focus::Unmarked, Focus::Flags, Focus::Low];

#[derive(Default)]
pub struct Page {
    pub data: Option<Dashboard>,
    pub focus: Focus,
    pub cursor: Cursor,
    pub counts: TableState,
    pub unmarked: TableState,
    pub flags: TableState,
    pub low: TableState,
}

impl Page {
    fn len(&self, f: Focus) -> usize {
        self.data.as_ref().map_or(0, |d| match f {
            Focus::Unmarked => d.unmarked.len(),
            Focus::Flags => d.open_flags.len(),
            Focus::Low => d.low.len(),
        })
    }

    /// Where Enter on row `i` of `f` goes.
    fn jump(&self, f: Focus, i: usize) -> Option<Jump> {
        let d = self.data.as_ref()?;
        Some(match f {
            Focus::Unmarked => Jump::Mark(d.unmarked.get(i)?.employee_id),
            Focus::Flags => Jump::Flag(d.open_flags.get(i)?.flag.id),
            Focus::Low => {
                let l = d.low.get(i)?;
                if l.low_paid_leave() {
                    Jump::Leave(l.employee_id)
                } else {
                    Jump::CompOff(l.employee_id)
                }
            }
        })
    }
}

impl State {
    pub fn load_dashboard(&mut self) {
        let today = self.db().today();
        match self.db().dashboard(today) {
            Ok(d) => self.dashboard.data = Some(d),
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    /// The dashboard's keys: move in the focused panel, `f` to the next one, Enter to jump.
    pub fn dashboard_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let p = &mut self.dashboard;
        if p.cursor.step(cmd, p.len(p.focus), 1) {
            if let Some(j) = p.jump(p.focus, p.cursor.row) {
                tx.scroll_into_view_in(table_key(p.focus), row_id(j));
            }
            return;
        }
        match cmd {
            Cmd::NextPanel => {
                let i = FOCI.iter().position(|&f| f == p.focus).unwrap_or(0);
                p.focus = FOCI[(i + 1) % FOCI.len()];
                p.cursor = Cursor::default();
                tx.scroll_into_view_in("dashboard-scroll", panel_key(p.focus));
            }
            Cmd::Open => {
                if let Some(j) = p.jump(p.focus, p.cursor.row) {
                    self.jump(j, tx);
                }
            }
            _ => {}
        }
    }
}

fn table_key(f: Focus) -> &'static str {
    match f {
        Focus::Unmarked => "unmarked-table",
        Focus::Flags => "open-flag-table",
        Focus::Low => "low-table",
    }
}

fn panel_key(f: Focus) -> &'static str {
    match f {
        Focus::Unmarked => "unmarked-panel",
        Focus::Flags => "open-flag-panel",
        Focus::Low => "low-panel",
    }
}

/// A row's id: the record the row's jump opens.
fn row_id(j: Jump) -> String {
    match j {
        Jump::Mark(id) => format!("unmarked-{id}"),
        Jump::Flag(id) => format!("open-flag-{id}"),
        Jump::Leave(id) | Jump::CompOff(id) => format!("low-{id}"),
        _ => String::new(),
    }
}

fn dash(s: &State) -> &Dashboard {
    s.dashboard.data.as_ref().expect("loaded before drawn")
}

/// A table's selection: the cursor's row in the focused panel, and a click focuses it.
fn select(t: DataTable, s: &State, f: Focus) -> DataTable {
    fn pick(f: Focus) -> fn(&mut State, usize) {
        match f {
            Focus::Unmarked => {
                |s, i| (s.dashboard.focus, s.dashboard.cursor.row) = (Focus::Unmarked, i)
            }
            Focus::Flags => |s, i| (s.dashboard.focus, s.dashboard.cursor.row) = (Focus::Flags, i),
            Focus::Low => |s, i| (s.dashboard.focus, s.dashboard.cursor.row) = (Focus::Low, i),
        }
    }
    if s.dashboard.focus == f {
        t.selection(s.dashboard.cursor.row, pick(f))
    } else {
        t
    }
}

fn days(n: f64) -> String {
    format!("{n:.1}")
}

pub fn page(s: &State, k: &Kit) -> El {
    let mut page =
        col()
            .key("dashboard")
            .w_full()
            .gap(16.0)
            .child(heading(k, "page-title", "Dashboard"));
    if let Some(d) = &s.dashboard.data {
        page = page
            .child(panel(
                k,
                "counts-panel",
                format!("Today · {}", d.day.date.0.format("%A, %-d %B %Y")),
                Some(d.day.rows.len()),
                vec![],
                counts(s, k),
            ))
            .child(panel(
                k,
                panel_key(Focus::Unmarked),
                "Unmarked employees",
                Some(d.unmarked.len()),
                vec![],
                unmarked(s, k),
            ))
            .child(panel(
                k,
                panel_key(Focus::Flags),
                "Open flags",
                Some(d.open_flags.len()),
                vec![],
                open_flags(s, k),
            ))
            .child(panel(
                k,
                panel_key(Focus::Low),
                format!("Low balances (under {} day)", worksy_core::LOW_BALANCE),
                Some(d.low.len()),
                vec![],
                low(s, k),
            ));
    }
    col()
        .key("dashboard-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .padding(crate::widgets::DEPTH_ROOM)
        .child(page)
}

/// Records per status, then the unmarked count: the same numbers as the day view.
fn counts(s: &State, k: &Kit) -> El {
    fn rows(s: &State) -> usize {
        dash(s).by_status.len() + 1
    }
    DataTable::new(
        "count-table",
        (|s| &s.dashboard.counts, |s| &mut s.dashboard.counts),
        rows,
        |s, i| match dash(s).by_status.get(i) {
            Some((st, _)) => format!("status-{}", st.as_str()),
            None => "status-unmarked".into(),
        },
    )
    .column("status", "Status", 0.0, Align::Start)
    .fit("n", "Employees", ["0000"], Align::End)
    .cells({
        let k = k.clone();
        move |s, i, col| {
            let d = dash(s);
            let (label, tone, n) = match d.by_status.get(i) {
                Some(&(st, n)) => (status_label(st), status_tone(st, 0.0), n),
                None => ("Unmarked", Tone::Unmarked, d.unmarked.len()),
            };
            match col {
                "status" => Cell::el(chip(&k, tone, label)),
                _ => Cell::text(n.to_string()).mono(),
            }
        }
    })
    .build(s, k)
}

fn unmarked(s: &State, k: &Kit) -> El {
    let t = DataTable::new(
        table_key(Focus::Unmarked),
        (|s| &s.dashboard.unmarked, |s| &mut s.dashboard.unmarked),
        |s| dash(s).unmarked.len(),
        |s, i| format!("unmarked-{}", dash(s).unmarked[i].employee_id),
    )
    .column("name", "Employee", 0.0, Align::Start)
    .column("agency", "Agency", 0.0, Align::Start)
    .cells(|s, i, col| {
        let r = &dash(s).unmarked[i];
        match col {
            "name" => Cell::text(&r.name),
            _ => Cell::text(&r.agency_name).muted(),
        }
    })
    .actions(80.0, |s, i, k| {
        let id = dash(s).unmarked[i].employee_id;
        vec![row_button_tx(k, "mark", "Mark", move |s, tx| {
            s.jump(Jump::Mark(id), tx)
        })]
    })
    .empty("Everyone is marked for today, or today is a weekly off or holiday.");
    select(t, s, Focus::Unmarked).build(s, k)
}

fn open_flags(s: &State, k: &Kit) -> El {
    let t = DataTable::new(
        table_key(Focus::Flags),
        (|s| &s.dashboard.flags, |s| &mut s.dashboard.flags),
        |s| dash(s).open_flags.len(),
        |s, i| format!("open-flag-{}", dash(s).open_flags[i].flag.id),
    )
    .column("employee", "Employee", 0.0, Align::Start)
    .date("date", "Date")
    .column("reason", "Reason", 0.0, Align::Start)
    .fit("status", "Status", ["Open", "Under review"], Align::Start)
    .cells(|s, i, col| {
        let l = &dash(s).open_flags[i];
        match col {
            "employee" => Cell::text(&l.employee_name),
            "date" => Cell::text(l.flag.date.to_string()).mono(),
            "reason" => Cell::text(&l.flag.reason),
            _ => Cell::text(match l.flag.status {
                worksy_core::models::FlagStatus::UnderReview => "Under review",
                _ => "Open",
            }),
        }
    })
    .actions(80.0, |s, i, k| {
        let id = dash(s).open_flags[i].flag.id;
        vec![row_button_tx(k, "review", "Review", move |s, tx| {
            s.jump(Jump::Flag(id), tx)
        })]
    })
    .empty("No open flags.");
    select(t, s, Focus::Flags).build(s, k)
}

fn low(s: &State, k: &Kit) -> El {
    let t = DataTable::new(
        table_key(Focus::Low),
        (|s| &s.dashboard.low, |s| &mut s.dashboard.low),
        |s| dash(s).low.len(),
        |s, i| format!("low-{}", dash(s).low[i].employee_id),
    )
    .column("name", "Employee", 0.0, Align::Start)
    .column("agency", "Agency", 0.0, Align::Start)
    .fit(
        "pl",
        "Paid leave",
        [DAYS[0], DAYS[1], "No policy"],
        Align::End,
    )
    .fit("co", "Comp off", DAYS, Align::End)
    .cells(|s, i, col| {
        let l = &dash(s).low[i];
        match col {
            "name" => Cell::text(&l.name),
            "agency" => Cell::text(&l.agency_name).muted(),
            "pl" => match l.paid_leave {
                Some(b) => Cell::text(days(b)).mono(),
                None => Cell::text("No policy").muted(),
            },
            _ => Cell::text(days(l.comp_off)).mono(),
        }
    })
    .actions(100.0, |s, i, k| {
        let jump = s.dashboard.jump(Focus::Low, i).expect("row in range");
        let label = if matches!(jump, Jump::Leave(_)) {
            "Ledger"
        } else {
            "History"
        };
        vec![row_button_tx(k, "open", label, move |s, tx| {
            s.jump(jump, tx)
        })]
    })
    .empty("No one is low on paid leave or comp off.");
    select(t, s, Focus::Low).build(s, k)
}
