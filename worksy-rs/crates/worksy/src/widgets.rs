//! Shared components every screen uses: the theme, the toast, the confirm dialog, the date
//! picker, the FormModal every form and detail table opens in, and the Panel and DataTable
//! every list screen is built from.

use std::borrow::Cow;
use std::rc::Rc;

use chrono::{Datelike, NaiveDate};
use rune::{
    Align, Anim, El, ScrollSpec, Sequence, TextEdit, TextStyle, Transition, Tx, col, el, icon, row,
    text,
};
use rune_kit::glyphs::{CHEVRON_LEFT, CHEVRON_RIGHT};
use rune_kit::{
    Button, ButtonVariant, Cell, ControlSize, IconButton, IconButtonVariant, Keybind,
    KeybindMetrics, Kit, Placement, Popover, SegmentedControl, Table, TableColumn, TableState,
    TableStyle, TextInput, Toast as KitToast, ToastRegion,
};
use worksy_core::models::{AttendanceStatus, Date};

use crate::attendance::status_tone;

use crate::theme::{HEADER_RULE, LINE, NONE, PANEL_FOOTER_GAP, PANEL_RADIUS, Tone, motion, tokens};
use crate::ui::{Action, State};

/// Seconds a toast stays up.
const TOAST_SECONDS: f64 = 4.0;

/// The widest a tooltip grows before it wraps, in points: narrower than the narrowest
/// dialog's fields, so a tooltip over a field row stays inside its modal (#79).
pub const TOOLTIP_W: f32 = 280.0;

/// A short message after a save or an error. It closes itself after a few seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    /// When it closes, on the frame clock. Set by [`poll_toast`] on the first frame it shows.
    until: Option<f64>,
}

impl Toast {
    pub fn info(text: impl Into<String>) -> Toast {
        Toast {
            text: text.into(),
            error: false,
            until: None,
        }
    }
    pub fn error(text: impl Into<String>) -> Toast {
        Toast {
            text: text.into(),
            error: true,
            until: None,
        }
    }
}

/// Times the toast out. Returns true when it closed.
pub fn poll_toast(toast: &mut Option<Toast>, now: f64, tx: &mut Tx) -> bool {
    let Some(t) = toast else { return false };
    match t.until {
        None => {
            let until = now + TOAST_SECONDS;
            t.until = Some(until);
            tx.wake_at(until);
            false
        }
        Some(until) if now >= until => {
            *toast = None;
            // A timer's commit lands at once; this one fades the toast out (#65).
            tx.animated();
            true
        }
        Some(_) => false,
    }
}

pub fn toast(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(t) = &s.toast else { return };
    let title = if t.error { "Error" } else { "Done" };
    let built = KitToast::new("toast", title)
        .description(t.text.clone())
        .on_close(|s: &mut State| s.toast = None)
        .build(k);
    // The region comes and goes with its one toast, so it carries the motion.
    layer.push(overlay(
        s,
        ToastRegion::new().toast(built).build(k),
        motion::slide_in(),
        Transition::offset(0.0, 8.0).combined(Transition::opacity()),
    ));
}

/// A question before a destructive action. Confirming runs `action`.
#[derive(Debug, Clone, PartialEq)]
pub struct Confirm {
    pub title: String,
    pub body: String,
    /// The confirm button's label ("Log out", "Delete", ...).
    pub verb: String,
    pub action: Action,
}

pub fn confirm(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(c) = &s.confirm else { return };
    let action = c.action.clone();
    let buttons = row()
        .key("confirm-actions")
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(8.0)
        .justify_end()
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.confirm = None)
                .build(k)
                .key("confirm-cancel"),
        )
        .child(
            Button::new(c.verb.clone())
                .variant(ButtonVariant::Danger)
                .on_press(move |s: &mut State| {
                    s.confirm = None;
                    s.run(action.clone());
                })
                .build(k)
                .key("confirm-ok"),
        );
    Modal::new("confirm", c.title.clone(), |s| s.confirm = None)
        .note(c.body.clone())
        .width(400.0)
        .build(s, k, buttons, layer);
}

/// The spring for layout and colour changes: none under Reduce Motion (#65).
pub fn spring(s: &State) -> rune::Spring {
    if s.reduced_motion.get() {
        rune::Spring::NONE
    } else {
        motion::MOVE
    }
}

/// `el` playing `entrance` as it mounts (#65). Under Reduce Motion it is there at once.
pub fn entrance(s: &State, el: El, entrance: Sequence) -> El {
    if s.reduced_motion.get() {
        el
    } else {
        el.sequence(entrance)
    }
}

/// An overlay that plays `entrance` as it opens and leaves through `exit` (#65). What it holds
/// mounts with it, whole. Under Reduce Motion it comes and goes at once.
pub fn overlay(s: &State, el: El, entrance: Sequence, exit: Transition) -> El {
    if s.reduced_motion.get() {
        return el;
    }
    el.sequence(entrance)
        .animated_changes()
        .instant_entrances()
        .transition(exit)
        .transition_motion(Anim::INSTANT, motion::exit())
}

/// Motion for the dialog a rune-kit `Dialog` pushed onto `layer` from index `at` (its scrim,
/// then its centred panel): the backdrop fades in and the panel springs up; both fade out on
/// close.
pub fn dialog_motion(s: &State, layer: &mut [El], at: usize) {
    if let Some(e) = layer.get_mut(at) {
        let scrim = std::mem::replace(e, el());
        *e = overlay(s, scrim, motion::fade(), Transition::opacity());
    }
    if let Some(e) = layer.get_mut(at + 1) {
        let panel = std::mem::replace(e, el());
        *e = overlay(
            s,
            panel,
            motion::pop(),
            Transition::scale(0.97).combined(Transition::opacity()),
        );
    }
}

/// The selected row's highlight (#65), for a row or one of its cells: `fill` under what they
/// show and clipped to them. It slides in from where the last one with `id` was, so a row's,
/// and each frozen cell's, move as one. Clipped, it never draws over another row: a band that
/// isn't, flying in its destination's paint order, covers the row it leaves (#84).
pub fn highlight(s: &State, fill: rune::Color, id: &str) -> El {
    slide(s, el().key("selection").fill(fill), id)
}

/// [`highlight`]'s motion for any `band` (the monthly grid's column tint and selected cell,
/// #78): it fills its parent under what that shows, clipped to it, and slides in from where
/// the last one with `id` was.
pub fn slide(s: &State, band: El, id: &str) -> El {
    let mut band = band
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .a11y_hidden();
    if !s.reduced_motion.get() {
        band = band
            .matched(id)
            .matched_in_place()
            .matched_motion(motion::slide())
            .animated_changes();
    }
    el().key("highlight")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .clip_soft(0.0)
        .paint_order(-1)
        .a11y_hidden()
        .child(band)
}

