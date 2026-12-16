//! The one keymap: every shortcut (keys, label, scope), and the one key handler that runs
//! them. Screens add their keys to [`screen_keys`] and handle their commands in [`run`];
//! nothing else in the app reads keys. See "Adding shortcuts to a screen" in the roadmap.

use std::cell::Cell;
use std::rc::Rc;

use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col, row, text};
use rune_kit::Kit;
use worksy_core::models::AttendanceStatus;

use worksy_core::models::FlagStatus;

use crate::export::What;
use crate::search::Jump;
use crate::ui::{Import, Route, Section, State, muted};
use crate::widgets::Hint;

/// Seconds the first key of a sequence (the `g` of `gg`) waits for the next one.
pub const SEQUENCE_SECONDS: f64 = 1.0;

/// Where a binding applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Global,
    Screen,
    List,
    Grid,
    Dialog,
}

impl Scope {
    fn title(self) -> &'static str {
        match self {
            Scope::Global => "Everywhere",
            Scope::Screen => "This screen",
            Scope::List => "Lists",
            Scope::Grid => "Grids",
            Scope::Dialog => "Dialogs",
        }
    }
}

/// What a binding does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    NextSection,
    PrevSection,
    Search,
    Help,
    Escape,
    Down,
    Up,
    Left,
    Right,
    First,
    Last,
    Filter,
    Open,
    New,
    Delete,
    Confirm,
    /// Focus the screen's first text field (vim's `i`).
    Insert,
    ImportFolder,
    ImportFile,
    StartEmpty,
    Continue,
    Policy,
    AgencyFilter,
    /// The next status filter chip.
    NextFilter,
    /// Reactivate the selected inactive employee.
    Reactivate,
    /// Transfer the selected active employee to another agency.
    Transfer,
    SetFlag(FlagStatus),
    ImportEmployees,
    /// Pick an opening-balance workbook (#19).
    ImportOpening,
    ImportTemplate,
    PrevYear,
    NextYear,
    ThisYear,
    PrevDay,
    NextDay,
    Today,
    PrevMonth,
    NextMonth,
    ThisMonth,
    PickDate,
    /// Show or hide what the status codes mean (#80).
    Legend,
    /// Show the selected row's change history.
    History,
    /// Open the adjustment form for the selected row.
    Adjust,
    /// Quick-mark the selected row.
    Mark(AttendanceStatus),
    /// Write the selected employee's missing monthly accruals.
    Initialize,
    /// Open the screen's export dialog (#20).
    Export,
    /// Pick or unpick the selected row.
    Toggle,
    /// Tick every row that can be ticked.
    TickAll,
    /// Preview copying the previous working day's marks (#72).
    CopyDay,
    /// Preview copying the previous year's holidays (#102).
    CopyYear,
    /// The attendance export's next format (#69).
    NextFormat,
    /// Move to the next panel of a page with several lists.
    NextPanel,
    /// Go to a screen, as a dashboard tile or button does (#56).
    Go(Jump),
    ZoomIn,
    ZoomOut,
    ZoomReset,
    /// Scroll half a view down or up (vim's Ctrl+D / Ctrl+U).
    HalfPageDown,
    HalfPageUp,
    /// Move the selection a table's height down or up (PageDown / PageUp).
    PageDown,
    PageUp,
    /// Show or hide the sidebar overlay on a narrow window.
    ToggleNav,
    /// Scroll the selected row back into view (after a resize). No key runs it.
    Reveal,
}

/// One shortcut. `keys` is a sequence of key names: a typed character (`j`, `G` is Shift+G,
/// `?`), `Esc`, `Enter`, `←`, `→`, `↑`, `↓`, `PgUp`, `PgDn`, or `Ctrl+K`.
#[derive(Debug, PartialEq, Eq)]
pub struct Binding {
    pub keys: &'static [&'static str],
    pub label: &'static str,
    pub scope: Scope,
    pub cmd: Cmd,
}

const fn bind(
    keys: &'static [&'static str],
    label: &'static str,
    scope: Scope,
    cmd: Cmd,
) -> Binding {
    Binding {
        keys,
        label,
        scope,
        cmd,
    }
}

impl Binding {
    /// How the help overlay writes the keys: `Shift+J`, `gg`, `Ctrl+K`.
    pub fn keys_label(&self) -> String {
        match self.keys {
            [k] if k.len() == 1 && k.chars().all(|c| c.is_ascii_uppercase()) => {
                format!("Shift+{k}")
            }
            // `gg`, but `Space e`.
            keys if keys.iter().any(|k| k.chars().count() > 1) => keys.join(" "),
            keys => keys.concat(),
        }
    }
}

use Cmd::*;
use Scope::*;

pub const GLOBAL: &[Binding] = &[
    bind(&["?"], "Show these shortcuts", Global, Help),
    bind(&["Esc"], "Leave the field, close or cancel", Global, Escape),
];

/// Zoom works everywhere, dialogs and text fields too (Ctrl chords pass insert mode).
pub const ZOOM: &[Binding] = &[
    bind(&["Ctrl+="], "Zoom in", Global, ZoomIn),
    bind(&["Ctrl++"], "Zoom in", Global, ZoomIn),
    bind(&["Ctrl+-"], "Zoom out", Global, ZoomOut),
    bind(&["Ctrl+0"], "Reset zoom", Global, ZoomReset),
];

/// Global keys inside the signed-in shell.
pub const SHELL: &[Binding] = &[
    bind(&["J"], "Next section", Global, NextSection),
    bind(&["K"], "Previous section", Global, PrevSection),
    bind(&["Ctrl+K"], "Search", Global, Search),
    bind(&["Ctrl+B"], "Show or hide the sections", Global, ToggleNav),
    bind(
        &["Space", "e"],
        "Show or hide the sections",
        Global,
        ToggleNav,
    ),
];

pub const LIST: &[Binding] = &[
    bind(&["j"], "Next row", List, Down),
    bind(&["k"], "Previous row", List, Up),
    bind(&["g", "g"], "First row", List, First),
    bind(&["G"], "Last row", List, Last),
    bind(&["Enter"], "Edit the selected row", List, Open),
    bind(&["e"], "Edit the selected row", List, Open),
    bind(&["n"], "New", List, New),
    bind(&["d", "d"], "Delete the selected row", List, Delete),
];

