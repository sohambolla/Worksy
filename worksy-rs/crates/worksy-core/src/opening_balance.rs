//! The opening-balance template, preview and import, with the old rules and messages of
//! `createOpeningBalanceImportTemplate`, `previewOpeningBalanceImport` and
//! `importOpeningBalances` (`backend/src/leave/leave.service.ts`).
//!
//! Each employee's balance from the old system, as of a date, becomes one `OPENING_BALANCE`
//! entry in the paid-leave ledger: the difference between that balance and the ledger then.
//! Accruals, lapses and carry-forwards up to that date are part of it, so the policy writes
//! none for the time before it (see `ensure_policy_accruals`).

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use calamine::{Data, Reader, Xlsx};
use rust_xlsxwriter::{Color, Format};

use crate::db::{Db, Error, Result};
use crate::employee_import::{cell_text, header_key, xlsx_error};
use crate::leave::round_days;
use crate::models::{Date, Employee, LeaveTransactionType as T, LedgerKind};

/// Most balance rows one workbook or import may hold.
pub const OPENING_MAX_ROWS: usize = 5000;
const MAX_BALANCE: f64 = 10_000.0;

const INSTRUCTIONS: [&str; 10] = [
    "Existing leave balance import",
    "Fill Leave Balance (Days) with each employee’s remaining balance from the old system.",
    "Keep each Full Name exactly as shown so Worksy can match it to the employee record.",
    "Delete rows for employees that are not part of this migration.",
    "Names must uniquely match an active employee. Unmatched or duplicate names will be flagged in the preview.",
    "Select the date those balances are accurate as of in Worksy before previewing the workbook.",
    "The import is one-time per employee. It reconciles Worksy’s existing ledger to the supplied balance.",
    "Leave already included in the imported balance will not be accrued again for months through the selected date.",
    "Balances must be zero or positive and may have up to two decimal places.",
    "Preview and correct every error before confirming the import.",
];

const NAME_COLUMNS: [&str; 3] = ["Full Name", "Employee Name", "Name"];
const BALANCE_COLUMNS: [&str; 8] = [
    "Leave Balance (Days)",
    "Leave Balance Count",
    "Current Balance (Days)",
    "Current Balance",
    "Opening Balance",
    "Available Balance",
    "Balance",
    "Leaves Balance",
];

/// One non-blank workbook row of a preview.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OpeningRow {
    /// The sheet's row number (the header is row 1).
    pub row: u32,
    /// The matched employee's name, else the name as written.
    pub employee_name: Option<String>,
    pub employee_id: Option<i64>,
    pub agency_name: Option<String>,
    pub opening_balance: Option<f64>,
    /// The ledger on the as-of date, and what the import adds to reach the opening balance.
    pub current_ledger_balance: Option<f64>,
    pub adjustment: Option<f64>,
    pub error: Option<String>,
}

impl OpeningRow {
    /// The row can be imported.
    pub fn valid(&self) -> bool {
        self.error.is_none() && self.employee_id.is_some() && self.opening_balance.is_some()
    }
}

/// What an opening-balance workbook would import, as of `as_of`. Nothing is written.
#[derive(Debug, Clone, PartialEq)]
pub struct OpeningPreview {
    pub as_of: Date,
    pub rows: Vec<OpeningRow>,
}

impl OpeningPreview {
    pub fn valid_rows(&self) -> usize {
        self.rows.iter().filter(|r| r.valid()).count()
    }

    pub fn error_count(&self) -> usize {
        self.rows.iter().filter(|r| r.error.is_some()).count()
    }

    /// The valid rows as import input: (employee id, balance).
    pub fn inputs(&self) -> Vec<(i64, f64)> {
        self.rows
            .iter()
            .filter(|r| r.valid())
            .filter_map(|r| Some((r.employee_id?, r.opening_balance?)))
            .collect()
    }
}

/// One employee's imported balance.
#[derive(Debug, Clone, PartialEq)]
pub struct OpeningImported {
    pub employee_id: i64,
    pub employee_name: String,
    pub opening_balance: f64,
    pub adjustment: f64,
}

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

/// The old `validateOpeningBalanceDate`, against `today`.
fn as_of_date(text: &str, today: Date) -> Result<Date> {
    let b = text.as_bytes();
    let pattern = b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        });
    if !pattern {
        return refused("Choose a valid balance date in YYYY-MM-DD format.");
    }
    let Ok(date) = text.parse::<Date>() else {
        return refused("Choose a valid balance date.");
    };
    if date > today {
        return refused("The balance as-of date cannot be in the future.");
    }
    Ok(date)
}

/// The old `parseBalance`: a number, or text that reads as one once commas are dropped.
fn parse_balance(d: &Data) -> Option<f64> {
    let n = match d {
        Data::Int(n) => *n as f64,
        Data::Float(f) => *f,
        Data::String(s) => {
            let s = s.replace(',', "");
            let s = s.trim();
            if s.is_empty() {
                return None;
            }
            s.parse().ok()?
        }
        _ => return None,
    };
    n.is_finite().then_some(n)
}

