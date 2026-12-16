//! The paid-leave ledger behind attendance: the old `AttendanceService` reconciliation,
//! policy accruals and leave cycle (`reconcilePaidLeave`, `ensurePolicyAccruals`,
//! `getLeaveCycle` in `backend/src/attendance/attendance.service.ts`), with loss of pay (#12).
//!
//! Paid leave (1 day) and HDPL (0.5) take what the balance covers. The rest of the day is loss
//! of pay with no deduction, where the old app refused the mark.
//!
//! Carry-forward (#24): at each month end the policy's month rule, and at the leave year's end
//! its year rule too, decide what carries on; the rest is written as a `LAPSE` entry dated
//! that last day. A lapse counts from the day after it, so leave on the last day still has it.
//! An opening balance (#19) holds every lapse and carry-forward before its date, so they start
//! after it.
//!
//! Comp off (1 day) and HDCO (0.5) do the same against the comp-off ledger (#14): the same
//! table with `ledger_kind = 'COMP_OFF'`, credited and adjusted by hand, with no accrual,
//! expiry or carry-forward. Every paid-leave query here filters on `ledger_kind = 'PL'`.

use chrono::{Datelike, NaiveDate};
use rusqlite::params;

use crate::db::{Db, Error, Result};
use crate::models::{
    AgencyLeavePolicy, AttendanceRecord, AttendanceStatus, Date, Employee, LeaveTransaction,
    LeaveTransactionType as T, LedgerKind, TransferMode,
};

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

/// The old `roundDays`: JavaScript's `Math.round(v * 100) / 100`.
pub(crate) fn round_days(v: f64) -> f64 {
    (v * 100.0 + 0.5).floor() / 100.0
}

/// Days of paid leave a status takes from the ledger.
pub fn paid_leave_days(status: AttendanceStatus) -> f64 {
    status.paid_leave_days()
}

/// Days of comp off a status takes from the comp-off ledger.
pub fn comp_off_days(status: AttendanceStatus) -> f64 {
    status.comp_off_days()
}

/// Loss of pay a status has on its own, without a ledger: absent all day, a plain half day
/// half of it.
fn own_loss_of_pay(status: AttendanceStatus) -> f64 {
    match status {
        AttendanceStatus::Absent => 1.0,
        AttendanceStatus::HalfDay => 0.5,
        _ => 0.0,
    }
}

/// One day's share of the monthly report columns (spec #1, Monthly pay calculation).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DayCount {
    pub present: f64,
    pub half_day: f64,
    pub weekly_off: f64,
    pub paid_leave: f64,
    pub comp_off: f64,
    pub holiday: f64,
    /// Loss of pay.
    pub absent: f64,
}

impl DayCount {
    /// The paid part of the day: 1 − loss of pay.
    pub fn payable(&self) -> f64 {
        1.0 - self.absent
    }

    /// How `record` counts. Present includes on site; a plain half day is one Half Day, 0.5
    /// Present and 0.5 loss of pay; HDPL is 0.5 Present and 0.5 Paid Leave, HDCO 0.5 Present
    /// and 0.5 Comp Off; leave or comp off past the balance (the record's loss of pay) moves
    /// from Paid Leave or Comp Off to Absent.
    pub fn of(record: &AttendanceRecord) -> DayCount {
        use AttendanceStatus as S;
        let (status, lop) = (record.status, record.loss_of_pay);
        let flag = |on: bool| if on { 1.0 } else { 0.0 };
        DayCount {
            present: match status {
                S::Present | S::OnSite => 1.0,
                S::HalfDay | S::HalfDayPl | S::HalfDayCo => 0.5,
                _ => 0.0,
            },
            half_day: flag(status == S::HalfDay),
            weekly_off: flag(status == S::WeeklyOff),
            holiday: flag(status == S::Holiday),
            // Loss of pay on a leave day is the part its ledger did not cover.
            paid_leave: (status.paid_leave_days() - lop).max(0.0),
            comp_off: (status.comp_off_days() - lop).max(0.0),
            absent: lop,
        }
    }
}