pub const FILTER: &[Binding] = &[bind(&["/"], "Search the list", List, Filter)];

/// Grids move left and right too, on top of [`LIST`]'s moves, and by the arrow keys (#78).
pub const GRID: &[Binding] = &[
    bind(&["h"], "Previous column", Grid, Left),
    bind(&["l"], "Next column", Grid, Right),
    bind(&["←"], "Previous column", Grid, Left),
    bind(&["→"], "Next column", Grid, Right),
    bind(&["↑"], "Previous row", Grid, Up),
    bind(&["↓"], "Next row", Grid, Down),
];

pub const DIALOG: &[Binding] = &[
    bind(&["y"], "Confirm", Dialog, Confirm),
    bind(&["Esc"], "Cancel", Dialog, Escape),
];

/// The Ctrl+K search: the arrows, PgUp/PgDn and Ctrl+N/P move while typing ([`TYPING`]);
/// j/k and the rest once Esc leaves the field.
pub const SEARCH: &[Binding] = &[
    bind(&["↓"], "Next result", Dialog, Down),
    bind(&["↑"], "Previous result", Dialog, Up),
    bind(&["PgDn"], "A page of results down", Dialog, PageDown),
    bind(&["PgUp"], "A page of results up", Dialog, PageUp),
    bind(&["Ctrl+N"], "Next result", Dialog, Down),
    bind(&["Ctrl+P"], "Previous result", Dialog, Up),
    bind(&["j"], "Next result", Dialog, Down),
    bind(&["k"], "Previous result", Dialog, Up),
    bind(&["g", "g"], "First result", Dialog, First),
    bind(&["G"], "Last result", Dialog, Last),
    bind(&["Enter"], "Go to the selected result", Dialog, Open),
    bind(&["/"], "Back to the search field", Dialog, Filter),
    bind(
        &["Esc"],
        "Leave the field, then close the search",
        Dialog,
        Escape,
    ),
];

/// The keys besides Ctrl chords the search takes from its one-line field (#75). Every other
/// text field keeps its arrows.
const TYPING: &[&str] = &["↓", "↑", "PgDn", "PgUp"];

/// The search's hint row, most important first.
pub const SEARCH_HINTS: &[Hint] = &[
    (&["↑", "↓"], "select"),
    (&["Enter"], "open"),
    (&["Esc"], "close"),
    (&["PgUp", "PgDn"], "page"),
];

/// The help overlay scrolls its list and closes.
const OVERLAY: &[Binding] = &[
    bind(&["j"], "Scroll these shortcuts down", Dialog, Down),
    bind(&["k"], "Scroll these shortcuts up", Dialog, Up),
    bind(&["Ctrl+D"], "Scroll down half a page", Dialog, HalfPageDown),
    bind(&["Ctrl+U"], "Scroll up half a page", Dialog, HalfPageUp),
    bind(&["g", "g"], "Scroll to the first shortcut", Dialog, First),
    bind(&["G"], "Scroll to the last shortcut", Dialog, Last),
    bind(&["?"], "Close these shortcuts", Dialog, Help),
    bind(&["Esc"], "Close these shortcuts", Dialog, Escape),
];

const FIRST_RUN: &[Binding] = &[
    bind(&["o"], "Import Windows folder", Screen, ImportFolder),
    bind(&["f"], "Import a worksy.sqlite file", Screen, ImportFile),
    bind(&["s"], "Start empty", Screen, StartEmpty),
];
const IMPORTED: &[Binding] = &[bind(&["c"], "Continue to sign in", Screen, Continue)];
const FORMS: &[Binding] = &[bind(&["i"], "Go to the first field", Screen, Insert)];
const AGENCIES: &[Binding] = &[
    bind(
        &["p"],
        "Edit the selected agency's leave policy",
        Screen,
        Policy,
    ),
    bind(
        &["v"],
        "Show the selected agency's policy history",
        Screen,
        History,
    ),
];
/// An open create or edit form ([`crate::widgets::FormModal`]). Enter in a one-line field
/// saves too, through the field itself.
const FORM: &[Binding] = &[
    bind(&["Ctrl+Enter"], "Save the form", Dialog, Confirm),
    bind(
        &["Esc"],
        "Leave the field, then cancel the form",
        Dialog,
        Escape,
    ),
];
/// An open detail table over the list: a ledger or a history.
const DETAIL: &[Binding] = &[
    bind(&["j"], "Next entry", Dialog, Down),
    bind(&["k"], "Previous entry", Dialog, Up),
    bind(&["g", "g"], "First entry", Dialog, First),
    bind(&["G"], "Last entry", Dialog, Last),
    bind(&["Esc"], "Close, back to the row", Dialog, Escape),
];
/// j/k/gg/G without the edit, new and delete keys: for lists of records that can't be made.
const MOVES: &[Binding] = LIST.split_at(4).0;
const FLAGS: &[Binding] = &[
    bind(&["Enter"], "Review the selected flag", List, Open),
    bind(&["e"], "Review the selected flag", List, Open),
    bind(&["f"], "Next status filter", Screen, NextFilter),
    bind(
        &["o"],
        "Mark the selected flag open",
        Screen,
        SetFlag(FlagStatus::Open),
    ),
    bind(
        &["u"],
        "Mark the selected flag under review",
        Screen,
        SetFlag(FlagStatus::UnderReview),
    ),
    bind(
        &["r"],
        "Resolve the selected flag",
        Screen,
        SetFlag(FlagStatus::Resolved),
    ),
];
const EMPLOYEES: &[Binding] = &[
    bind(&["a"], "Filter by agency", Screen, AgencyFilter),
    bind(&["f"], "Next status filter", Screen, NextFilter),
    bind(
        &["r"],
        "Reactivate the selected employee",
        Screen,
        Reactivate,
    ),
    bind(
        &["t"],
        "Transfer the selected employee to another agency",
        Screen,
        Transfer,
    ),
    bind(
        &["I"],
        "Import employees from Excel",
        Screen,
        ImportEmployees,
    ),
    bind(
        &["T"],
        "Download the import template",
        Screen,
        ImportTemplate,
    ),
];
/// The import dialogs' hint row (employees and opening balances).
pub const IMPORT_HINTS: &[Hint] = &[
    (&["j", "k"], "move"),
    (&["y"], "import"),
    (&["Esc"], "cancel"),
];

