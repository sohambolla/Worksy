//! The employees page: live search, the agency filter, the list, and the create/edit form with
//! the agency picker and photo. The rules live in core.

use rune::{
    Align, El, FileDialogOptions, FileDialogResult, Image, ScrollSpec, SurfaceFit, TextEdit, Tx,
    col, el, row, text,
};
use rune_kit::{Button, ButtonVariant, Cell, Field, Kit, Select, TableState, TextInput};
use worksy_core::models::Agency;
use worksy_core::{EmployeeInput, ListedEmployee};

use crate::keymap::{Cmd, Cursor};
use crate::ui::{Action, State, error_line, heading, muted};
use crate::widgets::{Confirm, DataTable, Toast, panel, row_button, search};

/// The filter option for every agency.
const ALL: &str = "All agencies";

/// An open drop-down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    /// The list's agency filter.
    Filter,
    /// The form's agency.
    Agency,
}

#[derive(Default)]
pub struct Page {
    pub query: TextEdit,
    /// The agency filter; `None` is every agency.
    pub agency: Option<i64>,
    /// Active agencies, for the filter and the picker.
    pub agencies: Vec<Agency>,
    pub list: Vec<ListedEmployee>,
    /// The open form: a new employee (`Some(None)`) or editing one.
    pub form: Option<Option<i64>>,
    pub name: TextEdit,
    pub email: TextEdit,
    pub phone: TextEdit,
    pub joined: TextEdit,
    pub form_agency: Option<i64>,
    /// The photo to save: blank, a data URL or an HTTPS URL.
    pub photo: String,
    pub preview: Option<Image>,
    pub picker: Option<Picker>,
    /// Who was created last and their username, until the next create.
    pub created: Option<String>,
    pub cursor: Cursor,
    pub table: TableState,
}

impl Page {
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
            let list = self.db().employees(&p.query.text, p.agency)?;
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

    fn set_photo(&mut self, photo: String) {
        let p = &mut self.employees;
        p.preview = worksy_core::photo_bytes(&photo)
            .and_then(|bytes| self.images.as_ref().map(|c| c.load(bytes)));
        p.photo = photo;
    }

    pub fn open_employee_form(&mut self, e: Option<&ListedEmployee>) {
        let p = &mut self.employees;
        let e = e.map(|l| &l.employee);
        p.name = TextEdit::new(e.map_or("", |e| &e.full_name));
        p.email = TextEdit::new(e.map_or("", |e| &e.email));
        p.phone = TextEdit::new(e.map_or("", |e| &e.phone));
        p.joined = TextEdit::new(e.map_or_else(
            || worksy_core::today().to_string(),
            |e| e.date_of_joining.to_string(),
        ));
        // A new employee goes to the filtered agency, else the first one.
        p.form_agency = e
            .map(|e| e.agency_id)
            .or(p.agency)
            .or(p.agencies.first().map(|a| a.id));
        p.form = Some(e.map(|e| e.id));
        p.picker = None;
        let photo = e.and_then(|e| e.profile_photo.clone()).unwrap_or_default();
        self.set_photo(photo);
        self.form_error = None;
    }

    pub fn close_employee_form(&mut self) {
        self.employees.form = None;
        self.employees.picker = None;
        self.employees.preview = None;
        self.form_error = None;
    }

