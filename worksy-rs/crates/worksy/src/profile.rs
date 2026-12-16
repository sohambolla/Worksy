//! The profile page (#64): a settings page of raised cards: the account, the look, the data
//! folder, the build and the keyboard. j/k pick a card and Enter runs its main action.

use rune::{Align, El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Cell, Kit, Switch, TableState};
use worksy_core::models::UserRole;
use worksy_core::{Profile, Theme};

use crate::keymap::{Cmd, Cursor, Overlay};
use crate::theme;
use crate::ui::{State, heading, muted, password_field};
use crate::widgets::{DataTable, FormModal, Panel, Toast};

/// The cards, in page order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    Account,
    Appearance,
    Data,
    About,
    Keyboard,
}

const CARDS: [Card; 5] = [
    Card::Account,
    Card::Appearance,
    Card::Data,
    Card::About,
    Card::Keyboard,
];

impl Card {
    fn key(self) -> &'static str {
        match self {
            Card::Account => "account-card",
            Card::Appearance => "appearance-card",
            Card::Data => "data-card",
            Card::About => "about-card",
            Card::Keyboard => "keyboard-card",
        }
    }

    /// What Enter does on the card, as its hint says.
    fn action(self) -> &'static str {
        match self {
            Card::Account => "change the password",
            Card::Appearance => "next theme",
            Card::Data => "back up now",
            Card::About => "copy these details",
            Card::Keyboard => "show the shortcuts",
        }
    }
}

/// What the Data and About cards show, read when the page opens.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub data_dir: String,
    pub size: String,
    pub counts: Vec<(&'static str, i64)>,
    /// The newest backup's time (local, as `local` shows it), if there is one.
    pub last_backup: Option<String>,
    pub version: String,
    pub authors: String,
}

#[derive(Default)]
pub struct Page {
    pub account: Option<Profile>,
    pub info: Option<Info>,
    /// The selected card.
    pub cursor: Cursor,
    /// The Change password modal is open.
    pub password: bool,
    pub counts: TableState,
}

impl Page {
    fn card(&self) -> Card {
        *self.cursor.pick(&CARDS).unwrap_or(&Card::Account)
    }
}

/// `bytes` as KB or MB, one decimal past 1 MB.
fn size(bytes: i64) -> String {
    const MB: i64 = 1024 * 1024;
    if bytes < MB {
        format!("{} KB", (bytes + 1023) / 1024)
    } else {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    }
}

