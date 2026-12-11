# Worksy Rust Rewrite Roadmap (Rune UI)

## Goal

Replace the Windows Electron desktop app (React/Vite frontend + NestJS/sql.js backend) with a single
native Rust binary using [Rune](https://github.com/anomalyco/rune), pinned to `dev` @
`e3e98b7d72e963ada34c47f5640b8115ba0d5866`.

Targets:

- Native Linux binary for Arch Linux / Omarchy (Hyprland, Wayland) first. Windows/macOS stay possible through Rune but are not in scope.
- One process: no Node.js, no Electron, no webview, no local HTTP server.
- Lower memory use and faster startup than Electron.
- Open existing Windows data (`%APPDATA%\Worksy\worksy.sqlite`) without data loss.
- Keep all current business behavior: attendance, paid-leave ledger, leave balances, flags, exports.

Scope (decided 2026-12-01): admin-only desktop app. Mobile is not used, so the employee portal,
mobile app, HTTP API and hosted Postgres API are all out of scope. No new features.

## Current system map

| Area | Location | Responsibility |
|---|---|---|
| Desktop shell | `web/electron/main.cjs` | spawns backend on `127.0.0.1`, opens window, backs up DB on start (keeps 10) |
| Frontend | `web/src` (React/Vite) | admin + employee UI |
| Backend/API | `backend/src` (NestJS, 47 routes) | auth, agencies, employees, attendance, leaves, flags, exports |
| Shared types | `shared/types.ts` | DTOs and string-union enums |
| Desktop data | `%APPDATA%\Worksy\worksy.sqlite` (sql.js, `synchronize: true`) | all desktop state |
| Server data | Postgres via `backend/src/migrations/1793577600000-initial-production-schema.ts` | production API state |
| Mobile | `mobile/` (git submodule, Expo) | not used; out of scope |

Domain modules to port (line counts show where the risk is):

- `backend/src/attendance` (~500 lines) — marking, deletion, history, summaries, paid-leave reconciliation
- `backend/src/leave` (~660 lines) — balances, projections, adjustments, opening-balance import
- `backend/src/export` (~240 lines) — Excel reports (exceljs)
- `backend/src/employee` — CRUD, Excel import/template, username generation, photo validation (base64 data URL ≤ 100 KB, or URL)
- `backend/src/agency` — CRUD, leave policy
- `backend/src/flag` — attendance flags
- `backend/src/auth` — admin login, password change, profile (employee logins are mobile-only, so not ported)
- `backend/src/seed` — admin bootstrap (`admin/admin`, forced password change)

## New requirements (beyond parity)

Full detail is in GitHub issue #1.

- **Monthly report columns:** Total Days, Present (includes on-site), Half Day, Weekly Off, Paid Leave, Comp Off, Holiday, Absent, Payable Days.
  - Payable = Total − Absent.
  - Absent = loss-of-pay days: absences, the uncovered 0.5 of each half day, PL or comp-off days taken beyond the balance, and unmarked working days.
- **HDPL / HDCO:** half day worked plus half day paid leave or comp off. The day is fully payable, like PL, and only 0.5 is deducted from the balance. A shortfall becomes loss of pay. HDPL counts 0.5 under Present and 0.5 under Paid Leave (HDCO: 0.5 under Comp Off).
- **Zoom:** Ctrl+= / Ctrl+- / Ctrl+0, from 50% to 300%, remembered in `$XDG_CONFIG_HOME/worksy/settings.toml` (#28).
- **Vim-style shortcuts:** one keymap registry. Shift+J/K switch sidebar sections, j/k/h/l, gg/G, `/`, Enter/e, n, dd, Shift+H/L for previous/next day or month, t for today, `?` for help. Text fields are insert mode (#29). Every screen registers its actions.
- **Paid leave over balance** is no longer rejected. It is saved but counted as loss of pay.
- **Weekly offs** are automatic: Sundays plus the 2nd and 4th Saturdays (banking calendar). The 1st, 3rd and 5th Saturdays are working days.
- **Holidays** are stored in a table, seeded from the current 2026 list, and editable. An employee's attendance record overrides the calendar.
- **Comp-off ledger:** credits are manual. A comp-off day is paid while there is balance, and is loss of pay after that.
- **UI:** previous/next day and month navigation with keyboard shortcuts. The monthly grid has a frozen date row and frozen name columns.
- **Exports** can be scoped to all employees, selected agencies, selected employees or one individual.
- **Leave carry-forward** is set per agency policy. A month rule (carry or lapse at month end, optional cap) and a year rule (carry or lapse, optional cap) are set separately. Lapsed days are recorded as `LAPSE` ledger entries, and existing policies keep today's behaviour.

## Key corrections to the earlier draft

1. **The desktop schema is not the migration file.** Desktop mode uses TypeORM `sqljs` with
   `synchronize: true` (`backend/src/app.module.ts`), so the SQLite schema is generated from
   `backend/src/entities/*.ts`. The migration file is Postgres DDL (`SERIAL`, `timestamp`, `now()`) and
   is only used by the hosted API. Source of truth for Rust = `sqlite3 worksy.sqlite .schema` from a
   real Windows DB.
2. **No JWT in a native single-process app.** There is no network boundary. Use an in-memory
   `Session { user_id }` and allow only `ADMIN` users to log in. Keep bcrypt to verify existing hashes.
   Employee `users` rows are kept untouched in the DB.
3. **"Importer" is mostly a file copy.** The old file is plain SQLite. Since the Rust app uses the
   same schema, migration = copy + verify + apply any new Rust migrations. No row-by-row copy, no
   `sqlite_sequence` rewrite.
4. **Rune patch list was incomplete.** Rune's root `Cargo.toml` also patches `accesskit_unix`
   (Linux accessibility). Copy the patch block from the pinned rev, not from the README.
5. **Fewer crates.** Seven crates is too many for a small attendance app. Two are enough (below).
6. **No mobile, no employee portal.** Mobile is unused, so the desktop app is admin-only and needs no server.

## Architecture

```text
worksy-rs/
  Cargo.toml            # workspace + Rune [patch.crates-io]
  crates/
    worksy-core/        # domain rules, SQLite repo (rusqlite), xlsx import/export, migrate. No UI.
    worksy/             # binary: Rune UI + CLI subcommands (migrate, backup, doctor)
  migrations/           # 0001_baseline.sql = frozen schema from a real Windows DB
  packaging/            # PKGBUILD, .desktop, icon
```

Split `worksy-core` further only when a second consumer appears (for example an Axum server).

### Rune dependency pin

Cargo does not apply a dependency's `[patch]`, so the workspace root must repeat Rune's patches at
the same rev. Copy the list from the pinned `Cargo.toml` (`[patch.crates-io]`), mapping each `path =
"vendor/x"` to the git rev:

```toml
[workspace.dependencies]
rune = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }
rune-kit = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }

[patch.crates-io]
winit = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }
sctk-adwaita = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }
parley_engine = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }
wgpu-hal = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }
naga = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }
accesskit_windows = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }
accesskit_macos = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }
accesskit_atspi_common = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }
accesskit_unix = { git = "https://github.com/anomalyco/rune", rev = "e3e98b7d72e963ada34c47f5640b8115ba0d5866" }
```

Notes:

- Rune is pre-release (`0.0.1`, MIT). On crates.io it ships as `rune-ui` (lib name `rune`). The
  crates.io crate called `rune` is an unrelated scripting language, so always use the git dependency.
- Use Rune's `scripts/check_rune_pins.py` in CI so every Rune line keeps the same rev.
- Upstream does not take PRs; bugs go in as issues. Budget for working around gaps locally.
- Linux rendering is wgpu over **Vulkan**. Target machines need a working Vulkan driver (`vulkan-radeon`, `vulkan-intel` or `nvidia-utils`).

### Other crates

- `rusqlite` (feature `bundled`) — sync is fine for a desktop app
- `bcrypt` — verify existing hashes unchanged
- `calamine` (read xlsx) + `rust_xlsxwriter` (write xlsx)
- `chrono`, `serde`, `anyhow`/`thiserror`, `tracing`
- `clap` for the CLI subcommands

Dropped: `jsonwebtoken`, `tokio`, `uuid` (PKs are integer autoincrement), `sqlx`.

## Data strategy

### Baseline schema

1. Get a real `worksy.sqlite` from Windows (see steps below).
2. Dump it with `sqlite3 worksy.sqlite .schema` and commit it as `migrations/0001_baseline.sql`.
3. Record a schema fingerprint (normalized `sqlite_master` SQL hash). On open, the Rust app
   refuses any DB whose fingerprint matches no known version.
4. Track Rust migrations in `PRAGMA user_version`. Baseline = 1.

Things to check in the dump: TypeORM's sqlite date/time text formats, booleans stored as `0/1`,
string enums stored as `varchar`, and float columns (leave balances). Rust types must round-trip
these exactly. Golden tests read and write each one.

Tables (9): `users`, `agencies`, `agency_leave_policies`, `employees`, `attendance_records`,
`attendance_history`, `leave_transactions`, `attendance_flags`, `attendance_report_approvals`.

### `worksy migrate`

```bash
worksy migrate --from /path/to/Worksy   # the copied Windows folder or its worksy.sqlite; --data-dir overrides the Linux target
```

1. Find the source. Defaults: `$WORKSY_DATA_DIR`, then `$XDG_DATA_HOME/worksy` (`~/.local/share/worksy`).
2. Run `PRAGMA integrity_check` and `PRAGMA foreign_key_check` on the source. Abort on failure.
3. Check the schema fingerprint is the known baseline.
4. Refuse if the target DB exists, unless `--force`. With `--force`, back up the target first.
5. Copy the file with `VACUUM INTO` (consistent copy, never touches the source).
6. Apply pending Rust migrations in one transaction.
7. Print row counts per table and re-run the integrity and FK checks.
8. Copy `backups/` across if present.

The first-run screen in the UI calls the same function.

### Runtime

- Data dir `~/.local/share/worksy/` (mode `0700`): `worksy.sqlite`, `backups/`, `logs/`.
- `PRAGMA journal_mode=WAL`, `foreign_keys=ON`.
- Back up on start, keep 10 (same as Electron).
- Attendance marking and paid-leave reconciliation each run in one transaction.

### Windows → Linux steps

The admin-facing version, with package install and Vulkan drivers, is
[`worksy-rs/packaging/INSTALL.md`](../worksy-rs/packaging/INSTALL.md).

1. **Close Worksy on Windows first.** sql.js keeps the DB in memory and rewrites the whole file on save, so a copy made while it runs may be stale or partial.
2. Copy `%APPDATA%\Worksy` (at least `worksy.sqlite`, ideally `backups/` too).
3. Move it to Linux (USB, scp, shared folder).
4. Run `worksy migrate --from /path/to/copied/Worksy`.
5. Start the app, log in as admin, check the row counts against the old app.

## Phases

Built as vertical slices: each phase ends with something usable on real data.

### Phase 0 — Spike and oracle (1 week)

- Hello-world Rune window on Omarchy (Hyprland). Check: Wayland window, HiDPI, keyboard input,
  text field, scrolling list, headless `--snap`/`--tree` output.
- Check which `rune-kit` widgets exist: table/grid, date picker, modal, toast, file dialog
  (XDG portal), dropdown. List what has to be built by hand. **Go/no-go on Rune here.**
- Get a real Windows DB. Commit an anonymized copy as a test fixture.
- Run the Jest specs. Save their inputs/outputs as JSON golden files for the Rust tests:
  `attendance.service.spec.ts`, `leave.service.spec.ts`, `employee.service.spec.ts`, `seed.service.spec.ts`.
- Feature inventory of the admin screens in `web/src` (one row per user action). Skip employee-portal screens.

### Phase 1 — Data foundation (1–2 weeks)

- Workspace, CI (`fmt`, `clippy -D warnings`, `test`, Rune pin check).
- `0001_baseline.sql`, fingerprint check, `user_version` migrations.
- `worksy migrate`, `worksy backup`, `worksy doctor` (integrity + FK + fingerprint).
- Read models for every table. Test: fixture DB loads, all rows round-trip unchanged.

Done when: the real Windows DB migrates on Linux and `doctor` passes.

### Phase 2 — Domain core (2–3 weeks)

Port in risk order, each with golden tests from Phase 0:

1. Paid-leave reconciliation and attendance marking rules (highest risk)
2. Leave balances, projections, accrual and carry-forward, adjustments
3. Attendance flags
4. Employee username generation, photo and date validation
5. Auth: bcrypt verify, admin seed, password change, admin-only login

Done when: every Jest golden case passes in Rust.

### Phase 3 — UI shell (2 weeks)

- One `App` state struct, routes as an enum. Split per feature only if it gets hard to follow.
- Login, forced password change, admin shell with sidebar.
- Shared parts: table, date picker, modal, toast, confirm dialog.
- Catppuccin themes (#57): Mocha (default), Macchiato, Frappé and Latte, picked on Profile and saved as `theme` in settings.toml. No system light/dark or Omarchy following.
- `Ctrl+K` search.

Done when: login → admin shell → logout works on the real DB, with headless tree snapshots in CI.

### Phase 4 — Feature screens (4–5 weeks)

In order of daily use:

0. Calendar: weekly-off rule + holidays table/screen
1. Attendance by date (mark, delete, history, day navigation)
2. Employees (CRUD, photo)
3. Leave management, balances, opening-balance import
4. Monthly grid (frozen panes) + pay calculation, dashboard, comp-off ledger
5. Agencies and leave policy
6. Flag review (report approvals: table kept, no UI — unused in current app)

Done when: each screen matches the old app on the same DB (manual checklist below).

#### Adding shortcuts to a screen

Every key goes through the one keymap in `crates/worksy/src/keymap.rs` (`App::on_key_capture`). Screens never read keys themselves.

1. **Pick the bindings.** A list screen takes the shared `LIST` table (j/k, gg/G, Enter/e, n, dd) and `FILTER` (`/`) if it has a search field. A grid adds `GRID` (h/l). A time view adds Shift+H/L and `t`, as the holiday screen does for years. Other actions go in a screen table: `bind(&["p"], "Edit the selected agency's leave policy", Screen, Cmd::Policy)`. Add a `Cmd` variant when no existing one fits.
2. **Register them** in `keymap::screen_keys` for the screen's route. Shell screens include `SHELL`, so Shift+J/K and Ctrl+K keep working.
3. **Handle the commands.** Keep a `keymap::Cursor` in the screen's state and call `cursor.step(cmd, rows, cols)` for the moves. Use `cursor.pick(&items)` for the selected row, pass `cursor.row` to the screen's `DataTable::selection` to highlight it, and after a move call `tx.scroll_into_view_in(<table key>, <row id>)` so the row scrolls into view. Send the rest from `keymap::run` to a `State::<screen>_key(cmd, tx)` method. Deletes call the screen's `ask_delete_*` so they go through the shared confirm dialog. `n` and edit focus their first field with `tx.focus(key, true)`, so the form opens in insert mode.
4. **Forms and detail tables open in a `widgets::FormModal`** (#61), built into the page's `layer`, never inline above the list: the table never moves. Add the screen's form to `State::form_open` and `State::save_form` (Ctrl+Enter), and a ledger or history to `State::detail_open`; `keymap::active` then gives the shared `FORM` or `DETAIL` keys. A save takes the `Tx`: it calls `tx.blur()`, selects the saved row with `cursor.select(&items, ...)` and scrolls it into view. A detail table keeps its own `Cursor`, which the screen's key method steps while it is open. A `Select` in a form builds its list into a local `Vec` passed to `FormModal::popups`, so the list draws over the modal.
5. **Esc.** Close the form, then the detail, in `keymap::escape`. The first Esc leaves the text field (focus moves to Save, so Enter still saves), and the second closes the modal.
6. **Tests.** Add the screen to `every_screen` in `main.rs`. The clash test and the `?` overlay test then cover it. Add it to `flows()` (and `detail_tables_open_over_the_list` for a detail table), and add a short flow test that presses the new keys.

Text fields are insert mode: only Ctrl chords and Esc reach the keymap there. The one exception is the Ctrl+K search field, which also takes ↑/↓ and PgUp/PgDn to move its results (`keymap::TYPING`, #75); every other field keeps its arrows. A dialog's key hints go on one line through `widgets::key_hints` (or `FormModal::hints`): keycaps and a small muted label each, most important first, dropped from the end when they don't fit. Each hint's keys must be bound in that dialog's table (`hints_name_bound_keys`). The zoom keys (`ZOOM`: Ctrl+=, Ctrl++, Ctrl+-, Ctrl+0) are global and stay on over dialogs too. Sequences time out after `SEQUENCE_SECONDS` (1 s), and the waiting key shows next to the brand in the sidebar.

#### List screens

Every list of records is a `DataTable` inside a `Panel` (`crates/worksy/src/widgets.rs`). No hand-built row layouts.

- **Panel** (`widgets::panel`): a section title, its row count, an optional toolbar on the right (`widgets::search`, a filter `Select`, the primary button) raised off the page by the soft-depth shadow pair. Each list on a page gets its own panel, so two lists never blur together.
- **DataTable** (on rune-kit's `Table`): `DataTable::new(key, (get, get_mut), len, row_id)`, then `.column(id, title, width, align)` (width 0 shares the free width; numbers and dates take `Align::End` and `Cell::mono()` for tabular digits), `.cells(...)`, `.actions(width, ...)` for the fixed actions column of `widgets::row_button` ghost buttons, `.selection(cursor.row, pick)` for the keymap's row, `.frozen(n)` to pin the first `n` columns while the rest scroll sideways (rune-kit's frozen panes, as the monthly grid does), and `.empty(note)`. It draws a stronger header row with a 3 pt rule under it, 2 pt row dividers, striped rows and a 2 pt bordered container, flat inside its raised panel; past 12 rows it scrolls under a sticky header, and too-narrow windows scroll it sideways. Keep a `TableState` for each table in the screen's state.
- **Responsive layout** (#62): the window width in points at the current zoom picks a `widgets::Breakpoint`: Wide (1200 and up), Medium (800 to 1199: narrower sidebar, no low-priority columns) or Narrow (under 800: the sidebar is an overlay behind a toggle, Ctrl+B or Space e; dialogs take the window's width). Each table has at least one flexible column (`.column` with width 0, or `.flex(id, title, min, align)`); numbers keep fixed widths. Mark a column `.low()` to hide it below Wide; its value must stay in the row's edit form. A screen's main list goes last in `widgets::screen(s, scroll_key, page)` with the table `.fill()`: it is as tall as its rows when they fit and the panel ends just under it; only a list that needs to scroll runs the panel down to the window's bottom. No row cap. Tables in modals keep the 12-row cap; `DataTable::max_rows` lowers it for a dialog on a short window (the search does). Give a modal's `TableState` its own key (`TableState::new().key(..)`): the kit sizes flex columns by `{key}/viewport`, and under the default `table` a modal reads the width of the page's table behind it.
- **Theme tokens** (`theme.rs`, #57): the only place colours live (`scripts/check_colours.sh` fails CI on any other). `theme::kit(theme)` builds the rune-kit tokens (raised pill buttons, inset fields, the accent (Tokyo Night blue in the dark flavours, mauve in Latte) and a 2.5 pt offset focus ring, a 150 ms press that Reduce Motion drops); `theme::tokens(k)` gives the app's own: page, sidebar, table lines, stripe, selected row, day shades, `raised()`/`raised_small()`/`inset()` shadow pairs and a status's chip fill and ink by name (`Tone`, shown with `widgets::chip`). `theme::colours` is what the app draws with: the dark flavours keep Catppuccin's surfaces but raise text, accent and status colours to Tokyo Night's brightness. A contrast test holds every text/surface pair to 4.5:1 in all four flavours.
- **Motion** (#65, `theme::motion`): opt-in and short. The view's root lands every change at once (`instant_changes`), with colours on a 120 ms spring; only what `widgets` animates moves: dialogs pop in over a fading backdrop and fade out (`widgets::dialog_motion`, called after every `Dialog` and `FormModal`), the toast slides in and fades out, a page moved to from another section rises in (never the first one), a table's selection highlight slides between rows (`DataTable`), and on the dashboard's first load after a sign-in its KPIs count up and its attendance bar fills in over 900 ms, easing out (`dashboard::Intro`, moved on by the frame hook since Rune can't tween text; keys act at once and leaving the page lands it). A table's highlight is clipped to its row, and a frozen cell draws its own (`widgets::highlight`), so it never covers another row's text (`highlight_slides_inside_its_row`). Nothing else runs past 200 ms (`motion_lands_within_200_ms`), and under Reduce Motion, the desktop's or Profile's switch (`settings.reduced_motion`, OR'd in by `cx.reduced_motion`), nothing moves at all (`reduced_motion_runs_no_animation`; `State::reduced_motion`). A new overlay calls `widgets::overlay` or `dialog_motion`; anything else just lands. `FRAMES=<dir> cargo test -p worksy motion_frames -- --ignored` renders the transitions at 60 fps.
- Readability wins over effect: tables stay flat, colour fills only on chips. Every toolbar button is a raised pill; only links and row actions are flat. Check new screens in every flavour at 100% and 200% zoom (`SHOTS=<dir> cargo test -p worksy screenshots -- --ignored` renders them).
- **Modal header** (#79, `widgets.rs`): every modal, the confirm, search and `?` dialogs included, opens with a centred heading, `widgets::modal_header(k, title, subtitle)`: the title in the modal heading style (18/24, semibold, `widgets::MODAL_HEADER` tall) and an optional muted subtitle under it. **The rule:** a subtitle is short and fits on one line (the attendance form's date, "Pick the month to export, then who."). Anything longer, an explanation or a count with a sentence after it, is a note: `.note(s)` puts it left-aligned in muted text at the top of the body, in line with the fields or table under it (the copy-day preview, the imports, the export dialog, every confirm). `FormModal::new(key, title, cancel).subtitle(s)` / `.note(s)` for a form. A dialog that builds its own body (export, confirm, search, `?`) wraps it in `widgets::Modal::new(key, title, close).subtitle(s).note(s).width(w).build(s, k, body, layer)`: the scrim, the `{key}-dialog` panel, the focus trap (Esc and the backdrop run `close`) and #84's pop-in. `.blur()` blurs the page behind, as `FormModal` does; `.close_button()` adds a × in the header's corner for a dialog without Cancel (search, `?`). rune-kit's `Dialog` draws a left-aligned header that can't be restyled at the pinned rev, so the app doesn't use it.
- **Tooltips** (#79): `El::help` text, drawn in the theme's colours (rune-kit's Standard tooltip, set once in `ui::view`), wraps at `widgets::TOOLTIP_W` (280 pt), stays 8 pt inside the window and shows at once when the keyboard focuses its element. A tooltip over a form field goes `.help_above().help_anchor(<the field's full-width row>)`, so it's centred over the row and never leaves the modal (`balance_tooltips_stay_inside_the_modal`). Icons are vectors (`rune::Icon`), never font symbols.
- **Date picker** (`widgets::date_picker`): a button showing the date that opens a Monday-first month calendar (‹ › page months). Keep a `widgets::DatePicker` in the screen's state; while it is open, `keymap::active` gives only Esc. Time views add `D` to open it.
- **Month picker and code legend** (#80): the monthly grid picks a month from a 12-month grid (`monthly::MonthPicker`, `D`; arrows or h/j/k/l move, H/L change the year, Enter shows it, Esc closes). The day view and the grid share a round `?` help button at the end of the panel's toolbar, so it never covers the table (`widgets::legend`, key `i`, since the global `?` is the shortcut list) that opens the status codes as their chips, then the pay rules. Popovers take `widgets::popover_motion`. Icons rune-kit lacks at the pinned rev (calendar, left/right chevrons) are `rune::Icon` SVGs in `widgets.rs`, never font characters.

### Phase 5 — Excel (1–2 weeks)

- Employee import and opening-balance import (calamine) using the existing `Employee-Import-Template.xlsx` as a fixture.
- Template generation and every export (rust_xlsxwriter), with export scope (all, agencies, employees, individual) and the new attendance columns.
- Native file dialogs through the XDG portal (`xdg-desktop-portal-hyprland`/`-gtk` on Omarchy).

Done when: old templates parse, and exports open in LibreOffice and Excel with the same columns as the old exports.

### Phase 6 — Packaging and cutover (1 week)

- Release build (`lto = "thin"`, `strip = true`).
- `PKGBUILD` that installs to `/usr/bin/worksy`, plus a `.desktop` file and icon, so it shows in the Omarchy launcher.
- Hyprland: check tiling and floating, and decide whether to turn off Rune's client-side title bar (default feature `wayland-csd-title`), since Omarchy draws no decorations.
- Mark Electron as legacy.

Rough total: **12–16 weeks** for one developer.

## Testing

- Golden tests: Jest inputs/outputs replayed against `worksy-core`.
- DB tests: fixture DB → migrate → round-trip → `doctor`.
- UI: Rune headless `--tree` snapshots for key screens. Use `--snap` PNGs only for manual review, since pixel output can differ between GPUs.
- Manual checklist on the real DB: admin login and password change, create agency and policy,
  create and import employees, mark attendance, paid-leave deduction, leave balances, flags, every export.

## Risks

| Risk | Mitigation |
|---|---|
| Rune is pre-release, no upstream PRs | Pin rev, spike first (Phase 0 go/no-go), keep UI code thin |
| Missing Rune widgets (date picker, table) | Find gaps in Phase 0 and budget time |
| Schema mismatch with sql.js DB | Baseline from a real DB dump, fingerprint check, round-trip tests |
| Business logic regressions | Golden tests from Jest before porting |
| Vulkan missing on target machine | Note in install docs and `worksy doctor` |
| Data loss in migration | Source is read-only, `VACUUM INTO`, refuse overwrite, back up |

## Open decisions

- **Rune go/no-go:** after the Phase 0 spike.
- **Unused backend code:** once cut over, `backend/`, `web/`, `mobile/`, the APKs and `cloudflared.exe` can leave this repo.

## Next steps

1. Phase 0 spike on Omarchy.
2. Copy a real `worksy.sqlite` from Windows (app closed) and dump its schema.