impl std::ops::AddAssign for DayCount {
    fn add_assign(&mut self, c: DayCount) {
        self.present += c.present;
        self.half_day += c.half_day;
        self.weekly_off += c.weekly_off;
        self.paid_leave += c.paid_leave;
        self.comp_off += c.comp_off;
        self.holiday += c.holiday;
        self.absent += c.absent;
    }
}

/// The period a carry-forward closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Month,
    /// The leave year's last month: the month rule, then the year rule.
    Year,
}

/// What of `balance`, left at the end of `period`, carries on and what lapses:
/// `(carried, lapsed)`. Nothing lapses from a zero or negative balance.
pub fn carry_forward(p: &AgencyLeavePolicy, balance: f64, period: Period) -> (f64, f64) {
    if balance <= 0.0 {
        return (0.0, 0.0);
    }
    // A cap of 0 is no cap.
    let keep = |on: bool, cap: f64, b: f64| match (on, cap > 0.0) {
        (false, _) => 0.0,
        (true, true) => b.min(cap),
        (true, false) => b,
    };
    let mut carried = keep(p.month_carry_forward, p.max_month_carry_forward, balance);
    if period == Period::Year {
        carried = keep(p.carry_forward, p.max_carry_forward, carried);
    }
    (round_days(carried), round_days(balance - carried))
}

/// `employee_id`'s leave balance on `date`, and what lapsed in its leave year before it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DayBalance {
    pub balance: f64,
    /// Days lapsed so far this leave year, as a positive number.
    pub lapsed: f64,
}

pub(crate) fn month_start(year: i32, month: u32) -> Date {
    Date(NaiveDate::from_ymd_opt(year, month, 1).expect("month 1-12"))
}

pub(crate) fn month_end(year: i32, month: u32) -> Date {
    let (y, m) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    Date(month_start(y, m).0.pred_opt().expect("after year 1"))
}

/// The policy's leave year crosses New Year (e.g. April to March).
pub(crate) fn wraps(p: &AgencyLeavePolicy) -> bool {
    p.leave_year_start_month > p.leave_year_end_month
}

fn in_cycle_month(p: &AgencyLeavePolicy, month: u32) -> bool {
    let (start, end) = (p.leave_year_start_month, p.leave_year_end_month);
    if wraps(p) {
        month >= start || month <= end
    } else {
        month >= start && month <= end
    }
}

/// The leave year `date` falls in.
pub(crate) struct Cycle {
    pub start_year: i32,
    pub start: Date,
}

pub(crate) fn cycle_end(p: &AgencyLeavePolicy, start_year: i32) -> Date {
    let ey = if wraps(p) { start_year + 1 } else { start_year };
    month_end(ey, p.leave_year_end_month)
}

pub(crate) fn cycle(date: Date, p: &AgencyLeavePolicy) -> Result<Cycle> {
    let (start, end) = (p.leave_year_start_month, p.leave_year_end_month);
    if !(1..=12).contains(&start) || !(1..=12).contains(&end) {
        return refused("Agency leave policy has invalid leave-year months");
    }
    let month = date.0.month();
    if !in_cycle_month(p, month) {
        return refused("Paid leave date is outside the agency leave year");
    }
    let start_year = if wraps(p) && month < start {
        date.year() - 1
    } else {
        date.year()
    };
    Ok(Cycle {
        start_year,
        start: month_start(start_year, start),
    })
}

