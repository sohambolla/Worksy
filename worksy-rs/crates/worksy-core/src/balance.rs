//! Leave management: balances, the year-end projection, the ledger, and the admin's manual
//! accruals, deductions, adjustments and initialize (`LeaveService` in
//! `backend/src/leave/leave.service.ts`). A manual entry moves the balance that paid leave and
//! HDPL draw on, so each re-runs #12's reconciliation for the days after it, in the same
//! transaction.

use chrono::{Datelike, NaiveDate};
use rusqlite::params;

use crate::db::{Db, Error, Result};
use crate::leave::{Period, carry_forward as policy_carry, month_end, month_start, round_days};
use crate::models::{Date, Employee, LeaveTransaction, LeaveTransactionType as T, LedgerKind};

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

/// One employee's leave in a year: the ledger totals (rows whose `year` is that year) and the
/// policy's projection to the end of the leave year.
#[derive(Debug, Clone, PartialEq)]
pub struct LeaveBalance {
    pub employee_id: i64,
    pub employee_name: String,
    pub agency_name: String,
    pub date_of_joining: Date,
    pub year: i32,
    pub accrued: f64,
    /// Days taken: deductions, as a positive number.
    pub deducted: f64,
    /// Adjustments (refunds and manual ones) and the opening balance.
    pub adjustments: f64,
    pub carry_forward: f64,
    /// Unused leave that lapsed (#24), as a positive number.
    pub lapsed: f64,
    pub available: f64,
    /// 0 without an active policy.
    pub leaves_per_month: f64,
    /// Months the policy accrues this year; `None` without an active policy.
    pub eligible_months: Option<u32>,
    pub projected_year_end: f64,
}

/// A manual entry is a finite number of days, at most a year's worth (as for comp-offs).
fn check_days(amount: f64) -> Result<()> {
    if !amount.is_finite() || amount.abs() > 366.0 {
        return refused("Days must be a number between -366 and 366");
    }
    Ok(())
}