/// The employee import dialog: move through its rows, import, or cancel.
const IMPORT: &[Binding] = &[
    bind(&["j"], "Next import row", Dialog, Down),
    bind(&["k"], "Previous import row", Dialog, Up),
    bind(&["g", "g"], "First import row", Dialog, First),
    bind(&["G"], "Last import row", Dialog, Last),
    bind(&["y"], "Import the rows marked OK", Dialog, Confirm),
    bind(&["Esc"], "Cancel or close the import", Dialog, Escape),
];
/// An open drop-down takes the arrows and Enter itself.
const PICKER: &[Binding] = &[bind(&["Esc"], "Close the list", Dialog, Escape)];
const HOLIDAYS: &[Binding] = &[
    bind(&["H"], "Previous year", Screen, PrevYear),
    bind(&["L"], "Next year", Screen, NextYear),
    bind(&["t"], "This year", Screen, ThisYear),
    bind(
        &["C"],
        "Copy the previous year's holidays",
        Screen,
        CopyYear,
    ),
];

/// The holiday year-copy preview (#102): move, copy, or cancel.
const COPY_HOLIDAYS: &[Binding] = &[
    bind(&["j"], "Next holiday", Dialog, Down),
    bind(&["k"], "Previous holiday", Dialog, Up),
    bind(&["g", "g"], "First holiday", Dialog, First),
    bind(&["G"], "Last holiday", Dialog, Last),
    bind(&["Enter"], "Copy the holidays", Dialog, Confirm),
    bind(&["Esc"], "Cancel the copy", Dialog, Escape),
];

/// The holiday copy preview's hint row (#75, #102).
pub const COPY_HOLIDAYS_HINTS: &[Hint] = &[
    (&["Enter"], "copy"),
    (&["Esc"], "cancel"),
    (&["j", "k"], "move"),
];

const LEAVE: &[Binding] = &[
    bind(
        &["Enter"],
        "Show the selected employee's ledger",
        List,
        Open,
    ),
    bind(&["e"], "Show the selected employee's ledger", List, Open),
    bind(&["n"], "New credit, debit or adjustment", List, New),
    bind(&["a"], "Filter by agency", Screen, AgencyFilter),
    bind(&["H"], "Previous year", Screen, PrevYear),
    bind(&["L"], "Next year", Screen, NextYear),
    bind(&["t"], "This year", Screen, ThisYear),
    bind(
        &["I"],
        "Initialize the selected employee's accruals",
        Screen,
        Initialize,
    ),
    bind(
        &["O"],
        "Import opening balances from Excel",
        Screen,
        ImportOpening,
    ),
    bind(
        &["T"],
        "Download the opening-balance template",
        Screen,
        ImportTemplate,
    ),
];

/// The opening-balance dialog: move through its rows, import, or cancel.
const OPENING: &[Binding] = &[
    bind(&["j"], "Next balance row", Dialog, Down),
    bind(&["k"], "Previous balance row", Dialog, Up),
    bind(&["g", "g"], "First balance row", Dialog, First),
    bind(&["G"], "Last balance row", Dialog, Last),
    bind(&["y"], "Import the balances marked OK", Dialog, Confirm),
    bind(&["Esc"], "Cancel or close the import", Dialog, Escape),
];

const ATTENDANCE: &[Binding] = &[
    bind(&["H"], "Previous day", Screen, PrevDay),
    bind(&["L"], "Next day", Screen, NextDay),
    bind(&["←"], "Previous day", Screen, PrevDay),
    bind(&["→"], "Next day", Screen, NextDay),
    bind(&["t"], "Today", Screen, Today),
    bind(&["D"], "Pick a date", Screen, PickDate),
    LEGEND,
    bind(
        &["v"],
        "Show the selected row's change history",
        Screen,
        History,
    ),
    bind(
        &["p"],
        "Mark present",
        Screen,
        Mark(AttendanceStatus::Present),
    ),
    bind(
        &["o"],
        "Mark on site",
        Screen,
        Mark(AttendanceStatus::OnSite),
    ),
    bind(
        &["h"],
        "Mark half day",
        Screen,
        Mark(AttendanceStatus::HalfDay),
    ),
    bind(
        &["l"],
        "Mark paid leave",
        Screen,
        Mark(AttendanceStatus::PaidLeave),
    ),
    bind(
        &["P"],
        "Mark HDPL (half day + half paid leave)",
        Screen,
        Mark(AttendanceStatus::HalfDayPl),
    ),
    bind(
        &["c"],
        "Mark comp off",
        Screen,
        Mark(AttendanceStatus::CompOff),
    ),
    bind(
        &["C"],
        "Mark HDCO (half day + half comp off)",
        Screen,
        Mark(AttendanceStatus::HalfDayCo),
    ),
    bind(
        &["a"],
        "Mark absent",
        Screen,
        Mark(AttendanceStatus::Absent),
    ),
    bind(
        &["w"],
        "Mark weekly off",
        Screen,
        Mark(AttendanceStatus::WeeklyOff),
    ),
    bind(
        &["Y"],
        "Copy the previous working day's marks",
        Screen,
        CopyDay,
    ),
];

/// The copy preview (#72): move, tick, tick all, copy or cancel.
const COPY: &[Binding] = &[
    bind(&["j"], "Next copy row", Dialog, Down),
    bind(&["k"], "Previous copy row", Dialog, Up),
    bind(&["g", "g"], "First copy row", Dialog, First),
    bind(&["G"], "Last copy row", Dialog, Last),
    bind(&["x"], "Tick or untick the selected row", Dialog, Toggle),
    bind(&["a"], "Tick every row that can be copied", Dialog, TickAll),
    bind(&["y"], "Copy the ticked marks", Dialog, Confirm),
    bind(&["Esc"], "Cancel the copy", Dialog, Escape),
];

