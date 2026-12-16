//! The employees page: live search, the agency filter, the list, the create/edit form with
//! the agency picker and photo, and the Excel import with its template. The rules live in core.

use std::path::PathBuf;

use rune::{
    Align, El, FileDialogOptions, FileDialogResult, Image, SurfaceFit, TextEdit, Tx, col, el, row,
    text,
};
use rune_kit::{
    Button, ButtonVariant, Cell, ControlSize, Field, Kit, Select, TableState, TextInput,
};
use worksy_core::models::{Agency, Date, TransferMode};
use worksy_core::{EmployeeInput, ImportReport, ImportRow, ListedEmployee};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{Action, State, heading, muted};
use crate::widgets::{
    Confirm, DataTable, FormModal, Panel, Toast, row_button, row_button_tx, search,
};

/// The filter option for every agency.
const ALL: &str = "All agencies";

/// An Excel import in its dialog: the picked workbook and what importing it would do, or did.
pub struct Importing {
    pub file: PathBuf,
    pub xlsx: Vec<u8>,
    pub report: ImportReport,
    /// Imported: `report` is what happened, not a preview.
    pub done: bool,
    pub cursor: Cursor,
}

/// An open drop-down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    /// The list's agency filter.
    Filter,
    /// The list's active/inactive status filter.
    Status,
    /// The form's agency.
    Agency,
    /// The transfer modal's target agency.
    TransferAgency,
    /// The transfer's leave balance mode (#142).
    TransferMode,
}

/// Which employees the list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusFilter {
    #[default]
    Active,
    Inactive,
    All,
}

impl StatusFilter {
    const ALL: [Self; 3] = [Self::Active, Self::Inactive, Self::All];

    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Inactive => "Inactive",
            Self::All => "All",
        }
    }

    fn active_param(self) -> Option<bool> {
        match self {
            Self::Active => Some(true),
            Self::Inactive => Some(false),
            Self::All => None,
        }
    }

    fn from_label(s: &str) -> Self {
        match s {
            "Inactive" => Self::Inactive,
            "All" => Self::All,
            _ => Self::Active,
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Active => Self::Inactive,
            Self::Inactive => Self::All,
            Self::All => Self::Active,
        }
    }
}

#[derive(Default)]
pub struct Page {
    pub query: TextEdit,
    /// The agency filter; `None` is every agency.
    pub agency: Option<i64>,
    /// Active, inactive, or all employees.
    pub status: StatusFilter,
    /// Active agencies, for the filter and the picker.
    pub agencies: Vec<Agency>,
    pub list: Vec<ListedEmployee>,
    /// The open form: a new employee (`Some(None)`) or editing one.
    pub form: Option<Option<i64>>,
    /// The open deactivate modal: `(employee_id, full_name)`.
    pub deactivate: Option<(i64, String)>,
    pub exit_date: TextEdit,
    /// The open transfer modal: `(employee_id, full_name, from_agency_id)`.
    pub transfer: Option<(i64, String, i64)>,
    pub transfer_agency: Option<i64>,
    pub transfer_date: TextEdit,
    /// "Start afresh" picked for the transfer; the default is "Carry over" (#142).
    pub transfer_afresh: bool,
    pub original_agency: Option<i64>,
    pub name: TextEdit,
    pub email: TextEdit,
    pub phone: TextEdit,
    pub joined: TextEdit,
    /// The payroll details (#69), all optional.
    pub code: TextEdit,
    pub department: TextEdit,
    pub designation: TextEdit,
    pub project: TextEdit,
    pub form_agency: Option<i64>,
    /// The photo to save: blank, a data URL or an HTTPS URL.
    pub photo: String,
    pub preview: Option<Image>,
    pub picker: Option<Picker>,
    /// Who was created last and their username, until the next create.
    pub created: Option<String>,
    pub cursor: Cursor,
    pub table: TableState,
    /// The open import dialog.
    pub import: Option<Importing>,
    pub import_table: TableState,
}

impl Page {
    fn transfer_mode(&self) -> TransferMode {
        if self.transfer_afresh {
            TransferMode::StartAfresh
        } else {
            TransferMode::CarryOver
        }
    }

    fn agency_name(&self, id: Option<i64>) -> Option<&str> {
        let id = id?;
        self.agencies
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.as_str())
    }

    fn agency_id(&self, name: &str) -> Option<i64> {
        self.agencies.iter().find(|a| a.name == name).map(|a| a.id)
    }
}