impl Db {
    /// `employee_id`'s leave in `year`. For the current year, the policy's monthly accruals up
    /// to this month are written first, as [`Db::initialize_leaves`] does.
    pub fn leave_balance(&self, employee_id: i64, year: i32) -> Result<LeaveBalance> {
        let e = self.employee(employee_id)?;
        let agency_name = self
            .conn()
            .query_row(
                "SELECT coalesce((SELECT name FROM agencies WHERE id = ?1), '')",
                [e.agency_id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let policy = self.active_policy(e.agency_id)?;
        let today = self.today();
        if year == today.year() {
            match self.initialize_leaves(employee_id, year, "system") {
                Ok(_) => {}
                Err(Error::Refused(_)) if policy.is_none() => {}
                Err(err) => return Err(err),
            }
        }
        // Lapses and carry-forwards due by today, written lazily like accruals (#24).
        self.materialize_policy(&e, today)?;
        let (mut start, end, cutoff, exclude_lapse_on) =
            self.leave_year_window(policy.as_ref(), year);
        if let Some(p) = &policy
            && let Ok(eff_start) = self.effective_cycle_start(&e, p, cutoff)
        {
            start = start.max(eff_start);
        }
        let rows = self.leave_year_transactions(employee_id, start, cutoff, exclude_lapse_on)?;
        let total = |kinds: &[T]| {
            round_days(
                rows.iter()
                    .filter(|t| kinds.contains(&t.kind))
                    .map(|t| t.amount)
                    .sum(),
            )
        };
        let accrued = total(&[T::Accrual]);
        let deducted = -total(&[T::Deduction]) + 0.0;
        let adjustments = total(&[T::Adjustment, T::OpeningBalance]);
        let carry_forward = total(&[T::CarryForward]);
        let lapsed = -total(&[T::Lapse]) + 0.0;
        let available = round_days(carry_forward + accrued - deducted + adjustments - lapsed);
        let (leaves_per_month, eligible_months, projected_year_end) = match &policy {
            None => (0.0, None, available),
            Some(p) => {
                let join = (e.date_of_joining.year(), e.date_of_joining.0.month());
                let first = join.max((start.year(), start.0.month()));
                let end_ym = (end.year(), end.0.month());
                let mut months = 0u32;
                let mut expected_accruals = 0.0;
                let (mut y, mut m) = first;
                while (y, m) <= end_ym {
                    let on = month_start(y, m);
                    if on >= start {
                        months += 1;
                        expected_accruals += self
                            .effective_policy_on(&e, on.max(e.date_of_joining))?
                            .map_or(0.0, |mp| mp.leaves_per_month);
                    }
                    m += 1;
                    if m > 12 {
                        (m, y) = (1, y + 1);
                    }
                }
                // A leave year in the future starts from nothing, the day before it begins.
                let from = if start > today {
                    Date(start.0.pred_opt().expect("after year 1"))
                } else {
                    cutoff
                };
                // A closed year has its lapses in the ledger already.
                let future_lapses = if exclude_lapse_on.is_none() && start <= today {
                    0.0
                } else {
                    self.future_lapses(&e, available, from, end)?
                };
                let projected = round_days(
                    carry_forward + expected_accruals - deducted + adjustments
                        - lapsed
                        - future_lapses,
                );
                (p.leaves_per_month, Some(months), projected)
            }
        };
        Ok(LeaveBalance {
            employee_id,
            employee_name: e.full_name,
            agency_name,
            date_of_joining: e.date_of_joining,
            year,
            accrued,
            deducted,
            adjustments,
            carry_forward,
            lapsed,
            available,
            leaves_per_month,
            eligible_months,
            projected_year_end,
        })
    }

    /// Days that will lapse after `from` up to `end` (the leave year's last day), on the
    /// month and year rules of the policy in force at each month end, starting from `balance`
    /// on `from` and accruing each later month (#24). No further leave is assumed taken.
    fn future_lapses(&self, e: &Employee, balance: f64, from: Date, end: Date) -> Result<f64> {
        let mut bal = balance;
        let mut total = 0.0;
        let (mut y, mut m) = (from.year(), from.0.month());
        while (y, m) <= (end.year(), end.0.month()) {
            let (first, last) = (month_start(y, m), month_end(y, m));
            if first > from {
                bal += self
                    .effective_policy_on(e, first.max(e.date_of_joining))?
                    .map_or(0.0, |p| p.leaves_per_month);
            }
            if last >= from
                && let Some(p) = self.effective_policy_on(e, last)?
                && p.carry_rules_from.is_none_or(|rules| last >= rules)
            {
                let period = if m == p.leave_year_end_month {
                    Period::Year
                } else {
                    Period::Month
                };
                let (_, lapsed) = policy_carry(&p, bal, period);
                bal -= lapsed;
                total += lapsed;
            }
            m += 1;
            if m > 12 {
                (m, y) = (1, y + 1);
            }
        }
        Ok(total)
    }

    /// Every active employee's [`Db::leave_balance`] in `year`, by name, for those whose name,
    /// email or phone contains `query`, in `agency` when given.
    pub fn leave_balances(
        &self,
        year: i32,
        query: &str,
        agency: Option<i64>,
    ) -> Result<Vec<LeaveBalance>> {
        self.employees(query, agency)?
            .iter()
            .map(|l| self.leave_balance(l.employee.id, year))
            .collect()
    }

    fn leave_year_transactions(
        &self,
        employee_id: i64,
        start: Date,
        cutoff: Date,
        exclude_lapse_on: Option<Date>,
    ) -> Result<Vec<LeaveTransaction>> {
        self.select(
            "employee_id = ?1 AND ledger_kind = 'PL' AND date >= ?2 AND date <= ?3 \
             AND (?4 IS NULL OR NOT (type = 'LAPSE' AND date = ?4))",
            params![employee_id, start, cutoff, exclude_lapse_on],
        )
    }

    /// `employee_id`'s ledger rows for `year`'s leave cycle, oldest first.
    pub fn leave_ledger(&self, employee_id: i64, year: i32) -> Result<Vec<LeaveTransaction>> {
        let e = self.employee(employee_id)?;
        let policy = self.active_policy(e.agency_id)?;
        let (mut start, _, cutoff, exclude_lapse_on) =
            self.leave_year_window(policy.as_ref(), year);
        if let Some(p) = &policy
            && let Ok(eff_start) = self.effective_cycle_start(&e, p, cutoff)
        {
            start = start.max(eff_start);
        }
        let mut rows =
            self.leave_year_transactions(employee_id, start, cutoff, exclude_lapse_on)?;
        rows.sort_by_key(|t| (t.date, t.id));
        Ok(rows)
    }

    /// Credits `amount` (> 0) days on `date`.
    pub fn add_accrual(
        &self,
        employee_id: i64,
        amount: f64,
        date: Date,
        reason: &str,
        by: &str,
    ) -> Result<LeaveTransaction> {
        if !amount.is_finite() || amount <= 0.0 {
            return refused("Leave accrual must be greater than zero");
        }
        self.manual_entry(employee_id, T::Accrual, amount, date, reason, by)
    }

    /// Debits `amount` days on `date`, at most what the balance holds then. One deduction per
    /// employee per day.
    pub fn deduct_leave(
        &self,
        employee_id: i64,
        amount: f64,
        date: Date,
        reason: &str,
        by: &str,
    ) -> Result<LeaveTransaction> {
        let taken: i64 = self.conn().query_row(
            "SELECT count(*) FROM leave_transactions \
             WHERE employee_id = ?1 AND type = 'DEDUCTION' AND date = ?2 AND ledger_kind = 'PL'",
            params![employee_id, date],
            |r| r.get(0),
        )?;
        if taken > 0 {
            return refused(format!(
                "Leave already deducted for this employee on {date}"
            ));
        }
        let amount = amount.abs();
        self.check_available(employee_id, date, amount)?;
        self.manual_entry(employee_id, T::Deduction, -amount, date, reason, by)
    }

    /// Adds `amount` days (negative takes them away, at most what the balance holds) on `date`.
    pub fn add_adjustment(
        &self,
        employee_id: i64,
        amount: f64,
        date: Date,
        reason: &str,
        by: &str,
    ) -> Result<LeaveTransaction> {
        check_days(amount)?;
        if amount < 0.0 {
            self.check_available(employee_id, date, -amount)?;
        }
        self.manual_entry(employee_id, T::Adjustment, amount, date, reason, by)
    }

    /// The old `assertAvailableLeave`: the leave year's ledger up to `date` must cover
    /// `amount`, matching `balance_on`.
    fn check_available(&self, employee_id: i64, date: Date, amount: f64) -> Result<()> {
        if !amount.is_finite() || amount <= 0.0 {
            return refused("Leave deduction must be greater than zero");
        }
        let start = self.leave_year_start(employee_id, date)?;
        let available = self.balance_on(employee_id, start, date)?;
        if available - amount < -0.0001 {
            return refused(format!(
                "Insufficient leave balance: {available:.2} available, {amount:.2} required"
            ));
        }
        Ok(())
    }

    /// Writes one manual ledger row and re-reconciles the paid leave and HDPL it affects, in
    /// one transaction.
    fn manual_entry(
        &self,
        employee_id: i64,
        kind: T,
        amount: f64,
        date: Date,
        reason: &str,
        by: &str,
    ) -> Result<LeaveTransaction> {
        check_days(amount)?;
        let reason = reason.trim();
        if reason.is_empty() {
            return refused("Give a reason for the leave entry");
        }
        let e = self.employee(employee_id)?;
        let tx = self.conn().unchecked_transaction()?;
        self.add_ledger(
            LedgerKind::PaidLeave,
            employee_id,
            None,
            kind,
            amount,
            date,
            date.year(),
            reason.to_owned(),
            by,
        )?;
        let id = self.conn().last_insert_rowid();
        self.reconcile_from(&e, date, by)?;
        tx.commit()?;
        Ok(self.select::<LeaveTransaction>("id = ?1", [id])?.remove(0))
    }

    /// Re-reconciles `e`'s paid leave and HDPL on `date` and after.
    pub(crate) fn reconcile_from(&self, e: &Employee, date: Date, by: &str) -> Result<()> {
        let before = Date(date.0.pred_opt().expect("after year 1"));
        self.reconcile_later(e, before, by)
    }

    /// Writes the monthly accrual for each month of `year` up to this month that has none,
    /// using the policy of the agency in force on the 1st of that month (or joining date for the
    /// joining month), from the joining month on and after any opening balance (the old
    /// `initializeLeaves`). Returns how many were written. Paid leave after them is
    /// re-reconciled in the same transaction.
    pub fn initialize_leaves(&self, employee_id: i64, year: i32, by: &str) -> Result<usize> {
        let e = self.employee(employee_id)?;
        let current_policy = self.active_policy(e.agency_id)?;
        let today = self.today();
        if year > today.year() {
            if current_policy.is_none() {
                return refused("No active leave policy for this agency");
            }
            return Ok(0);
        }
        let last = if year < today.year() {
            12
        } else {
            today.0.month()
        };
        let opening = self
            .select::<LeaveTransaction>(
                "employee_id = ?1 AND type = 'OPENING_BALANCE'",
                [employee_id],
            )?
            .into_iter()
            .map(|t| t.date)
            .max();
        let join = (e.date_of_joining.year(), e.date_of_joining.0.month());
        let tx = self.conn().unchecked_transaction()?;
        let (mut first, mut written) = (None, 0);
        let mut saw_policy = current_policy.is_some();
        for month in 1..=last {
            let on = Date(NaiveDate::from_ymd_opt(year, month, 1).expect("month 1-12"));
            let Some(policy) = self.effective_policy_on(&e, on.max(e.date_of_joining))? else {
                continue;
            };
            saw_policy = true;
            if policy.leaves_per_month <= 0.0 {
                continue;
            }
            if (year, month) < join || opening.is_some_and(|o| on <= o) {
                continue;
            }
            let exists: i64 = self.conn().query_row(
                "SELECT count(*) FROM leave_transactions WHERE employee_id = ?1 \
                 AND type = 'ACCRUAL' AND date = ?2 AND year = ?3 AND ledger_kind = 'PL' \
                 AND policy_accrual = 1",
                params![employee_id, on, year],
                |r| r.get(0),
            )?;
            if exists == 0 {
                self.add_policy_accrual(
                    employee_id,
                    policy.leaves_per_month,
                    on,
                    year,
                    format!("Monthly accrual for {}", on.0.format("%B %Y")),
                    by,
                )?;
                first.get_or_insert(on);
                written += 1;
            }
        }
        if !saw_policy {
            return refused("No active leave policy for this agency");
        }
        if let Some(first) = first {
            self.reconcile_from(&e, first, by)?;
        }
        tx.commit()?;
        Ok(written)
    }
}