/// The monthly grid: Enter (or a double click) opens the selected day in the day view; a click
/// only moves to it (#78). The grid is a report, so
/// no `n` or `dd`: records are made and deleted in the day view.
const MONTHLY: &[Binding] = &[
    bind(
        &["Enter"],
        "Open the selected day in the day view (or double-click it)",
        List,
        Open,
    ),
    bind(
        &["e"],
        "Open the selected day in the day view (or double-click it)",
        List,
        Open,
    ),
    bind(&["a"], "Filter by agency", Screen, AgencyFilter),
    bind(&["H"], "Previous month", Screen, PrevMonth),
    bind(&["L"], "Next month", Screen, NextMonth),
    bind(&["t"], "This month", Screen, ThisMonth),
    bind(&["D"], "Pick a month", Screen, PickDate),
    bind(&["x"], "Export to Excel", Screen, Export),
    LEGEND,
];

/// `i` (info) on the day view and the grid: the global `?` is the shortcut list (#80).
const LEGEND: Binding = bind(&["i"], "Show what the codes mean", Screen, Legend);

/// The open code legend.
const LEGEND_OPEN: &[Binding] = &[
    bind(&["i"], "Close what the codes mean", Dialog, Legend),
    bind(&["Esc"], "Close what the codes mean", Dialog, Escape),
];

/// The monthly grid's month picker (#80): a month and year grid, all from the keys.
const MONTH_PICKER: &[Binding] = &[
    bind(&["←"], "Previous month", Dialog, Left),
    bind(&["→"], "Next month", Dialog, Right),
    bind(&["↑"], "Three months back", Dialog, Up),
    bind(&["↓"], "Three months on", Dialog, Down),
    bind(&["h"], "Previous month", Dialog, Left),
    bind(&["l"], "Next month", Dialog, Right),
    bind(&["k"], "Three months back", Dialog, Up),
    bind(&["j"], "Three months on", Dialog, Down),
    bind(&["H"], "Previous year", Dialog, PrevYear),
    bind(&["L"], "Next year", Dialog, NextYear),
    bind(&["Enter"], "Show the highlighted month", Dialog, Open),
    bind(&["Esc"], "Close the month picker", Dialog, Escape),
];

/// The month picker's hint row.
pub const MONTH_PICKER_HINTS: &[Hint] = &[
    (&["Enter"], "show"),
    (&["Esc"], "close"),
    (&["←", "→", "↑", "↓"], "move"),
    (&["H", "L"], "year"),
];

/// `x` on a list that exports (#21); the monthly grid has it in [`MONTHLY`].
const EXPORTS: &[Binding] = &[bind(&["x"], "Export to Excel", Screen, Export)];

/// The export dialog: move, pick rows, change the scope, search, export or cancel.
const EXPORT: &[Binding] = &[
    bind(&["j"], "Next row", Dialog, Down),
    bind(&["k"], "Previous row", Dialog, Up),
    bind(&["g", "g"], "First row", Dialog, First),
    bind(&["G"], "Last row", Dialog, Last),
    bind(&["x"], "Pick or unpick the selected row", Dialog, Toggle),
    bind(&["s"], "Next scope", Dialog, NextFilter),
    bind(&["f"], "Next format (attendance)", Dialog, NextFormat),
    bind(&["/"], "Search the list", Dialog, Filter),
    bind(&["Enter"], "Export", Dialog, Confirm),
    bind(&["y"], "Export", Dialog, Confirm),
    bind(&["Esc"], "Cancel the export", Dialog, Escape),
];

/// The export dialog's hint row.
pub const EXPORT_HINTS: &[Hint] = &[
    (&["Enter"], "export"),
    (&["Esc"], "cancel"),
    (&["j", "k"], "move"),
    (&["x"], "pick"),
    (&["s"], "scope"),
    (&["/"], "search"),
];

/// The Exports page (#55): j/k (from [`MOVES`]) pick an export, Enter or x starts it.
const EXPORT_PAGE: &[Binding] = &[
    bind(&["Enter"], "Export the selected kind", List, Open),
    bind(&["x"], "Export the selected kind", Screen, Export),
];

/// The month or year step's hint row.
pub const PERIOD_HINTS: &[Hint] = &[
    (&["Enter"], "continue"),
    (&["Esc"], "cancel"),
    (&["←", "→"], "step"),
];

/// The month or year asked before an attendance or leave export.
const PERIOD: &[Binding] = &[
    bind(&["←"], "Previous month or year", Dialog, PrevMonth),
    bind(&["→"], "Next month or year", Dialog, NextMonth),
    bind(&["H"], "Previous month or year", Dialog, PrevMonth),
    bind(&["L"], "Next month or year", Dialog, NextMonth),
    bind(&["Enter"], "Continue to the scope", Dialog, Confirm),
    bind(&["y"], "Continue to the scope", Dialog, Confirm),
    bind(&["Esc"], "Cancel the export", Dialog, Escape),
];

/// The comp-off list: Enter shows history, `n` credits, `a` adjusts. Entries are never
/// deleted (corrections are adjustments), so no `dd`.
const COMP_OFFS: &[Binding] = &[
    bind(
        &["Enter"],
        "Show the selected employee's history",
        List,
        Open,
    ),
    bind(&["e"], "Show the selected employee's history", List, Open),
    bind(
        &["n"],
        "Credit comp off to the selected employee",
        List,
        New,
    ),
    bind(
        &["a"],
        "Adjust the selected employee's comp off",
        Screen,
        Adjust,
    ),
];

/// The dashboard: j/k in the focused panel, `f` to the next panel, Enter to deal with the row;
/// a key for each header button, tile and card (#56).
const DASHBOARD: &[Binding] = &[
    bind(&["Enter"], "Open the selected row's screen", List, Open),
    bind(&["e"], "Open the selected row's screen", List, Open),
    bind(&["f"], "Next panel", Screen, NextPanel),
    bind(&["m"], "Mark today's attendance", Screen, Go(Jump::Today)),
    bind(
        &["c"],
        "Holidays & weekly offs",
        Screen,
        Go(Jump::Screen(Section::Calendar)),
    ),
    bind(
        &["1"],
        "Employees (total employees)",
        Screen,
        Go(Jump::Screen(Section::Employees)),
    ),
    bind(
        &["2"],
        "Agencies (active agencies)",
        Screen,
        Go(Jump::Screen(Section::Agencies)),
    ),
    bind(
        &["3"],
        "Today's attendance (attendance %)",
        Screen,
        Go(Jump::Today),
    ),
    bind(
        &["4"],
        "Flags (open flags)",
        Screen,
        Go(Jump::Screen(Section::Flags)),
    ),
    bind(
        &["l"],
        "Leave balances",
        Screen,
        Go(Jump::Screen(Section::Leave)),
    ),
    bind(
        &["x"],
        "Exports",
        Screen,
        Go(Jump::Screen(Section::Exports)),
    ),
];

