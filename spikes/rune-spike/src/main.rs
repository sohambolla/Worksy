//! Throwaway Rune spike for Worksy (issue #2). One window with the UI pieces the admin app needs.
//! `cargo run` opens it; `cargo run -- --snap snapshots/main.png --tree snapshots/main.json` renders headless.

use std::borrow::Cow;

use rune::{Align, AppSpec, Cx, El, FileDialogOptions, ScrollSpec, TextEdit, Tx, col, row, text};
use rune_kit::{Button, ScrollBar, ButtonVariant, Cell, Dialog, Kit, Table, TableColumn, TableState, TextInput, Toast, ToastRegion};

const DAYS: usize = 31;
const GRID_ROWS: usize = 40;
const LIST_ROWS: usize = 500;
const AGENCIES: [&str; 4] = ["Alpha Staffing", "Bharat Manpower", "City Services", "Delta Facility"];
const MARKS: [&str; 6] = ["P", "P", "P", "A", "H", "PL"];

#[derive(Default)]
struct State {
    search: TextEdit,
    grid: TableState,
    modal: bool,
    confirm: bool,
    toast: Option<String>,
    picked: Option<String>,
}

fn name(i: usize) -> String { format!("Employee {:03}", i + 1) }

fn list(s: &State, k: &Kit) -> El {
    let q = s.search.text.to_lowercase();
    let rows = (0..LIST_ROWS).filter(|i| q.is_empty() || name(*i).to_lowercase().contains(&q)).map(|i| {
        row().key(format!("emp-{i}")).w_full().h(28.0).px(8.0).gap(12.0).center_y()
            .fill(if i % 2 == 0 { k.c.bg_base } else { k.c.surface_base })
            .child(text(name(i)).font(k.ty.ui).color(k.c.text_base).grow(1.0))
            .child(text(AGENCIES[i % 4]).font(k.ty.small).color(k.c.text_muted))
    });
    // ponytail: plain scroll builds all 500 rows; switch to El::virtual_rows if it stutters.
    col().key("employee-list").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).children(rows).scroll_bar(k).grow(1.0).min_h(0.0)
}

fn grid(s: &State, k: &Kit) -> El {
    let mut t = Table::new(|s: &State| &s.grid, |s: &mut State| &mut s.grid, |_: &State| GRID_ROWS, |_: &State, i| Cow::Owned(format!("g{i}")))
        .name("Attendance, December 2026")
        .scroll_wide(true)
        .frozen_columns(1)
        .column(TableColumn::new("name", "Employee").width(160.0));
    for d in 1..=DAYS {
        t = t.column(TableColumn::new(format!("d{d}"), d.to_string()).width(40.0).align(Align::Center).resizable(false));
    }
    t.cell(|_: &State, i, c| match c {
        "name" => Cell::text(name(i)),
        d => {
            let d: usize = d[1..].parse().unwrap_or(0);
            Cell::text(MARKS[(i * 7 + d * 3) % MARKS.len()]).mono()
        }
    })
    .zebra(true)
    .build(s, k)
    .grow(1.0)
    .min_h(0.0)
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = Kit::neutral(cx.system_dark());
    let mut layer = Vec::new();

    Dialog::new("modal", "Edit employee").description("A plain modal.").open(s.modal)
        .on_close(|s: &mut State| s.modal = false)
        .child(text("Modal body. Escape or the close button dismisses it.").font(k.ty.body).color(k.c.text_base))
        .build(&k, &mut layer);

    let actions = row().w_full().padding(16.0).gap(8.0).justify_end()
        .child(Button::new("Cancel").variant(ButtonVariant::Ghost).on_press(|s: &mut State| s.confirm = false).build(&k))
        .child(Button::new("Delete").on_press(|s: &mut State| { s.confirm = false; s.toast = Some("Attendance deleted".into()); }).build(&k).key("confirm-delete"));
    Dialog::new("confirm", "Delete attendance?").description("This cannot be undone.").width(400.0).fit().open(s.confirm)
        .on_close(|s: &mut State| s.confirm = false).child(actions).build(&k, &mut layer);

    if let Some(msg) = &s.toast {
        let t = Toast::new("toast", msg.clone()).on_close(|s: &mut State| s.toast = None).build(&k);
        layer.push(ToastRegion::new().toast(t).build(&k));
    }

    let buttons = row().gap(8.0).wrap()
        .child(Button::new("Open modal").on_press(|s: &mut State| s.modal = true).build(&k).key("open-modal"))
        .child(Button::new("Confirm…").variant(ButtonVariant::Ghost).on_press(|s: &mut State| s.confirm = true).build(&k).key("open-confirm"))
        .child(Button::new("Toast").variant(ButtonVariant::Ghost).on_press(|s: &mut State| s.toast = Some("Saved".into())).build(&k).key("show-toast"))
        .child(Button::new("Open file…").variant(ButtonVariant::Ghost).on_press_tx(|_: &mut State, tx: &mut Tx| {
            let o = FileDialogOptions { title: "Import employees".into(), ..Default::default() }.filter("Excel", &["xlsx"]);
            tx.open_file(o, |s: &mut State, r, _| s.picked = Some(match r {
                Ok(Some(p)) => p.display().to_string(),
                Ok(None) => "cancelled".into(),
                Err(e) => format!("error: {e}"),
            }));
        }).build(&k).key("open-file"));

    let left = col().w(340.0).h_full().gap(10.0)
        .child(TextInput::new(&s.search).label("Search employees").placeholder("Search 500 employees").width(None)
            .on_edit(|s: &mut State| &mut s.search).build(&k).key("search"))
        .child(list(s, &k))
        .child(buttons)
        .child(text(format!("File: {}", s.picked.as_deref().unwrap_or("none"))).font(k.ty.small).color(k.c.text_muted).key("file-result"));

    let body = row().w_full().h_full().padding(12.0).gap(12.0).fill(k.c.page)
        .child(left)
        .child(col().key("grid-frame").grow(1.0).h_full().min_w(0.0).radius(k.radius.md).fill(k.c.bg_base).clip_rounded(k.radius.md).child(grid(s, &k)));
    rune_kit::root(body, layer)
}

fn main() {
    rune::run(AppSpec::<State> {
        scenes: &[
            ("modal", |s| s.modal = true),
            ("confirm", |s| s.confirm = true),
            ("toast", |s| s.toast = Some("Saved".into())),
            ("search", |s| s.search = TextEdit::new("01")),
        ],
        ..AppSpec::new("Worksy Rune spike", (1280.0, 800.0), State::default, view)
    });
}