impl State {
    /// Reloads the agencies and the list for the search and filter.
    pub fn load_employees(&mut self) {
        let p = &self.employees;
        let loaded = self.db().agencies("").and_then(|a| {
            let list =
                self.db()
                    .employees_filtered(&p.query.text, p.agency, p.status.active_param())?;
            Ok((a, list))
        });
        match loaded {
            Ok((a, list)) => (self.employees.agencies, self.employees.list) = (a, list),
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    pub fn filter_employees(&mut self, agency: Option<i64>) {
        self.employees.agency = agency;
        self.employees.picker = None;
        self.load_employees();
    }

    pub fn set_employee_status(&mut self, status: StatusFilter) {
        self.employees.status = status;
        self.employees.picker = None;
        self.employees.cursor = Cursor::default();
        self.load_employees();
    }

    fn set_photo(&mut self, photo: String) {
        let p = &mut self.employees;
        p.preview = worksy_core::photo_bytes(&photo)
            .and_then(|bytes| self.images.as_ref().map(|c| c.load(bytes)));
        p.photo = photo;
    }

    pub fn open_employee_form(&mut self, e: Option<&ListedEmployee>) {
        let today = self.db().today().to_string();
        let p = &mut self.employees;
        let e = e.map(|l| &l.employee);
        p.name = TextEdit::new(e.map_or("", |e| &e.full_name));
        p.email = TextEdit::new(e.map_or("", |e| &e.email));
        p.phone = TextEdit::new(e.map_or("", |e| &e.phone));
        p.joined = TextEdit::new(e.map_or_else(
            || worksy_core::today().to_string(),
            |e| e.date_of_joining.to_string(),
        ));
        let detail = |f: fn(&worksy_core::models::Employee) -> &Option<String>| {
            TextEdit::new(e.and_then(|e| f(e).as_deref()).unwrap_or(""))
        };
        p.code = detail(|e| &e.employee_code);
        p.department = detail(|e| &e.department);
        p.designation = detail(|e| &e.designation);
        p.project = detail(|e| &e.project_code);
        // A new employee goes to the filtered agency, else the first one.
        p.original_agency = e.map(|e| e.agency_id);
        p.form_agency = e
            .map(|e| e.agency_id)
            .or(p.agency)
            .or(p.agencies.first().map(|a| a.id));
        p.transfer_date = TextEdit::new(today);
        p.transfer_afresh = false;
        p.transfer = None;
        p.form = Some(e.map(|e| e.id));
        p.picker = None;
        if let Some(e) = e {
            p.cursor.select(&p.list, |x| x.employee.id == e.id);
        }
        let photo = e.and_then(|e| e.profile_photo.clone()).unwrap_or_default();
        self.set_photo(photo);
        self.form_error = None;
    }

    pub fn close_employee_form(&mut self) {
        self.employees.form = None;
        self.employees.original_agency = None;
        self.employees.picker = None;
        self.employees.preview = None;
        self.form_error = None;
    }

    fn actor(&self) -> String {
        self.session
            .as_ref()
            .map_or_else(|| "admin".to_owned(), |s| s.username.clone())
    }

    /// Saves the form. The saved or new employee's row is selected and in view after, and
    /// nothing keeps the focus.
    pub fn save_employee_form(&mut self, tx: &mut Tx) {
        let Some(id) = self.employees.form else {
            return;
        };
        let p = &self.employees;
        let input = EmployeeInput {
            full_name: p.name.text.clone(),
            email: p.email.text.clone(),
            phone: p.phone.text.clone(),
            agency_id: p.form_agency,
            date_of_joining: p.joined.text.clone(),
            profile_photo: p.photo.clone(),
            employee_code: p.code.text.clone(),
            department: p.department.text.clone(),
            designation: p.designation.text.clone(),
            project_code: p.project.text.clone(),
            ..EmployeeInput::default()
        };
        let agency_changed = id.is_some() && p.form_agency != p.original_agency;
        let saved = match id {
            Some(id) if agency_changed => {
                let Ok(transfer_date) = p.transfer_date.text.trim().parse::<Date>() else {
                    self.form_error =
                        Some("Transfer date must be a real date written YYYY-MM-DD".into());
                    return;
                };
                let Some(to_agency) = p.form_agency else {
                    self.form_error = Some("Choose a target agency".into());
                    return;
                };
                let by = self.actor();
                self.db()
                    .update_and_transfer_employee(
                        id,
                        &input,
                        to_agency,
                        transfer_date,
                        p.transfer_mode(),
                        &by,
                    )
                    .map(|_| None)
            }
            Some(id) => self.db().update_employee(id, &input).map(|_| None),
            None => self.db().create_employee(&input).map(Some),
        };
        match saved {
            Ok(created) => {
                self.close_employee_form();
                self.load_employees();
                tx.blur();
                let p = &mut self.employees;
                let saved_id = created.as_ref().map(|c| c.employee.id).or(id);
                if let Some(saved_id) = saved_id
                    && p.cursor.select(&p.list, |e| e.employee.id == saved_id)
                {
                    tx.scroll_into_view_in("employee-table", format!("employee-{saved_id}"));
                }
                self.toast = Some(Toast::info(match &created {
                    Some(c) => format!("{} added", c.employee.full_name),
                    None if agency_changed => "Employee updated and transferred".into(),
                    None => "Employee updated".into(),
                }));
                if let Some(c) = created {
                    self.employees.created = Some(format!(
                        "{} can sign in as {}, with their phone number as the first password.",
                        c.employee.full_name, c.username
                    ));
                }
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    /// Takes a picked image file as the photo, or shows why it can't be one.
    fn take_photo(&mut self, picked: FileDialogResult) {
        let path = match picked {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(e) => return self.form_error = Some(e.to_string()),
        };
        let photo = std::fs::read(&path)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))
            .and_then(|b| worksy_core::photo_from_file(&b).map_err(|e| e.to_string()));
        match photo {
            Ok(photo) => {
                self.set_photo(photo);
                self.form_error = None;
            }
            Err(e) => self.form_error = Some(e),
        }
    }

    pub fn ask_delete_employee(&mut self, e: &ListedEmployee) {
        let e = &e.employee;
        if !e.active {
            return;
        }
        self.employees
            .cursor
            .select(&self.employees.list, |x| x.employee.id == e.id);
        self.employees.exit_date = TextEdit::new(self.db().today().to_string());
        self.employees.deactivate = Some((e.id, e.full_name.clone()));
        self.employees.picker = None;
        self.form_error = None;
    }

    pub fn close_deactivate_form(&mut self) {
        self.employees.deactivate = None;
        self.form_error = None;
    }

    pub fn save_deactivate_form(&mut self, tx: &mut Tx) {
        let Some((id, name)) = self.employees.deactivate.clone() else {
            return;
        };
        let Ok(exit_date) = self.employees.exit_date.text.trim().parse::<Date>() else {
            self.form_error = Some("Exit date must be a real date written YYYY-MM-DD".into());
            return;
        };
        match self.db().delete_employee(id, exit_date) {
            Ok(()) => {
                self.close_deactivate_form();
                if self.employees.form == Some(Some(id)) {
                    self.close_employee_form();
                }
                self.load_employees();
                tx.blur();
                if self
                    .employees
                    .cursor
                    .select(&self.employees.list, |e| e.employee.id == id)
                {
                    tx.scroll_into_view_in("employee-table", format!("employee-{id}"));
                }
                self.toast = Some(Toast::info(format!("{name} deactivated")));
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    pub fn ask_reactivate_employee(&mut self, e: &ListedEmployee) {
        let e = &e.employee;
        if e.active {
            return;
        }
        self.confirm = Some(Confirm {
            title: "Reactivate employee?".into(),
            body: format!(
                "Restore {} to active employees? Their login is turned back on and their exit \
                 date is cleared.",
                e.full_name
            ),
            verb: "Reactivate".into(),
            action: Action::ReactivateEmployee(e.id, e.full_name.clone()),
        });
    }

    pub fn reactivate_employee(&mut self, id: i64, name: &str) {
        match self.db().reactivate_employee(id) {
            Ok(_) => {
                self.load_employees();
                self.toast = Some(Toast::info(format!("{name} reactivated")));
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    pub fn open_transfer_form(&mut self, e: &ListedEmployee) {
        let emp = &e.employee;
        if !emp.active {
            self.toast = Some(Toast::error("Cannot transfer an inactive employee"));
            return;
        }
        self.employees
            .cursor
            .select(&self.employees.list, |x| x.employee.id == emp.id);
        let default_target = self
            .employees
            .agencies
            .iter()
            .find(|a| a.id != emp.agency_id)
            .map(|a| a.id);
        self.employees.transfer_agency = default_target;
        self.employees.transfer_date = TextEdit::new(self.db().today().to_string());
        self.employees.transfer_afresh = false;
        self.employees.transfer = Some((emp.id, emp.full_name.clone(), emp.agency_id));
        self.employees.picker = None;
        self.form_error = None;
    }

    pub fn close_transfer_form(&mut self) {
        self.employees.transfer = None;
        self.employees.picker = None;
        self.form_error = None;
    }

    pub fn save_transfer_form(&mut self, tx: &mut Tx) {
        let Some((id, name, _)) = self.employees.transfer.clone() else {
            return;
        };
        let Some(to_agency) = self.employees.transfer_agency else {
            self.form_error = Some("Choose a target agency".into());
            return;
        };
        let Ok(effective_date) = self.employees.transfer_date.text.trim().parse::<Date>() else {
            self.form_error = Some("Transfer date must be a real date written YYYY-MM-DD".into());
            return;
        };
        let by = self.actor();
        let mode = self.employees.transfer_mode();
        match self
            .db()
            .transfer_employee(id, to_agency, effective_date, mode, &by)
        {
            Ok(_) => {
                self.close_transfer_form();
                self.load_employees();
                tx.blur();
                if self
                    .employees
                    .cursor
                    .select(&self.employees.list, |e| e.employee.id == id)
                {
                    tx.scroll_into_view_in("employee-table", format!("employee-{id}"));
                }
                self.toast = Some(Toast::info(format!("{name} transferred")));
            }
            Err(e) => self.form_error = Some(e.to_string()),
        }
    }

    /// Previews the picked workbook in the import dialog, or toasts why it can't be read.
    pub(crate) fn preview_employee_import(&mut self, picked: FileDialogResult) {
        let file = match picked {
            Ok(Some(file)) => file,
            Ok(None) => return,
            Err(e) => return self.toast = Some(Toast::error(e.to_string())),
        };
        let previewed = std::fs::read(&file)
            .map_err(|e| format!("Cannot read {}: {e}", file.display()))
            .and_then(|xlsx| {
                let report = self
                    .db()
                    .preview_employee_import(&xlsx)
                    .map_err(|e| e.to_string())?;
                Ok((xlsx, report))
            });
        match previewed {
            Ok((xlsx, report)) => {
                self.employees.import_table = TableState::default();
                self.employees.import = Some(Importing {
                    file,
                    xlsx,
                    report,
                    done: false,
                    cursor: Cursor::default(),
                });
            }
            Err(e) => self.toast = Some(Toast::error(e)),
        }
    }

    /// Imports the previewed workbook; the dialog then shows what happened to each row. Once
    /// done, closes the dialog.
    pub fn finish_employee_import(&mut self) {
        let Some(mut imp) = self.employees.import.take() else {
            return;
        };
        if imp.done {
            return;
        }
        match self.db().import_employees(&imp.xlsx) {
            Ok(report) => {
                let (ok, skipped) = (report.created(), report.errors().len());
                self.toast = Some(Toast::info(match skipped {
                    0 => format!("Imported {ok} employee(s)"),
                    _ => format!("Imported {ok} employee(s); {skipped} row(s) skipped"),
                }));
                imp.report = report;
                imp.done = true;
                self.employees.import = Some(imp);
                self.load_employees();
            }
            Err(e) => {
                self.toast = Some(Toast::error(e.to_string()));
                self.employees.import = Some(imp);
            }
        }
    }

    pub fn close_employee_import(&mut self) {
        self.employees.import = None;
    }

    /// Writes the import template where the save dialog says.
    fn save_import_template(&mut self, picked: FileDialogResult) {
        let path = match picked {
            Ok(Some(path)) => path,
            Ok(None) => return,
            Err(e) => return self.toast = Some(Toast::error(e.to_string())),
        };
        let saved = worksy_core::employee_import_template()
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

    /// The employee list's keys, or the import dialog's while it is open.
    pub fn employee_key(&mut self, cmd: Cmd, tx: &mut Tx) {
        if let Some(imp) = &mut self.employees.import {
            let rows = &imp.report.rows;
            if imp.cursor.step(cmd, rows.len(), 1)
                && let Some(r) = imp.cursor.pick(rows)
            {
                tx.scroll_into_view_in("import-table", format!("import-row-{}", r.row));
            }
            return;
        }
        let p = &mut self.employees;
        if p.cursor.step(cmd, p.list.len(), 1) {
            if let Some(e) = p.cursor.pick(&p.list) {
                tx.scroll_into_view_in("employee-table", format!("employee-{}", e.employee.id));
            }
            return;
        }
        match cmd {
            Cmd::Filter => return tx.focus("employee-search", true),
            Cmd::AgencyFilter => {
                p.picker = Some(Picker::Filter);
                return;
            }
            Cmd::NextFilter => {
                let next = p.status.next();
                self.set_employee_status(next);
                return;
            }
            Cmd::New => {
                self.open_employee_form(None);
                return tx.focus("employee-name", true);
            }
            Cmd::ImportEmployees => return pick_import(tx),
            Cmd::ImportTemplate => return save_template(tx),
            _ => {}
        }
        let Some(e) = p.cursor.pick(&p.list).cloned() else {
            return;
        };
        match cmd {
            Cmd::Open => {
                self.open_employee_form(Some(&e));
                tx.focus("employee-name", true);
            }
            Cmd::Delete => {
                self.ask_delete_employee(&e);
                if self.employees.deactivate.is_some() {
                    tx.focus("employee-exit-date", true);
                }
            }
            Cmd::Reactivate => self.ask_reactivate_employee(&e),
            Cmd::Transfer => {
                self.open_transfer_form(&e);
                if self.employees.transfer.is_some() {
                    tx.focus("transfer-date", true);
                }
            }
            _ => {}
        }
    }

    /// Esc: closes the import dialog, else an open drop-down, else the deactivate, transfer or edit form.
    pub fn employee_escape(&mut self) {
        if self.employees.import.take().is_some() {
            return;
        }
        if self.employees.picker.take().is_none() {
            if self.employees.deactivate.is_some() {
                self.close_deactivate_form();
            } else if self.employees.transfer.is_some() {
                self.close_transfer_form();
            } else {
                self.close_employee_form();
            }
        }
    }
}

pub fn pick_photo(tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Choose a profile photo".into(),
        ..Default::default()
    };
    tx.open_file(
        options.filter("JPEG, PNG or WebP image", &["jpg", "jpeg", "png", "webp"]),
        |s: &mut State, picked, _: &mut Tx| s.take_photo(picked),
    );
}

/// Asks for a workbook with the native open dialog, then previews it.
pub fn pick_import(tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Import employees from Excel".into(),
        ..Default::default()
    };
    tx.open_file(
        options.filter("Excel workbook", &["xlsx"]),
        |s: &mut State, picked, _: &mut Tx| s.preview_employee_import(picked),
    );
}

/// Asks where to save the import template with the native save dialog.
pub fn save_template(tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Save the employee import template".into(),
        file_name: Some("worksy-employee-import-template.xlsx".into()),
        ..Default::default()
    };
    tx.save_file(
        options.filter("Excel workbook", &["xlsx"]),
        |s: &mut State, picked, _: &mut Tx| s.save_import_template(picked),
    );
}

fn input(
    k: &Kit,
    key: &str,
    label: &str,
    edit: &TextEdit,
    lens: fn(&mut State) -> &mut TextEdit,
) -> El {
    Field::new()
        .label(label)
        .control(
            TextInput::new(edit)
                .label(label)
                .width(None)
                .on_edit(lens)
                .on_submit(|s: &mut State, tx: &mut Tx| s.save_employee_form(tx))
                .build(k)
                .key(key),
        )
        .build(k)
}

/// Opens or closes `which` drop-down.
fn toggle(s: &mut State, which: Picker) {
    let p = &mut s.employees.picker;
    *p = if *p == Some(which) { None } else { Some(which) };
}

pub fn page(s: &State, k: &Kit, layer: &mut Vec<El>) -> El {
    let p = &s.employees;
    let mut filters = vec![ALL];
    filters.extend(p.agencies.iter().map(|a| a.name.as_str()));
    let filter = Select::new("employee-agency-filter", &filters)
        .label("Filter by agency")
        .current(Some(p.agency_name(p.agency).unwrap_or(ALL)))
        .width(220.0)
        .open(p.picker == Some(Picker::Filter))
        .on_toggle(|s: &mut State| toggle(s, Picker::Filter))
        .on_close(|s: &mut State| s.employees.picker = None)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            let id = s.employees.agency_id(v);
            s.filter_employees(id);
        })
        .build(k, layer);
    let status_labels: Vec<&str> = StatusFilter::ALL.iter().map(|s| s.label()).collect();
    let status_filter = Select::new("employee-status-filter", &status_labels)
        .label("Filter by status")
        .current(Some(p.status.label()))
        .width(120.0)
        .open(p.picker == Some(Picker::Status))
        .on_toggle(|s: &mut State| toggle(s, Picker::Status))
        .on_close(|s: &mut State| s.employees.picker = None)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            s.set_employee_status(StatusFilter::from_label(v));
        })
        .build(k, layer);
    let centre = vec![
        search(
            k,
            "employee-search",
            "Search name, email or phone",
            &p.query,
            |s| &mut s.employees.query,
            State::load_employees,
        ),
        filter,
        status_filter,
    ];
    let add = Button::new("Add employee")
        .variant(ButtonVariant::Contrast)
        .control_size(ControlSize::Large)
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.open_employee_form(None);
            tx.focus("employee-name", true);
        })
        .build(k)
        .key("add-employee");
    let files = vec![
        Button::new("Import…")
            .on_press(|_: &mut State, tx: &mut Tx| pick_import(tx))
            .build(k)
            .key("import-employees"),
        crate::export::button(k, "employee-export", |_| crate::export::What::Employees),
    ];
    let template = Button::new("Template")
        .variant(ButtonVariant::Neutral)
        .on_press(|_: &mut State, tx: &mut Tx| save_template(tx))
        .build(k)
        .key("import-template");
    let mut page =
        col()
            .key("employees")
            .w_full()
            .gap(16.0)
            .child(heading(k, "page-title", "Employees"));
    if let Some(note) = &p.created {
        page = page.child(
            text(note.clone())
                .key("created-note")
                .role("status")
                .font(k.ty.ui_medium)
                .color(k.c.text_base)
                .wrap()
                .w_full(),
        );
    }
    if let Some(id) = p.form {
        form_modal(s, k, id, layer);
    }
    deactivate_modal(s, k, layer);
    transfer_modal(s, k, layer);
    import_dialog(s, k, layer);
    page = page.child(
        Panel::new("employee-panel")
            .count(p.list.len())
            .centre(centre)
            .actions(vec![add])
            .footer(files, vec![template])
            .build(k, table(s, k)),
    );
    crate::widgets::screen(s, "employees-scroll", page)
}

fn photo_row(s: &State, k: &Kit) -> El {
    let p = &s.employees;
    let shown = match &p.preview {
        Some(img) => el()
            .key("photo-preview")
            .size(72.0, 72.0)
            .radius(36.0)
            .pixels_fit(img.pixels(), SurfaceFit::Fill),
        None if p.photo.is_empty() => muted(k, "photo-none", "No photo"),
        None => muted(k, "photo-url", p.photo.clone()),
    };
    // The buttons first: a long photo address wraps under them instead of pushing them past
    // the modal's edge.
    let mut line = row().key("photo").w_full().gap(8.0).items_center().child(
        Button::new("Choose photo…")
            .variant(ButtonVariant::Neutral)
            .on_press(|_: &mut State, tx: &mut Tx| pick_photo(tx))
            .build(k)
            .key("choose-photo"),
    );
    if !p.photo.is_empty() {
        line = line.child(
            Button::new("Remove photo")
                .variant(ButtonVariant::Neutral)
                .on_press(|s: &mut State| s.set_photo(String::new()))
                .build(k)
                .key("remove-photo"),
        );
    }
    col()
        .key("photo-field")
        .w_full()
        .gap(4.0)
        .child(
            text("Profile photo (JPEG, PNG or WebP, under 100 KB)")
                .font(k.ty.body)
                .color(k.c.text_muted),
        )
        .child(line)
        .child(shown)
}

fn form_modal(s: &State, k: &Kit, id: Option<i64>, layer: &mut Vec<El>) {
    let p = &s.employees;
    // The agency drop-down's list, drawn over the modal.
    let mut popups = Vec::new();
    let names: Vec<&str> = p.agencies.iter().map(|a| a.name.as_str()).collect();
    let agency = Select::new("employee-agency", &names)
        .label("Agency")
        .placeholder("Choose an agency")
        .current(p.agency_name(p.form_agency))
        .fill()
        .open(p.picker == Some(Picker::Agency))
        .on_toggle(|s: &mut State| toggle(s, Picker::Agency))
        .on_close(|s: &mut State| s.employees.picker = None)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            s.employees.form_agency = s.employees.agency_id(v);
            s.employees.picker = None;
        })
        .build(k, &mut popups);
    let mut fields = vec![
        input(k, "employee-name", "Full name", &p.name, |s| {
            &mut s.employees.name
        }),
        input(k, "employee-email", "Email", &p.email, |s| {
            &mut s.employees.email
        }),
        input(k, "employee-phone", "Phone (10 digits)", &p.phone, |s| {
            &mut s.employees.phone
        }),
        Field::new().label("Agency").control(agency).build(k),
    ];
    if id.is_some() && p.form_agency != p.original_agency {
        fields.extend(transfer_fields(
            k,
            "employee-transfer-date",
            p,
            |s, tx| s.save_employee_form(tx),
            &mut popups,
        ));
    }
    fields.extend([
        input(
            k,
            "employee-joined",
            "Date of joining (YYYY-MM-DD)",
            &p.joined,
            |s| &mut s.employees.joined,
        ),
        input(k, "employee-code", "Emp ID (optional)", &p.code, |s| {
            &mut s.employees.code
        }),
        input(
            k,
            "employee-department",
            "Department (optional)",
            &p.department,
            |s| &mut s.employees.department,
        ),
        input(
            k,
            "employee-designation",
            "Designation (optional)",
            &p.designation,
            |s| &mut s.employees.designation,
        ),
        input(
            k,
            "employee-project",
            "Project code (optional)",
            &p.project,
            |s| &mut s.employees.project,
        ),
        photo_row(s, k),
    ]);
    if id.is_none() {
        fields.push(muted(
            k,
            "login-note",
            "A login is made from the name, with the phone number as the first password.",
        ));
    }
    FormModal::new(
        "employee-form",
        if id.is_some() {
            "Edit employee"
        } else {
            "Add employee"
        },
        State::close_employee_form,
    )
    .children(fields)
    .popups(popups)
    .save("Save", State::save_employee_form)
    .build(s, k, layer);
}