/// The profile page (#64): j/k pick a card, Enter runs its action.
const PROFILE: &[Binding] = &[
    bind(&["j"], "Next card", List, Down),
    bind(&["k"], "Previous card", List, Up),
    bind(&["Enter"], "Use the selected card", List, Open),
];

/// The current screen's own keys, past the global ones.
fn screen_keys(s: &State) -> Vec<&'static [Binding]> {
    match s.route {
        Route::FirstRun => match s.import {
            None | Some(Import::Failed(_)) => vec![FIRST_RUN],
            Some(Import::Done(_)) => vec![IMPORTED],
            Some(Import::Running(_)) => vec![],
        },
        Route::Refused => vec![],
        Route::Login | Route::ForcedChange => vec![FORMS],
        Route::Shell(Section::Profile) => vec![SHELL, PROFILE],
        Route::Shell(Section::Agencies) => vec![SHELL, LIST, FILTER, AGENCIES],
        Route::Shell(Section::Calendar) => vec![SHELL, LIST, HOLIDAYS],
        Route::Shell(Section::Employees) => vec![SHELL, LIST, FILTER, EMPLOYEES, EXPORTS],
        Route::Shell(Section::Flags) => vec![SHELL, MOVES, FLAGS, EXPORTS],
        // The ledger is an audit trail: no dd.
        Route::Shell(Section::Leave) => vec![SHELL, MOVES, FILTER, LEAVE, EXPORTS],
        Route::Shell(Section::CompOffs) => vec![SHELL, MOVES, FILTER, COMP_OFFS, EXPORTS],
        Route::Shell(Section::Monthly) => vec![SHELL, MOVES, GRID, FILTER, MONTHLY],
        // Every active employee is already a row, so no `n` (LIST[6]).
        Route::Shell(Section::Attendance) => {
            vec![SHELL, &LIST[..6], &LIST[7..], FILTER, ATTENDANCE]
        }
        Route::Shell(Section::Dashboard) => vec![SHELL, MOVES, DASHBOARD],
        Route::Shell(Section::Exports) => vec![SHELL, MOVES, EXPORT_PAGE],
    }
}

/// Every action on the current screen, ignoring any open dialog: what `?` lists.
pub fn screen_bindings(s: &State) -> Vec<&'static Binding> {
    GLOBAL
        .iter()
        .chain(ZOOM)
        .chain(screen_keys(s).into_iter().flatten())
        .collect()
}

/// The keys that work right now: a dialog's, or the screen's.
pub fn active(s: &State) -> Vec<&'static Binding> {
    if s.overlay == Some(Overlay::Search) {
        SEARCH.iter().chain(ZOOM).collect()
    } else if s.overlay.is_some() {
        OVERLAY.iter().chain(ZOOM).collect()
    } else if s.confirm.is_some() {
        DIALOG.iter().chain(ZOOM).collect()
    } else if s.employees.import.is_some() {
        IMPORT.iter().chain(ZOOM).collect()
    } else if s.leave.opening.is_some() {
        OPENING.iter().chain(ZOOM).collect()
    } else if s.attendance.copy.is_some() {
        COPY.iter().chain(ZOOM).collect()
    } else if s.holidays.copy.is_some() {
        COPY_HOLIDAYS.iter().chain(ZOOM).collect()
    } else if s.export.what.is_some() {
        EXPORT.iter().chain(ZOOM).collect()
    } else if s.exports.picking {
        PICKER.iter().chain(ZOOM).collect()
    } else if s.exports.ask.is_some() {
        PERIOD.iter().chain(ZOOM).collect()
    } else if s.monthly.month_picker.open {
        MONTH_PICKER.iter().chain(ZOOM).collect()
    } else if s.legend {
        LEGEND_OPEN.iter().chain(ZOOM).collect()
    } else if s.employees.picker.is_some()
        || s.attendance.popup_open()
        || s.leave.picker
        || s.monthly.popup_open()
    {
        PICKER.iter().chain(ZOOM).collect()
    } else if s.form_open() {
        FORM.iter().chain(ZOOM).collect()
    } else if s.detail_open() {
        DETAIL.iter().chain(ZOOM).collect()
    } else {
        screen_bindings(s)
    }
}

/// The help and search overlays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    Help,
    /// Ctrl+K (`crate::search`).
    Search,
}

/// The start of a sequence, waiting for its next key.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    pub keys: Vec<String>,
    /// When the first key came, on the frame clock.
    pub at: f64,
}

/// A selected row (and column, in a grid) that j/k/h/l/gg/G move.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub col: usize,
}

impl Cursor {
    /// Moves for `cmd` within `rows` × `cols`. False for a command that isn't a move.
    pub fn step(&mut self, cmd: Cmd, rows: usize, cols: usize) -> bool {
        let (last_row, last_col) = (rows.saturating_sub(1), cols.saturating_sub(1));
        self.row = self.row.min(last_row);
        self.col = self.col.min(last_col);
        match cmd {
            Down => self.row = (self.row + 1).min(last_row),
            Up => self.row = self.row.saturating_sub(1),
            Right => self.col = (self.col + 1).min(last_col),
            Left => self.col = self.col.saturating_sub(1),
            First => self.row = 0,
            Last => self.row = last_row,
            Reveal => {}
            _ => return false,
        }
        true
    }

    /// Selects the first item `is` matches. False when none does.
    pub fn select<T>(&mut self, items: &[T], is: impl Fn(&T) -> bool) -> bool {
        items.iter().position(is).map(|i| self.row = i).is_some()
    }

    /// The selected item, kept in range when the list shrank.
    pub fn pick<'a, T>(&self, items: &'a [T]) -> Option<&'a T> {
        items.get(self.row.min(items.len().saturating_sub(1)))
    }
}

