//! The employee Excel import and its template, with the old rules of
//! `EmployeeService.importEmployeesFromExcel` and `createEmployeeImportTemplate`
//! (`backend/src/employee/employee.service.ts`).
//!
//! As before, a row with an error is skipped and listed, and the valid rows are still
//! imported. Unlike before, all of them go in one transaction.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use calamine::{Data, Range, Reader, Xlsx};
use chrono::NaiveDate;
use rust_xlsxwriter::{Color, DocProperties, ExcelDateTime, Format, Workbook, XlsxError};

use crate::db::{Db, Error, Result};
use crate::employee::{EmployeeInput, PHOTO_MAX_BYTES, password_hash};

/// The template's Employees columns and their widths. The payroll details (#69) come last, so
/// the old columns keep their places.
const COLUMNS: [(&str, f64); 11] = [
    ("Full Name", 28.0),
    ("Email", 32.0),
    ("Phone", 18.0),
    ("Agency Name", 26.0),
    ("Agency Number", 18.0),
    ("Date of Joining", 20.0),
    ("Profile Photo URL or Inserted Image (Optional)", 48.0),
    ("Emp ID", 16.0),
    ("Department", 18.0),
    ("Designation", 18.0),
    ("Project Code", 16.0),
];

const INSTRUCTIONS: [&str; 10] = [
    "Employee import instructions",
    "Complete one employee per row on the Employees sheet. Keep the header row unchanged.",
    "Required: Full Name, Email, Phone, Agency Name, Date of Joining.",
    "Optional: Emp ID, Department, Designation and Project Code, shown in the payroll attendance export.",
    "Phone must contain exactly 10 digits. It will also be the employee temporary password.",
    "Use an existing agency name or enter a new one; a new agency will be created automatically.",
    "Date of Joining accepts Excel dates, YYYY-MM-DD, or DD/MM/YYYY.",
    "In the photo column, enter a direct HTTPS image URL to an image under 100 KB OR insert one JPEG/PNG image anchored inside that employee row. Do not use both.",
    "Inserted images are checked during import and must be smaller than 100 KB. Admins can upload private photos from Add/Edit Employee.",
    "Rows with errors are skipped and listed after import; valid rows are still imported.",
];

/// The header names each field goes by, after [`header_key`].
const ALIASES: [(&str, &[&str]); 12] = [
    (
        "full_name",
        &["fullname", "employeename", "empname", "name"],
    ),
    ("email", &["email", "emailaddress", "employeeemail"]),
    (
        "phone",
        &[
            "phone",
            "phonenumber",
            "mobile",
            "mobileno",
            "mobilenumber",
            "contact",
            "contactnumber",
        ],
    ),
    (
        "agency_name",
        &["agencyname", "agency", "companyname", "company"],
    ),
    ("agency_number", &["agencynumber", "agencyno"]),
    ("agency_id", &["agencyid"]),
    (
        "date_of_joining",
        &["dateofjoining", "joiningdate", "doj", "datejoined"],
    ),
    (
        "profile_photo",
        &[
            "profilephotourl",
            "profilephotourloptional",
            "profilephotourlorinsertedimageoptional",
            "photourl",
            "profilephoto",
        ],
    ),
    (
        "employee_code",
        &["empid", "employeecode", "empcode", "employeeid"],
    ),
    ("department", &["department", "dept"]),
    ("designation", &["designation"]),
    ("project_code", &["projectcode", "project"]),
];

/// One non-blank workbook row: what was read from it and what happened to it.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportRow {
    /// The sheet's row number (the header is row 1).
    pub row: u32,
    pub input: EmployeeInput,
    /// The new employee's username, or why the row was skipped.
    pub outcome: std::result::Result<String, String>,
}

/// Every non-blank row of an employee import, in sheet order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportReport {
    pub rows: Vec<ImportRow>,
}