fn deactivate_modal(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some((_, name)) = &s.employees.deactivate else {
        return;
    };
    FormModal::new(
        "employee-deactivate",
        "Deactivate employee",
        State::close_deactivate_form,
    )
    .subtitle(name.clone())
    .note(
        "Remove from active employees? Their login is turned off. Their attendance, leave and \
         history are kept.",
    )
    .child(
        Field::new()
            .label("Exit date (last working day, YYYY-MM-DD)")
            .control(
                TextInput::new(&s.employees.exit_date)
                    .label("Exit date (last working day, YYYY-MM-DD)")
                    .placeholder("2026-12-31")
                    .width(None)
                    .on_edit(|s: &mut State| &mut s.employees.exit_date)
                    .on_submit(|s: &mut State, tx: &mut Tx| s.save_deactivate_form(tx))
                    .build(k)
                    .key("employee-exit-date"),
            )
            .build(k),
    )
    .save("Deactivate", State::save_deactivate_form)
    .build(s, k, layer);
}

const CARRY_OVER: &str = "Carry over";
const START_AFRESH: &str = "Start afresh";

fn transfer_fields(
    k: &Kit,
    date_key: &str,
    p: &Page,
    submit: fn(&mut State, &mut Tx),
    popups: &mut Vec<El>,
) -> [El; 3] {
    let date = &p.transfer_date;
    let mode = Select::new("transfer-mode", &[CARRY_OVER, START_AFRESH])
        .label("Leave balance")
        .current(Some(if p.transfer_afresh {
            START_AFRESH
        } else {
            CARRY_OVER
        }))
        .fill()
        .open(p.picker == Some(Picker::TransferMode))
        .on_toggle(|s: &mut State| toggle(s, Picker::TransferMode))
        .on_close(|s: &mut State| s.employees.picker = None)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            s.employees.transfer_afresh = v == START_AFRESH;
            s.employees.picker = None;
        })
        .build(k, popups);
    [
        Field::new()
            .label("Effective transfer date (YYYY-MM-DD)")
            .control(
                TextInput::new(date)
                    .label("Effective transfer date (YYYY-MM-DD)")
                    .placeholder("2026-11-16")
                    .width(None)
                    .on_edit(|s: &mut State| &mut s.employees.transfer_date)
                    .on_submit(submit)
                    .build(k)
                    .key(date_key),
            )
            .build(k),
        Field::new().label("Leave balance").control(mode).build(k),
        muted(
            k,
            "transfer-mode-note",
            if p.transfer_afresh {
                "Start afresh: the old balance stays in the ledger; the new agency starts at 0 from the transfer date."
            } else {
                "Carry over: the previous leave balance carries forward to the new agency."
            },
        ),
    ]
}