/// The name a key goes by in [`Binding::keys`], or `None` for keys the keymap never binds.
fn key_name(ev: &KeyEvent) -> Option<String> {
    let m = ev.mods;
    match &ev.key {
        Key::Command(c) if !m.alt && !m.logo => Some(format!("Ctrl+{}", c.to_ascii_uppercase())),
        Key::Text(t) if !m.cmd && !m.ctrl && !m.alt && !m.logo && t == " " => Some("Space".into()),
        Key::Text(t) if !m.cmd && !m.ctrl && !m.alt && !m.logo && t.chars().count() == 1 => {
            Some(t.clone())
        }
        Key::Escape => Some("Esc".into()),
        Key::Left if m == Default::default() => Some("←".into()),
        Key::Right if m == Default::default() => Some("→".into()),
        Key::Up if m == Default::default() => Some("↑".into()),
        Key::Down if m == Default::default() => Some("↓".into()),
        Key::PageUp if m == Default::default() => Some("PgUp".into()),
        Key::PageDown if m == Default::default() => Some("PgDn".into()),
        Key::Enter if m == Default::default() => Some("Enter".into()),
        Key::Enter if m.ctrl && !m.alt && !m.logo => Some("Ctrl+Enter".into()),
        _ => None,
    }
}

/// The window's key hook (`App::on_key_capture`), so it sees keys before any control.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(name) = key_name(ev) else {
        return false;
    };
    // Insert mode: a text field types every key but Ctrl chords; Esc leaves it.
    if tx.text_focused() {
        if name == "Esc" {
            s.pending = None;
            // A modal's focus trap takes a blurred focus straight back to its field, so a
            // form's field hands it to Save instead: the next Esc cancels, Enter saves.
            if s.form_open() {
                tx.focus("form-save", false);
            } else {
                tx.blur();
            }
            return true;
        }
        let typing = s.overlay == Some(Overlay::Search) && TYPING.contains(&name.as_str());
        if !name.starts_with("Ctrl+") && !typing {
            return false;
        }
    }
    // The export steps and holiday copy bind Enter to go ahead, but on their focused Cancel it cancels (#81).
    if name == "Enter"
        && (s.exports.ask.is_some() || s.export.what.is_some() || s.holidays.copy.is_some())
        && tx.focused() == Some("form-cancel")
    {
        run(s, Escape, tx);
        return true;
    }
    // A focused button takes its own Enter, unless the keys in play bind Enter: a row's
    // button left focused by a click must not steal the list's Enter (#61), and in the search
    // Enter opens the selected result.
    // Space too: it presses a focused button unless a sequence starts with it.
    if (name == "Enter" || name == "Space")
        && tx.focused().is_some()
        && !active(s).iter().any(|b| b.keys[0] == name)
    {
        return false;
    }
    let now = tx.clock();
    let mut keys = s
        .pending
        .take()
        .filter(|p| now < p.at + SEQUENCE_SECONDS)
        .map_or_else(Vec::new, |p| p.keys);
    keys.push(name.clone());
    if !press(s, keys, now, tx) && name != "Esc" {
        // `gj`: drop the dead `g` and try `j` on its own.
        return press(s, vec![name], now, tx);
    }
    true
}

/// Runs the binding `keys` names, or waits for the rest of a sequence. False when nothing
/// starts with `keys`.
fn press(s: &mut State, keys: Vec<String>, now: f64, tx: &mut Tx) -> bool {
    let active = active(s);
    let same =
        |b: &Binding, n: usize| b.keys.len() >= n && b.keys.iter().zip(&keys).all(|(a, b)| a == b);
    if let Some(b) = active
        .iter()
        .find(|b| b.keys.len() == keys.len() && same(b, keys.len()))
    {
        run(s, b.cmd, tx);
        return true;
    }
    if active.iter().any(|b| same(b, keys.len())) {
        s.pending = Some(Pending { keys, at: now });
        tx.wake_at(now + SEQUENCE_SECONDS);
        return true;
    }
    false
}

/// Frame hook: a sequence left half-typed times out. Returns true when it did.
pub fn poll(s: &mut State, now: f64) -> bool {
    let expired = s
        .pending
        .as_ref()
        .is_some_and(|p| now >= p.at + SEQUENCE_SECONDS);
    if expired {
        s.pending = None;
    }
    expired
}

fn next_section(current: Section, by: isize) -> Section {
    let all = Section::ALL;
    let i = all.iter().position(|&x| x == current).unwrap_or(0) as isize;
    all[(i + by).rem_euclid(all.len() as isize) as usize]
}