/// The modal heading's line height.
const HEADING_LINE: f32 = 24.0;
/// A [`modal_header`]'s height with no subtitle.
pub const MODAL_HEADER: f32 = 2.0 * DIALOG_MARGIN + HEADING_LINE;

/// A modal's heading (#79): `title` centred in the modal heading style, larger and bolder than
/// the form's text, and `subtitle`, when given, centred under it in muted text. Both wrap.
pub fn modal_header(k: &Kit, title: &str, subtitle: Option<&str>) -> El {
    let centred = |key: &str, t: &str, font: TextStyle, ink| {
        text(t.to_string())
            .key(key)
            .font(font)
            .color(ink)
            .align(Align::Center)
            .wrap()
            .w_full()
    };
    let heading = TextStyle {
        size: 18.0,
        weight: 600.0,
        ..k.ty.ui_medium
    }
    .lh(HEADING_LINE);
    col()
        .key("header")
        .w_full()
        .padding(DIALOG_MARGIN)
        .gap(4.0)
        .child(centred("modal-title", title, heading, k.c.text_base))
        .children(subtitle.map(|d| centred("modal-subtitle", d, k.ty.ui.lh(20.0), k.c.text_muted)))
}

/// A centred dialog over the dimmed page: [`modal_header`], an optional [`Self::note`], then
/// `body` (#79). Esc and the backdrop run `close`; it pops in and fades out ([`dialog_motion`],
/// #84). rune-kit's `Dialog` draws a left-aligned header we can't restyle at the pinned rev, so
/// this builds its scrim, panel and focus trap (`fit()`) around ours.
pub struct Modal {
    key: String,
    title: String,
    subtitle: Option<String>,
    note: Option<String>,
    close_button: bool,
    width: f32,
    blur: bool,
    close: fn(&mut State),
}

impl Modal {
    /// `key` names the panel (`{key}-dialog`) and its scrim (`{key}-scrim`).
    pub fn new(key: &str, title: impl Into<String>, close: fn(&mut State)) -> Modal {
        Modal {
            key: key.into(),
            title: title.into(),
            subtitle: None,
            note: None,
            close_button: false,
            width: 480.0,
            blur: false,
            close,
        }
    }

    /// A short line under the title, centred like it: one line, as a date. Anything longer
    /// is a [`Self::note`].
    pub fn subtitle(mut self, s: impl Into<String>) -> Modal {
        self.subtitle = Some(s.into());
        self
    }

    /// A paragraph that explains the dialog, left-aligned at the top of the body in muted
    /// text, in line with what follows.
    pub fn note(mut self, s: impl Into<String>) -> Modal {
        self.note = Some(s.into());
        self
    }

    /// A × in the header's corner that runs `close`, for a dialog without a Cancel button.
    pub fn close_button(mut self) -> Modal {
        self.close_button = true;
        self
    }

    /// The widest it gets; a narrow window takes less ([`dialog_width`]).
    pub fn width(mut self, w: f32) -> Modal {
        self.width = w;
        self
    }

    /// Blurs the page behind the scrim.
    pub fn blur(mut self) -> Modal {
        self.blur = true;
        self
    }

    pub fn build(self, s: &State, k: &Kit, body: El, layer: &mut Vec<El>) {
        let close = self.close;
        let mut header = modal_header(k, &self.title, self.subtitle.as_deref());
        if self.close_button {
            // Pinned in the corner, so the title stays centred on the panel.
            header = header.child(
                IconButton::new(k.glyph.close)
                    .variant(IconButtonVariant::Ghost)
                    .label(rune::labels::label(rune::Label::Close))
                    .on_press(move |s: &mut State| close(s))
                    .build(k)
                    .key("close")
                    .size(20.0, 20.0)
                    .pin(
                        None,
                        Some(DIALOG_MARGIN - 2.0),
                        Some(DIALOG_MARGIN - 2.0),
                        None,
                    ),
            );
        }
        let note = self.note.clone().map(|n| {
            col()
                .w_full()
                .px(DIALOG_MARGIN)
                .pb(12.0)
                .child(crate::ui::muted(k, "modal-note", n).font(k.ty.ui.lh(20.0)))
        });
        let description = [self.subtitle, self.note]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        let panel = col()
            .key(format!("{}-dialog", self.key))
            .role("dialog")
            .label(self.title)
            .description(description)
            .w_full()
            .max_w(dialog_width(s, self.width))
            .shrink()
            .min_h(0.0)
            .radius(k.radius.md)
            .fill(k.c.layer_01)
            .child(header)
            .child(
                col()
                    .key("body")
                    .w_full()
                    .shrink()
                    .min_h(0.0)
                    .children(note)
                    .child(body),
            )
            .token_motion(k.motion.overlay);
        let panel = k
            .elevate(panel, &k.elevation.overlay)
            .modal(true, move |s: &mut State| close(s))
            .modal_click_outside(true);
        let at = layer.len();
        let mut scrim = el()
            .key(format!("{}-scrim", self.key))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(k.c.scrim)
            .token_motion(k.motion.overlay)
            .a11y_hidden();
        if self.blur {
            scrim = scrim.backdrop_blur(BACKDROP_BLUR);
        }
        layer.push(scrim);
        layer.push(
            col()
                .key(format!("{}-layer", self.key))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .padding(DIALOG_MARGIN)
                .center()
                .child(panel),
        );
        dialog_motion(s, layer, at);
    }
}

/// What a [`FormModal`]'s Save runs.
type Save = fn(&mut State, &mut Tx);

/// How much a [`FormModal`] blurs the page behind it, in points.
const BACKDROP_BLUR: f32 = 6.0;

/// The one modal every create and edit form, and every detail table over a list, opens in: a
/// [`Modal`] over the dimmed and blurred page with the centred title and subtitle, the fields,
/// the form's error and its buttons (#61, #79). The page behind doesn't move. Cancel, Esc and the backdrop run
/// `cancel`; Save, Ctrl+Enter and Enter in a one-line field run `save`. Without
/// [`Self::save`] it is a detail panel, closed with Close.
pub struct FormModal {
    key: String,
    title: String,
    subtitle: Option<String>,
    note: Option<String>,
    width: f32,
    cancel_focus: bool,
    split: bool,
    body: Vec<El>,
    popups: Vec<El>,
    actions: Vec<El>,
    save: Option<(String, Save)>,
    hints: &'static [Hint],
    cancel: fn(&mut State),
}