fn two_places(v: f64) -> bool {
    (v * 100.0 - (v * 100.0).round()).abs() <= 0.0001
}

fn balance_ok(v: f64) -> bool {
    (0.0..=MAX_BALANCE).contains(&v) && two_places(v)
}

fn normal_name(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl Db {
    /// The opening-balance template: a Balances sheet listing every active employee by name,
    /// and the Instructions sheet.
    pub fn opening_balance_template(&self) -> Result<Vec<u8>> {
        let mut wb = crate::employee_import::template_workbook();
        let header = Format::new()
            .set_bold()
            .set_font_color(Color::White)
            .set_background_color(Color::RGB(0x5145CD));
        let sheet = wb
            .add_worksheet()
            .set_name("Balances")
            .map_err(xlsx_error)?;
        for (col, title, width) in [(0, "Full Name", 32), (1, "Leave Balance (Days)", 24)] {
            sheet
                .write_string_with_format(0, col, title, &header)
                .map_err(xlsx_error)?;
            sheet.set_column_width(col, width).map_err(xlsx_error)?;
        }
        sheet.set_freeze_panes(1, 0).map_err(xlsx_error)?;
        for (row, e) in (1u32..).zip(self.employees("", None)?) {
            sheet
                .write_string(row, 0, &e.employee.full_name)
                .map_err(xlsx_error)?;
        }
        let sheet = wb
            .add_worksheet()
            .set_name("Instructions")
            .map_err(xlsx_error)?;
        sheet.set_column_width(0, 115).map_err(xlsx_error)?;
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

    /// The PL ledger on `as_of`, as the old import read it: that calendar year's entries up
    /// to and including the day.
    fn ledger_on(&self, employee_id: i64, as_of: Date) -> Result<f64> {
        let sum: f64 = self.conn().query_row(
            "SELECT coalesce(sum(amount), 0) FROM leave_transactions WHERE employee_id = ?1 \
             AND ledger_kind = 'PL' AND year = ?2 AND date <= ?3",
            rusqlite::params![employee_id, as_of.year(), as_of],
            |r| r.get(0),
        )?;
        Ok(round_days(sum))
    }

    fn has_opening_balance(&self, employee_id: i64) -> Result<bool> {
        Ok(self.conn().query_row(
            "SELECT count(*) FROM leave_transactions WHERE employee_id = ?1 \
             AND type = 'OPENING_BALANCE' AND ledger_kind = 'PL'",
            [employee_id],
            |r| r.get::<_, i64>(0),
        )? > 0)
    }

    /// Reads the workbook's Balances sheet (else its first) and checks each row against the
    /// active employees, as of `as_of` (`YYYY-MM-DD`, not in the future). Writes nothing.
    pub fn preview_opening_balances(&self, xlsx: &[u8], as_of: &str) -> Result<OpeningPreview> {
        let as_of = as_of_date(as_of, self.today())?;
        let Ok(mut wb) = Xlsx::new(Cursor::new(xlsx)) else {
            return refused(
                "Could not read this Excel file. Please upload a valid .xlsx workbook.",
            );
        };
        let no_sheet = "The workbook needs a Balances sheet with a header row.";
        let range = match wb.worksheet_range("Balances") {
            Ok(r) => Some(r),
            Err(_) => wb.worksheet_range_at(0).and_then(|r| r.ok()),
        };
        let Some((range, (last_row, last_col))) = range.and_then(|r| {
            let end = r.end()?;
            Some((r, end))
        }) else {
            return refused(no_sheet);
        };
        if last_row as usize > OPENING_MAX_ROWS {
            return refused("The balance workbook can contain at most 5,000 employee rows.");
        }
        let cell = |row: u32, col: u32| range.get_value((row, col)).unwrap_or(&Data::Empty);
        // A later column with the same header wins, as in the old Map.
        let headers: HashMap<String, u32> = (0..=last_col)
            .map(|c| (header_key(&cell_text(cell(0, c))), c))
            .collect();
        let find = |aliases: &[&str]| aliases.iter().find_map(|a| headers.get(&header_key(a)));
        let Some(&balance_col) = find(&BALANCE_COLUMNS) else {
            return refused(
                "Missing the Leave Balance (Days) column. Download the Worksy balance template for the expected format.",
            );
        };
        let Some(&name_col) = find(&NAME_COLUMNS) else {
            return refused(
                "Missing the Full Name column. Worksy matches each balance to an employee by full name.",
            );
        };

        let employees = self.employees("", None)?;
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        for r in 1..=last_row {
            if (0..=last_col).all(|c| cell_text(cell(r, c)).is_empty()) {
                continue;
            }
            let name = cell_text(cell(r, name_col));
            let balance = parse_balance(cell(r, balance_col));
            let mut p = OpeningRow {
                row: r + 1,
                employee_name: (!name.is_empty()).then(|| name.clone()),
                ..OpeningRow::default()
            };
            if name.is_empty() {
                p.error = Some("Full Name is required.".into());
                rows.push(p);
                continue;
            }
            let wanted = normal_name(&name);
            let matches: Vec<_> = employees
                .iter()
                .filter(|e| normal_name(&e.employee.full_name) == wanted)
                .collect();
            let e = match matches[..] {
                [] => {
                    p.error = Some("No active employee matches this full name. Check the spelling against the Worksy employee record.".into());
                    rows.push(p);
                    continue;
                }
                [e] => e,
                _ => {
                    p.error = Some("This full name matches multiple active employees. Name-only mapping is ambiguous; resolve the duplicate names before importing.".into());
                    rows.push(p);
                    continue;
                }
            };
            p.employee_id = Some(e.employee.id);
            p.employee_name = Some(e.employee.full_name.clone());
            p.agency_name = Some(e.agency_name.clone());
            if !seen.insert(e.employee.id) {
                p.error = Some("This employee appears more than once in the workbook.".into());
            }
            match balance.filter(|&b| balance_ok(b)) {
                Some(b) => p.opening_balance = Some(round_days(b)),
                None => p.error = Some(
                    "Leave Balance must be from 0 to 10,000 days with up to two decimal places."
                        .into(),
                ),
            }
            if p.error.is_none() {
                if self.has_opening_balance(e.employee.id)? {
                    p.error = Some(
                        "A balance migration has already been applied to this employee.".into(),
                    );
                } else {
                    let ledger = self.ledger_on(e.employee.id, as_of)?;
                    p.current_ledger_balance = Some(ledger);
                    p.adjustment = p.opening_balance.map(|b| round_days(b - ledger));
                }
            }
            rows.push(p);
        }
        if rows.is_empty() {
            return refused("The workbook does not contain any employee balance rows.");
        }
        Ok(OpeningPreview { as_of, rows })
    }

    /// Writes each `(employee id, balance)` as an `OPENING_BALANCE` entry dated `as_of`, all
    /// or nothing, then re-reconciles each employee's paid leave after that date.
    pub fn import_opening_balances(
        &self,
        as_of: &str,
        inputs: &[(i64, f64)],
        by: &str,
    ) -> Result<Vec<OpeningImported>> {
        let as_of = as_of_date(as_of, self.today())?;
        if inputs.is_empty() || inputs.len() > OPENING_MAX_ROWS {
            return refused("Provide between 1 and 5,000 employee balances to import.");
        }
        let tx = self.conn().unchecked_transaction()?;
        let mut seen = HashSet::new();
        let mut employees = Vec::new();
        for &(id, balance) in inputs {
            if id <= 0 || !seen.insert(id) {
                return refused(
                    "Each employee must have a unique, valid Employee ID. Preview the workbook again before importing.",
                );
            }
            if !balance.is_finite() || !balance_ok(balance) {
                return refused(format!(
                    "Employee #{id} has an invalid balance. Use 0 to 10,000 days with up to two decimal places."
                ));
            }
            let Some(e) = self
                .select::<Employee>("id = ?1 AND active = 1", [id])?
                .pop()
            else {
                return refused(format!("Employee #{id} is no longer active."));
            };
            if self.has_opening_balance(id)? {
                return refused(format!(
                    "A balance migration has already been applied to {}.",
                    e.full_name
                ));
            }
            employees.push(e);
        }
        let mut imported = Vec::new();
        for (e, &(_, balance)) in employees.iter().zip(inputs) {
            let opening = round_days(balance);
            let adjustment = round_days(opening - self.ledger_on(e.id, as_of)?);
            let sign = if adjustment >= 0.0 { "+" } else { "" };
            self.add_ledger(
                LedgerKind::PaidLeave,
                e.id,
                None,
                T::OpeningBalance,
                adjustment,
                as_of,
                as_of.year(),
                format!(
                    "Imported current balance snapshot of {opening:.2} days as of {as_of}; \
                     ledger reconciliation {sign}{adjustment:.2} days"
                ),
                by,
            )?;
            self.reconcile_later(e, as_of, by)?;
            imported.push(OpeningImported {
                employee_id: e.id,
                employee_name: e.full_name.clone(),
                opening_balance: opening,
                adjustment,
            });
        }
        tx.commit()?;
        Ok(imported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_of_dates() {
        let today: Date = "2026-12-02".parse().unwrap();
        assert!(as_of_date("2026-12-02", today).is_ok());
        let msg = |t| as_of_date(t, today).unwrap_err().to_string();
        assert_eq!(
            msg("2026-1-02"),
            "Choose a valid balance date in YYYY-MM-DD format."
        );
        assert_eq!(msg("2026-02-30"), "Choose a valid balance date.");
        assert_eq!(
            msg("2026-12-03"),
            "The balance as-of date cannot be in the future."
        );
    }

    #[test]
    fn balances() {
        let s = |t: &str| parse_balance(&Data::String(t.into()));
        assert_eq!(s(" 1,234.5 "), Some(1234.5));
        assert_eq!(s(""), None);
        assert_eq!(s("x"), None);
        assert_eq!(s("NaN"), None);
        assert_eq!(parse_balance(&Data::Bool(true)), None);
        assert!(balance_ok(4.25) && balance_ok(0.0) && balance_ok(10_000.0));
        assert!(!balance_ok(-0.5) && !balance_ok(1.005) && !balance_ok(10_000.01));
    }
}