fn run(s: &mut State, cmd: Cmd, tx: &mut Tx) {
    let section = match s.route {
        Route::Shell(section) => Some(section),
        _ => None,
    };
    let zoom = matches!(cmd, ZoomIn | ZoomOut | ZoomReset);
    if s.overlay == Some(Overlay::Search) && cmd != Escape && !zoom {
        return s.search_key(cmd, tx);
    }
    if s.overlay == Some(Overlay::Help) && !matches!(cmd, Help | Escape) && !zoom {
        return help_scroll(cmd, tx);
    }
    match (cmd, section) {
        (Help, _) => {
            s.overlay = match s.overlay {
                Some(Overlay::Help) => None,
                _ => Some(Overlay::Help),
            }
        }
        (Search, _) => s.open_search(tx),
        (ToggleNav, _) => s.nav_open = !s.nav_open,
        (Legend, _) => s.legend = !s.legend,
        (ZoomIn, _) => s.zoom(1),
        (ZoomOut, _) => s.zoom(-1),
        (ZoomReset, _) => s.zoom(0),
        (NextSection, Some(x)) => s.go(next_section(x, 1)),
        (PrevSection, Some(x)) => s.go(next_section(x, -1)),
        // A form's button may hold the focus; once the form is gone, nothing should.
        (Escape, _) => {
            escape(s);
            tx.blur();
        }
        (Confirm, _) => {
            if let Some(c) = s.confirm.take() {
                s.run(c.action);
            } else if s.employees.import.is_some() {
                s.finish_employee_import();
            } else if s.leave.opening.is_some() {
                s.finish_opening_import();
            } else if s.attendance.copy.is_some() {
                s.finish_copy_day();
            } else if s.holidays.copy.is_some() {
                s.finish_copy_holidays(tx);
            } else if s.export.what.is_some() {
                s.start_export(tx);
            } else if s.exports.ask.is_some() {
                s.continue_export();
            } else if s.form_open() {
                s.save_form(tx);
            }
        }
        (ImportFolder, _) => crate::ui::pick_import(tx, true),
        (ImportFile, _) => crate::ui::pick_import(tx, false),
        (StartEmpty, _) => s.start_empty(),
        (Continue, _) => s.finish_import(),
        (Insert, _) => tx.focus(
            match s.route {
                Route::Login => "username",
                Route::ForcedChange => "new-password",
                _ => "current-password",
            },
            true,
        ),
        _ if s.export.what.is_some() => s.export_key(cmd, tx),
        _ if s.exports.ask.is_some() => s.period_key(cmd),
        (Export, Some(Section::Employees)) => s.open_export(What::Employees),
        (Export, Some(Section::Leave)) => s.open_export(What::Leave(s.leave.year)),
        (Export, Some(Section::CompOffs)) => s.open_export(What::CompOff),
        (Export, Some(Section::Flags)) => s.open_export(What::Flags),
        (_, Some(Section::Agencies)) => s.agency_key(cmd, tx),
        (_, Some(Section::Calendar)) => s.holiday_key(cmd, tx),
        (_, Some(Section::Employees)) => s.employee_key(cmd, tx),
        (_, Some(Section::Flags)) => s.flag_key(cmd, tx),
        (_, Some(Section::Attendance)) => s.attendance_key(cmd, tx),
        (_, Some(Section::Leave)) => s.leave_key(cmd, tx),
        (_, Some(Section::CompOffs)) => s.comp_off_key(cmd, tx),
        (_, Some(Section::Monthly)) => s.monthly_key(cmd, tx),
        (_, Some(Section::Dashboard)) => s.dashboard_key(cmd, tx),
        (_, Some(Section::Exports)) => s.exports_key(cmd, tx),
        (_, Some(Section::Profile)) => s.profile_key(cmd, tx),
        _ => {}
    }
}

/// Scrolls the current list's selected row back into view, as a move would.
pub fn reveal(s: &mut State, tx: &mut Tx) {
    run(s, Reveal, tx);
}

/// The `?` list's scroll viewport.
const HELP_SCROLL: &str = "help-scroll";

/// j/k scroll the `?` list a line, Ctrl+D/U half its view, gg/G to its ends.
fn help_scroll(cmd: Cmd, tx: &mut Tx) {
    const LINE: f32 = 24.0;
    let half = match cmd {
        First => return tx.scroll_to_y(HELP_SCROLL, 0.0),
        Last => return tx.scroll_to_bottom_instant(HELP_SCROLL),
        Down => return scroll_help_by(tx, move |_| LINE),
        Up => return scroll_help_by(tx, move |_| -LINE),
        HalfPageDown => 0.5,
        HalfPageUp => -0.5,
        _ => return,
    };
    scroll_help_by(tx, move |view_h| view_h * half);
}

/// Scrolls the `?` list by `by(view height)` points from where it is: the viewport's top less
/// the list's (scrolled) top is the offset.
fn scroll_help_by(tx: &mut Tx, by: impl FnOnce(f32) -> f32 + 'static) {
    let view = Rc::new(Cell::new(None));
    let seen = view.clone();
    tx.read_layout(HELP_SCROLL, move |_: &mut State, r, _| seen.set(r));
    tx.read_layout("help-list", move |_: &mut State, list, tx| {
        if let (Some(v), Some(l)) = (view.get(), list) {
            tx.scroll_to_y(HELP_SCROLL, v[1] - l[1] + by(v[3]));
        }
    });
}

/// Esc in normal mode: closes the top dialog, else the screen's open form.
fn escape(s: &mut State) {
    if s.overlay.take().is_some() || s.confirm.take().is_some() || std::mem::take(&mut s.legend) {
        return;
    }
    if s.nav_open {
        s.nav_open = false;
        return;
    }
    if s.export.what.is_some() {
        return s.close_export();
    }
    if std::mem::take(&mut s.exports.picking) {
        return;
    }
    if s.exports.ask.is_some() {
        return s.close_period();
    }
    match s.route {
        Route::Shell(Section::Agencies) => s.agency_escape(),
        Route::Shell(Section::Calendar) => s.holiday_escape(),
        Route::Shell(Section::Employees) => s.employee_escape(),
        Route::Shell(Section::Flags) => s.close_flag_review(),
        Route::Shell(Section::Attendance) => s.attendance_escape(),
        Route::Shell(Section::Leave) => s.leave_escape(),
        Route::Shell(Section::CompOffs) => s.comp_off_escape(),
        Route::Shell(Section::Monthly) => s.monthly_escape(),
        Route::Shell(Section::Profile) => s.close_password(),
        _ => s.form_error = None,
    }
}