impl FormModal {
    /// `key` names the dialog (`{key}-dialog`); `cancel` closes it.
    pub fn new(key: &str, title: impl Into<String>, cancel: fn(&mut State)) -> FormModal {
        FormModal {
            key: key.into(),
            title: title.into(),
            subtitle: None,
            note: None,
            width: 480.0,
            cancel_focus: false,
            split: false,
            body: Vec::new(),
            popups: Vec::new(),
            actions: Vec::new(),
            save: None,
            hints: &[],
            cancel,
        }
    }

    /// A short line under the title, centred like it ([`Modal::subtitle`]).
    pub fn subtitle(mut self, d: impl Into<String>) -> FormModal {
        self.subtitle = Some(d.into());
        self
    }

    /// A paragraph at the top of the body, left-aligned ([`Modal::note`]).
    pub fn note(mut self, d: impl Into<String>) -> FormModal {
        self.note = Some(d.into());
        self
    }

    /// Opens with the focus on Cancel (or Close): normal mode, so the list keys of a dialog
    /// without a field to type in work at once, and Return doesn't save.
    pub fn focus_cancel(mut self) -> FormModal {
        self.cancel_focus = true;
        self
    }

    /// A step that goes ahead or not (#81): Cancel in soft red at the bottom left, Save in
    /// green at the bottom right with the focus.
    pub fn split(mut self) -> FormModal {
        self.split = true;
        self
    }

    pub fn width(mut self, w: f32) -> FormModal {
        self.width = w;
        self
    }

    pub fn child(mut self, el: El) -> FormModal {
        self.body.push(el);
        self
    }

    pub fn children(mut self, els: impl IntoIterator<Item = El>) -> FormModal {
        self.body.extend(els);
        self
    }

    /// Drop-down lists the fields opened (a `Select` builds its list into these), drawn over
    /// the modal.
    pub fn popups(mut self, popups: Vec<El>) -> FormModal {
        self.popups = popups;
        self
    }

    /// A button between Cancel and Save.
    pub fn action(mut self, button: El) -> FormModal {
        self.actions.push(button);
        self
    }

    /// A [`key_hints`] line under the buttons.
    pub fn hints(mut self, hints: &'static [Hint]) -> FormModal {
        self.hints = hints;
        self
    }

    /// The Save button's label and what it runs.
    pub fn save(mut self, label: impl Into<String>, f: Save) -> FormModal {
        self.save = Some((label.into(), f));
        self
    }

    pub fn build(self, s: &State, k: &Kit, layer: &mut Vec<El>) {
        let cancel = self.cancel;
        let mut close = Button::new(if self.save.is_some() {
            "Cancel"
        } else {
            "Close"
        })
        .variant(if self.split {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Ghost
        })
        .on_press(move |s: &mut State, tx: &mut Tx| {
            cancel(s);
            tx.blur();
        })
        .build(k)
        .key("form-cancel");
        if self.cancel_focus {
            close = close.autofocus();
        }
        let mut buttons = row()
            .key("form-actions")
            .w_full()
            .px(16.0)
            .gap(8.0)
            .child(close)
            .children(self.actions);
        buttons = if self.split {
            buttons.justify_between()
        } else {
            buttons.justify_end()
        };
        if let Some((label, save)) = self.save {
            let go = self.split.then(|| crate::theme::go(k));
            let mut save = Button::new(label)
                .variant(ButtonVariant::Contrast)
                .control_size(ControlSize::Large)
                .on_press(save)
                .build(go.as_ref().unwrap_or(k))
                .key("form-save");
            if self.split {
                save = save.autofocus();
            }
            // Return presses it once no field has the focus (after Esc); never in a dialog
            // that opens on Cancel, where Return mustn't commit, nor in a split one, where
            // the keymap binds Enter and a focused Cancel keeps it.
            buttons = buttons.child(if self.cancel_focus || self.split {
                save
            } else {
                save.default_button()
            });
        }
        // The fields scroll when the window is short; the buttons stay in view.
        let fields = col()
            .key("form-fields")
            .w_full()
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .px(16.0)
            .pt(2.0)
            .gap(12.0)
            .children(self.body)
            .children(crate::ui::error_line(s, k));
        let mut body = col()
            .key("form-body")
            .w_full()
            .shrink()
            .min_h(0.0)
            .pb(16.0)
            .gap(12.0)
            .child(fields)
            .child(buttons);
        if !self.hints.is_empty() {
            let room = dialog_room(s, self.width);
            body = body.child(col().w_full().px(DIALOG_MARGIN).child(key_hints(
                k,
                "form-keys",
                self.hints,
                room,
            )));
        }
        let mut modal = Modal::new(&self.key, self.title, cancel);
        modal.note = self.note;
        if let Some(sub) = self.subtitle {
            modal = modal.subtitle(sub);
        }
        modal.width(self.width).blur().build(s, k, body, layer);
        layer.extend(self.popups);
    }
}

/// A search field: the field style plus a search icon.
pub fn search(
    k: &Kit,
    key: &str,
    label: &str,
    edit: &TextEdit,
    lens: fn(&mut State) -> &mut TextEdit,
    on_change: fn(&mut State),
) -> El {
    TextInput::new(edit)
        .label(label)
        .placeholder(label)
        .leading_icon(k.glyph.search)
        .width(Some(300.0))
        .on_edit(lens)
        .on_change(move |s: &mut State, _: &mut Tx| on_change(s))
        .build(k)
        .key(key)
}

/// A key hint: its keycaps and what they do, as `(&["Enter"], "open")`.
pub type Hint = (&'static [&'static str], &'static str);

/// The room round a dialog's panel (rune-kit's `Dialog` layer padding) and inside its body.
const DIALOG_MARGIN: f32 = 16.0;
/// The room between a hint's keycaps and its label, and between hints.
const HINT_GAP: f32 = 4.0;
const HINTS_GAP: f32 = 12.0;
/// The gap rune-kit's `Keybind` leaves between keycaps.
const KEYCAP_GAP: f32 = 2.0;

/// The width inside a `w`-point dialog's body padding at the current window size.
pub fn dialog_room(s: &State, w: f32) -> f32 {
    dialog_width(s, w).min(s.window.get()[0] - 2.0 * DIALOG_MARGIN) - 2.0 * DIALOG_MARGIN
}