    pub fn save_employee_form(&mut self) {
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
            ..EmployeeInput::default()
        };
        let saved = match id {
            Some(id) => self.db().update_employee(id, &input).map(|_| None),
            None => self.db().create_employee(&input).map(Some),
        };
        match saved {
            Ok(created) => {
                self.close_employee_form();
                self.load_employees();
                self.toast = Some(Toast::info(match &created {
                    Some(c) => format!("{} added", c.employee.full_name),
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
        self.confirm = Some(Confirm {
            title: "Delete employee?".into(),
            body: format!(
                "Remove {} from active employees? Their login is turned off. Their attendance, \
                 leave and history are kept.",
                e.full_name
            ),
            verb: "Delete employee".into(),
            action: Action::DeleteEmployee(e.id, e.full_name.clone()),
        });
    }

    pub fn delete_employee(&mut self, id: i64, name: &str) {
        match self.db().delete_employee(id) {
            Ok(()) => {
                if self.employees.form == Some(Some(id)) {
                    self.close_employee_form();
                }
                self.load_employees();
                self.toast = Some(Toast::info(format!("{name} removed")));
            }
            Err(e) => self.toast = Some(Toast::error(e.to_string())),
        }
    }

    /// The employee list's keys.
    pub fn employee_key(&mut self, cmd: Cmd, tx: &mut Tx) {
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
            Cmd::New => {
                self.open_employee_form(None);
                return tx.focus("employee-name", true);
            }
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
            Cmd::Delete => self.ask_delete_employee(&e),
            _ => {}
        }
    }

    /// Esc: closes an open drop-down, else the form.
    pub fn employee_escape(&mut self) {
        if self.employees.picker.take().is_none() {
            self.close_employee_form();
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
                .on_submit(|s: &mut State, _: &mut Tx| s.save_employee_form())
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
    let tools = vec![
        search(
            k,
            "employee-search",
            "Search name, email or phone",
            &p.query,
            |s| &mut s.employees.query,
            State::load_employees,
        ),
        filter,
        Button::new("Add employee")
            .variant(ButtonVariant::Contrast)
            .on_press(|s: &mut State| s.open_employee_form(None))
            .build(k)
            .key("add-employee"),
    ];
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
        page = page.child(form_panel(s, k, id, layer));
    }
    page = page.child(panel(
        k,
        "employee-panel",
        "Employees",
        Some(p.list.len()),
        tools,
        table(s, k),
    ));
    col()
        .key("employees-scroll")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(page)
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
    let mut line = row()
        .key("photo")
        .w_full()
        .gap(8.0)
        .items_center()
        .child(shown)
        .child(
            Button::new("Choose photo…")
                .variant(ButtonVariant::Ghost)
                .on_press_tx(|_: &mut State, tx: &mut Tx| pick_photo(tx))
                .build(k)
                .key("choose-photo"),
        );
    if !p.photo.is_empty() {
        line = line.child(
            Button::new("Remove photo")
                .variant(ButtonVariant::Ghost)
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
}

fn form_panel(s: &State, k: &Kit, id: Option<i64>, layer: &mut Vec<El>) -> El {
    let p = &s.employees;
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
        .build(k, layer);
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
        input(
            k,
            "employee-joined",
            "Date of joining (YYYY-MM-DD)",
            &p.joined,
            |s| &mut s.employees.joined,
        ),
        photo_row(s, k),
    ];
    if id.is_none() {
        fields.push(muted(
            k,
            "login-note",
            "A login is made from the name, with the phone number as the first password.",
        ));
    }
    fields.extend(error_line(s, k));
    col()
        .key("employee-form")
        .w(480.0)
        .gap(12.0)
        .padding(16.0)
        .fill(k.c.layer_01)
        .child(
            text(if id.is_some() {
                "Edit employee"
            } else {
                "Add employee"
            })
            .key("form-title")
            .font(k.ty.ui_medium)
            .color(k.c.text_base),
        )
        .children(fields)
        .child(
            row()
                .key("form-actions")
                .gap(8.0)
                .justify_end()
                .w_full()
                .child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::Ghost)
                        .on_press(|s: &mut State| s.close_employee_form())
                        .build(k)
                        .key("form-cancel"),
                )
                .child(
                    Button::new("Save")
                        .variant(ButtonVariant::Contrast)
                        .on_press(|s: &mut State| s.save_employee_form())
                        .build(k)
                        .key("form-save"),
                ),
        )
}

fn table(s: &State, k: &Kit) -> El {
    let p = &s.employees;
    let empty = if p.query.text.trim().is_empty() && p.agency.is_none() {
        "No employees yet. Add one to get started."
    } else {
        "No employees match the search."
    };
    DataTable::new(
        "employee-table",
        (|s| &s.employees.table, |s| &mut s.employees.table),
        |s| s.employees.list.len(),
        |s, i| format!("employee-{}", s.employees.list[i].employee.id),
    )
    .column("name", "Name", 0.0, Align::Start)
    .column("agency", "Agency", 140.0, Align::Start)
    .column("email", "Email", 0.0, Align::Start)
    .column("phone", "Phone", 120.0, Align::End)
    .column("username", "Username", 140.0, Align::Start)
    .cells(|s, i, col| {
        let l = &s.employees.list[i];
        let e = &l.employee;
        match col {
            "name" => Cell::text(&e.full_name),
            "agency" => Cell::text(&l.agency_name),
            "email" => Cell::text(&e.email),
            "phone" => Cell::text(&e.phone).mono(),
            _ => Cell::text(l.username.clone().unwrap_or_default()).muted(),
        }
    })
    .actions(150.0, |s, i, k| {
        let l = &s.employees.list[i];
        let (edit, del) = (l.clone(), l.clone());
        vec![
            row_button(k, "edit", "Edit", move |s| {
                s.open_employee_form(Some(&edit))
            }),
            row_button(k, "delete", "Delete", move |s| s.ask_delete_employee(&del)),
        ]
    })
    .selection(p.cursor.row, |s, i| s.employees.cursor.row = i)
    .empty(empty)
    .build(s, k)
}