/// A table name as a heading: `leave_transactions` is "Leave transactions".
fn table_label(table: &str) -> String {
    let words = table.replace('_', " ");
    let mut c = words.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

impl State {
    /// Reads the account, the data folder and the build for the page, and selects its first
    /// card.
    pub fn load_profile(&mut self) {
        self.profile.cursor = Cursor::default();
        self.profile.password = false;
        match self.session.as_ref().map(|s| self.db().profile(s)) {
            Some(Ok(p)) => self.profile.account = Some(p),
            Some(Err(e)) => self.toast = Some(Toast::error(e.to_string())),
            None => {}
        }
        let db = self.db();
        match db
            .size_bytes()
            .and_then(|b| Ok((b, worksy_core::row_counts(db.conn())?)))
        {
            Ok((bytes, counts)) => {
                self.profile.info = Some(Info {
                    data_dir: self.data_dir.display().to_string(),
                    size: size(bytes),
                    counts,
                    last_backup: worksy_core::last_backup(&self.data_dir).map(local),
                    version: worksy_core::version().into(),
                    authors: worksy_core::authors(),
                })
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    /// The profile page's keys: j/k between the cards, Enter runs the selected one.
    pub fn profile_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        if self.profile.cursor.step(cmd, CARDS.len(), 1) {
            tx.scroll_into_view_in("profile-scroll", self.profile.card().key());
            return;
        }
        if cmd == Cmd::Open {
            self.use_card(self.profile.card(), tx);
        }
    }

    fn use_card(&mut self, card: Card, tx: &mut Tx) {
        match card {
            Card::Account => self.open_password(tx),
            Card::Appearance => {
                // System, then each flavour.
                let i = Theme::ALL.iter().position(|&t| t == self.settings.theme);
                let next = match (self.settings.system_theme, i) {
                    (true, _) => Some(Theme::ALL[0]),
                    (false, Some(i)) if i + 1 < Theme::ALL.len() => Some(Theme::ALL[i + 1]),
                    _ => None,
                };
                match next {
                    Some(t) => self.set_theme(t),
                    None => self.set_system_theme(),
                }
                self.toast = Some(Toast::info(format!("Theme {}", theme::name(next))));
            }
            Card::Data => self.back_up_now(),
            Card::About => {
                if let Some(i) = &self.profile.info {
                    tx.copy(format!(
                        "Worksy {} (git {}), Rune {}",
                        i.version,
                        env!("WORKSY_GIT_REV"),
                        env!("WORKSY_RUNE_REV")
                    ));
                    self.toast = Some(Toast::info("Version details copied"));
                }
            }
            Card::Keyboard => self.overlay = Some(Overlay::Help),
        }
    }

    pub fn open_password(&mut self, tx: &mut Tx) {
        self.profile.password = true;
        self.form_error = None;
        tx.focus("current-password", true);
    }

    pub fn close_password(&mut self) {
        self.profile.password = false;
        self.form_error = None;
        for f in [
            &mut self.current_password,
            &mut self.new_password,
            &mut self.repeat_password,
        ] {
            f.clear();
        }
    }

    /// Writes a backup now (the same as at start-up) and shows its time.
    pub fn back_up_now(&mut self) {
        match self.db().backup(&self.data_dir) {
            Ok(path) => {
                let last = worksy_core::last_backup(&self.data_dir).map(local);
                if let Some(i) = &mut self.profile.info {
                    i.last_backup = last;
                }
                self.toast = Some(Toast::info(format!("Backed up to {}", path.display())));
            }
            Err(e) => self.toast = Some(Toast::error(format!("Could not back up: {e}"))),
        }
    }

    fn copy_data_dir(&mut self, tx: &mut Tx) {
        tx.copy(self.data_dir.display().to_string());
        self.toast = Some(Toast::info("Data folder path copied"));
    }

    fn open_data_dir(&mut self, tx: &mut Tx) {
        if let Err(e) = tx.open_path(&self.data_dir) {
            self.toast = Some(Toast::error(format!("Could not open the data folder: {e}")));
        }
    }
}

/// A label and its value, on one line.
fn line(k: &Kit, key: &str, label: &str, value: El) -> El {
    row()
        .key(key)
        .w_full()
        .gap(12.0)
        .items_center()
        .child(
            text(label.to_owned())
                .font(k.ty.body)
                .color(k.c.text_muted)
                .w(140.0),
        )
        .child(value.shrink().min_w(0.0))
}

fn value(k: &Kit, t: impl Into<String>) -> El {
    text(t.into()).font(k.ty.body).color(k.c.text_base).wrap()
}

fn mono(k: &Kit, t: impl Into<String>) -> El {
    text(t.into()).font(k.ty.mono).color(k.c.text_base).wrap()
}

/// A labelled group inside a card.
fn group(k: &Kit, key: &str, title: &str, body: El) -> El {
    col()
        .key(key)
        .w_full()
        .gap(8.0)
        .child(
            text(title.to_owned())
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
        .child(body)
}

fn button(k: &Kit, key: &str, label: &str, f: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    Button::new(label)
        .variant(ButtonVariant::Neutral)
        .on_press(f)
        .build(k)
        .key(key)
}

/// A card: a raised panel, ringed in the accent while selected, with Enter's hint.
fn card(s: &State, k: &Kit, which: Card, title: &str, toolbar: Vec<El>, body: El) -> El {
    let on = s.profile.card() == which;
    let mut tools = Vec::new();
    if on {
        tools.push(
            text(format!("Enter to {}", which.action()))
                .key("card-hint")
                .font(k.ty.ui)
                .color(k.c.text_muted),
        );
    }
    tools.extend(toolbar);
    let p = Panel::new(which.key())
        .title(title)
        .actions(tools)
        .build(k, body);
    let t = theme::tokens(k);
    p.border(theme::LINE, if on { t.accent } else { theme::NONE })
}

fn account(s: &State, k: &Kit) -> El {
    let mut body = col().key("account-lines").w_full().gap(8.0);
    if let Some(p) = &s.profile.account {
        let role = match p.role {
            UserRole::Admin => "Administrator",
            UserRole::Employee => "Employee",
        };
        body = body
            .child(line(
                k,
                "profile-username",
                "Username",
                value(k, &p.username),
            ))
            .child(line(k, "profile-role", "Role", value(k, role)));
        if let Some(name) = &p.employee_name {
            body = body.child(line(k, "profile-employee", "Employee", value(k, name)));
        }
        body = body
            .child(line(
                k,
                "profile-last-sign-in",
                "Last sign-in",
                value(k, p.last_sign_in.map_or("This is the first".into(), local)),
            ))
            .child(line(
                k,
                "profile-updated",
                "Password changed",
                value(k, local(p.updated_at)),
            ));
    }
    card(
        s,
        k,
        Card::Account,
        "Account",
        vec![button(k, "change-password", "Change password", |s, tx| {
            s.open_password(tx)
        })],
        body,
    )
}

fn appearance(s: &State, k: &Kit) -> El {
    let body = col()
        .key("appearance-body")
        .w_full()
        .gap(20.0)
        .child(group(k, "theme", "Theme", theme_picker(s, k)))
        .child(group(k, "zoom", "Zoom", zoom_control(s, k)))
        .child(group(
            k,
            "motion",
            "Motion",
            col()
                .w_full()
                .gap(8.0)
                .child(
                    row()
                        .gap(12.0)
                        .items_center()
                        .child(value(k, "Reduce motion"))
                        .child(
                            Switch::new(s.settings.reduced_motion)
                                .label("Reduce motion")
                                .hide_label()
                                .on_toggle(|s: &mut State| {
                                    s.set_reduced_motion(!s.settings.reduced_motion)
                                })
                                .build(k)
                                .key("reduced-motion"),
                        ),
                )
                .child(muted(
                    k,
                    "motion-note",
                    "Animations jump straight to their end. Off follows the desktop's setting.",
                )),
        ));
    card(s, k, Card::Appearance, "Appearance", vec![], body)
}

/// The theme picker: each Catppuccin flavour with a swatch of its colours. Picking one
/// applies it at once and saves it.
fn theme_picker(s: &State, k: &Kit) -> El {
    let t = theme::tokens(k);
    // `None` is System: it shows the swatch of the flavour the desktop picks now.
    let option = |choice: Option<Theme>| {
        let flavour = choice.unwrap_or_else(|| s.flavour.get());
        let p = theme::colours(flavour);
        let accent = theme::tokens_of(flavour).accent;
        let on = choice.is_none() == s.settings.system_theme
            && (choice.is_none() || flavour == s.settings.theme);
        let name = theme::name(choice);
        let swatch = row().key("swatch").gap(3.0).children(
            [p.base, p.surface1, p.text, accent, p.green, p.peach, p.red].map(|c| {
                rune::el()
                    .size(10.0, 10.0)
                    .radius(5.0)
                    .fill(c)
                    .border(1.0, t.border)
            }),
        );
        let mut b = Button::new(name)
            .variant(if on {
                ButtonVariant::Ghost
            } else {
                ButtonVariant::Neutral
            })
            .pressed(on)
            .label_with(move |font, ink| {
                row()
                    .gap(8.0)
                    .items_center()
                    .child(swatch)
                    .child(text(name).font(font).color(ink))
            })
            .on_press(move |s: &mut State| match choice {
                Some(t) => s.set_theme(t),
                None => s.set_system_theme(),
            })
            .build(k)
            .key(format!("theme-{}", choice.map_or("system", Theme::as_str)));
        // The chosen flavour sits pressed in.
        if on {
            for sh in t.inset() {
                b = b.box_shadow(sh);
            }
        }
        b
    };
    row()
        .key("theme-row")
        .flex_wrap()
        .gap(12.0)
        .children([None].into_iter().chain(Theme::ALL.map(Some)).map(option))
}

/// The zoom buttons, the same as Ctrl+- / Ctrl+0 / Ctrl+=.
fn zoom_control(s: &State, k: &Kit) -> El {
    let button = |label: &str, key: &str, steps: i64| {
        Button::new(label)
            .variant(ButtonVariant::Neutral)
            .on_press(move |s: &mut State| s.zoom(steps))
            .build(k)
            .key(key)
    };
    col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .key("zoom-row")
                .flex_wrap()
                .gap(8.0)
                .items_center()
                .child(button("Zoom out", "zoom-out", -1))
                .child(
                    text(format!("{}%", s.settings.zoom))
                        .key("zoom-level")
                        .font(k.ty.body)
                        .color(k.c.text_base)
                        .w(48.0),
                )
                .child(button("Zoom in", "zoom-in", 1))
                .child(button("Reset", "zoom-reset", 0)),
        )
        .child(muted(
            k,
            "zoom-keys",
            "Ctrl+= zooms in, Ctrl+- out, Ctrl+0 resets.",
        ))
}

fn data(s: &State, k: &Kit) -> El {
    let mut body = col().key("data-body").w_full().gap(8.0);
    if let Some(i) = &s.profile.info {
        body = body
            .child(line(
                k,
                "data-dir",
                "Data folder",
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(mono(k, &i.data_dir).shrink().min_w(0.0))
                    .child(button(k, "copy-data-dir", "Copy", |s, tx| {
                        s.copy_data_dir(tx)
                    })),
            ))
            .child(line(k, "data-size", "Database size", value(k, &i.size)))
            .child(line(
                k,
                "last-backup",
                "Last backup",
                value(k, i.last_backup.as_deref().unwrap_or("None yet")),
            ))
            .child(
                row()
                    .key("data-actions")
                    .flex_wrap()
                    .gap(8.0)
                    .pt(4.0)
                    .child(
                        Button::new("Back up now")
                            .variant(ButtonVariant::Contrast)
                            .on_press(|s: &mut State| s.back_up_now())
                            .build(k)
                            .key("back-up-now"),
                    )
                    .child(button(k, "open-data-dir", "Open data folder", |s, tx| {
                        s.open_data_dir(tx)
                    })),
            )
            .child(group(k, "records", "Records", records(s, k)));
    }
    card(s, k, Card::Data, "Data", vec![], body)
}

fn records(s: &State, k: &Kit) -> El {
    fn counts(s: &State) -> &[(&'static str, i64)] {
        s.profile.info.as_ref().map_or(&[], |i| &i.counts)
    }
    DataTable::new(
        "record-counts",
        (|s| &s.profile.counts, |s| &mut s.profile.counts),
        |s| counts(s).len(),
        |s, i| format!("records-{}", counts(s)[i].0),
    )
    .column("table", "Table", 0.0, Align::Start)
    .column("rows", "Rows", 90.0, Align::End)
    .cells(|s, i, col| {
        let (table, n) = counts(s)[i];
        match col {
            "table" => Cell::text(table_label(table)),
            _ => Cell::text(n.to_string()).mono(),
        }
    })
    .build(s, k)
}

fn about(s: &State, k: &Kit) -> El {
    let mut body = col().key("about-lines").w_full().gap(8.0);
    if let Some(i) = &s.profile.info {
        body = body
            .child(line(k, "about-version", "Version", mono(k, &i.version)))
            .child(line(
                k,
                "about-authors",
                "Developed by",
                value(k, &i.authors),
            ));
    }
    card(s, k, Card::About, "About", vec![], body)
}

fn keyboard(s: &State, k: &Kit) -> El {
    let note = muted(
        k,
        "keyboard-note",
        "Press ? on any screen to see every shortcut that works there. Here, j and k move \
         between these cards and Enter uses the selected one.",
    );
    let show = button(k, "show-shortcuts", "Show shortcuts", |s, _| {
        s.overlay = Some(Overlay::Help)
    });
    card(s, k, Card::Keyboard, "Keyboard", vec![show], note)
}

/// The page, and the Change password modal over it when open.
pub fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    if s.profile.password {
        FormModal::new("password-form", "Change password", State::close_password)
            .child(password_field(
                k,
                "current-password",
                "Current password",
                &s.current_password,
                |s| &mut s.current_password,
                State::change_own_password,
            ))
            .child(password_field(
                k,
                "new-password",
                "New password",
                &s.new_password,
                |s| &mut s.new_password,
                State::change_own_password,
            ))
            .child(password_field(
                k,
                "repeat-password",
                "Repeat new password",
                &s.repeat_password,
                |s| &mut s.repeat_password,
                State::change_own_password,
            ))
            .save("Change password", |s, _| s.change_own_password())
            .build(s, k, layer);
    }
    col()
        .key("profile")
        .w_full()
        .max_w(760.0)
        .gap(20.0)
        .child(heading(k, "page-title", "Profile"))
        .child(account(s, k))
        .child(appearance(s, k))
        .child(data(s, k))
        .child(about(s, k))
        .child(keyboard(s, k))
}

/// A stored UTC time in the local zone, e.g. `Fri 11 Dec 09:49`; the year is added when it
/// isn't this year. Tests use UTC so snapshots don't depend on the machine's zone.
pub(crate) fn local(t: worksy_core::models::DateTime) -> String {
    use chrono::{Datelike, Local, Offset, TimeZone, Utc};
    let (offset, year) = if cfg!(test) {
        (Utc.fix(), t.0.year())
    } else {
        (
            Local.offset_from_utc_datetime(&t.0).fix(),
            Local::now().year(),
        )
    };
    show(t, offset, year)
}

fn show(t: worksy_core::models::DateTime, offset: chrono::FixedOffset, this_year: i32) -> String {
    use chrono::Datelike;
    let at = t.0 + offset;
    let fmt = if at.year() == this_year {
        "%a %-d %b %H:%M"
    } else {
        "%a %-d %b %Y %H:%M"
    };
    at.format(fmt).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_labels() {
        assert_eq!(size(0), "0 KB");
        assert_eq!(size(4096), "4 KB");
        assert_eq!(size(4097), "5 KB");
        assert_eq!(size(3 * 1024 * 1024 + 512 * 1024), "3.5 MB");
        assert_eq!(table_label("leave_transactions"), "Leave transactions");
        assert_eq!(table_label("users"), "Users");
    }

    #[test]
    fn times_in_the_local_zone() {
        let ist = chrono::FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        let t = "2026-12-11 04:19:00".parse().unwrap();
        assert_eq!(show(t, ist, 2026), "Fri 11 Dec 09:49");
        assert_eq!(show(t, ist, 2027), "Fri 11 Dec 2026 09:49");
        // Late UTC evening is the next day in IST.
        let t = "2026-12-10 20:00:00".parse().unwrap();
        assert_eq!(show(t, ist, 2026), "Fri 11 Dec 01:30");
    }
}