impl ImportReport {
    /// How many rows were (or would be) imported.
    pub fn created(&self) -> usize {
        self.rows.iter().filter(|r| r.outcome.is_ok()).count()
    }

    /// The skipped rows' numbers and errors.
    pub fn errors(&self) -> Vec<(u32, &str)> {
        self.rows
            .iter()
            .filter_map(|r| r.outcome.as_ref().err().map(|e| (r.row, e.as_str())))
            .collect()
    }
}

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

/// Most bytes of `.xlsx` the importers read.
pub const XLSX_MAX_BYTES: usize = 5 * 1024 * 1024;
/// Most rows (below the header) and columns a worksheet may span before calamine loads it.
const SHEET_MAX_ROWS: u32 = 5000;
const SHEET_MAX_COLS: u32 = 64;

pub(crate) const UNREADABLE: &str =
    "Could not read this Excel file. Please upload a valid .xlsx workbook.";

/// Opens the workbook after the size cap, so an oversized file is never parsed.
pub(crate) fn open_xlsx(bytes: &[u8]) -> Result<Xlsx<Cursor<&[u8]>>> {
    if bytes.len() > XLSX_MAX_BYTES {
        return refused("This Excel file is too large to import (5 MB at most).");
    }
    Xlsx::new(Cursor::new(bytes)).or_else(|_| refused(UNREADABLE))
}

/// The sheet's range, once its declared size and every cell's position (a stream, nothing
/// dense) are inside the caps: calamine's `worksheet_range` allocates the whole bounding box,
/// so one cell at `CV1000000` would take gigabytes.
pub(crate) fn bounded_range(
    wb: &mut Xlsx<Cursor<&[u8]>>,
    name: &str,
    too_big: &str,
) -> Result<Option<Range<Data>>> {
    let within = |(row, col): (u32, u32)| row <= SHEET_MAX_ROWS && col < SHEET_MAX_COLS;
    {
        let Ok(mut cells) = wb.worksheet_cells_reader(name) else {
            return Ok(None);
        };
        if !within(cells.dimensions().end) {
            return refused(too_big);
        }
        // A stream error fails closed: a sheet that can't be read to the end isn't bounded.
        loop {
            match cells.next_cell() {
                Ok(Some(cell)) if !within(cell.get_position()) => return refused(too_big),
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(_) => return refused(UNREADABLE),
            }
        }
    }
    Ok(wb.worksheet_range(name).ok())
}

pub(crate) fn xlsx_error(e: XlsxError) -> Error {
    Error::Refused(format!("Could not write the workbook: {e}"))
}

/// A workbook for a downloadable template. Its creation time is fixed so the same template
/// is the same bytes, whenever it is written.
pub(crate) fn template_workbook() -> Workbook {
    let created = ExcelDateTime::from_ymd(2026, 1, 1).expect("a valid date");
    let mut wb = Workbook::new();
    wb.set_properties(&DocProperties::new().set_creation_datetime(&created));
    wb
}

/// The employee import template: the Employees header row and the Instructions sheet.
pub fn employee_import_template() -> Result<Vec<u8>> {
    let mut wb = template_workbook();
    let header = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x5145CD));
    let sheet = wb
        .add_worksheet()
        .set_name("Employees")
        .map_err(xlsx_error)?;
    for (col, (title, width)) in (0u16..).zip(COLUMNS) {
        sheet
            .write_string_with_format(0, col, title, &header)
            .map_err(xlsx_error)?;
        sheet.set_column_width(col, width).map_err(xlsx_error)?;
    }
    sheet.set_freeze_panes(1, 0).map_err(xlsx_error)?;
    for row in 1..=25 {
        sheet.set_row_height(row, 72).map_err(xlsx_error)?;
    }
    let sheet = wb
        .add_worksheet()
        .set_name("Instructions")
        .map_err(xlsx_error)?;
    sheet.set_column_width(0, 105).map_err(xlsx_error)?;
    let title = Format::new().set_bold().set_font_size(14);
    for (row, line) in (0u32..).zip(INSTRUCTIONS) {
        match row {
            0 => sheet.write_string_with_format(row, 0, line, &title),
            _ => sheet.write_string(row, 0, line),
        }
        .map_err(xlsx_error)?;
    }
    wb.save_to_buffer().map_err(xlsx_error)
}

