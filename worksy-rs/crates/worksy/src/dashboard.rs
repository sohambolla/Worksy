//! The dashboard (#16, reworked in #56): a header with today's date and quick actions, four KPI
//! tiles, today's attendance overview, cards for leave and exports, then who is still
//! unmarked, open flags and low balances, one panel each. Enter on a row jumps to the screen
//! that deals with it; every tile and button has a key too.

use rune::{Align, El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Cell, ControlSize, Kit, TableState};
use worksy_core::models::AttendanceStatus as S;
use worksy_core::{Dashboard, DayKind};

use crate::keymap::{Cmd, Cursor};
use crate::search::Jump;
use crate::theme::{PANEL_RADIUS, Tone, motion, tokens};
use crate::ui::{Route, Section, State, heading, muted};
use crate::widgets::{DAYS, DataTable, Panel, Toast, row_button_tx};

/// The panels j/k/Enter work in, in page order; `f` moves between them.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    #[default]
    Unmarked,
    Flags,
    Low,
}

const FOCI: [Focus; 3] = [Focus::Unmarked, Focus::Flags, Focus::Low];

/// The first load's KPI count-up and attendance bar fill (#65).
#[derive(Debug, Default, Clone, Copy)]
pub struct Intro {
    /// The frame clock it started at, once a frame has seen it.
    at: Option<f64>,
    /// How far through it is, 0 to 1.
    t: f32,
}

#[derive(Default)]
pub struct Page {
    pub data: Option<Dashboard>,
    /// Running only on the first load, and never under Reduce Motion.
    pub intro: Option<Intro>,
    pub focus: Focus,
    pub cursor: Cursor,
    pub unmarked: TableState,
    pub flags: TableState,
    pub low: TableState,
}

impl Page {
    /// How much of the KPIs and the bar shows: 1 once landed.
    fn shown(&self) -> f32 {
        self.intro.map_or(1.0, |i| motion::count(i.t))
    }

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