fn transfer_modal(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let p = &s.employees;
    let Some((_, name, from_agency)) = &p.transfer else {
        return;
    };
    let current = p.agency_name(Some(*from_agency)).unwrap_or("Unknown");
    let mut popups = Vec::new();
    let names: Vec<&str> = p
        .agencies
        .iter()
        .filter(|a| a.id != *from_agency)
        .map(|a| a.name.as_str())
        .collect();
    let agency = Select::new("transfer-agency", &names)
        .label("New agency")
        .placeholder("Choose a new agency")
        .current(p.agency_name(p.transfer_agency))
        .fill()
        .open(p.picker == Some(Picker::TransferAgency))
        .on_toggle(|s: &mut State| toggle(s, Picker::TransferAgency))
        .on_close(|s: &mut State| s.employees.picker = None)
        .on_choose(|s: &mut State, v: &str, _: &mut Tx| {
            s.employees.transfer_agency = s.employees.agency_id(v);
            s.employees.picker = None;
        })
        .build(k, &mut popups);
    let mut fields = vec![Field::new().label("New agency").control(agency).build(k)];
    fields.extend(transfer_fields(
        k,
        "transfer-date",
        p,
        State::save_transfer_form,
        &mut popups,
    ));
    FormModal::new(
        "employee-transfer",
        "Transfer employee",
        State::close_transfer_form,
    )
    .subtitle(format!("{name} · Current: {current}"))
    .children(fields)
    .popups(popups)
    .save("Transfer", State::save_transfer_form)
    .build(s, k, layer);
}

