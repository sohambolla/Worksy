//! Shared components every screen uses: the toast and the confirm dialog.

use rune::{El, Tx, row};
use rune_kit::{Button, ButtonVariant, Dialog, Kit, Toast as KitToast, ToastRegion};

use crate::ui::{Action, State};

/// Seconds a toast stays up.
const TOAST_SECONDS: f64 = 4.0;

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
    layer.push(ToastRegion::new().toast(built).build(k));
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
    Dialog::new("confirm", c.title.clone())
        .description(c.body.clone())
        .width(400.0)
        .fit()
        .open(true)
        .close_button(false)
        .on_close(|s: &mut State| s.confirm = None)
        .child(buttons)
        .build(k, layer);
}
