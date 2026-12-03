//! The comp-off ledger (#14): per-employee credits and adjustments entered by hand, each with
//! a date and note, and the balance that comp-off and HDCO days draw on. The days themselves
//! reconcile in `leave.rs`, through the same path as paid leave.

use rusqlite::params;

use crate::db::{Db, Error, Result};
use crate::leave::round_days;
use crate::models::{
    AttendanceRecord, Date, Employee, LeaveTransaction, LeaveTransactionType as T, LedgerKind,
};

/// An active employee's comp-off balance, for the comp-off list.
#[derive(Debug, Clone, PartialEq)]
pub struct CompOffBalance {
    pub employee_id: i64,
    pub name: String,
    pub agency_name: String,
    pub balance: f64,
}

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

impl Db {
    /// `employee_id`'s comp-off balance on `date`: every comp-off entry dated on or before it.
    pub fn comp_off_balance(&self, employee_id: i64, date: Date) -> Result<f64> {
        let sum: f64 = self.conn().query_row(
            "SELECT coalesce(sum(amount), 0) FROM leave_transactions \
             WHERE employee_id = ?1 AND ledger_kind = 'COMP_OFF' AND date <= ?2",
            params![employee_id, date],
            |r| r.get(0),
        )?;
        Ok(round_days(sum))
    }

    /// Every active employee's comp-off balance on `date`, by name.
    pub fn comp_off_balances(&self, date: Date) -> Result<Vec<CompOffBalance>> {
        let mut stmt = self.conn().prepare_cached(
            "SELECT e.id, e.full_name, coalesce(a.name, ''), coalesce(( \
               SELECT sum(t.amount) FROM leave_transactions t WHERE t.employee_id = e.id \
               AND t.ledger_kind = 'COMP_OFF' AND t.date <= ?1), 0) \
             FROM employees e LEFT JOIN agencies a ON a.id = e.agency_id \
             WHERE e.active = 1 ORDER BY e.full_name, e.id",
        )?;
        let rows = stmt
            .query_map([date], |r| {
                Ok(CompOffBalance {
                    employee_id: r.get(0)?,
                    name: r.get(1)?,
                    agency_name: r.get(2)?,
                    balance: round_days(r.get(3)?),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }

    /// `employee_id`'s comp-off history: credits, adjustments and the days taken, oldest first.
    pub fn comp_off_history(&self, employee_id: i64) -> Result<Vec<LeaveTransaction>> {
        let mut rows: Vec<LeaveTransaction> = self.select(
            "employee_id = ?1 AND ledger_kind = 'COMP_OFF'",
            [employee_id],
        )?;
        rows.sort_by_key(|t| (t.date, t.id));
        Ok(rows)
    }

    /// Credits `days` (> 0) of comp off earned on `date`, e.g. for working a weekly off.
    pub fn credit_comp_off(
        &self,
        employee_id: i64,
        date: Date,
        days: f64,
        note: &str,
        by: &str,
    ) -> Result<LeaveTransaction> {
        if days <= 0.0 {
            return refused("Credit at least some comp off: days must be more than 0");
        }
        self.add_comp_off(T::Credit, employee_id, date, days, note, by)
    }

    /// Corrects the comp-off balance by `days` (+ or −) on `date`. Refused if it would leave
    /// the balance below zero.
    pub fn adjust_comp_off(
        &self,
        employee_id: i64,
        date: Date,
        days: f64,
        note: &str,
        by: &str,
    ) -> Result<LeaveTransaction> {
        if days == 0.0 {
            return refused("An adjustment can't be 0 days");
        }
        self.add_comp_off(T::Adjustment, employee_id, date, days, note, by)
    }

    /// Writes the entry and re-reconciles the employee's comp-off days from `date` on, in one
    /// transaction: a credit can cover a day that was loss of pay, a cut can uncover one.
    fn add_comp_off(
        &self,
        kind: T,
        employee_id: i64,
        date: Date,
        days: f64,
        note: &str,
        by: &str,
    ) -> Result<LeaveTransaction> {
        let days = round_days(days);
        if !days.is_finite() || days.abs() > 366.0 || days == 0.0 {
            return refused("Days must be a number between -366 and 366, and not 0");
        }
        let note = note.trim();
        if note.is_empty() {
            return refused("Add a note saying why");
        }
        let Some(employee) = self.select::<Employee>("id = ?1", [employee_id])?.pop() else {
            return refused("Employee not found");
        };
        if date < employee.date_of_joining {
            return refused(format!(
                "{} joined on {}: comp off can't be dated before that",
                employee.full_name, employee.date_of_joining
            ));
        }
        let tx = self.conn().unchecked_transaction()?;
        tx.execute(
            "INSERT INTO leave_transactions (employee_id, type, amount, date, year, remarks, \
             created_by, ledger_kind) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                employee_id,
                kind,
                days,
                date,
                date.year(),
                note,
                by,
                LedgerKind::CompOff
            ],
        )?;
        let id = tx.last_insert_rowid();
        let mut days_taken = self.select::<AttendanceRecord>(
            "employee_id = ?1 AND date >= ?2 AND status IN ('COMP_OFF', 'HALF_DAY_CO')",
            params![employee_id, date],
        )?;
        days_taken.sort_by_key(|r| r.date);
        for r in days_taken {
            let lop = self.reconcile_leave(&employee, &r, Some(r.status), by)?;
            if lop != r.loss_of_pay {
                tx.execute(
                    "UPDATE attendance_records SET loss_of_pay = ?1 WHERE id = ?2",
                    params![lop, r.id],
                )?;
            }
        }
        let total: f64 = tx.query_row(
            "SELECT coalesce(sum(amount), 0) FROM leave_transactions \
             WHERE employee_id = ?1 AND ledger_kind = 'COMP_OFF'",
            [employee_id],
            |r| r.get(0),
        )?;
        if round_days(total) < 0.0 {
            return refused(format!(
                "That leaves {}'s comp-off balance below 0 ({})",
                employee.full_name,
                round_days(total)
            ));
        }
        let saved = self.select::<LeaveTransaction>("id = ?1", [id])?.remove(0);
        tx.commit()?;
        Ok(saved)
    }
}