impl Db {
    fn ledger_rows(&self, employee_id: i64) -> Result<Vec<LeaveTransaction>> {
        self.select("employee_id = ?1 AND ledger_kind = 'PL'", [employee_id])
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_ledger(
        &self,
        ledger: LedgerKind,
        employee_id: i64,
        record_id: Option<i64>,
        kind: T,
        amount: f64,
        date: Date,
        year: i32,
        remarks: String,
        by: &str,
        policy_accrual: bool,
    ) -> Result<()> {
        self.conn().execute(
            "INSERT INTO leave_transactions (employee_id, attendance_record_id, type, amount, \
             date, year, remarks, created_by, ledger_kind, policy_accrual) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                employee_id,
                record_id,
                kind,
                amount,
                date,
                year,
                remarks,
                by,
                ledger,
                policy_accrual,
            ],
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_ledger(
        &self,
        ledger: LedgerKind,
        employee_id: i64,
        record_id: Option<i64>,
        kind: T,
        amount: f64,
        date: Date,
        year: i32,
        remarks: String,
        by: &str,
    ) -> Result<()> {
        self.insert_ledger(
            ledger,
            employee_id,
            record_id,
            kind,
            amount,
            date,
            year,
            remarks,
            by,
            false,
        )
    }

    /// Writes an automatic monthly policy accrual row (`policy_accrual = true`) so it
    /// deduplicates independently of manual `add_accrual` entries.
    pub(crate) fn add_policy_accrual(
        &self,
        employee_id: i64,
        amount: f64,
        date: Date,
        year: i32,
        remarks: String,
        by: &str,
    ) -> Result<()> {
        self.insert_ledger(
            LedgerKind::PaidLeave,
            employee_id,
            None,
            T::Accrual,
            amount,
            date,
            year,
            remarks,
            by,
            true,
        )
    }

    /// The ledger from `start` up to `date`, without lapses dated `date` (they count from the
    /// next day).
    pub(crate) fn balance_on(&self, employee_id: i64, start: Date, date: Date) -> Result<f64> {
        let sum: f64 = self.conn().query_row(
            "SELECT coalesce(sum(amount), 0) FROM leave_transactions WHERE employee_id = ?1 \
             AND ledger_kind = 'PL' AND date >= ?2 AND date <= ?3 \
             AND NOT (type = 'LAPSE' AND date = ?3)",
            params![employee_id, start, date],
            |r| r.get(0),
        )?;
        Ok(round_days(sum))
    }

    /// Active leave policy for `employee` on `date`, using `employee_agency_history`.
    pub(crate) fn effective_policy_on(
        &self,
        employee: &Employee,
        date: Date,
    ) -> Result<Option<AgencyLeavePolicy>> {
        let agency_id = self.effective_agency_on(employee, date)?;
        self.active_policy(agency_id)
    }

    /// Cycle start for `date` under `policy`, clamped to any mid-cycle agency transfer that
    /// changed leave-year boundaries (so the `CARRY_FORWARD` row on that transfer date starts
    /// the new cycle without double-counting prior months).
    pub(crate) fn effective_cycle_start(
        &self,
        employee: &Employee,
        policy: &AgencyLeavePolicy,
        date: Date,
    ) -> Result<Date> {
        let c = cycle(date, policy)?;
        let history = self.agency_history(employee.id)?;
        // "Start afresh" (#142): the new agency's cycle starts on the transfer date.
        // A later carry-over transfer across leave years can still start the cycle after it.
        let start = history
            .iter()
            .filter(|h| {
                h.transfer_mode == TransferMode::StartAfresh
                    && h.effective_from > c.start
                    && h.effective_from <= date
            })
            .map(|h| h.effective_from)
            .max()
            .unwrap_or(c.start);
        for pair in history.windows(2).rev() {
            let [prev, next] = pair else { continue };
            let t_date = next.effective_from;
            if t_date > c.start && t_date <= date {
                let p_prev = self.active_policy(prev.agency_id)?;
                let p_next = self.active_policy(next.agency_id)?;
                if let (Some(a), Some(b)) = (p_prev, p_next)
                    && (a.leave_year_start_month, a.leave_year_end_month)
                        != (b.leave_year_start_month, b.leave_year_end_month)
                {
                    return Ok(t_date.max(start));
                }
            }
        }
        Ok(start)
    }

    /// Start of the leave year containing `date` under the policy in force for `employee_id` on
    /// `date`, falling back to January 1 when there is no active policy or `date` falls outside it.
    pub(crate) fn leave_year_start(&self, employee_id: i64, date: Date) -> Result<Date> {
        let e = self.employee(employee_id)?;
        if let Some(p) = self.effective_policy_on(&e, date)?
            && let Ok(start) = self.effective_cycle_start(&e, &p, date)
        {
            return Ok(start);
        }
        Ok(month_start(date.year(), 1))
    }

    /// Leave-year date bounds `(start, end, cutoff, exclude_lapse_on)` for `year`. When `year`
    /// is today's calendar year, `cutoff` is today and any `LAPSE` dated today is excluded so
    /// queries agree with [`Db::balance_on`]; wrapping policies map `year` relative to today's
    /// leave year.
    pub(crate) fn leave_year_window(
        &self,
        policy: Option<&AgencyLeavePolicy>,
        year: i32,
    ) -> (Date, Date, Date, Option<Date>) {
        let today = self.today();
        let (start, end) = match policy {
            Some(p)
                if (1..=12).contains(&p.leave_year_start_month)
                    && (1..=12).contains(&p.leave_year_end_month) =>
            {
                let shift = i32::from(wraps(p) && today.0.month() < p.leave_year_start_month);
                let start_year = year - shift;
                (
                    month_start(start_year, p.leave_year_start_month),
                    cycle_end(p, start_year),
                )
            }
            _ => (month_start(year, 1), month_end(year, 12)),
        };
        if year == today.year() {
            (start, end, today, Some(today))
        } else {
            (start, end, end, None)
        }
    }

    /// Writes the lapse due at `end`, the last day of a month (or leave year, for
    /// [`Period::Year`]) of the leave year from `start`, as a delta on what is there.
    fn reconcile_lapse(
        &self,
        employee: &Employee,
        policy: &AgencyLeavePolicy,
        start: Date,
        end: Date,
        period: Period,
    ) -> Result<()> {
        let balance = self.balance_on(employee.id, start, end)?;
        let (_, lapsed) = carry_forward(policy, balance, period);
        let existing: f64 = self.conn().query_row(
            "SELECT coalesce(sum(amount), 0) FROM leave_transactions \
             WHERE employee_id = ?1 AND ledger_kind = 'PL' AND type = 'LAPSE' AND date = ?2",
            params![employee.id, end],
            |r| r.get(0),
        )?;
        let delta = round_days(-lapsed - existing);
        if delta == 0.0 {
            return Ok(());
        }
        let what = match period {
            Period::Month => "month",
            Period::Year => "leave year",
        };
        self.add_ledger(
            LedgerKind::PaidLeave,
            employee.id,
            None,
            T::Lapse,
            delta,
            end,
            end.year(),
            format!(
                "Unused leave lapsed at {what} end under agency policy #{}",
                policy.id
            ),
            "system",
        )
    }

    fn opening_balance(&self, employee_id: i64) -> Result<Option<LeaveTransaction>> {
        Ok(self
            .select::<LeaveTransaction>(
                "employee_id = ?1 AND type = 'OPENING_BALANCE' AND ledger_kind = 'PL'",
                [employee_id],
            )?
            .into_iter()
            .next())
    }

    /// Reconciles `CARRY_FORWARD` on `on` from `prev_start..=prev_day`, optionally capped at
    /// `max_carry` (`None` = uncapped, e.g. mid-year transfer across differing leave years).
    fn reconcile_carry_forward(
        &self,
        employee: &Employee,
        prev_start: Date,
        prev_day: Date,
        on: Date,
        max_carry: Option<f64>,
        reason: String,
    ) -> Result<()> {
        let rows = self.ledger_rows(employee.id)?;
        let prev_balance = round_days(
            rows.iter()
                .filter(|t| t.date >= prev_start && t.date <= prev_day)
                .map(|t| t.amount)
                .sum(),
        );
        let carry = match max_carry {
            Some(cap) if cap > 0.0 => prev_balance.min(cap),
            _ => prev_balance,
        }
        .max(0.0);
        let existing = round_days(
            rows.iter()
                .filter(|t| t.kind == T::CarryForward && t.date == on)
                .map(|t| t.amount)
                .sum(),
        );
        let delta = round_days(carry - existing);
        if delta != 0.0 {
            self.add_ledger(
                LedgerKind::PaidLeave,
                employee.id,
                None,
                T::CarryForward,
                delta,
                on,
                on.year(),
                reason,
                "system",
            )?;
        }
        Ok(())
    }

    /// Writes monthly accruals, lapses and carry-forwards due up to `date` using the agency
    /// policy in force on each date. Existing entries are kept; lapses and carry-forwards get
    /// delta rows, except before a policy's `carry_rules_from`, which stay as they are.
    fn ensure_policy_accruals(&self, employee: &Employee, date: Date) -> Result<()> {
        let join = employee.date_of_joining;
        if date < join {
            return refused("Paid leave cannot be marked before the employee joining date");
        }
        let target_policy = self.effective_policy_on(employee, date)?;
        if let Some(tp) = &target_policy {
            let target = cycle(date, tp)?;
            if let Some(jp) = self.effective_policy_on(employee, join)?
                && (jp.leave_year_start_month, jp.leave_year_end_month)
                    == (tp.leave_year_start_month, tp.leave_year_end_month)
            {
                let (join_month, join_year) = (join.0.month(), join.year());
                let (start, end) = (jp.leave_year_start_month, jp.leave_year_end_month);
                let first_cycle_year = if wraps(&jp) {
                    if join_month >= start {
                        join_year
                    } else if join_month <= end {
                        join_year - 1
                    } else {
                        join_year
                    }
                } else if join_month > end {
                    join_year + 1
                } else {
                    join_year
                };
                if first_cycle_year > target.start_year {
                    return refused("Employee is not yet eligible for this agency leave year");
                }
            }
        }
        let opening = self.opening_balance(employee.id)?;
        let frozen =
            |p: &AgencyLeavePolicy, d: Date| p.carry_rules_from.is_some_and(|from| d < from);
        // An opening balance already holds what lapsed or carried up to its date (#19): a
        // lapse counts from the day after its date, a carry-forward from its own.
        let opened = |d: Date| opening.as_ref().is_some_and(|o| d < o.date);
        let history = self.agency_history(employee.id)?;
        let afresh_on = |d: Date| {
            history
                .iter()
                .any(|h| h.transfer_mode == TransferMode::StartAfresh && h.effective_from == d)
        };
        let mut accrued: Vec<Date> = self
            .select::<LeaveTransaction>(
                "employee_id = ?1 AND type = 'ACCRUAL' AND ledger_kind = 'PL' AND policy_accrual = 1",
                [employee.id],
            )?
            .into_iter()
            .map(|t| t.date)
            .collect();

        let (mut year, mut month) = (join.year(), join.0.month());
        let first_month = month_start(year, month);
        while month_start(year, month) <= date {
            let on = month_start(year, month);
            let last = month_end(year, month);
            let p_on = self.effective_policy_on(employee, on.max(join))?;

            if on > first_month
                && let Some(po) = &p_on
                && month == po.leave_year_start_month
                && !frozen(po, on)
                && opening.as_ref().is_none_or(|o| on > o.date)
                && !afresh_on(on)
            {
                let prev_day = Date(on.0.pred_opt().expect("after year 1"));
                let p_prev = self.effective_policy_on(employee, prev_day)?;
                let prev_policy = p_prev.as_ref().unwrap_or(po);
                let cycle_differs = (
                    prev_policy.leave_year_start_month,
                    prev_policy.leave_year_end_month,
                ) != (po.leave_year_start_month, po.leave_year_end_month);
                let is_year_end = prev_day.0.month() == prev_policy.leave_year_end_month;
                if ((is_year_end && prev_policy.carry_forward) || cycle_differs)
                    && let Ok(prev_start) =
                        self.effective_cycle_start(employee, prev_policy, prev_day)
                {
                    let max_carry = is_year_end.then_some(prev_policy.max_carry_forward);
                    let prev_label = prev_day.year();
                    self.reconcile_carry_forward(
                        employee,
                        prev_start,
                        prev_day,
                        on,
                        max_carry,
                        format!(
                            "Agency policy #{} carry-forward reconciliation from {prev_label}",
                            po.id
                        ),
                    )?;
                }
            }

            if let Some(po) = &p_on
                && in_cycle_month(po, month)
                && opening.as_ref().is_none_or(|o| on > o.date)
                && !accrued.contains(&on)
            {
                self.add_policy_accrual(
                    employee.id,
                    po.leaves_per_month,
                    on,
                    year,
                    format!(
                        "Monthly accrual under agency policy #{} for {year}-{month:02}",
                        po.id
                    ),
                    "system",
                )?;
                accrued.push(on);
            }

            // Mid-month transfer across differing leave-year boundaries: carry the old cycle's
            // balance onto the transfer date so subsequent days start cleanly on the new cycle.
            for pair in history.windows(2) {
                let [prev, next] = pair else { continue };
                let t_date = next.effective_from;
                if t_date > on
                    && t_date <= last
                    && t_date <= date
                    && opening.as_ref().is_none_or(|o| t_date > o.date)
                    && next.transfer_mode == TransferMode::CarryOver
                    && let (Some(pa), Some(pb)) = (
                        self.active_policy(prev.agency_id)?,
                        self.active_policy(next.agency_id)?,
                    )
                    && (pa.leave_year_start_month, pa.leave_year_end_month)
                        != (pb.leave_year_start_month, pb.leave_year_end_month)
                {
                    let prev_day = Date(t_date.0.pred_opt().expect("after year 1"));
                    if let Ok(prev_start) = self.effective_cycle_start(employee, &pa, prev_day) {
                        self.reconcile_carry_forward(
                            employee,
                            prev_start,
                            prev_day,
                            t_date,
                            None,
                            format!("Agency policy #{} carry-forward on transfer", pb.id),
                        )?;
                    }
                }
            }

            // A closed month: its lapse is due under the policy active on its last day.
            if last < date
                && let Some(pe) = self.effective_policy_on(employee, last)?
                && in_cycle_month(&pe, month)
                && !frozen(&pe, last)
                && !opened(last)
            {
                let period = if month == pe.leave_year_end_month {
                    Period::Year
                } else {
                    Period::Month
                };
                if let Ok(cycle_start) = self.effective_cycle_start(employee, &pe, last) {
                    self.reconcile_lapse(employee, &pe, cycle_start, last, period)?;
                }
            }

            month += 1;
            if month > 12 {
                (month, year) = (1, year + 1);
            }
        }
        Ok(())
    }

    /// Brings `record`'s linked ledger entries in line with `status` (`None` when the record
    /// is being deleted) and returns the record's loss of pay. Paid leave and HDPL deduct what
    /// the balance up to their date covers; the uncovered part is loss of pay.
    pub(crate) fn reconcile_paid_leave(
        &self,
        employee: &Employee,
        record: &AttendanceRecord,
        status: Option<AttendanceStatus>,
        by: &str,
    ) -> Result<f64> {
        let linked = self.select::<LeaveTransaction>(
            "attendance_record_id = ?1 AND ledger_kind = 'PL'",
            [record.id],
        )?;
        let existing = round_days(linked.iter().map(|t| t.amount).sum());
        let policy = self.effective_policy_on(employee, record.date)?;
        let need = status.map_or(0.0, paid_leave_days);
        let name = &employee.full_name;
        let date = record.date;

        let (desired, lop) = if need > 0.0 {
            if let Some(o) = self.opening_balance(employee.id)?
                && date <= o.date
            {
                return refused(format!(
                    "Paid Leave on or before {} is already included in {name}'s imported balance",
                    o.date
                ));
            }
            // A manual deduction that day, or another record's that is not refunded (a deleted
            // record's refunded entries stay in the ledger and must not block a new mark).
            let same_day = self.select::<LeaveTransaction>(
                "employee_id = ?1 AND date = ?2 AND type IN ('DEDUCTION', 'ADJUSTMENT') \
                 AND ledger_kind = 'PL' AND (attendance_record_id IS NULL OR attendance_record_id != ?3)",
                params![employee.id, date, record.id],
            )?;
            let manual = same_day
                .iter()
                .any(|t| t.attendance_record_id.is_none() && t.kind == T::Deduction);
            let mut nets = std::collections::BTreeMap::<i64, f64>::new();
            for t in &same_day {
                if let Some(id) = t.attendance_record_id {
                    *nets.entry(id).or_default() += t.amount;
                }
            }
            let other_deduction = manual || nets.values().any(|&n| round_days(n) < 0.0);
            if other_deduction {
                return refused(format!(
                    "Leave has already been deducted for {name} on {date}"
                ));
            }
            let Some(policy) = &policy else {
                return refused(format!("No active leave policy for {name}'s agency"));
            };
            self.ensure_policy_accruals(employee, date)?;
            let start = self.effective_cycle_start(employee, policy, date)?;
            let balance = self.balance_on(employee.id, start, date)?;
            // What is left without this record's own entries.
            let available = round_days(balance - existing).max(0.0);
            let covered = available.min(need);
            (-covered, round_days(need - covered))
        } else {
            (0.0, status.map_or(0.0, own_loss_of_pay))
        };

        let delta = round_days(desired - existing);
        if delta == 0.0 {
            return Ok(lop);
        }
        let refund = delta > 0.0;
        let policy_id = policy
            .as_ref()
            .map_or_else(|| "unknown".to_owned(), |p| p.id.to_string());
        self.add_ledger(
            LedgerKind::PaidLeave,
            employee.id,
            Some(record.id),
            if refund { T::Adjustment } else { T::Deduction },
            delta,
            date,
            date.year(),
            if refund {
                format!("Paid Leave correction/refund for attendance record {}", record.id)
            } else {
                format!(
                    "Paid Leave deduction of {:.2} day(s) under agency policy #{policy_id} for attendance record {}",
                    delta.abs(),
                    record.id
                )
            },
            by,
        )?;
        // As before: a change in the past brings accruals (and next year's carry) up to today.
        let today = self.today();
        if date < today
            && let Some(today_policy) = self.effective_policy_on(employee, today)?
            && in_cycle_month(&today_policy, today.0.month())
        {
            self.ensure_policy_accruals(employee, today)?;
        }
        Ok(lop)
    }

    /// Brings `record`'s comp-off entries in line with `status` (`None` when deleting) and
    /// returns the comp-off loss of pay. Comp off and HDCO deduct what the comp-off balance up
    /// to their date covers; the uncovered part is loss of pay.
    fn reconcile_comp_off(
        &self,
        employee: &Employee,
        record: &AttendanceRecord,
        status: Option<AttendanceStatus>,
        by: &str,
    ) -> Result<f64> {
        let existing: f64 = self.conn().query_row(
            "SELECT coalesce(sum(amount), 0) FROM leave_transactions \
             WHERE attendance_record_id = ?1 AND ledger_kind = 'COMP_OFF'",
            [record.id],
            |r| r.get(0),
        )?;
        let existing = round_days(existing);
        let need = status.map_or(0.0, comp_off_days);
        let date = record.date;
        let (desired, lop) = if need > 0.0 {
            let balance = self.comp_off_balance(employee.id, date)?;
            let covered = round_days(balance - existing).max(0.0).min(need);
            (-covered, round_days(need - covered))
        } else {
            (0.0, 0.0)
        };
        let delta = round_days(desired - existing);
        if delta != 0.0 {
            let refund = delta > 0.0;
            self.add_ledger(
                LedgerKind::CompOff,
                employee.id,
                Some(record.id),
                if refund { T::Adjustment } else { T::Deduction },
                delta,
                date,
                date.year(),
                if refund {
                    format!(
                        "Comp off correction/refund for attendance record {}",
                        record.id
                    )
                } else {
                    format!(
                        "Comp off deduction of {:.2} day(s) for attendance record {}",
                        delta.abs(),
                        record.id
                    )
                },
                by,
            )?;
        }
        Ok(lop)
    }

    /// Reconciles `record` with both ledgers for `status` (`None` when deleting) and returns
    /// its loss of pay: the status's own, or the part its balance does not cover.
    pub(crate) fn reconcile_leave(
        &self,
        employee: &Employee,
        record: &AttendanceRecord,
        status: Option<AttendanceStatus>,
        by: &str,
    ) -> Result<f64> {
        let pl = self.reconcile_paid_leave(employee, record, status, by)?;
        let co = self.reconcile_comp_off(employee, record, status, by)?;
        Ok(pl + co)
    }

    /// Re-reconciles `employee`'s paid leave, HDPL, comp off and HDCO after `date`, oldest
    /// first, since a change on `date` moves the balances they draw on. Updates their loss of
    /// pay. Paid leave and HDPL on or before the opening-balance date are left as they are.
    pub(crate) fn reconcile_later(&self, employee: &Employee, date: Date, by: &str) -> Result<()> {
        let mut later = self.select::<AttendanceRecord>(
            "employee_id = ?1 AND date > ?2 \
             AND status IN ('PAID_LEAVE', 'HALF_DAY_PL', 'COMP_OFF', 'HALF_DAY_CO')",
            params![employee.id, date],
        )?;
        later.sort_by_key(|r| r.date);
        // Paid leave on or before the opening-balance date is already inside that balance.
        let opened = self.opening_balance(employee.id)?.map(|o| o.date);
        for r in later {
            if opened.is_some_and(|o| r.date <= o)
                && matches!(
                    r.status,
                    AttendanceStatus::PaidLeave | AttendanceStatus::HalfDayPl
                )
            {
                continue;
            }
            let lop = self.reconcile_leave(employee, &r, Some(r.status), by)?;
            if lop != r.loss_of_pay {
                self.conn().execute(
                    "UPDATE attendance_records SET loss_of_pay = ?1 WHERE id = ?2",
                    params![lop, r.id],
                )?;
            }
        }
        Ok(())
    }

    /// Brings every active employee of `agency_id` up to the start of this month under
    /// `policy`, so a change to its carry rules leaves closed months as they were.
    pub(crate) fn close_periods(&self, agency_id: i64, _policy: &AgencyLeavePolicy) -> Result<()> {
        let today = self.today();
        let from = month_start(today.year(), today.0.month());
        for e in self.select::<Employee>("agency_id = ?1 AND active = 1", [agency_id])? {
            match self.ensure_policy_accruals(&e, from) {
                // Not eligible yet, or outside the leave year: nothing is due.
                Ok(()) | Err(Error::Refused(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Writes what the employee's historical and current policies have due for `e` up to `date`
    /// (accruals, lapses, carry-forwards), for a balance read or transfer reconciliation.
    /// Nothing when `e` is not yet eligible or `date` is outside the leave year.
    pub(crate) fn materialize_to(&self, e: &Employee, date: Date) -> Result<()> {
        match self.ensure_policy_accruals(e, date) {
            Ok(()) | Err(Error::Refused(_)) => {}
            Err(e) => return Err(e),
        }
        Ok(())
    }

    /// Transactional wrapper around [`Db::materialize_to`].
    pub(crate) fn materialize_policy(&self, e: &Employee, date: Date) -> Result<()> {
        let tx = self.conn().unchecked_transaction()?;
        self.materialize_to(e, date)?;
        tx.commit()?;
        Ok(())
    }

    /// `employee_id`'s paid-leave balance on `date`: the ledger from the start of that leave
    /// year up to `date`, and what lapsed before it. `None` when the agency in force on `date`
    /// has no active policy or `date` is outside its leave year. Accruals, lapses and
    /// carry-forwards due by `date` count even before a mark writes them: they are written in a
    /// transaction that is rolled back.
    pub fn paid_leave_balance(&self, employee_id: i64, date: Date) -> Result<Option<DayBalance>> {
        let Some(e) = self.select::<Employee>("id = ?1", [employee_id])?.pop() else {
            return refused("Employee not found");
        };
        let Some(policy) = self.effective_policy_on(&e, date)? else {
            return Ok(None);
        };
        if cycle(date, &policy).is_err() {
            return Ok(None);
        }
        let _rollback = self.conn().unchecked_transaction()?;
        // Before joining or eligibility there is nothing to accrue: the ledger as it is.
        let _ = self.ensure_policy_accruals(&e, date);
        let start = self.effective_cycle_start(&e, &policy, date)?;
        let lapsed: f64 = self.conn().query_row(
            "SELECT coalesce(sum(amount), 0) FROM leave_transactions \
             WHERE employee_id = ?1 AND ledger_kind = 'PL' AND type = 'LAPSE' \
             AND date >= ?2 AND date < ?3",
            params![employee_id, start, date],
            |r| r.get(0),
        )?;
        Ok(Some(DayBalance {
            balance: self.balance_on(employee_id, start, date)?,
            lapsed: round_days(-lapsed),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_like_javascript() {
        assert_eq!(round_days(0.125), 0.13);
        assert_eq!(round_days(-0.125), -0.12);
        assert_eq!(round_days(1.0 / 3.0), 0.33);
    }

    #[test]
    fn month_ends() {
        assert_eq!(month_end(2026, 2).to_string(), "2026-02-28");
        assert_eq!(month_end(2024, 2).to_string(), "2024-02-29");
        assert_eq!(month_end(2026, 12).to_string(), "2026-12-31");
    }
}
