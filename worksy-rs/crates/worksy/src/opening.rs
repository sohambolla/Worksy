//! The opening-balance import on the leave page (#19): the template, the preview dialog with
//! its as-of date, and the all-or-nothing import. The rules live in core.

use std::path::PathBuf;

use rune::{Align, El, FileDialogOptions, FileDialogResult, TextEdit, Tx, col, row};
use rune_kit::{Button, ButtonVariant, Cell, Dialog, Field, Kit, TextInput};
use worksy_core::{OpeningPreview, OpeningRow};

use crate::keymap::{Cmd, Cursor};
use crate::ui::State;
use crate::widgets::{DataTable, Toast};

/// A picked balance workbook in its dialog.
pub struct Importing {
    pub file: PathBuf,
    pub xlsx: Vec<u8>,
    /// The date the balances are accurate as of; Enter previews again with it.
    pub as_of: TextEdit,
    /// The preview for the last date tried, or `None` when that date was refused.
    pub preview: Option<OpeningPreview>,
    pub error: Option<String>,
    /// Imported: the valid rows are in the ledger.
    pub done: bool,
    pub cursor: Cursor,
}

fn days(v: f64) -> String {
    format!("{}", v + 0.0)
}

impl State {
    fn by(&self) -> String {
        self.session
            .as_ref()
            .map_or_else(|| "admin".into(), |s| s.username.clone())
    }

    /// Previews the picked workbook as of today in the dialog, or toasts why it can't be read.
    pub(crate) fn preview_opening_import(&mut self, picked: FileDialogResult) {
        let file = match picked {
            Ok(Some(file)) => file,
            Ok(None) => return,
            Err(e) => return self.toast = Some(Toast::error(e.to_string())),
        };
        let as_of = self.db().today().to_string();
        let previewed = std::fs::read(&file)
            .map_err(|e| format!("Cannot read {}: {e}", file.display()))
            .and_then(|xlsx| {
                let p = self
                    .db()
                    .preview_opening_balances(&xlsx, &as_of)
                    .map_err(|e| e.to_string())?;
                Ok((xlsx, p))
            });
        match previewed {
            Ok((xlsx, preview)) => {
                self.leave.opening_table = Default::default();
                self.leave.opening = Some(Importing {
                    file,
                    xlsx,
                    as_of: TextEdit::new(as_of),
                    preview: Some(preview),
                    error: None,
                    done: false,
                    cursor: Cursor::default(),
                });
            }
            Err(e) => self.toast = Some(Toast::error(e)),
        }
    }

    /// Previews the workbook again for the date in the as-of field.
    pub fn repreview_opening(&mut self) {
        let Some(imp) = &self.leave.opening else {
            return;
        };
        if imp.done {
            return;
        }
        let got = self
            .db()
            .preview_opening_balances(&imp.xlsx, imp.as_of.text.trim());
        let imp = self.leave.opening.as_mut().expect("checked above");
        (imp.preview, imp.error) = match got {
            Ok(p) => (Some(p), None),
            Err(e) => (None, Some(e.to_string())),
        };
        imp.cursor = Cursor::default();
    }

    /// Imports the previewed rows, all or nothing. Once done, closes the dialog.
    pub fn finish_opening_import(&mut self) {
        let Some(imp) = &self.leave.opening else {
            return;
        };
        if imp.done {
            return self.close_opening_import();
        }
        let Some(p) = &imp.preview else {
            return;
        };
        let inputs = p.inputs();
        if inputs.is_empty() {
            return;
        }
        let as_of = p.as_of.to_string();
        match self
            .db()
            .import_opening_balances(&as_of, &inputs, &self.by())
        {
            Ok(rows) => {
                self.toast = Some(Toast::info(format!(
                    "Imported {} opening balance(s) as of {as_of}",
                    rows.len()
                )));
                if let Some(imp) = &mut self.leave.opening {
                    imp.done = true;
                }
                self.load_leave();
            }
            Err(e) => {
                if let Some(imp) = &mut self.leave.opening {
                    imp.error = Some(e.to_string());
                }
            }
        }
    }