/// A dialog's key hints on one compact line (#75): keycaps and a small muted label each, most
/// important first. Hints past `room` points are dropped from the end, so the line never
/// wraps or overflows at any zoom.
pub fn key_hints(k: &Kit, key: &str, hints: &[Hint], room: f32) -> El {
    let m = k.metrics.keybind.unwrap_or_else(|| KeybindMetrics::kit(k));
    let font = k.ty.caption();
    let width = |t: &str, f| rune::text::measure(t, &[], f, None).0;
    let mut line = row().key(key).w_full().gap(HINTS_GAP).items_center();
    let mut used = -HINTS_GAP;
    for (i, &(keys, label)) in hints.iter().enumerate() {
        let caps: f32 = keys
            .iter()
            .map(|c| (width(c, m.label) + 2.0 * m.padding_x).max(m.height) + KEYCAP_GAP)
            .sum();
        used += HINTS_GAP + caps - KEYCAP_GAP + HINT_GAP + width(label, font);
        if used > room {
            break;
        }
        line = line.child(
            row()
                .key(format!("hint-{i}"))
                .gap(HINT_GAP)
                .items_center()
                .child(Keybind::new(keys).keep_case().build(k))
                .child(text(label).font(font).color(k.c.text_muted)),
        );
    }
    line
}

/// The year switcher: last year, `year` and next, as a segmented control. Picking one calls
/// `show` with it.
pub fn year_bar(k: &Kit, key: &str, year: i32, show: fn(&mut State, i32)) -> El {
    let labels = [year - 1, year, year + 1].map(|y| y.to_string());
    SegmentedControl::new(&labels, Some(1))
        .label("Year")
        .fit()
        .on_pick(move |s: &mut State, i: usize, _: &mut Tx| {
            if i != 1 {
                show(s, year + i as i32 - 1);
            }
        })
        .build(k)
        .key(key)
}

/// The layout for a window width in points at the current zoom (#62).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Breakpoint {
    /// Under 800: the sidebar is an overlay behind a toggle, padding shrinks, dialogs widen.
    Narrow,
    /// 800 to 1199: a narrower sidebar and no low-priority columns.
    Medium,
    /// 1200 and up.
    Wide,
}

impl Breakpoint {
    pub fn of(width: f32) -> Breakpoint {
        if width >= 1200.0 {
            Breakpoint::Wide
        } else if width >= 800.0 {
            Breakpoint::Medium
        } else {
            Breakpoint::Narrow
        }
    }
}

/// A dialog `w` points wide; on a narrow window, as wide as the window allows (the dialog
/// keeps its margin).
pub fn dialog_width(s: &State, w: f32) -> f32 {
    match s.breakpoint() {
        Breakpoint::Narrow => w.max(s.window.get()[0]),
        _ => w,
    }
}

/// The room a page keeps round itself inside its scroll container (and the page's padding gives
/// up), so the clip doesn't cut raised panels' shadows.
pub const DEPTH_ROOM: f32 = 16.0;

/// A screen's body under its sidebar: scrolls once its main [`DataTable::fill`] table is down
/// to its few rows.
pub fn screen(s: &State, key: &str, page: El) -> El {
    col()
        .key(key)
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .padding(DEPTH_ROOM)
        .child(page.min_h((s.page_h.get() - 2.0 * DEPTH_ROOM).max(0.0)))
}

/// A panel's padding.
const PANEL_PAD: f32 = 16.0;
/// A [`Panel`]'s footer of file actions, under it on the page.
pub const FOOTER: &str = "panel-footer";

/// A section of a page, raised off it (#107). Its top line: live info on the left (an optional
/// title, the row count and a live note), search and filters in the centre, the main actions on
/// the right. An optional footer of file actions sits on the page under the panel (#117): file
/// actions left (Import…, Export…), a template right, lined up with the panel's edges. On a
/// narrow panel the top line wraps: the centre, then the actions; the footer wraps too.
pub struct Panel {
    key: String,
    title: Option<String>,
    count: Option<usize>,
    note: Option<String>,
    centre: Vec<El>,
    actions: Vec<El>,
    footer: (Vec<El>, Vec<El>),
}

impl Panel {
    pub fn new(key: &str) -> Self {
        Panel {
            key: key.to_owned(),
            title: None,
            count: None,
            note: None,
            centre: Vec::new(),
            actions: Vec::new(),
            footer: (Vec::new(), Vec::new()),
        }
    }

    /// A heading, for a panel the page's own heading doesn't name (the dashboard's, Profile's).
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn count(mut self, n: usize) -> Self {
        self.count = Some(n);
        self
    }

    /// Live info after the count, shown as `· note`.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// The search field and filters, centred.
    pub fn centre(mut self, centre: Vec<El>) -> Self {
        self.centre = centre;
        self
    }

    /// The main actions, on the right.
    pub fn actions(mut self, actions: Vec<El>) -> Self {
        self.actions = actions;
        self
    }

    /// The file actions under the panel: `left` (Import…, Export…) and `right` (a template).
    pub fn footer(mut self, left: Vec<El>, right: Vec<El>) -> Self {
        self.footer = (left, right);
        self
    }

    pub fn build(self, k: &Kit, body: El) -> El {
        let group = |key: &str, children: Vec<El>| {
            row()
                .key(key)
                .flex_wrap()
                .gap(8.0)
                .items_center()
                .children(children)
        };
        let mut info = Vec::new();
        if let Some(title) = self.title {
            info.push(
                text(title)
                    .key("panel-title")
                    .role("heading")
                    .font(k.ty.ui_medium)
                    .color(k.c.text_base),
            );
        }
        let live = match (self.count, self.note) {
            (Some(n), Some(note)) => Some(format!("{n} · {note}")),
            (Some(n), None) => Some(n.to_string()),
            (None, note) => note,
        };
        if let Some(live) = live {
            info.push(
                text(live)
                    .key("panel-count")
                    .font(k.ty.ui)
                    .color(k.c.text_muted),
            );
        }
        let info = group("panel-info", info);
        let tools = group("panel-tools", self.actions).justify_end();
        let head = row()
            .key("panel-head")
            .w_full()
            .flex_wrap()
            .justify_center()
            .gap(8.0)
            .items_center();
        let head = if self.centre.is_empty() {
            // On a narrow panel the actions wrap under the info, then onto more lines.
            head.child(info)
                .child(el().grow(1.0))
                .child(tools.shrink().min_w(0.0))
        } else {
            // Equal spacers either side centre it between the info and the actions; each group
            // keeps its width, so past the panel's width the centre, then the actions, wrap.
            head.child(info)
                .child(el().grow(1.0))
                .child(group("panel-centre", self.centre).justify_center())
                .child(el().grow(1.0))
                .child(tools)
        };
        let t = tokens(k);
        let area = format!("{}-area", self.key);
        let mut panel = col()
            .key(self.key)
            .w_full()
            .gap(12.0)
            .padding(PANEL_PAD)
            .radius(PANEL_RADIUS)
            .fill(t.page);
        for sh in t.raised() {
            panel = panel.box_shadow(sh);
        }
        let panel = panel.child(head).child(body);
        let (left, right) = self.footer;
        if left.is_empty() && right.is_empty() {
            return panel;
        }
        // The footer is a sibling under the raised panel, on the page: no fill, border or shadow.
        col()
            .key(area)
            .w_full()
            .gap(PANEL_FOOTER_GAP)
            .child(panel)
            .child(
                row()
                    .key(FOOTER)
                    .w_full()
                    .flex_wrap()
                    .gap(8.0)
                    .items_center()
                    .child(group("panel-files", left))
                    .child(el().grow(1.0))
                    .child(group("panel-templates", right)),
            )
    }
}