/// The overlays: `?` help and the Ctrl+K search.
pub fn overlay(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let close = |s: &mut State| s.overlay = None;
    match s.overlay {
        None => {}
        Some(Overlay::Search) => crate::search::overlay(s, k, layer),
        Some(Overlay::Help) => {
            let mut list = col().key("help-list").w_full().px(16.0).pb(16.0).gap(4.0);
            let mut scope = None;
            let import: &[Binding] = match s.route {
                Route::Shell(Section::Employees) => IMPORT,
                Route::Shell(Section::Leave) => OPENING,
                Route::Shell(Section::Attendance) => COPY,
                Route::Shell(Section::Calendar) => COPY_HOLIDAYS,
                _ => &[],
            };
            let export = match s.route {
                Route::Shell(
                    Section::Monthly
                    | Section::Employees
                    | Section::Leave
                    | Section::CompOffs
                    | Section::Flags
                    | Section::Exports,
                ) => EXPORT,
                _ => &[],
            };
            let period = match s.route {
                Route::Shell(Section::Exports) => PERIOD,
                Route::Shell(Section::Monthly) => MONTH_PICKER,
                _ => &[],
            };
            let legend = match s.route {
                Route::Shell(Section::Monthly | Section::Attendance) => LEGEND_OPEN,
                _ => &[],
            };
            let search = match s.route {
                Route::Shell(_) => SEARCH,
                _ => &[],
            };
            let (forms, details) = match s.route {
                Route::Shell(_) => (FORM, DETAIL),
                _ => (&[][..], &[][..]),
            };
            let all = screen_bindings(s)
                .into_iter()
                .chain(DIALOG)
                .chain(import)
                .chain(period)
                .chain(legend)
                .chain(export)
                .chain(search)
                .chain(forms)
                .chain(details)
                .chain(OVERLAY);
            for (i, b) in all.enumerate() {
                if scope != Some(b.scope) {
                    scope = Some(b.scope);
                    list = list.child(
                        text(b.scope.title())
                            .key(format!("help-scope-{i}"))
                            .font(k.ty.ui_medium)
                            .color(k.c.text_base)
                            .mt(8.0),
                    );
                }
                list = list.child(
                    row()
                        .key(format!("help-{i}"))
                        .w_full()
                        .gap(12.0)
                        .child(
                            text(b.keys_label())
                                .font(k.ty.ui_medium)
                                .color(k.c.text_base)
                                .w(96.0),
                        )
                        .child(muted(k, "label", b.label).shrink().min_w(0.0)),
                );
            }
            crate::widgets::Modal::new("help", "Keyboard shortcuts", close)
                .close_button()
                .build(
                    s,
                    k,
                    // The panel is capped at the window; the list scrolls in what's left.
                    col()
                        .key(HELP_SCROLL)
                        .w_full()
                        .shrink()
                        .min_h(0.0)
                        .scroll(ScrollSpec::default())
                        .child(list),
                    layer,
                );
        }
    }
}

/// The half-typed sequence (`g…`), shown while it waits.
pub fn pending(s: &State, k: &Kit) -> Option<El> {
    let p = s.pending.as_ref()?;
    Some(
        text(format!("{}…", p.keys.concat()))
            .key("pending-keys")
            .role("status")
            .font(k.ty.ui_medium)
            .color(k.c.text_muted),
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Every table a screen can put together.
    const TABLES: &[&[Binding]] = &[
        GLOBAL,
        ZOOM,
        SHELL,
        LIST,
        FILTER,
        GRID,
        DIALOG,
        OVERLAY,
        FORM,
        DETAIL,
        FIRST_RUN,
        IMPORTED,
        FORMS,
        AGENCIES,
        EMPLOYEES,
        IMPORT,
        OPENING,
        COPY,
        PICKER,
        HOLIDAYS,
        COPY_HOLIDAYS,
        FLAGS,
        ATTENDANCE,
        LEAVE,
        COMP_OFFS,
        MONTHLY,
        EXPORT,
        EXPORTS,
        SEARCH,
        DASHBOARD,
        EXPORT_PAGE,
        PERIOD,
        PROFILE,
        LEGEND_OPEN,
        MONTH_PICKER,
    ];

    /// No key (or sequence) in `set` is another's, or the start of another's.
    pub(crate) fn assert_no_clash(what: &str, set: &[&Binding]) {
        for (i, a) in set.iter().enumerate() {
            for b in &set[i + 1..] {
                let n = a.keys.len().min(b.keys.len());
                assert_ne!(a.keys[..n], b.keys[..n], "{what}: {a:?} clashes with {b:?}");
            }
        }
    }

    #[test]
    fn no_clash_within_a_scope() {
        for scope in [Global, Screen, List, Grid, Dialog] {
            for table in TABLES {
                let set: Vec<_> = table.iter().filter(|b| b.scope == scope).collect();
                assert_no_clash(&format!("{scope:?}"), &set);
            }
        }
        // A grid is a list with columns.
        let grid: Vec<_> = LIST.iter().chain(GRID).chain(SHELL).chain(GLOBAL).collect();
        assert_no_clash("grid screen", &grid);
    }

    /// Each hint row names keys its dialog binds.
    #[test]
    fn hints_name_bound_keys() {
        for (hints, table) in [
            (SEARCH_HINTS, SEARCH),
            (IMPORT_HINTS, IMPORT),
            (IMPORT_HINTS, OPENING),
            (EXPORT_HINTS, EXPORT),
            (PERIOD_HINTS, PERIOD),
            (MONTH_PICKER_HINTS, MONTH_PICKER),
            (COPY_HOLIDAYS_HINTS, COPY_HOLIDAYS),
        ] {
            for (keys, label) in hints {
                for key in *keys {
                    assert!(
                        table.iter().any(|b| b.keys == [*key]),
                        "{key} ({label}) isn't bound"
                    );
                }
            }
        }
        for key in TYPING {
            assert!(SEARCH.iter().any(|b| b.keys == [*key]), "{key}");
        }
    }

    #[test]
    fn cursor_moves_and_stays_in_range() {
        let mut c = Cursor::default();
        for cmd in [Down, Down, Down, Right, Right, Right] {
            assert!(c.step(cmd, 3, 2));
        }
        assert_eq!(c, Cursor { row: 2, col: 1 });
        c.step(Up, 3, 2);
        c.step(Left, 3, 2);
        assert_eq!(c, Cursor { row: 1, col: 0 });
        c.step(Last, 5, 2);
        assert_eq!(c.row, 4);
        c.step(First, 5, 2);
        assert_eq!(c.row, 0);
        assert!(!c.step(Open, 5, 2));
        // The list shrank under the cursor.
        let c = Cursor { row: 9, col: 0 };
        assert_eq!(c.pick(&[1, 2]), Some(&2));
        assert_eq!(c.pick::<i32>(&[]), None);
    }

    #[test]
    fn sections_wrap() {
        assert_eq!(next_section(Section::Profile, 1), Section::Dashboard);
        assert_eq!(next_section(Section::Dashboard, -1), Section::Profile);
        assert_eq!(next_section(Section::Dashboard, 1), Section::Attendance);
    }

    #[test]
    fn keys_label() {
        assert_eq!(SHELL[0].keys_label(), "Shift+J");
        assert_eq!(LIST[2].keys_label(), "gg");
        assert_eq!(SHELL[2].keys_label(), "Ctrl+K");
        assert_eq!(SHELL[3].keys_label(), "Ctrl+B");
        assert_eq!(SHELL[4].keys_label(), "Space e");
        assert_eq!(GLOBAL[0].keys_label(), "?");
        assert_eq!(ZOOM[1].keys_label(), "Ctrl++");
    }
}
