# Rune spike findings (issue #2)

Rune `dev` @ `e3e98b7d72e963ada34c47f5640b8115ba0d5866`, rune-kit from the same rev, Rust 1.99.1
(Rune's pinned toolchain). Throwaway code: `spikes/rune-spike/`. Built and rendered headless on
Arch (NVIDIA RTX 3060, Vulkan). **Not yet run in a real Hyprland window**; see the manual checklist.

## What the spike window has

| # | Piece | How | Verified headless |
|---|---|---|---|
| 1 | Text field | `rune_kit::TextInput` bound to a `TextEdit` | Script taps it, types `01`, list filters (`snapshots/scrolled.png`) |
| 2 | 500-row scrolling list | Plain `El::scroll` column, all 500 rows built, kit scroll bar | Renders (`snapshots/main.png`) |
| 3 | 40 × 31 attendance grid, frozen header + frozen name column | `rune_kit::Table` with `scroll_wide(true)` + `frozen_columns(1)` | Script wheels it right and down: header row and name column stay pinned (`snapshots/scrolled.png`) |
| 4 | Modal, confirm dialog, toast | `rune_kit::Dialog`, `Dialog::fit()` + Cancel/Delete buttons, `Toast` in `ToastRegion` | Scenes `modal`, `confirm`, `toast` (`snapshots/*.png`) |
| 5 | Date picker | Not built: rune-kit has none | — |
| 6 | Native file dialog | `Tx::open_file` with Rune feature `native-file-dialog` (XDG portal over zbus on Linux) | Tapping the button puts a `fileDialog` request (`kind: open`, `.xlsx` filter) in `--tree`. Whether the real portal opens needs a manual check. |

Snapshots: `snapshots/main.png` + `snapshots/main.json` (element tree dump), and
`modal.png`, `confirm.png`, `toast.png`, `search.png`, `scrolled.png`. All 1280×800 at 2×.

## Inventory

Status describes rune-kit at this rev. "Verified" means the spike exercised it. "From docs/source"
means I read the rune-kit README or source but the spike does not use it.

| Building block | Status | Notes |
|---|---|---|
| Table/grid with frozen header row + frozen columns | **Available in rune-kit** (verified) | `Table` + `scroll_wide` + `frozen_columns(n)`. Sticky header and frozen columns hold in both scroll directions. Virtualised rows, plus `virtual_columns(true)` for wide sheets. Sort, resize and reorder are built in. Cells are text or any `El`, so coloured status cells are possible. |
| Date picker | **Build by hand (~0.5–1 day)** | No date or calendar component exists in rune-kit or rune. Plan: `Popover` + 7×6 grid of `Button`s + month prev/next, using `chrono`. Plain typed-date `TextInput` with validation as a fallback. |
| Modal | **Available in rune-kit** (verified) | `Dialog`: focus trap, Escape, close button, `close_disabled` while saving. |
| Confirm dialog | **Available in rune-kit** (verified) | `Dialog::fit()` + your own action buttons (same pattern as the gallery's `dialog-fit` story). No one-line `confirm()` helper. |
| Toast | **Available in rune-kit** (verified) | `Toast` + `ToastRegion`, with actions and a close button. The app has to auto-dismiss it itself (timer via `wake_after`), roughly 10 lines. |
| Dropdown | **Available in rune-kit** (from docs/source) | `Select` (grouped, keyboard, `step_closed`), `Combobox` (searchable, 200+ rows). |
| Multi-select | **Build by hand from kit parts (~0.5 day)** | No multi-select `Select`/`Combobox` found. Compose from `Menu` checkbox items or `Popover` + `Checkbox` list. Needed for export scoping (agencies/employees). |
| XDG portal file dialog | **Available in rune** (request verified headless, real dialog not yet checked) | Feature `native-file-dialog`. `Tx::open_file`/`open_files`/`save_file`/`open_folder`. Linux uses the portal's FileChooser directly. Fails with an error (doesn't hang) when no portal is running. |

Also present and relevant: `Field` (labelled form fields with errors), `TextInput::secure()`
(password), `Tree`, `SplitView`/`Sidebar` app shell, `SegmentedControl`, `Checkbox`, `Switch`,
`Menu`/context menus, `Tooltip`.

## Build numbers (this machine)

| Measure | Value |
|---|---|
| Cold `cargo build` (dev), deps already fetched | 1 min 36 s wall, 283 s CPU, peak RSS 3.2 GB |
| Cold `cargo build --release` | 1 min 05 s wall, peak RSS 3.7 GB |
| Incremental dev rebuild (one file touched) | ~1–3 s |
| Release binary | 48.6 MB (37.8 MB stripped) |
| Debug binary | 695 MB |
| Headless first frame (debug, 2×) | ~0.3–0.6 s, plus ~0.2–0.7 s GPU init |

The binary is big because Rune's defaults pull in media (ogg audio, video), hunspell and embedded
fonts. Production can set `default-features = false` and enable only what it uses, then measure
again. Release builds leave out the headless CLI (`--snap`/`--tree`) unless Rune's `tooling`
feature is on. Debug builds always have it.

## Compile / patch problems

- **No patch problems.** All nine `[patch.crates-io]` entries from Rune's root `Cargo.toml`
  (including `accesskit_unix`) resolve at the pinned rev, and Cargo printed no
  ``Patch `…` was not used`` warnings.
- **Toolchain:** Rune pins Rust 1.99.1, and the spike pins the same version in `rust-toolchain.toml`.
  The machine's stable toolchain was 1.92. I didn't try 1.92.
- **Git fetch with an SSH `insteadOf` rewrite:** this machine's global git config rewrites
  `https://github.com/` to `git@github.com:`, which made Cargo's built-in git fail with
  `failed to authenticate ... revision not found`. Fix: `CARGO_NET_GIT_FETCH_WITH_CLI=true` (or
  `[net] git-fetch-with-cli = true` in `.cargo/config.toml`). Production should commit that
  config.
- **API slips (mine, fixed):** `TextEdit::text` is a field, not a method. `.scroll_bar(k)` needs
  `use rune_kit::ScrollBar`, and size modifiers (`grow`, `min_h`) go **after** `.scroll_bar()`,
  because the bar wraps the viewport. With them before it, the 500-row list overflowed onto the
  buttons below it.
- Minor: the button row wraps a little wider than its 340 pt column. That's spike layout, not a Rune
  issue.

## MANUAL CHECKLIST (run on Omarchy / Hyprland)

Run:

```sh
cd spikes/rune-spike
CARGO_NET_GIT_FETCH_WITH_CLI=true cargo run --release
```

(Use `cargo run` without `--release` for a debug build that also takes `--snap`/`--tree`.)

- [ ] Window opens natively on Wayland, not XWayland (`hyprctl clients` shows `xwayland: 0`).
- [ ] Window **tiles** correctly in the layout and resizes cleanly when the tiling changes.
- [ ] Window **floats** (toggle float), can be moved and resized, and keeps a sane size.
- [ ] **HiDPI:** text and borders are sharp at your monitor scale (try a fractional scale like 1.25/1.5 if you use one). Not blurry, not double-sized.
- [ ] **Typing:** click the search field and type. Check caret, selection (Shift+arrows, double-click word, drag-select), Ctrl+C / Ctrl+V to and from another app (e.g. a terminal), Ctrl+Z undo.
- [ ] **List scrolling:** wheel and touchpad through all 500 rows. Smooth, no stutter or blank rows.
- [ ] **Grid frozen panes:** scroll the attendance grid right (Shift+wheel or touchpad) and down. The day header row and the Employee column stay pinned, and nothing tears at the corner.
- [ ] Modal: "Open modal" opens it, and Escape / × closes it. Tab focus stays inside while it's open.
- [ ] Confirm: "Confirm…" → Delete closes it and shows a toast. Cancel closes without a toast.
- [ ] Toast appears bottom-right and × dismisses it.
- [ ] **File dialog:** "Open file…" opens the portal chooser (hyprland/gtk portal) filtered to `.xlsx`. Pick a file → the path shows under the buttons. Cancel → shows `cancelled`.
- [ ] **Client-side title bar:** Hyprland draws no server-side decorations, so Rune's Adwaita CSD title bar (feature `wayland-csd-title`, on by default) may show inside the tiled window. Decide whether it should be **turned off**. Likely yes on Hyprland, where it wastes space and duplicates the bar. Production options: `default-features = false` on `rune` (re-enable the features you need), or a borderless window via `WindowOptions`/`WindowSpec` and kit `Toolbar` for in-app chrome. Record the decision on #2.
- [ ] Memory: note RSS of the running window (`ps -o rss= -C rune-spike`) for comparison with Electron.

## Recommendation (agent's; human decides)

**Lean go**, if the manual checklist passes on Hyprland.

For:
- Worksy's hardest UI need, the monthly grid with frozen date row and frozen name columns, is a
  built-in rune-kit `Table` feature, virtualised and keyboard/accessibility-aware, and it worked
  first try.
- Modal, confirm, toast, dropdown, form fields and the XDG file dialog are all there. Only the
  date picker and multi-select need hand-building, about 1–1.5 days total, from kit parts.
- The headless `--snap`/`--tree`/`--script` tooling makes UI verifiable by agents and in CI
  without a display. That fits the agent-driven workflow.
- Builds are clean at the pin, with no patch drift, and incremental rebuilds take seconds.

Against / risks:
- Pre-release (0.0.1), and upstream takes no PRs, so we work around gaps ourselves. The large API
  surface changes fast, so stay pinned and bump on purpose with `check_rune_pins.py`.
- A 37–48 MB binary and 3–4 GB peak RAM to compile, so trim features before shipping.
- Not proven yet: real Wayland behaviour (tiling, HiDPI, CSD, portal, clipboard). That is exactly
  what the manual checklist covers. Any failure there is a no-go signal.
- Toolchain 1.99.1 has to be installed through rustup, not Arch's `rust` package.