/// Rows a table shows before it scrolls under its header.
const MAX_ROWS: usize = 12;
/// Rows a [`DataTable::fill`] table keeps on a short window; past them the page scrolls.
const FILL_MIN_ROWS: usize = 3;
const ROW_HEIGHT: f32 = 32.0;
const HEADER_HEIGHT: f32 = 32.0;
/// The rows, up to a full table's, a table `h` points tall shows (at least one).
pub fn rows_fitting(h: f32) -> usize {
    (((h - HEADER_HEIGHT - 2.0 * LINE) / ROW_HEIGHT)
        .floor()
        .max(1.0) as usize)
        .min(MAX_ROWS)
}

/// A table cell's padding on each side (rune-kit's default).
pub const CELL_PAD: f32 = 10.0;

/// The widest date the app shows: every date column is as wide as it (#73).
pub const DATE: &str = "2026-12-31";
/// The widest timestamp to the minute, and to the second.
pub const MINUTE: &str = "2026-12-31 23:59";
pub const SECOND: &str = "2026-12-31 23:59:59";
/// The widest day counts a table shows: a sign, three digits and two decimals.
pub const DAYS: [&str; 2] = ["-000.25", "+000.25"];
/// A weekday's three letters, as the Day columns show them.
pub const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// The most a [`DataTable::fit`] column takes. Its texts are short formats; one fitted to row
/// data (phones, codes, an unchecked import row) never grows past this on a long value, which
/// then cuts off with an ellipsis and shows whole on hover.
const FIT_CAP: f32 = 240.0;

/// `text`'s width in `font`, in points at 100% (zoom scales the window, not the points). Of
/// text on several lines, its widest line.
pub fn text_width(text: &str, font: TextStyle) -> f32 {
    rune::text::measure(text, &[], font, None).0
}

/// A column wide enough for content `widest` points wide plus the cell padding, rounded up so
/// a zoomed layout never cuts it by a fraction of a point.
pub fn fit(widest: f32) -> f32 {
    (widest + 2.0 * CELL_PAD + 2.0).ceil()
}

/// A table's faces: its header's, the body's and the body's with tabular digits.
pub fn faces(k: &Kit) -> [TextStyle; 3] {
    let header = TableStyle::from_kit(k).header_font;
    [header, k.ty.body, k.ty.body.features("'tnum' 1")]
}

/// How wide [`DataTable::fit`] makes a column titled `title` for `widest`, in a table's
/// [`faces`].
pub fn fit_width<S: AsRef<str>>(
    faces: [TextStyle; 3],
    title: &str,
    widest: impl IntoIterator<Item = S>,
) -> f32 {
    let w = widest
        .into_iter()
        .flat_map(|t| faces.map(|f| text_width(t.as_ref(), f)))
        .fold(text_width(title, faces[0]), f32::max);
    fit(w).min(FIT_CAP)
}

#[cfg(test)]
thread_local! {
    /// Every `(table key, column id)` built with [`DataTable::fit`] on this thread: the
    /// columns the no-cut-off check reads.
    pub static FITTED: std::cell::RefCell<std::collections::BTreeSet<(String, String)>> =
        Default::default();
}

/// A table column: rune-kit's, whether it is low priority (hidden below
/// [`Breakpoint::Wide`]), and for a fixed-format column the widest texts it shows.
struct Column {
    column: TableColumn,
    low: bool,
    fit: Option<Vec<String>>,
}

/// Finds a table's [`TableState`] in the app state.
type Lens = (fn(&State) -> &TableState, fn(&mut State) -> &mut TableState);
/// Moves the keymap's selection to row `i`.
type Pick = fn(&mut State, usize);
type Cells = Box<dyn Fn(&State, usize, &str) -> Cell>;
type Actions = Box<dyn Fn(&State, usize, &Kit) -> Vec<El>>;
type Header = Box<dyn Fn(&State, &str, &Kit) -> Option<El>>;

/// A bordered table on rune-kit's Table: a sticky header row, thin row dividers, per-column
/// width and alignment, the keymap's selected row, a fixed actions column on the right, frozen
/// leading columns and an empty-state message.
pub struct DataTable {
    key: String,
    get: fn(&State) -> &TableState,
    get_mut: fn(&mut State) -> &mut TableState,
    len: fn(&State) -> usize,
    row_id: fn(&State, usize) -> String,
    columns: Vec<Column>,
    cells: Option<Cells>,
    actions: Option<(f32, Actions)>,
    selection: Option<(usize, Pick)>,
    frozen: usize,
    header_height: f32,
    headers: Option<Header>,
    empty: String,
    fill: bool,
    max_rows: usize,
}

impl DataTable {
    /// `state` finds the table's [`TableState`]; `len` counts the rows and `row_id` names row
    /// `i` uniquely (it keys the row).
    pub fn new(
        key: &str,
        state: Lens,
        len: fn(&State) -> usize,
        row_id: fn(&State, usize) -> String,
    ) -> DataTable {
        DataTable {
            key: key.into(),
            get: state.0,
            get_mut: state.1,
            len,
            row_id,
            columns: Vec::new(),
            cells: None,
            actions: None,
            selection: None,
            frozen: 0,
            header_height: HEADER_HEIGHT,
            headers: None,
            empty: String::new(),
            fill: false,
            max_rows: MAX_ROWS,
        }
    }