fn table(s: &State, k: &Kit) -> El {
    let p = &s.employees;
    let empty =
        if p.query.text.trim().is_empty() && p.agency.is_none() && p.status == StatusFilter::Active
        {
            "No employees yet. Add one to get started."
        } else {
            "No employees match the filter."
        };
    let show_inactive = p.status != StatusFilter::Active;
    let mut t = DataTable::new(
        "employee-table",
        (|s| &s.employees.table, |s| &mut s.employees.table),
        |s| s.employees.list.len(),
        |s, i| format!("employee-{}", s.employees.list[i].employee.id),
    )
    .column("name", "Name", 0.0, Align::Start)
    .column("agency", "Agency", 140.0, Align::Start)
    .column("email", "Email", 0.0, Align::Start)
    .low()
    .fit(
        "phone",
        "Phone",
        p.list.iter().map(|l| l.employee.phone.as_str()),
        Align::End,
    )
    .low()
    .column("username", "Username", 140.0, Align::Start);
    if show_inactive {
        t = t
            .fit("status", "Status", ["Active", "Inactive"], Align::Start)
            .date("exit_date", "Exit date")
            .low();
    }
    t.cells(|s, i, col| {
        let l = &s.employees.list[i];
        let e = &l.employee;
        match col {
            "name" => Cell::text(&e.full_name),
            "agency" => Cell::text(&l.agency_name),
            "email" => Cell::text(&e.email),
            "phone" => Cell::text(&e.phone).mono(),
            "status" => Cell::text(if e.active { "Active" } else { "Inactive" }),
            "exit_date" => {
                Cell::text(e.exit_date.map_or_else(String::new, |d| d.to_string())).mono()
            }
            _ => Cell::text(l.username.clone().unwrap_or_default()).muted(),
        }
    })
    .actions(if show_inactive { 190.0 } else { 150.0 }, |s, i, k| {
        let l = &s.employees.list[i];
        let (edit, action) = (l.clone(), l.clone());
        let second = if l.employee.active {
            row_button_tx(k, "delete", "Delete", move |s, tx| {
                s.ask_delete_employee(&action);
                if s.employees.deactivate.is_some() {
                    tx.focus("employee-exit-date", true);
                }
            })
        } else {
            row_button(k, "reactivate", "Reactivate", move |s| {
                s.ask_reactivate_employee(&action);
            })
        };
        vec![
            row_button_tx(k, "edit", "Edit", move |s, tx| {
                s.open_employee_form(Some(&edit));
                tx.focus("employee-name", true);
            }),
            second,
        ]
    })
    .selection(p.cursor.row, |s, i| s.employees.cursor.row = i)
    .empty(empty)
    .fill()
    .build(s, k)
}