/// A header cell as the old import compared it: lower case, letters and digits only.
pub(crate) fn header_key(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// A cell as text, as exceljs' cell values came out of the old `cellText`.
pub(crate) fn cell_text(d: &Data) -> String {
    match d {
        Data::Empty => String::new(),
        Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_owned(),
        Data::Int(n) => n.to_string(),
        Data::Float(f) => f.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(d) => serial_date(d.as_f64()).unwrap_or_default(),
        Data::Error(e) => e.to_string(),
    }
}

/// The UTC date of an Excel serial date (1900 system).
// ponytail: ignores the 1904 date system; add `is_1904` if a Mac workbook ever turns up.
fn serial_date(serial: f64) -> Option<String> {
    let ms = (serial * 86_400_000.0).round();
    if !ms.is_finite() {
        return None;
    }
    let days = (ms / 86_400_000.0).floor() as i64;
    let base = NaiveDate::from_ymd_opt(1899, 12, 30)?;
    let date = base.checked_add_signed(chrono::Duration::try_days(days)?)?;
    Some(date.format("%Y-%m-%d").to_string())
}

/// `YYYY-MM-DD` or `DD/MM/YYYY` (also `.` or `-`) as `YYYY-MM-DD`, if a real date.
fn text_date(t: &str) -> Option<String> {
    let digits = |s: &str, lo: usize, hi: usize| {
        (lo..=hi).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
    };
    let iso: Vec<&str> = t.split('-').collect();
    let local: Vec<&str> = t.split(['/', '.', '-']).collect();
    let (y, m, d) = match (&iso[..], &local[..]) {
        ([y, m, d], _) if digits(y, 4, 4) && digits(m, 1, 2) && digits(d, 1, 2) => (y, m, d),
        (_, [d, m, y]) if digits(d, 1, 2) && digits(m, 1, 2) && digits(y, 4, 4) => (y, m, d),
        _ => return None,
    };
    let year: i32 = y.parse().ok()?;
    // JavaScript's Date.UTC reads years 0-99 as 1900-1999, so the old check refused them.
    if year < 100 {
        return None;
    }
    let date = NaiveDate::from_ymd_opt(year, m.parse().ok()?, d.parse().ok()?)?;
    Some(date.format("%Y-%m-%d").to_string())
}

/// The old `cellDate`: a date cell, an Excel serial number, or a date written as text.
fn cell_date(d: &Data) -> Option<String> {
    match d {
        Data::DateTime(x) => serial_date(x.as_f64()),
        Data::Float(f) => serial_date(*f),
        Data::Int(n) => serial_date(*n as f64),
        other => text_date(&cell_text(other)),
    }
}

/// The old import's email pattern, `^[^\s@]+@[^\s@]+\.[^\s@]{2,}$`.
fn import_email_ok(email: &str) -> bool {
    let Some((user, domain)) = email.split_once('@') else {
        return false;
    };
    let plain = |s: &str| !s.is_empty() && !s.contains(|c: char| c.is_whitespace() || c == '@');
    if !plain(user) || !plain(domain) {
        return false;
    }
    // The first dot past the domain's first character leaves the longest ending.
    let mut chars = domain.char_indices().skip(1);
    chars
        .find(|&(_, c)| c == '.')
        .is_some_and(|(i, _)| domain[i + 1..].chars().count() >= 2)
}

/// A positive whole number, as `Number(text)` read it.
fn agency_id(text: &str) -> Option<i64> {
    let n: f64 = text.parse().ok()?;
    (n.is_finite() && n.fract() == 0.0 && n > 0.0 && n <= i64::MAX as f64).then_some(n as i64)
}

/// Largest workbook XML part read for the image anchors. A sheet's drawing is a few KB.
const PART_MAX_BYTES: u64 = 16 * 1024 * 1024;

/// At most `max + 1` bytes of a package entry, so a compressed bomb never inflates past that.
fn entry(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str, max: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    zip.by_name(name)
        .ok()?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// A workbook part's text, if it is there and not over [`PART_MAX_BYTES`].
fn part(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let bytes = entry(zip, name, PART_MAX_BYTES)?;
    if bytes.len() as u64 > PART_MAX_BYTES {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// The value of `name="..."` in the attributes `tag`.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let (at, _) = tag
        .match_indices(&key)
        .find(|&(i, _)| i == 0 || tag.as_bytes()[i - 1].is_ascii_whitespace())?;
    let start = at + key.len();
    let len = tag[start..].find('"')?;
    Some(&tag[start..start + len])
}

/// The number inside `<tag>...</tag>` in `xml`.
fn number_in(xml: &str, tag: &str) -> Option<u32> {
    let start = xml.find(&format!("<{tag}>"))? + tag.len() + 2;
    let len = xml[start..].find('<')?;
    xml[start..start + len].trim().parse().ok()
}

/// `target` of a relationship from a part in `dir`, as a path inside the package.
fn resolve(dir: &str, target: &str) -> String {
    if let Some(abs) = target.strip_prefix('/') {
        return abs.to_owned();
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            ".." => {
                parts.pop();
            }
            "" | "." => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// The relationships of the part at `path`: (id, type, resolved target).
fn rels(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, path: &str) -> Vec<(String, String, String)> {
    let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
    let Some(xml) = part(zip, &format!("{dir}/_rels/{file}.rels")) else {
        return Vec::new();
    };
    xml.split("<Relationship ")
        .skip(1)
        .filter_map(|tag| {
            let tag = &tag[..tag.find('>')?];
            Some((
                attr(tag, "Id")?.to_owned(),
                attr(tag, "Type")?.to_owned(),
                resolve(dir, attr(tag, "Target")?),
            ))
        })
        .collect()
}

/// An image anchored on the first sheet: its top-left cell (0-based) and its file.
struct Picture {
    row: u32,
    col: u32,
    extension: String,
    bytes: Vec<u8>,
}

/// The images anchored on the workbook's first sheet, in drawing order.
// ponytail: reads the parts as text with the `xdr:`/`a:` prefixes Excel, LibreOffice and
// exceljs all write; switch to quick-xml if a workbook with other prefixes turns up.
fn first_sheet_pictures(bytes: &[u8]) -> Vec<Picture> {
    let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(bytes)) else {
        return Vec::new();
    };
    let sheet_path = (|| {
        let wb = part(&mut zip, "xl/workbook.xml")?;
        let first = wb.split("<sheet ").nth(1)?;
        let id = attr(&first[..first.find('>')?], "r:id")?.to_owned();
        rels(&mut zip, "xl/workbook.xml")
            .into_iter()
            .find(|(rid, ..)| *rid == id)
            .map(|(.., target)| target)
    })();
    let Some(sheet_path) = sheet_path else {
        return Vec::new();
    };
    let mut pictures = Vec::new();
    let drawings: Vec<String> = rels(&mut zip, &sheet_path)
        .into_iter()
        .filter(|(_, kind, _)| kind.ends_with("/drawing"))
        .map(|(.., target)| target)
        .collect();
    for drawing in drawings {
        let Some(xml) = part(&mut zip, &drawing) else {
            continue;
        };
        let media = rels(&mut zip, &drawing);
        for anchor in xml.split("CellAnchor").skip(1).step_by(2) {
            let place = anchor.split_once("<xdr:from>").and_then(|(_, from)| {
                Some((number_in(from, "xdr:row")?, number_in(from, "xdr:col")?))
            });
            let embed = anchor
                .split_once("<a:blip ")
                .and_then(|(_, blip)| attr(blip, "r:embed").map(str::to_owned));
            let (Some((row, col)), Some(embed)) = (place, embed) else {
                continue;
            };
            let Some((.., target)) = media.iter().find(|(id, ..)| *id == embed) else {
                continue;
            };
            // One byte past the limit is enough to refuse it as too big.
            let bytes = entry(&mut zip, target, PHOTO_MAX_BYTES as u64).unwrap_or_default();
            pictures.push(Picture {
                row,
                col,
                extension: target
                    .rsplit_once('.')
                    .map_or("", |(_, e)| e)
                    .to_lowercase(),
                bytes,
            });
        }
    }
    pictures
}

/// The photo column's inserted images by sheet row: a data URL, or the row's error.
fn inserted_photos(
    bytes: &[u8],
    photo_col: u32,
) -> HashMap<u32, std::result::Result<String, String>> {
    let mut photos: HashMap<u32, std::result::Result<String, String>> = HashMap::new();
    for p in first_sheet_pictures(bytes) {
        if p.col != photo_col {
            continue;
        }
        let row = p.row + 1;
        let not_image = "Inserted profile photos must be JPEG or PNG images.";
        let kind = match p.extension.as_str() {
            "jpeg" => "image/jpeg",
            "png" => "image/png",
            _ => {
                photos.insert(row, Err(not_image.into()));
                continue;
            }
        };
        // The file must be what its name says, so the stored data URL never lies.
        let signed = match kind {
            "image/jpeg" => p.bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
            _ => p.bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        };
        let error = if p.bytes.is_empty() {
            "Could not read the inserted profile image."
        } else if p.bytes.len() >= PHOTO_MAX_BYTES {
            "Inserted profile image must be smaller than 100 KB."
        } else if !signed {
            not_image
        } else if matches!(photos.get(&row), Some(Ok(_))) {
            "Insert only one profile image per employee."
        } else {
            photos.insert(
                row,
                Ok(format!("data:{kind};base64,{}", BASE64.encode(&p.bytes))),
            );
            continue;
        };
        photos.insert(row, Err(error.into()));
    }
    photos
}

/// A workbook row read and checked, before it meets the database.
struct Parsed {
    row: u32,
    input: EmployeeInput,
    error: Option<String>,
}

/// The first sheet's non-blank rows, each with its first failing check, in the old order.
fn parse(bytes: &[u8]) -> Result<Vec<Parsed>> {
    let mut wb = open_xlsx(bytes)?;
    let no_sheet = "The workbook does not contain an Employees sheet with a header row.";
    let Some(first) = wb.sheet_names().into_iter().next() else {
        return refused(no_sheet);
    };
    let Some(range) = bounded_range(
        &mut wb,
        &first,
        "The worksheet is too large to import (5,000 rows by 64 columns at most).",
    )?
    else {
        return refused("Could not read this Excel file. Please upload a valid .xlsx workbook.");
    };
    let Some((_, last_col)) = range.end() else {
        return refused(no_sheet);
    };
    let last_row = range.end().map_or(0, |(r, _)| r);
    let cell = |row: u32, col: u32| range.get_value((row, col)).unwrap_or(&Data::Empty);

    // A later column with the same header wins, as in the old Map.
    let headers: HashMap<String, u32> = (0..=last_col)
        .map(|c| (header_key(&cell_text(cell(0, c))), c))
        .collect();
    let columns: HashMap<&str, u32> = ALIASES
        .iter()
        .filter_map(|(field, names)| Some((*field, names.iter().find_map(|n| headers.get(*n))?)))
        .map(|(f, c)| (f, *c))
        .collect();
    let mut required = vec!["full_name", "email", "phone", "date_of_joining"];
    if !columns.contains_key("agency_name") && !columns.contains_key("agency_id") {
        required.push("agency_name");
    }
    let missing: Vec<String> = required
        .iter()
        .filter(|f| !columns.contains_key(**f))
        .map(|f| f.replace('_', " "))
        .collect();
    if !missing.is_empty() {
        return refused(format!(
            "Missing required columns: {}. Download the template for the expected format.",
            missing.join(", ")
        ));
    }

    let photos = columns
        .get("profile_photo")
        .map(|&c| inserted_photos(bytes, c))
        .unwrap_or_default();
    let mut seen_emails = std::collections::HashSet::new();
    let mut rows = Vec::new();
    for r in 1..=last_row {
        let read = |field: &str| columns.get(field).map_or(&Data::Empty, |&c| cell(r, c));
        let text = |field: &str| cell_text(read(field));
        let row = r + 1;
        let (embedded, embedded_error) = match photos.get(&row) {
            Some(Ok(url)) => (Some(url.clone()), None),
            Some(Err(e)) => (None, Some(e.clone())),
            None => (None, None),
        };
        let photo_text = text("profile_photo");
        let date = cell_date(read("date_of_joining"));
        let input = EmployeeInput {
            full_name: text("full_name"),
            email: text("email").to_lowercase(),
            phone: text("phone").split_whitespace().collect(),
            agency_id: agency_id(&text("agency_id")),
            agency_name: text("agency_name"),
            agency_number: text("agency_number"),
            date_of_joining: date.clone().unwrap_or_else(|| text("date_of_joining")),
            profile_photo: if photo_text.is_empty() {
                embedded.clone().unwrap_or_default()
            } else {
                photo_text.clone()
            },
            employee_code: text("employee_code"),
            department: text("department"),
            designation: text("designation"),
            project_code: text("project_code"),
        };
        let id_text = text("agency_id");
        let blank = [
            &input.full_name,
            &input.email,
            &input.phone,
            &input.agency_name,
            &id_text,
            &input.date_of_joining,
            &input.profile_photo,
            &input.employee_code,
            &input.department,
            &input.designation,
            &input.project_code,
        ]
        .iter()
        .all(|s| s.is_empty())
            && embedded_error.is_none();
        if blank {
            continue;
        }
        let error = if let Some(e) = embedded_error {
            Some(e)
        } else if !photo_text.is_empty() && embedded.is_some() {
            Some("Use either a Profile Photo URL or an inserted image, not both.".into())
        } else if input.full_name.is_empty() {
            Some("Full Name is required.".into())
        } else if !import_email_ok(&input.email) {
            Some("Enter a valid email address.".into())
        } else if seen_emails.contains(&input.email) {
            Some("This email appears more than once in the workbook.".into())
        } else if input.phone.len() != 10 || !input.phone.bytes().all(|b| b.is_ascii_digit()) {
            Some("Phone must contain exactly 10 digits.".into())
        } else if input.agency_name.is_empty() && id_text.is_empty() {
            Some("Agency Name is required.".into())
        } else if date.is_none() {
            Some("Date of Joining is invalid or missing.".into())
        } else if !id_text.is_empty() && input.agency_id.is_none() {
            Some("Agency ID must be a positive whole number.".into())
        } else if let Some((_, message)) = input.detail_too_long() {
            Some(format!("{message}."))
        } else {
            seen_emails.insert(input.email.clone());
            None
        };
        rows.push(Parsed { row, input, error });
    }
    Ok(rows)
}

impl Db {
    /// What [`Db::import_employees`] would do with this workbook, without saving anything.
    pub fn preview_employee_import(&self, xlsx: &[u8]) -> Result<ImportReport> {
        self.run_employee_import(xlsx, false)
    }

    /// Imports the workbook's employees (and any new agencies) in one transaction. Rows with
    /// an error are skipped and listed, the rest are imported, as the old importer did.
    /// Refuses the whole file only when it is unreadable or lacks a required column.
    pub fn import_employees(&self, xlsx: &[u8]) -> Result<ImportReport> {
        self.run_employee_import(xlsx, true)
    }

    fn run_employee_import(&self, xlsx: &[u8], commit: bool) -> Result<ImportReport> {
        let parsed = parse(xlsx)?;
        let tx = self.conn().unchecked_transaction()?;
        let mut report = ImportReport::default();
        for p in parsed {
            let outcome = match p.error {
                Some(e) => Err(e),
                None => {
                    // Hashing is the slow part, and a preview is thrown away.
                    let hash = if commit {
                        password_hash(&p.input.phone)?
                    } else {
                        String::new()
                    };
                    self.conn().execute_batch("SAVEPOINT import_row")?;
                    match self.insert_employee(&p.input, &hash) {
                        Ok(created) => {
                            self.conn().execute_batch("RELEASE import_row")?;
                            Ok(created.username)
                        }
                        Err(Error::Refused(e)) => {
                            self.conn()
                                .execute_batch("ROLLBACK TO import_row; RELEASE import_row")?;
                            Err(e)
                        }
                        Err(e) => return Err(e),
                    }
                }
            };
            report.rows.push(ImportRow {
                row: p.row,
                input: p.input,
                outcome,
            });
        }
        if commit {
            tx.commit()?;
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(text_date("2026-10-17").as_deref(), Some("2026-10-17"));
        assert_eq!(text_date("2026-1-5").as_deref(), Some("2026-01-05"));
        assert_eq!(text_date("17/10/2026").as_deref(), Some("2026-10-17"));
        assert_eq!(text_date("7.1.2026").as_deref(), Some("2026-01-07"));
        assert_eq!(text_date("17-10-2026").as_deref(), Some("2026-10-17"));
        for bad in ["31/02/2026", "2026/10/17", "10/17", "0050-01-01", "abc", ""] {
            assert_eq!(text_date(bad), None, "{bad}");
        }
        assert_eq!(serial_date(46312.0).as_deref(), Some("2026-10-17"));
        assert_eq!(serial_date(46312.75).as_deref(), Some("2026-10-17"));
    }

    #[test]
    fn emails() {
        for ok in ["a@b.co", "x@b.cc.d", "soham.bolla@example.com"] {
            assert!(import_email_ok(ok), "{ok}");
        }
        for bad in ["a@b.c", "a@.co", "@b.co", "a b@c.co", "a@b@c.co", "a@bco"] {
            assert!(!import_email_ok(bad), "{bad}");
        }
    }

    #[test]
    fn agency_ids() {
        assert_eq!(agency_id("3"), Some(3));
        assert_eq!(agency_id("3.0"), Some(3));
        for bad in ["0", "-1", "1.5", "x", "inf"] {
            assert_eq!(agency_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn package_reads_stop_past_their_cap() {
        use std::io::Write;
        let mut out = Cursor::new(Vec::new());
        let mut w = zip::ZipWriter::new(&mut out);
        w.start_file(
            "xl/media/bomb.png",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        w.write_all(&vec![0u8; 4 * PHOTO_MAX_BYTES]).unwrap();
        w.finish().unwrap();
        let bytes = out.into_inner();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap();
        let read = entry(&mut zip, "xl/media/bomb.png", PHOTO_MAX_BYTES as u64).unwrap();
        assert_eq!(read.len(), PHOTO_MAX_BYTES + 1);
    }

    #[test]
    fn headers_and_paths() {
        assert_eq!(
            header_key(" Profile Photo URL or Inserted Image (Optional) "),
            "profilephotourlorinsertedimageoptional"
        );
        assert_eq!(
            resolve("xl/worksheets", "../drawings/d1.xml"),
            "xl/drawings/d1.xml"
        );
        assert_eq!(resolve("xl", "/xl/worksheets/s.xml"), "xl/worksheets/s.xml");
        assert_eq!(resolve("xl", "worksheets/s.xml"), "xl/worksheets/s.xml");
    }
}