    /// A column `w` points wide, or sharing the free width when `w` is 0 (at least 140, past
    /// which the table scrolls sideways). Text in it cuts off with an ellipsis and shows whole
    /// on hover; dates, numbers, phones and codes take [`Self::date`] or [`Self::fit`] instead.
    pub fn column(self, id: &str, title: &str, w: f32, align: Align) -> DataTable {
        let c = TableColumn::new(id, title).align(align).resizable(false);
        self.push(if w > 0.0 {
            c.width(w)
        } else {
            c.flex(1.0).min(140.0)
        })
    }

    /// A column sharing the free width, at least `min` points wide. Its text cuts off with an
    /// ellipsis and shows whole on hover.
    pub fn flex(self, id: &str, title: &str, min: f32, align: Align) -> DataTable {
        let c = TableColumn::new(id, title).align(align).resizable(false);
        self.push(c.flex(1.0).min(min))
    }

    /// A fixed-format column (numbers, phones, codes) that never cuts off: as wide as the
    /// widest of `widest` and its title, in the header font and the body faces, plus the cell
    /// padding.
    pub fn fit<S: AsRef<str>>(
        mut self,
        id: &str,
        title: &str,
        widest: impl IntoIterator<Item = S>,
        align: Align,
    ) -> DataTable {
        self = self.push(TableColumn::new(id, title).align(align).resizable(false));
        if let Some(c) = self.columns.last_mut() {
            c.fit = Some(widest.into_iter().map(|t| t.as_ref().to_owned()).collect());
        }
        self
    }

    /// A date column, [`Self::fit`] to [`DATE`].
    pub fn date(self, id: &str, title: &str) -> DataTable {
        self.fit(id, title, [DATE], Align::End)
    }

    fn push(mut self, column: TableColumn) -> DataTable {
        self.columns.push(Column {
            column,
            low: false,
            fit: None,
        });
        self
    }

    /// Marks the last column low priority: hidden on a window narrower than
    /// [`Breakpoint::Wide`]. Its value stays in the row's edit form.
    pub fn low(mut self) -> DataTable {
        if let Some(c) = self.columns.last_mut() {
            c.low = true;
        }
        self
    }

    /// The screen's main list, the last thing in its [`panel`] at the bottom of a [`screen`]:
    /// as tall as its rows when they fit, else down to the window's bottom (the panel ends just
    /// under it either way), and it scrolls under its header. No fixed row count.
    pub fn fill(mut self) -> DataTable {
        self.fill = true;
        self
    }

    /// What row `i` shows in column `col`.
    pub fn cells(mut self, f: impl Fn(&State, usize, &str) -> Cell + 'static) -> DataTable {
        self.cells = Some(Box::new(f));
        self
    }

    /// The fixed actions column, `w` points wide: row `i`'s ghost buttons.
    pub fn actions(
        mut self,
        w: f32,
        f: impl Fn(&State, usize, &Kit) -> Vec<El> + 'static,
    ) -> DataTable {
        self.actions = Some((w, Box::new(f)));
        self
    }

    /// Highlights the keymap's `row`; a click or the arrow keys move it through `pick`.
    pub fn selection(mut self, row: usize, pick: Pick) -> DataTable {
        self.selection = Some((row, pick));
        self
    }

    /// Keeps the first `n` columns pinned on the left while the rest scroll sideways under
    /// them (rune-kit's frozen panes); the header row stays pinned on top as always.
    pub fn frozen(mut self, n: usize) -> DataTable {
        self.frozen = n;
        self
    }

    /// A taller header row, for titles on two lines.
    pub fn header_height(mut self, h: f32) -> DataTable {
        self.header_height = h.max(HEADER_HEIGHT);
        self
    }

    /// What column `id`'s header shows in place of its title, inside the header cell's
    /// padding, or `None` for the title; rune-kit keeps the cell's role, label, rules and sort
    /// chevron (#95).
    pub fn headers(mut self, f: impl Fn(&State, &str, &Kit) -> Option<El> + 'static) -> DataTable {
        self.headers = Some(Box::new(f));
        self
    }

    /// Fewer rows than [`MAX_ROWS`] before it scrolls, for a dialog on a short window.
    pub fn max_rows(mut self, n: usize) -> DataTable {
        self.max_rows = n.clamp(1, MAX_ROWS);
        self
    }

    pub fn empty(mut self, note: impl Into<String>) -> DataTable {
        self.empty = note.into();
        self
    }