    pub fn close_opening_import(&mut self) {
        self.leave.opening = None;
    }

    /// Writes the opening-balance template where the save dialog says.
    fn save_opening_template(&mut self, picked: FileDialogResult) {
        let path = match picked {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(e) => return self.toast = Some(Toast::error(e.to_string())),
        };
        let saved = self
            .db()
            .opening_balance_template()
            .map_err(|e| e.to_string())
            .and_then(|x| {
                std::fs::write(&path, x)
                    .map_err(|e| format!("Cannot write {}: {e}", path.display()))
            });
        self.toast = Some(match saved {
            Ok(()) => Toast::info(format!("Template saved to {}", path.display())),
            Err(e) => Toast::error(e),
        });
    }

    /// The dialog's row moves.
    pub fn opening_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        let Some(imp) = &mut self.leave.opening else {
            return;
        };
        let rows = imp.preview.as_ref().map_or(&[][..], |p| &p.rows);
        if imp.cursor.step(cmd, rows.len(), 1)
            && let Some(r) = imp.cursor.pick(rows)
        {
            tx.scroll_into_view_in("opening-table", format!("opening-row-{}", r.row));
        }
    }
}

/// Asks for a balance workbook with the native open dialog, then previews it.
pub fn pick(tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Import opening leave balances".into(),
        ..Default::default()
    };
    tx.open_file(
        options.filter("Excel workbook", &["xlsx"]),
        |s: &mut State, picked, _: &mut Tx| s.preview_opening_import(picked),
    );
}

/// Asks where to save the opening-balance template with the native save dialog.
pub fn save_template(tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Save the opening-balance template".into(),
        file_name: Some("worksy-opening-balance-template.xlsx".into()),
        ..Default::default()
    };
    tx.save_file(
        options.filter("Excel workbook", &["xlsx"]),
        |s: &mut State, picked, _: &mut Tx| s.save_opening_template(picked),
    );
}

/// The template and import buttons, in a row under the page title.
pub fn buttons(k: &Kit) -> El {
    row().key("opening-tools").gap(8.0).children([
        Button::new("Balance template")
            .variant(ButtonVariant::Ghost)
            .on_press_tx(|_: &mut State, tx: &mut Tx| save_template(tx))
            .build(k)
            .key("opening-template"),
        Button::new("Import balances…")
            .on_press_tx(|_: &mut State, tx: &mut Tx| pick(tx))
            .build(k)
            .key("opening-import"),
    ])
}

const TABLE_W: f32 = 860.0;

fn rows(s: &State) -> &[OpeningRow] {
    s.leave
        .opening
        .as_ref()
        .and_then(|i| i.preview.as_ref())
        .map_or(&[], |p| p.rows.as_slice())
}