    /// Frame hook: moves the first load's count-up and bar fill on (#65). It lands at once under
    /// Reduce Motion, from the desktop or Profile's switch, and when the page is left.
    pub fn poll_dashboard(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(i) = &mut self.dashboard.intro else {
            return false;
        };
        let at = *i.at.get_or_insert(now);
        i.t = ((now - at) / motion::COUNT) as f32;
        if i.t >= 1.0 || self.reduced_motion.get() || self.route != Route::Shell(Section::Dashboard)
        {
            self.dashboard.intro = None;
        } else {
            tx.wake_after(std::time::Duration::from_millis(16));
        }
        true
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
            Cmd::Go(j) => self.jump(j, tx),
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
    let mut page = col().key("dashboard").w_full().gap(16.0);
    if let Some(d) = &s.dashboard.data {
        page = page
            .child(header(k, d))
            .child(tiles(k, d, s.dashboard.shown()))
            .child(
                Panel::new("overview-panel")
                    .title("Today's attendance overview")
                    .build(k, overview(k, d, s.dashboard.shown())),
            )
            .child(cards(k))
            .child(
                Panel::new(panel_key(Focus::Unmarked))
                    .title("Unmarked employees")
                    .count(d.unmarked.len())
                    .build(k, unmarked(s, k)),
            )
            .child(
                Panel::new(panel_key(Focus::Flags))
                    .title("Open flags")
                    .count(d.open_flags.len())
                    .build(k, open_flags(s, k)),
            )
            .child(
                Panel::new(panel_key(Focus::Low))
                    .title(format!(
                        "Low balances (under {} day)",
                        worksy_core::LOW_BALANCE
                    ))
                    .count(d.low.len())
                    .build(k, low(s, k)),
            );
    } else {
        page = page.child(heading(k, "page-title", "Workforce attendance"));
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

/// The title, the active agencies and today's date, then Calendar and Mark attendance.
fn header(k: &Kit, d: &Dashboard) -> El {
    let agencies = match d.agencies {
        1 => "1 active agency".to_owned(),
        n => format!("{n} active agencies"),
    };
    let button = |label: &str, key: &str, variant, to: Jump| {
        Button::new(label)
            .variant(variant)
            .control_size(ControlSize::Large)
            .on_press(move |s: &mut State, tx: &mut Tx| s.jump(to, tx))
            .build(k)
            .key(key)
    };
    row()
        .key("dashboard-head")
        .w_full()
        .flex_wrap()
        .gap(12.0)
        .items_center()
        .child(
            col()
                .key("dashboard-title")
                .gap(2.0)
                .child(heading(k, "page-title", "Workforce attendance"))
                .child(
                    text(format!(
                        "{agencies} · {}",
                        d.day.date.0.format("%A, %-d %B %Y")
                    ))
                    .key("dashboard-subtitle")
                    .font(k.ty.body)
                    .color(k.c.text_muted),
                ),
        )
        .child(el().grow(1.0))
        .child(button(
            "Calendar",
            "open-calendar",
            ButtonVariant::Neutral,
            Jump::Screen(Section::Calendar),
        ))
        .child(button(
            "Mark attendance",
            "mark-attendance",
            ButtonVariant::Contrast,
            Jump::Today,
        ))
}

/// A raised, pressable card: a tile or a quick-action card. Tab reaches it, Space or Return
/// presses it, and the keymap has a key for it.
fn card(k: &Kit, key: &str, to: Jump, body: Vec<El>) -> El {
    let t = tokens(k);
    let mut c = col()
        .key(key)
        .grow(1.0)
        .min_w(220.0)
        .gap(6.0)
        .padding(16.0)
        .radius(PANEL_RADIUS)
        .fill(t.page)
        .focusable(true)
        .on_press(move |s: &mut State, tx: &mut Tx| s.jump(to, tx));
    for sh in t.raised() {
        c = c.box_shadow(sh);
    }
    c.children(body)
}

fn tile_value(k: &Kit, v: String) -> El {
    text(v).key("tile-value").font(
        rune::TextStyle {
            size: 28.0,
            ..k.ty.ui_medium
        }
        .lh(34.0),
    )
}

fn tile_label(k: &Kit, label: &str) -> El {
    text(label.to_owned())
        .key("tile-label")
        .font(k.ty.body)
        .color(k.c.text_muted)
}

/// Total employees, active agencies, today's attendance % and open flags, `p` of the way up.
fn tiles(k: &Kit, d: &Dashboard, p: f32) -> El {
    let count = |n: usize| (n as f32 * p).round().to_string();
    let tile = |key: &str, label: &str, value: String, foot: El, to: Jump| {
        card(
            k,
            key,
            to,
            vec![
                tile_label(k, label),
                tile_value(k, value).color(k.c.text_base),
                foot,
            ],
        )
    };
    let percent = match d.attendance_percent() {
        Some(pc) => format!("{:.0}%", pc * f64::from(p)),
        None => "No work today".into(),
    };
    let marked = groups(d);
    let breakdown = if marked.iter().all(|g| g.2 == 0) {
        muted(
            k,
            "tile-foot",
            match d.day.default {
                DayKind::Working => "Nothing marked yet",
                _ => "Weekly off or holiday",
            },
        )
    } else {
        legend(k, &marked, false)
    };
    row()
        .key("tiles")
        .w_full()
        .flex_wrap()
        .gap(16.0)
        .child(tile(
            "tile-employees",
            "Total employees",
            count(d.day.rows.len()),
            muted(k, "tile-foot", "Active, across every agency"),
            Jump::Screen(Section::Employees),
        ))
        .child(tile(
            "tile-agencies",
            "Active agencies",
            count(d.agencies),
            muted(k, "tile-foot", "With their leave policies"),
            Jump::Screen(Section::Agencies),
        ))
        .child(tile(
            "tile-attendance",
            "Today's attendance",
            percent,
            breakdown,
            Jump::Today,
        ))
        .child(tile(
            "tile-flags",
            "Open flags",
            count(d.flags.open + d.flags.under_review),
            muted(
                k,
                "tile-foot",
                format!("{} under review", d.flags.under_review),
            ),
            Jump::Screen(Section::Flags),
        ))
}

/// The overview's status groups: label, colour, and today's records in it.
type Group = (&'static str, Tone, usize);

/// Today's records by group, as the day view and the grid colour them. Weekly offs marked on a
/// working day are rare, so their group only shows when there are some.
fn groups(d: &Dashboard) -> Vec<Group> {
    let n = |of: &[S]| -> usize {
        d.by_status
            .iter()
            .filter(|(st, _)| of.contains(st))
            .map(|(_, n)| n)
            .sum()
    };
    let mut g = vec![
        ("Present", Tone::Present, n(&[S::Present])),
        ("On site", Tone::OnSite, n(&[S::OnSite])),
        ("Half day", Tone::HalfDay, n(&[S::HalfDay])),
        ("PL/HDPL", Tone::PaidLeave, n(&[S::PaidLeave, S::HalfDayPl])),
        (
            "Comp off/HDCO",
            Tone::CompOff,
            n(&[S::CompOff, S::HalfDayCo]),
        ),
        ("Holiday", Tone::Holiday, n(&[S::Holiday])),
        ("Absent", Tone::Absent, n(&[S::Absent])),
    ];
    let off = n(&[S::WeeklyOff]);
    if off > 0 {
        g.insert(6, ("Weekly off", Tone::WeeklyOff, off));
    }
    g
}

/// A dot in the status's colour, its label and its count; `all` keeps the empty groups.
fn legend(k: &Kit, groups: &[Group], all: bool) -> El {
    let t = tokens(k);
    row().key("legend").w_full().flex_wrap().gap(12.0).children(
        groups
            .iter()
            .filter(|g| all || g.2 > 0)
            .map(|&(label, tone, n)| {
                row()
                    .key(format!("legend-{label}"))
                    .gap(6.0)
                    .items_center()
                    .child(
                        el().key("dot")
                            .size(10.0, 10.0)
                            .radius(5.0)
                            .fill(t.hue(tone)),
                    )
                    .child(
                        text(format!("{label} {n}"))
                            .key("legend-text")
                            .font(k.ty.body)
                            .color(k.c.text_base),
                    )
            }),
    )
}

/// A bar split by group, each part as wide as its count, filled `p` of the way.
fn stacked_bar(k: &Kit, groups: &[Group], p: f32) -> El {
    let t = tokens(k);
    let total: usize = groups.iter().map(|g| g.2).sum();
    let bar = row()
        .key("status-bar")
        .w_full()
        .h(14.0)
        .clip_rounded(7.0)
        .fill(t.stripe)
        .children(groups.iter().filter(|g| g.2 > 0).map(|&(label, tone, n)| {
            el().key(format!("bar-{label}"))
                .h_full()
                .min_w(0.0)
                .grow(n as f32 * p)
                .fill(t.hue(tone))
        }));
    if p < 1.0 {
        bar.child(el().key("bar-rest").h_full().grow(total as f32 * (1.0 - p)))
    } else {
        bar
    }
}

/// Not a working day; or who is still unmarked with Mark now, over the marked ones'
/// breakdown; or, with everyone marked, the full breakdown.
fn overview(k: &Kit, d: &Dashboard, p: f32) -> El {
    let body = col().key("overview").w_full().gap(12.0);
    let note = |t: String| {
        text(t)
            .key("overview-note")
            .font(k.ty.ui_medium)
            .color(k.c.text_base)
    };
    match &d.day.default {
        DayKind::WeeklyOff => return body.child(note("Today is a weekly off.".into())),
        DayKind::Holiday(name) => {
            return body.child(note(format!("Today is a holiday: {name}.")));
        }
        DayKind::Working => {}
    }
    if d.day.rows.is_empty() {
        return body.child(muted(k, "overview-empty", "No active employees yet."));
    }
    let g = groups(d);
    if d.unmarked.is_empty() {
        return body
            .child(note("Everyone is marked for today.".into()))
            .child(stacked_bar(k, &g, p))
            .child(legend(k, &g, true));
    }
    let n = d.unmarked.len();
    let mut body = body.child(
        row()
            .key("unmarked-note")
            .w_full()
            .flex_wrap()
            .gap(12.0)
            .items_center()
            .child(note(match n {
                1 => "1 employee not marked yet".into(),
                n => format!("{n} employees not marked yet"),
            }))
            .child(
                Button::new("Mark now")
                    .variant(ButtonVariant::Contrast)
                    .on_press(|s: &mut State, tx: &mut Tx| s.jump(Jump::Today, tx))
                    .build(k)
                    .key("mark-now"),
            ),
    );
    if g.iter().any(|g| g.2 > 0) {
        body = body
            .child(stacked_bar(k, &g, p))
            .child(legend(k, &g, false));
    }
    body
}

/// Leave balances and Exports.
fn cards(k: &Kit) -> El {
    let quick = |key: &str, title: &str, line: &str, to: Jump| {
        card(
            k,
            key,
            to,
            vec![
                text(title.to_owned())
                    .key("card-title")
                    .role("heading")
                    .font(k.ty.ui_medium)
                    .color(k.c.text_base),
                muted(k, "card-line", line),
            ],
        )
    };
    row()
        .key("cards")
        .w_full()
        .flex_wrap()
        .gap(16.0)
        .child(quick(
            "card-leave",
            "Leave balances",
            "Paid leave and comp off left for each employee, with the ledger behind it.",
            Jump::Screen(Section::Leave),
        ))
        .child(quick(
            "card-exports",
            "Exports",
            "Employees, attendance, leave, comp offs and flags as Excel workbooks.",
            Jump::Screen(Section::Exports),
        ))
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
    .actions(100.0, |s, i, k| {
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
    .actions(100.0, |s, i, k| {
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