    pub fn build(self, s: &State, k: &Kit) -> El {
        let t = tokens(k);
        let (len_fn, row_id) = (self.len, self.row_id);
        let len = len_fn(s);
        let wide = s.breakpoint() == Breakpoint::Wide;
        let shown = |c: &Column| wide || !c.low;
        let frozen = self.columns[..self.frozen.min(self.columns.len())]
            .iter()
            .filter(|c| shown(c))
            .count();
        let faces = faces(k);
        let mut table = Table::new(self.get, self.get_mut, len_fn, move |s: &State, i| {
            Cow::Owned(row_id(s, i))
        })
        .name(self.key.clone())
        .scroll_wide(true)
        .frozen_columns(frozen)
        .style(TableStyle {
            row_height: ROW_HEIGHT,
            header_height: self.header_height,
            cell_pad: CELL_PAD,
            font: k.ty.body,
            // `Cell::mono` keeps the body face, with tabular digits so numbers line up.
            mono: faces[2],
            header_text: k.c.text_base,
            rule: t.border,
            selected: NONE,
            ..TableStyle::from_kit(k)
        });
        for c in self.columns.into_iter().filter(shown) {
            let Some(widest) = c.fit else {
                table = table.column(c.column);
                continue;
            };
            #[cfg(test)]
            FITTED.with(|f| {
                f.borrow_mut()
                    .insert((self.key.clone(), c.column.id().to_owned()))
            });
            let w = fit_width(faces, c.column.title(), &widest);
            table = table.column(c.column.width(w));
        }
        if let Some((w, _)) = &self.actions {
            table = table.column(
                TableColumn::new("actions", "")
                    .width(*w)
                    .align(Align::End)
                    .resizable(false),
            );
        }
        let selected = self
            .selection
            .map(|(row, _)| row.min(len.saturating_sub(1)));
        if let Some((_, pick)) = self.selection {
            table = table.on_select(move |s: &mut State, id: &str, _: &mut Tx| {
                if let Some(i) = (0..len_fn(s)).find(|&i| row_id(s, i) == id) {
                    pick(s, i);
                }
            });
        }
        if let Some(f) = self.headers {
            table = table.header_cell(f);
        }
        let kit = Rc::new(k.clone());
        let (cells, actions) = (self.cells, self.actions.map(|(_, f)| f));
        let (bg, stripe, divider, pick) = (t.row, t.stripe, t.divider, t.selected);
        let slide = format!("{}-selection", self.key);
        let table = table
            .cell(move |s: &State, i, col| match (&actions, col) {
                (Some(f), "actions") => Cell::el(
                    row()
                        .key("buttons")
                        .gap(2.0)
                        .items_center()
                        .children(f(s, i, &kit)),
                ),
                _ => cells
                    .as_ref()
                    .map_or_else(|| Cell::text(""), |f| f(s, i, col)),
            })
            .row(move |s: &State, i, r| {
                let mut r = r.fill(if i % 2 == 1 { stripe } else { bg });
                if selected == Some(i) {
                    r = r.child(highlight(s, pick, &slide));
                }
                if i + 1 == len {
                    return r;
                }
                r.child(
                    el().key("divider")
                        .pin(Some(0.0), None, Some(0.0), Some(0.0))
                        .h(LINE)
                        .fill(divider)
                        .a11y_hidden(),
                )
            })
            .build(s, k)
            .fill(t.header_bg);
        let rows_h = |n: usize| self.header_height + n as f32 * ROW_HEIGHT + 2.0 * LINE;
        let mut out = col()
            .key(self.key.clone())
            .w_full()
            .padding(LINE)
            .radius(10.0)
            .clip_rounded(10.0)
            .border(LINE, t.border);
        let h = if self.fill && len > 0 {
            // Down to the page's bottom, under the panel's padding, as the last layout placed
            // it (layout reads settle in the same commit); never past every row, never under a
            // few. Past those the page scrolls.
            // A panel footer under the table (#117) keeps its row and gap at the bottom.
            let room = rune::memo::layout("page-body")
                .zip(rune::memo::layout(&self.key))
                .map_or(f32::MAX, |(body, me)| {
                    let footer = rune::memo::layout(FOOTER)
                        .filter(|f| f[1] > me[1])
                        .map_or(0.0, |f| f[3] + PANEL_FOOTER_GAP);
                    body[1] + body[3] - DEPTH_ROOM - me[1] - PANEL_PAD - footer
                });
            room.clamp(rows_h(len.min(FILL_MIN_ROWS)), rows_h(len))
        } else {
            rows_h(len.min(self.max_rows))
        };
        // A heavier rule under the header than the kit's hairline, drawn over it.
        let header_rule = el()
            .key("header-rule")
            .pin(
                Some(0.0),
                Some(LINE + self.header_height - HEADER_RULE),
                Some(0.0),
                None,
            )
            .h(HEADER_RULE)
            .fill(t.header_rule)
            .a11y_hidden();
        out = out.child(table.h(h - 2.0 * LINE)).child(header_rule);
        if len == 0 {
            out = out.child(
                text(self.empty)
                    .key("empty")
                    .font(k.ty.body)
                    .color(k.c.text_muted)
                    .wrap()
                    .w_full()
                    .px(10.0)
                    .py(12.0)
                    .fill(bg),
            );
        }
        out
    }
}

/// A status chip's corner radius: half its height, a pill.
pub const CHIP_RADIUS: f32 = 11.0;

/// The embedded Nerd Font's `nf-md-calendar`, before a date or month picker's label (#100).
pub const CALENDAR_GLYPH: &str = "\u{F00ED}";

/// A picker's trigger (#80, #100): the calendar glyph, `label` and a chevron, so the
/// Attendance day picker and the Monthly month picker look alike.
pub fn picker_button(k: &Kit, label: String) -> Button {
    let chevron = k.glyph.chevron_down;
    Button::new(label.clone()).label_with(move |font, ink| {
        row()
            .gap(6.0)
            .items_center()
            .child(
                text(CALENDAR_GLYPH)
                    .key("calendar-glyph")
                    .font(font)
                    .color(ink),
            )
            .child(text(label).key("picker-label").font(font).color(ink))
            .child(icon(chevron, 14.0).color(ink))
    })
}

/// The embedded Nerd Font's `nf-md-information_outline`: an "i" in a circle (#100).
pub const INFO_GLYPH: &str = "\u{F02FD}";

/// An info icon (#100): a circled "i" at body size in the muted text colour, turning accent
/// on hover or keyboard focus, whose tooltip is `tip`. `label` is its accessible name.
pub fn info_icon(k: &Kit, key: &str, label: impl Into<String>, tip: impl Into<String>) -> El {
    let glyph = text(INFO_GLYPH)
        .key("info-glyph")
        .font(k.ty.body)
        .color(k.c.text_muted)
        .group_color(k.c.text_accent);
    IconButton::from_el(glyph)
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .label(label)
        .build(k)
        .hover_group()
        .key(key)
        .help(tip)
}

/// A status chip: `label` on its status's colour, as the day view, the grid and the dashboard
/// show a status.
pub fn chip(k: &Kit, tone: Tone, label: impl Into<String>) -> El {
    let (fill, ink) = tokens(k).chip(tone);
    row()
        .key("chip")
        .h(22.0)
        .px(6.0)
        .radius(CHIP_RADIUS)
        .center()
        .fill(fill)
        .child(text(label.into()).font(k.ty.body_medium).color(ink))
}

/// A ghost button for a table's actions column.
pub fn row_button(k: &Kit, key: &str, label: &str, f: impl Fn(&mut State) + 'static) -> El {
    Button::new(label)
        .variant(ButtonVariant::Ghost)
        .on_press(f)
        .build(k)
        .key(key)
}

/// A [`row_button`] whose action needs the `Tx`, to focus or scroll.
pub fn row_button_tx(
    k: &Kit,
    key: &str,
    label: &str,
    f: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    Button::new(label)
        .variant(ButtonVariant::Ghost)
        .on_press(f)
        .build(k)
        .key(key)
}

/// The date picker's state: open or not, and the month it shows.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DatePicker {
    pub open: bool,
    /// `(year, month)` on show.
    pub month: (i32, u32),
}

