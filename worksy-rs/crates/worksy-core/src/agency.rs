//! Agencies and their leave policies, with the old `AgencyService` rules
//! (`backend/src/agency/agency.service.ts` and its DTOs).

use chrono::Datelike;
use rusqlite::{OptionalExtension, params};

use crate::db::{Db, Error, Result};
use crate::models::{Agency, AgencyLeavePolicy};

/// What the agency form edits.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AgencyInput {
    pub name: String,
    /// Blank means none.
    pub agency_number: String,
}

/// What the leave policy form edits. The deduction per paid-leave day (1) and negative
/// balances (never) are fixed rules, not policy fields.
#[derive(Debug, Clone, PartialEq)]
pub struct PolicyInput {
    pub leaves_per_month: f64,
    pub leave_year_start_month: u32,
    pub leave_year_end_month: u32,
    /// Unused leave carries into the next leave year. Needs `month_carry_forward`.
    pub carry_forward: bool,
    /// Most days carried into the next leave year; 0 is no cap.
    pub max_carry_forward: f64,
    /// Unused leave carries into the next month; off, it lapses at month end.
    pub month_carry_forward: bool,
    /// Most days carried into the next month; 0 is no cap.
    pub max_month_carry_forward: f64,
}

impl Default for PolicyInput {
    /// The old policy form's defaults for an agency without a policy.
    fn default() -> Self {
        PolicyInput {
            leaves_per_month: 1.25,
            leave_year_start_month: 1,
            leave_year_end_month: 12,
            carry_forward: true,
            max_carry_forward: 0.0,
            month_carry_forward: true,
            max_month_carry_forward: 0.0,
        }
    }
}

impl From<&AgencyLeavePolicy> for PolicyInput {
    fn from(p: &AgencyLeavePolicy) -> Self {
        PolicyInput {
            leaves_per_month: p.leaves_per_month,
            leave_year_start_month: p.leave_year_start_month,
            leave_year_end_month: p.leave_year_end_month,
            carry_forward: p.carry_forward,
            max_carry_forward: p.max_carry_forward,
            month_carry_forward: p.month_carry_forward,
            max_month_carry_forward: p.max_month_carry_forward,
        }
    }
}

impl PolicyInput {
    /// The carry rules, to tell whether an edit changes them.
    fn carry_rules(&self) -> (bool, f64, bool, f64) {
        (
            self.month_carry_forward,
            self.max_month_carry_forward,
            self.carry_forward,
            self.max_carry_forward,
        )
    }
}

/// The policy's carry-forward rules in plain words, e.g. "Unused leave lapses each month."
pub fn carry_summary(p: &PolicyInput) -> String {
    let cap = |c: f64| {
        if c > 0.0 {
            format!("up to {c} day(s)")
        } else {
            "all of it".into()
        }
    };
    if !p.month_carry_forward {
        return "Unused leave lapses each month.".into();
    }
    let month = format!(
        "Unused leave carries to the next month ({}).",
        cap(p.max_month_carry_forward)
    );
    let year = if p.carry_forward {
        format!(
            "At leave year end it carries into the next year ({}); the rest lapses.",
            cap(p.max_carry_forward)
        )
    } else {
        "It lapses at leave year end.".into()
    };
    format!("{month} {year}")
}

/// A row of the all-policies list.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedPolicy {
    pub policy: AgencyLeavePolicy,
    pub agency_name: String,
    pub agency_number: Option<String>,
}

fn refused<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error::Refused(msg.into()))
}

impl AgencyInput {
    /// Trimmed name and number; refuses a blank name.
    fn clean(&self) -> Result<(&str, Option<&str>)> {
        let name = self.name.trim();
        if name.is_empty() {
            return refused("Agency name is required");
        }
        let number = Some(self.agency_number.trim()).filter(|n| !n.is_empty());
        Ok((name, number))
    }
}