/// The import dialog's table width; the dialog is this plus its padding.
const IMPORT_TABLE_W: f32 = 928.0;

/// The open import's rows, or none.
fn import_rows(s: &State) -> &[ImportRow] {
    s.employees
        .import
        .as_ref()
        .map_or(&[], |i| i.report.rows.as_slice())
}

/// The import dialog: every non-blank row of the workbook, OK or why it is skipped, then the
/// import itself.
fn import_dialog(s: &State, k: &Kit, layer: &mut Vec<El>) {
    let Some(imp) = &s.employees.import else {
        return;
    };
    let (ok, skipped) = (imp.report.created(), imp.report.errors().len());
    let file = imp.file.file_name().map_or_else(
        || imp.file.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let description = if imp.done {
        format!(
            "Imported {ok} employee(s) from {file}; {skipped} row(s) skipped. Each new employee \
             signs in with the username shown here and their phone number as the first \
             password, which they must change."
        )
    } else {
        format!(
            "{file}: {ok} row(s) ready to import, {skipped} with errors. Rows with errors are \
             skipped; the rest are imported together."
        )
    };
    let danger = k.c.danger.fg;
    let table = DataTable::new(
        "import-table",
        (
            |s| &s.employees.import_table,
            |s| &mut s.employees.import_table,
        ),
        |s| import_rows(s).len(),
        |s, i| format!("import-row-{}", import_rows(s)[i].row),
    )
    .fit("row", "Row", ["00000"], Align::End)
    .column("name", "Name", 150.0, Align::Start)
    .column("email", "Email", 180.0, Align::Start)
    .low()
    .fit(
        "phone",
        "Phone",
        import_rows(s).iter().map(|r| r.input.phone.as_str()),
        Align::End,
    )
    .column("agency", "Agency", 110.0, Align::Start)
    .date("joined", "Joined")
    .low()
    .column("result", "Result", 0.0, Align::Start)
    .cells(move |s, i, col| {
        let r = &import_rows(s)[i];
        let done = s.employees.import.as_ref().is_some_and(|i| i.done);
        let input = &r.input;
        match col {
            "row" => Cell::text(r.row.to_string()).mono(),
            "name" => Cell::text(&input.full_name),
            "email" => Cell::text(&input.email),
            "phone" => Cell::text(&input.phone).mono(),
            "agency" => Cell::text(match input.agency_id {
                Some(id) if input.agency_name.is_empty() => format!("ID {id}"),
                _ => input.agency_name.clone(),
            }),
            "joined" => Cell::text(&input.date_of_joining).mono(),
            _ => match &r.outcome {
                Ok(user) if done => Cell::text(format!("Imported as {user}")),
                Ok(user) => Cell::text(format!("OK, username {user}")),
                Err(e) => Cell::text(e).color(danger),
            },
        }
    })
    .selection(imp.cursor.row, |s, i| {
        if let Some(imp) = &mut s.employees.import {
            imp.cursor.row = i;
        }
    })
    .empty("The workbook has no employee rows.")
    .build(s, k);
    let mut modal = FormModal::new(
        "employee-import",
        if imp.done {
            "Import finished"
        } else {
            "Import employees"
        },
        State::close_employee_import,
    )
    .note(description)
    .width(IMPORT_TABLE_W + 32.0)
    .hints(crate::keymap::IMPORT_HINTS)
    .focus_cancel()
    .child(col().key("import-table-box").w_full().child(table));
    if !imp.done && ok > 0 {
        modal = modal.save(format!("Import {ok} employee(s)"), |s, _| {
            s.finish_employee_import()
        });
    }
    modal.build(s, k, layer);
}