/// A [`picker_button`] reading `label`, for `current`, that opens a month calendar (Monday
/// first). the chevron icon buttons page the months; picking a day closes it and calls `pick`. `lens` finds
/// its [`DatePicker`].
#[allow(clippy::too_many_arguments)]
pub fn date_picker(
    k: &Kit,
    layer: &mut Vec<El>,
    key: &str,
    label: String,
    current: Date,
    picker: DatePicker,
    lens: fn(&mut State) -> &mut DatePicker,
    pick: fn(&mut State, Date),
) -> El {
    let trigger = picker_button(k, label)
        .on_press(move |s: &mut State| {
            let p = lens(s);
            p.open = !p.open;
            p.month = (current.year(), current.0.month());
        })
        .build(k)
        .key(format!("{key}-button"));
    let mut popover = Popover::new(key)
        .label("Pick a date")
        .trigger(trigger)
        .placement(Placement::BottomStart)
        .open(picker.open)
        .on_close(move |s: &mut State| lens(s).open = false);
    if !picker.open {
        return popover.build(k, layer);
    }
    let (year, month) = picker.month;
    let page = move |by: i32| {
        move |s: &mut State| {
            let p = lens(s);
            let m = p.month.0 * 12 + p.month.1 as i32 - 1 + by;
            p.month = (m.div_euclid(12), m.rem_euclid(12) as u32 + 1);
        }
    };
    popover = popover.child(
        row()
            .key("month-bar")
            .w_full()
            .items_center()
            .child(
                IconButton::new(&CHEVRON_LEFT)
                    .label("Previous month")
                    .on_press(page(-1))
                    .build(k)
                    .key("prev-month"),
            )
            .child(
                row().grow(1.0).justify_center().child(
                    text(
                        NaiveDate::from_ymd_opt(year, month, 1)
                            .map_or_else(String::new, |d| d.format("%B %Y").to_string()),
                    )
                    .key("month")
                    .font(k.ty.ui_medium)
                    .color(k.c.text_base),
                ),
            )
            .child(
                IconButton::new(&CHEVRON_RIGHT)
                    .label("Next month")
                    .on_press(page(1))
                    .build(k)
                    .key("next-month"),
            ),
    );
    let cell = |el: El| col().w(DAY_CELL).h(DAY_CELL).center().child(el);
    let mut weeks = vec![
        row().key("weekdays").children(
            ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
                .map(|d| cell(text(d).font(k.ty.body).color(k.c.text_muted))),
        ),
    ];
    let first = NaiveDate::from_ymd_opt(year, month, 1).expect("a real month");
    let mut week = vec![cell(el()); first.weekday().num_days_from_monday() as usize];
    for day in 1..=worksy_core::days_in_month(year, month) {
        let date = Date(first.with_day(day).expect("in the month"));
        week.push(cell(
            Button::new(day.to_string())
                .variant(if date == current {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Ghost
                })
                .on_press(move |s: &mut State| {
                    lens(s).open = false;
                    pick(s, date);
                })
                .build(k)
                .key(format!("day-{day}")),
        ));
        if week.len() == 7 {
            weeks.push(
                row()
                    .key(format!("week-{}", weeks.len()))
                    .children(std::mem::take(&mut week)),
            );
        }
    }
    if !week.is_empty() {
        weeks.push(row().key(format!("week-{}", weeks.len())).children(week));
    }
    popover
        .child(col().key("days").children(weeks))
        .build(k, layer)
}

/// A day's square in the date picker.
const DAY_CELL: f32 = 36.0;

/// Motion for a rune-kit `Popover` pushed onto `layer` from index `at` (its outside-press
/// catcher, then its surface): the surface pops in and fades out, as a dialog does (#80).
pub fn popover_motion(s: &State, layer: &mut [El], at: usize) {
    if layer.len() > at
        && let Some(e) = layer.last_mut()
    {
        let surface = std::mem::replace(e, el());
        *e = overlay(
            s,
            surface,
            motion::pop(),
            Transition::scale(0.97).combined(Transition::opacity()),
        );
    }
}

/// The non-status legend entries and pay rules shown after `AttendanceStatus::ALL`.
const EXTRA_CODES: [(&str, Tone, &str); 2] = [
    ("–", Tone::Unmarked, "Not marked"),
    ("PL", Tone::LossOfPay, "Leave past the balance"),
];
const RULES: [&str; 3] = [
    "Red leave is loss of pay",
    "– not marked counts as absent",
    "Payable = Total − Absent",
];
/// The round `?` help button for the day view's and the grid's panel toolbar, and the code
/// legend it opens below it (`i`, #80). In the toolbar it never covers the table. Esc or a
/// press outside closes it.
pub fn legend(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    // Round, as tall as the toolbar's other buttons.
    let d = k
        .metrics
        .button
        .unwrap_or_else(|| rune_kit::ButtonMetrics::kit(k))
        .get(ControlSize::Regular)
        .height;
    let button = Button::new("?")
        .help("What the codes mean  i")
        .on_press(|s: &mut State| s.legend = !s.legend)
        .build(k)
        .key("legend-button")
        .label("What the codes mean")
        .w(d)
        .px(0.0)
        .radius(d / 2.0);
    let mut popover = Popover::new("legend")
        .title("What the codes mean")
        .trigger(button)
        .placement(Placement::BottomEnd)
        .open(s.legend)
        .on_close(|s: &mut State| s.legend = false);
    if s.legend {
        let mut rows = col().key("codes").gap(6.0);
        let codes = AttendanceStatus::ALL
            .iter()
            .map(|&st| (st.short_code(), status_tone(st, 0.0), st.legend()))
            .chain(EXTRA_CODES);
        for (i, (code, tone, meaning)) in codes.enumerate() {
            rows = rows.child(
                row()
                    .key(format!("code-{i}"))
                    .gap(8.0)
                    .items_center()
                    .child(row().w(48.0).child(chip(k, tone, code)))
                    .child(text(meaning).font(k.ty.ui).color(k.c.text_base)),
            );
        }
        let rules = col()
            .key("rules")
            .gap(2.0)
            .mt(8.0)
            .children(RULES.map(|r| text(r).font(k.ty.caption()).color(k.c.text_muted)));
        popover = popover.child(
            col()
                .key("legend-scroll")
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(rows)
                .child(rules),
        );
    }
    let at = layer.len();
    let trigger = popover.build(k, layer);
    popover_motion(s, layer, at);
    trigger
}

/// Reads a picked workbook, but only after its size on disk is under the import cap.
pub(crate) fn read_xlsx(file: &std::path::Path) -> Result<Vec<u8>, String> {
    let cannot = |e: std::io::Error| format!("Cannot read {}: {e}", file.display());
    let len = std::fs::metadata(file).map_err(cannot)?.len();
    if len > worksy_core::XLSX_MAX_BYTES as u64 {
        return Err("This Excel file is too large to import (5 MB at most).".into());
    }
    std::fs::read(file).map_err(cannot)
}