impl PolicyInput {
    fn check(&self) -> Result<()> {
        if !(self.leaves_per_month.is_finite() && self.leaves_per_month >= 0.0) {
            return refused("Leaves per month must be 0 or more");
        }
        if !(self.max_carry_forward.is_finite() && self.max_carry_forward >= 0.0) {
            return refused("Max carry forward must be 0 or more");
        }
        if !(self.max_month_carry_forward.is_finite() && self.max_month_carry_forward >= 0.0) {
            return refused("Max monthly carry forward must be 0 or more");
        }
        if self.carry_forward && !self.month_carry_forward {
            return refused("Yearly carry forward needs monthly carry forward");
        }
        for m in [self.leave_year_start_month, self.leave_year_end_month] {
            if !(1..=12).contains(&m) {
                return refused("Leave year months must be from 1 to 12");
            }
        }
        Ok(())
    }
}

/// The fixed leave rules, whatever an old row stored.
fn fixed(mut p: AgencyLeavePolicy) -> AgencyLeavePolicy {
    p.paid_leave_deduction_days = 1.0;
    p.allow_negative_balance = false;
    p
}

impl Db {
    fn agency(&self, id: i64) -> Result<Agency> {
        match self.select::<Agency>("id = ?1", [id])?.pop() {
            Some(a) => Ok(a),
            None => refused("Agency not found"),
        }
    }

    fn policy(&self, id: i64) -> Result<AgencyLeavePolicy> {
        match self.select::<AgencyLeavePolicy>("id = ?1", [id])?.pop() {
            Some(p) => Ok(fixed(p)),
            None => refused("Leave policy not found"),
        }
    }

    /// Refuses a name another agency (active or not) already has.
    fn check_name_free(&self, name: &str, except: Option<i64>) -> Result<()> {
        let taken = self
            .conn()
            .query_row(
                "SELECT id FROM agencies WHERE name = ?1 AND id IS NOT ?2",
                params![name, except],
                |r| r.get::<_, i64>(0),
            )
            .optional()?;
        match taken {
            Some(_) => refused(format!("Agency \"{name}\" already exists")),
            None => Ok(()),
        }
    }

    /// Active agencies whose name contains `query` (any case), by name. A blank query lists all.
    pub fn agencies(&self, query: &str) -> Result<Vec<Agency>> {
        let mut found = self.select::<Agency>(
            "active = 1 AND instr(lower(name), lower(?1)) > 0",
            [query.trim()],
        )?;
        found.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(found)
    }

    pub fn create_agency(&self, input: &AgencyInput) -> Result<Agency> {
        let (name, number) = input.clean()?;
        self.check_name_free(name, None)?;
        self.conn().execute(
            "INSERT INTO agencies (name, agency_number) VALUES (?1, ?2)",
            params![name, number],
        )?;
        self.agency(self.conn().last_insert_rowid())
    }

    pub fn update_agency(&self, id: i64, input: &AgencyInput) -> Result<Agency> {
        self.agency(id)?;
        let (name, number) = input.clean()?;
        self.check_name_free(name, Some(id))?;
        self.conn().execute(
            "UPDATE agencies SET name = ?1, agency_number = ?2, updated_at = datetime('now') WHERE id = ?3",
            params![name, number, id],
        )?;
        self.agency(id)
    }

    /// Removes the agency from the active list. Its policies, attendance and leave history are
    /// kept. Refused while active employees belong to it.
    pub fn delete_agency(&self, id: i64) -> Result<()> {
        if self
            .select::<Agency>("id = ?1 AND active = 1", [id])?
            .is_empty()
        {
            return refused("Agency not found");
        }
        let assigned: i64 = self.conn().query_row(
            "SELECT count(*) FROM employees WHERE agency_id = ?1 AND active = 1",
            [id],
            |r| r.get(0),
        )?;
        if assigned > 0 {
            let who = if assigned == 1 {
                "active employee is"
            } else {
                "active employees are"
            };
            return refused(format!(
                "Cannot delete this agency while {assigned} {who} assigned. Reassign or deactivate them first."
            ));
        }
        self.conn().execute(
            "UPDATE agencies SET active = 0, updated_at = datetime('now') WHERE id = ?1",
            [id],
        )?;
        Ok(())
    }