/// The preview dialog: every non-blank row with its balance, the ledger on the date and the
/// adjustment, or why it can't be imported; then the import.
pub fn dialog(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(imp) = &s.leave.opening else {
        return;
    };
    let file = imp.file.file_name().map_or_else(
        || imp.file.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let (valid, errors) = imp
        .preview
        .as_ref()
        .map_or((0, 0), |p| (p.valid_rows(), p.error_count()));
    let description = match (&imp.preview, imp.done) {
        (Some(p), true) => format!(
            "Imported {valid} opening balance(s) from {file} as of {}. Paid leave after that \
             date was checked again against them.",
            p.as_of
        ),
        (Some(p), false) => format!(
            "{file} as of {}: {valid} row(s) ready, {errors} with errors. The import is all or \
             nothing, and only once per employee. Rows with errors are left out.",
            p.as_of
        ),
        (None, _) => format!("{file}: choose the date the balances are accurate as of."),
    };
    let danger = k.c.danger.fg;
    let table = DataTable::new(
        "opening-table",
        (|s| &s.leave.opening_table, |s| &mut s.leave.opening_table),
        |s| rows(s).len(),
        |s, i| format!("opening-row-{}", rows(s)[i].row),
    )
    .column("row", "Row", 56.0, Align::End)
    .column("name", "Name", 170.0, Align::Start)
    .column("agency", "Agency", 130.0, Align::Start)
    .column("balance", "Balance", 76.0, Align::End)
    .column("ledger", "Ledger", 70.0, Align::End)
    .column("adjustment", "Adjustment", 90.0, Align::End)
    .column("result", "Result", 0.0, Align::Start)
    .cells(move |s, i, col| {
        let r = &rows(s)[i];
        let done = s.leave.opening.as_ref().is_some_and(|i| i.done);
        let n = |v: Option<f64>| Cell::text(v.map(days).unwrap_or_default()).mono();
        match col {
            "row" => Cell::text(r.row.to_string()).mono(),
            "name" => Cell::text(r.employee_name.clone().unwrap_or_default()),
            "agency" => Cell::text(r.agency_name.clone().unwrap_or_default()),
            "balance" => n(r.opening_balance),
            "ledger" => n(r.current_ledger_balance),
            "adjustment" => Cell::text(
                r.adjustment
                    .map(|a| format!("{:+}", a + 0.0))
                    .unwrap_or_default(),
            )
            .mono(),
            _ => match &r.error {
                Some(e) => Cell::text(e).color(danger),
                None if done => Cell::text("Imported"),
                None => Cell::text("OK"),
            },
        }
    })
    .selection(imp.cursor.row, |s, i| {
        if let Some(imp) = &mut s.leave.opening {
            imp.cursor.row = i;
        }
    })
    .empty("No rows to show for this date.")
    .build(s, k);

    let date = col().w(160.0).child(
        Field::new()
            .label("Balances as of")
            .control(
                TextInput::new(&imp.as_of)
                    .label("Balances as of")
                    .placeholder("YYYY-MM-DD")
                    .width(None)
                    .on_edit(|s: &mut State| {
                        &mut s.leave.opening.as_mut().expect("dialog open").as_of
                    })
                    .on_submit(|s: &mut State, _: &mut Tx| s.repreview_opening())
                    .build(k)
                    .key("opening-as-of"),
            )
            .build(k),
    );
    let mut top = row().key("opening-date-row").gap(12.0).items_end();
    if !imp.done {
        top = top.child(date).child(
            Button::new("Preview")
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.repreview_opening())
                .build(k)
                .key("opening-preview"),
        );
    }
    let mut buttons = row()
        .key("opening-actions")
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(
            Button::new(if imp.done { "Close" } else { "Cancel" })
                .variant(ButtonVariant::Ghost)
                .on_press(|s: &mut State| s.close_opening_import())
                .build(k)
                .key("opening-cancel")
                // Opens in normal mode: j/k/y work at once, and Enter can't import.
                .autofocus(),
        );
    if !imp.done && valid > 0 {
        buttons = buttons.child(
            Button::new(format!("Import {valid} balance(s)"))
                .variant(ButtonVariant::Contrast)
                .on_press(|s: &mut State| s.finish_opening_import())
                .build(k)
                .key("opening-confirm"),
        );
    }
    let mut body = col()
        .key("opening-body")
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(12.0)
        .child(top);
    if let Some(e) = &imp.error {
        body = body.child(
            rune::text(e.clone())
                .key("opening-error")
                .role("alert")
                .font(k.ty.body)
                .color(danger)
                .wrap()
                .w_full(),
        );
    }
    body = body
        .child(col().key("opening-table-box").w(TABLE_W).child(table))
        .child(buttons);
    Dialog::new(
        "opening-import",
        if imp.done {
            "Opening balances imported"
        } else {
            "Import opening balances"
        },
    )
    .description(description)
    .width(TABLE_W + 32.0)
    .fit()
    .open(true)
    .close_button(false)
    .on_close(|s: &mut State| s.close_opening_import())
    .child(body)
    .build(k, layer);
}