    /// The agency's active leave policy.
    pub fn active_policy(&self, agency_id: i64) -> Result<Option<AgencyLeavePolicy>> {
        Ok(self
            .select::<AgencyLeavePolicy>("agency_id = ?1 AND active = 1", [agency_id])?
            .pop()
            .map(fixed))
    }

    /// Gives the agency a new active policy; its previous ones stay, inactive.
    pub fn create_leave_policy(
        &self,
        agency_id: i64,
        input: &PolicyInput,
    ) -> Result<AgencyLeavePolicy> {
        self.agency(agency_id)?;
        input.check()?;
        let tx = self.conn().unchecked_transaction()?;
        let from = match self.active_policy(agency_id)? {
            Some(old) => self.carry_rules_from(&old, input)?,
            None => None,
        };
        tx.execute(
            "UPDATE agency_leave_policies SET active = 0, updated_at = datetime('now') WHERE agency_id = ?1 AND active = 1",
            [agency_id],
        )?;
        tx.execute(
            "INSERT INTO agency_leave_policies (agency_id, leaves_per_month, paid_leave_deduction_days, \
             allow_negative_balance, leave_year_start_month, leave_year_end_month, carry_forward, max_carry_forward, \
             month_carry_forward, max_month_carry_forward, carry_rules_from) \
             VALUES (?1, ?2, 1, 0, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                agency_id,
                input.leaves_per_month,
                input.leave_year_start_month,
                input.leave_year_end_month,
                input.carry_forward,
                input.max_carry_forward,
                input.month_carry_forward,
                input.max_month_carry_forward,
                from
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        self.policy(id)
    }

    /// Where `old`'s successor with `input`'s rules starts recomputing lapses and carries.
    /// Changed carry rules apply from this month: closed months are first brought up to date
    /// under the old rules, then frozen.
    fn carry_rules_from(
        &self,
        old: &AgencyLeavePolicy,
        input: &PolicyInput,
    ) -> Result<Option<crate::models::Date>> {
        if PolicyInput::from(old).carry_rules() == input.carry_rules() {
            return Ok(old.carry_rules_from);
        }
        if old.active {
            self.close_periods(old.agency_id, old)?;
        }
        let today = self.today();
        Ok(today.0.with_day(1).map(crate::models::Date))
    }

    /// Changes a policy in place. Changed carry rules apply from this month on.
    pub fn update_leave_policy(&self, id: i64, input: &PolicyInput) -> Result<AgencyLeavePolicy> {
        let old = self.policy(id)?;
        input.check()?;
        let tx = self.conn().unchecked_transaction()?;
        let from = self.carry_rules_from(&old, input)?;
        tx.execute(
            "UPDATE agency_leave_policies SET leaves_per_month = ?1, paid_leave_deduction_days = 1, \
             allow_negative_balance = 0, leave_year_start_month = ?2, leave_year_end_month = ?3, \
             carry_forward = ?4, max_carry_forward = ?5, month_carry_forward = ?6, \
             max_month_carry_forward = ?7, carry_rules_from = ?8, updated_at = datetime('now') WHERE id = ?9",
            params![
                input.leaves_per_month,
                input.leave_year_start_month,
                input.leave_year_end_month,
                input.carry_forward,
                input.max_carry_forward,
                input.month_carry_forward,
                input.max_month_carry_forward,
                from,
                id
            ],
        )?;
        tx.commit()?;
        self.policy(id)
    }

    /// Every policy, active or not, of every agency, newest first.
    pub fn leave_policies(&self) -> Result<Vec<ListedPolicy>> {
        let agencies: std::collections::HashMap<i64, Agency> = self
            .all::<Agency>()?
            .into_iter()
            .map(|a| (a.id, a))
            .collect();
        let mut policies = self.all::<AgencyLeavePolicy>()?;
        policies.sort_by_key(|p| std::cmp::Reverse((p.created_at, p.id)));
        Ok(policies
            .into_iter()
            .map(|p| {
                let a = agencies.get(&p.agency_id);
                ListedPolicy {
                    agency_name: a.map(|a| a.name.clone()).unwrap_or_default(),
                    agency_number: a.and_then(|a| a.agency_number.clone()),
                    policy: fixed(p),
                }
            })
            .collect())
    }
}
