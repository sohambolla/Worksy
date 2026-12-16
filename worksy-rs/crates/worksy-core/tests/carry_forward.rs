//! Month and year carry-forward rules (#24) through the core facade: lapses are `LAPSE`
//! ledger entries dated the month's or leave year's last day, and a policy edit applies from
//! the current month.

use worksy_core::models::{
    AgencyLeavePolicy, AttendanceStatus as S, Date, Employee, LeaveTransaction,
    LeaveTransactionType as T, TransferMode,
};
use worksy_core::{
    AgencyInput, Db, EmployeeInput, Mark, Period, PolicyInput, carry_forward, carry_summary,
};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

/// Month rule (carry, cap) and year rule (carry, cap); a cap of 0 is none.
fn rules(month: (bool, f64), year: (bool, f64)) -> PolicyInput {
    PolicyInput {
        leaves_per_month: 1.0,
        leave_year_start_month: 1,
        leave_year_end_month: 12,
        month_carry_forward: month.0,
        max_month_carry_forward: month.1,
        carry_forward: year.0,
        max_carry_forward: year.1,
    }
}

fn policy(input: &PolicyInput) -> AgencyLeavePolicy {
    AgencyLeavePolicy {
        id: 1,
        agency_id: 1,
        leaves_per_month: input.leaves_per_month,
        paid_leave_deduction_days: 1.0,
        allow_negative_balance: false,
        leave_year_start_month: input.leave_year_start_month,
        leave_year_end_month: input.leave_year_end_month,
        carry_forward: input.carry_forward,
        max_carry_forward: input.max_carry_forward,
        active: true,
        created_at: "2026-01-01 00:00:00".parse().unwrap(),
        updated_at: "2026-01-01 00:00:00".parse().unwrap(),
        month_carry_forward: input.month_carry_forward,
        max_month_carry_forward: input.max_month_carry_forward,
        carry_rules_from: None,
    }
}

#[test]
fn carry_forward_covers_every_rule_combination() {
    use Period::{Month, Year};
    let off = (false, 0.0);
    let all = (true, 0.0);
    let cap = |c| (true, c);
    // (month rule, year rule, balance, period) -> (carried, lapsed)
    let cases = [
        // No carry: everything lapses every month.
        (off, off, 3.0, Month, (0.0, 3.0)),
        (off, off, 3.0, Year, (0.0, 3.0)),
        // Monthly only: rolls each month, lapses at year end.
        (all, off, 3.0, Month, (3.0, 0.0)),
        (all, off, 3.0, Year, (0.0, 3.0)),
        (cap(2.0), off, 3.0, Month, (2.0, 1.0)),
        (cap(2.0), off, 1.5, Month, (1.5, 0.0)),
        (cap(2.0), off, 3.0, Year, (0.0, 3.0)),
        // Monthly and yearly, each capped or not (the old app: all, all).
        (all, all, 13.0, Month, (13.0, 0.0)),
        (all, all, 13.0, Year, (13.0, 0.0)),
        (all, cap(5.0), 13.0, Year, (5.0, 8.0)),
        (all, cap(5.0), 4.0, Year, (4.0, 0.0)),
        // The last month's cap applies before the year's.
        (cap(2.0), all, 13.0, Year, (2.0, 11.0)),
        (cap(8.0), cap(5.0), 13.0, Year, (5.0, 8.0)),
        (cap(2.0), cap(5.0), 13.0, Year, (2.0, 11.0)),
        // Nothing lapses from a zero or negative balance.
        (off, off, 0.0, Month, (0.0, 0.0)),
        (cap(2.0), cap(5.0), -1.0, Year, (0.0, 0.0)),
        // Rounded like the ledger.
        (cap(1.1), off, 3.3333, Month, (1.1, 2.23)),
    ];
    for (month, year, balance, period, want) in cases {
        let p = policy(&rules(month, year));
        assert_eq!(
            carry_forward(&p, balance, period),
            want,
            "month {month:?}, year {year:?}, {balance} at {period:?} end"
        );
    }
}

#[test]
fn summary_says_the_rules_in_plain_words() {
    let cases = [
        (
            rules((false, 0.0), (false, 0.0)),
            "Unused leave lapses each month.",
        ),
        (
            rules((true, 0.0), (false, 0.0)),
            "Unused leave carries to the next month (all of it). It lapses at leave year end.",
        ),
        (
            rules((true, 2.0), (true, 5.0)),
            "Unused leave carries to the next month (up to 2 day(s)). At leave year end it carries into the next year (up to 5 day(s)); the rest lapses.",
        ),
    ];
    for (input, want) in cases {
        assert_eq!(carry_summary(&input), want);
    }
}

/// A fresh database, today pinned to `today`, with one agency on `input` and one employee who
/// joined on `joined`.
fn setup(input: &PolicyInput, today: &str, joined: &str) -> (tempfile::TempDir, Db, i64) {
    let tmp = tempfile::tempdir().unwrap();
    let db = Db::create(&tmp.path().join("worksy.sqlite")).unwrap();
    db.set_today(Some(d(today)));
    let agency = db
        .create_agency(&AgencyInput {
            name: "Agency".into(),
            agency_number: String::new(),
        })
        .unwrap();
    db.create_leave_policy(agency.id, input).unwrap();
    let e = employee(&db, agency.id, "asha@example.com", joined);
    (tmp, db, e)
}

fn employee(db: &Db, agency: i64, email: &str, joined: &str) -> i64 {
    db.create_employee(&EmployeeInput {
        full_name: email.into(),
        email: email.into(),
        phone: "9876543210".into(),
        agency_id: Some(agency),
        date_of_joining: joined.into(),
        ..EmployeeInput::default()
    })
    .unwrap()
    .employee
    .id
}

fn balance(db: &Db, e: i64, date: &str) -> f64 {
    db.paid_leave_balance(e, d(date)).unwrap().unwrap().balance
}

fn lapsed(db: &Db, e: i64, date: &str) -> f64 {
    db.paid_leave_balance(e, d(date)).unwrap().unwrap().lapsed
}

/// The employee's `LAPSE` entries as (date, amount), netted per date, without those netting
/// to 0.
fn lapses(db: &Db, e: i64) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for t in db
        .select::<LeaveTransaction>("employee_id = ?1 AND type = 'LAPSE'", [e])
        .unwrap()
    {
        assert!(
            t.remarks
                .as_deref()
                .unwrap()
                .starts_with("Unused leave lapsed"),
            "{t:?}"
        );
        match out.iter_mut().find(|(date, _)| *date == t.date.to_string()) {
            Some((_, a)) => *a += t.amount,
            None => out.push((t.date.to_string(), t.amount)),
        }
    }
    out.retain(|(_, a)| a.abs() > 1e-9);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Writes everything due up to the pinned today (a balance query only looks).
fn materialize(db: &Db, e: i64, date: &str) {
    let m = Mark {
        employee_id: e,
        status: S::PaidLeave,
        attendance_type: None,
        remarks: None,
    };
    db.mark_attendance(d(date), &[m], "admin").unwrap();
}

fn mark(db: &Db, e: i64, date: &str, status: S) -> worksy_core::models::AttendanceRecord {
    let m = Mark {
        employee_id: e,
        status,
        attendance_type: None,
        remarks: None,
    };
    db.mark_attendance(d(date), &[m], "admin")
        .unwrap()
        .pop()
        .unwrap()
}

#[test]
fn no_carry_lapses_every_month() {
    let (_t, db, e) = setup(
        &rules((false, 0.0), (false, 0.0)),
        "2026-03-15",
        "2025-01-01",
    );
    // The last day still has the month's leave; it lapses after it.
    assert_eq!(balance(&db, e, "2025-01-31"), 1.0);
    assert_eq!(balance(&db, e, "2025-02-01"), 1.0);
    assert_eq!(lapsed(&db, e, "2025-02-01"), 1.0);
    assert_eq!(lapsed(&db, e, "2025-12-31"), 11.0);
    assert_eq!(balance(&db, e, "2026-01-01"), 1.0);
    assert_eq!(lapsed(&db, e, "2026-03-15"), 2.0);
    // Only looking writes nothing.
    assert!(lapses(&db, e).is_empty());
}

#[test]
fn monthly_uncapped_without_yearly_lapses_at_year_end() {
    let (_t, db, e) = setup(
        &rules((true, 0.0), (false, 0.0)),
        "2026-03-15",
        "2025-01-01",
    );
    assert_eq!(balance(&db, e, "2025-12-31"), 12.0);
    assert_eq!(balance(&db, e, "2026-01-01"), 1.0);
    materialize(&db, e, "2026-03-02");
    assert_eq!(lapses(&db, e), [("2025-12-31".into(), -12.0)]);
}

#[test]
fn monthly_capped_lapses_the_excess_each_month() {
    let (_t, db, e) = setup(
        &rules((true, 2.0), (false, 0.0)),
        "2026-03-15",
        "2025-01-01",
    );
    assert_eq!(balance(&db, e, "2025-02-28"), 2.0);
    assert_eq!(balance(&db, e, "2025-03-31"), 3.0);
    assert_eq!(balance(&db, e, "2025-04-01"), 3.0, "2 carried + April");
    assert_eq!(balance(&db, e, "2026-01-01"), 1.0);
    materialize(&db, e, "2026-03-02");
    let l = lapses(&db, e);
    assert_eq!(l.first(), Some(&("2025-03-31".into(), -1.0)));
    assert_eq!(l.len(), 10, "March to November, then the year end");
    assert_eq!(l.last(), Some(&("2025-12-31".into(), -3.0)));
}

#[test]
fn monthly_and_yearly_uncapped_carries_everything() {
    let (_t, db, e) = setup(&rules((true, 0.0), (true, 0.0)), "2026-03-15", "2025-01-01");
    assert_eq!(balance(&db, e, "2026-01-01"), 13.0);
    materialize(&db, e, "2026-03-02");
    assert!(lapses(&db, e).is_empty());
}

#[test]
fn monthly_and_yearly_capped() {
    let (_t, db, e) = setup(&rules((true, 0.0), (true, 5.0)), "2026-03-15", "2025-01-01");
    assert_eq!(balance(&db, e, "2025-12-31"), 12.0);
    assert_eq!(balance(&db, e, "2026-01-01"), 6.0);
    materialize(&db, e, "2026-03-02");
    assert_eq!(lapses(&db, e), [("2025-12-31".into(), -7.0)]);

    // The last month's cap lapses first, then the year's carry is what is left.
    let (_t, db, e) = setup(&rules((true, 2.0), (true, 5.0)), "2026-03-15", "2025-01-01");
    assert_eq!(balance(&db, e, "2025-12-31"), 3.0);
    assert_eq!(balance(&db, e, "2026-01-01"), 3.0, "2 carried + January");
    materialize(&db, e, "2026-03-02");
    let carried: f64 = db
        .select::<LeaveTransaction>("employee_id = ?1 AND type = 'CARRY_FORWARD'", [e])
        .unwrap()
        .iter()
        .map(|t| t.amount)
        .sum();
    assert_eq!(carried, 2.0);
    assert_eq!(
        lapses(&db, e)
            .iter()
            .find(|(d, _)| d == "2025-12-31")
            .unwrap()
            .1,
        -1.0
    );
}

#[test]
fn leave_year_crossing_calendar_years() {
    let mut input = rules((true, 0.0), (true, 3.0));
    (input.leave_year_start_month, input.leave_year_end_month) = (4, 3);
    let (_t, db, e) = setup(&input, "2026-06-15", "2025-04-01");
    assert_eq!(balance(&db, e, "2026-03-31"), 12.0);
    assert_eq!(balance(&db, e, "2026-04-01"), 4.0, "3 carried + April");
    materialize(&db, e, "2026-06-01");
    assert_eq!(lapses(&db, e), [("2026-03-31".into(), -9.0)]);
    let lapse = db
        .select::<LeaveTransaction>("employee_id = ?1 AND type = 'LAPSE'", [e])
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!((lapse.kind, lapse.year), (T::Lapse, 2026));
}

#[test]
fn paid_leave_past_the_post_lapse_balance_is_loss_of_pay() {
    let (_t, db, e) = setup(
        &rules((false, 0.0), (false, 0.0)),
        "2026-03-15",
        "2025-01-01",
    );
    // The month's last day is still covered, so nothing is left to lapse.
    let jan = mark(&db, e, "2025-01-31", S::PaidLeave);
    assert_eq!(jan.loss_of_pay, 0.0);
    // February's one day: the first is covered, the second is loss of pay.
    mark(&db, e, "2025-02-10", S::PaidLeave);
    assert_eq!(mark(&db, e, "2025-02-11", S::PaidLeave).loss_of_pay, 1.0);
    let l = lapses(&db, e);
    assert!(
        l.iter()
            .all(|(d, _)| d != "2025-01-31" && d != "2025-02-28"),
        "no lapse from a used-up balance: {l:?}"
    );
    // March lapses unused.
    assert!(l.contains(&("2025-03-31".into(), -1.0)));
}

#[test]
fn a_correction_in_an_open_rule_period_reconciles_its_lapse() {
    let (_t, db, e) = setup(
        &rules((true, 0.0), (false, 0.0)),
        "2026-03-15",
        "2025-01-01",
    );
    let r = mark(&db, e, "2025-06-10", S::PaidLeave);
    assert_eq!(lapses(&db, e), [("2025-12-31".into(), -11.0)]);
    db.delete_attendance(r.id, "admin").unwrap();
    assert_eq!(lapses(&db, e), [("2025-12-31".into(), -12.0)]);
}

#[test]
fn a_policy_edit_applies_from_this_month_and_leaves_closed_months_alone() {
    let (_t, db, e) = setup(&rules((true, 0.0), (true, 0.0)), "2026-03-15", "2025-01-01");
    let agency = db.select::<Employee>("id = ?1", [e]).unwrap()[0].agency_id;
    // Never looked at before the edit: brought up to date under the old rules.
    let quiet = employee(&db, agency, "ravi@example.com", "2025-01-01");
    materialize(&db, e, "2026-03-02");
    let p = db.active_policy(agency).unwrap().unwrap();
    let edited = db
        .update_leave_policy(p.id, &rules((false, 0.0), (false, 0.0)))
        .unwrap();
    assert_eq!(edited.carry_rules_from, Some(d("2026-03-01")));

    for who in [e, quiet] {
        let carried: f64 = db
            .select::<LeaveTransaction>("employee_id = ?1 AND type = 'CARRY_FORWARD'", [who])
            .unwrap()
            .iter()
            .map(|t| t.amount)
            .sum();
        assert_eq!(carried, 12.0, "employee {who}: 2025's carry kept");
    }
    // January and February keep rolling; March is the first month under the new rule.
    assert_eq!(balance(&db, quiet, "2026-03-31"), 15.0);
    assert_eq!(balance(&db, quiet, "2026-04-01"), 1.0);
    db.set_today(Some(d("2026-05-02")));
    materialize(&db, e, "2026-05-01");
    assert_eq!(
        lapses(&db, e),
        [("2026-03-31".into(), -14.0), ("2026-04-30".into(), -1.0)],
        "one PL day taken in March"
    );

    // A same-rules edit keeps the date; editing rules back starts from the new month.
    let again = db
        .update_leave_policy(p.id, &rules((false, 0.0), (false, 0.0)))
        .unwrap();
    assert_eq!(again.carry_rules_from, Some(d("2026-03-01")));
    let back = db
        .update_leave_policy(p.id, &rules((true, 0.0), (true, 0.0)))
        .unwrap();
    assert_eq!(back.carry_rules_from, Some(d("2026-05-01")));
    assert_eq!(lapses(&db, e).len(), 2, "March and April stay as they were");
}

#[test]
fn year_carry_needs_month_carry() {
    let tmp = tempfile::tempdir().unwrap();
    let db = Db::create(&tmp.path().join("worksy.sqlite")).unwrap();
    let a = db
        .create_agency(&AgencyInput {
            name: "A".into(),
            agency_number: String::new(),
        })
        .unwrap();
    for (input, want) in [
        (
            rules((false, 0.0), (true, 0.0)),
            "Yearly carry forward needs monthly carry forward",
        ),
        (
            rules((true, -1.0), (true, 0.0)),
            "Max monthly carry forward must be 0 or more",
        ),
    ] {
        match db.create_leave_policy(a.id, &input) {
            Err(worksy_core::Error::Refused(m)) => assert_eq!(m, want),
            other => panic!("{other:?}"),
        }
    }
}

/// Every fixture employee's balance on a few days, with the fixture's policies as they are,
/// with yearly carry off and with a yearly cap of 2, matches what the app gave before the
/// migration added the month rules.
#[test]
fn fixture_balances_are_unchanged_by_the_migration() {
    let want = include_str!("fixture_balances.txt");
    let mut checked = 0;
    for (variant, sql) in [
        ("as_is", ""),
        ("off", "UPDATE agency_leave_policies SET carry_forward = 0"),
        (
            "cap2",
            "UPDATE agency_leave_policies SET max_carry_forward = 2",
        ),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("worksy.sqlite");
        std::fs::copy(FIXTURE, &path).unwrap();
        let db = Db::open(&path).unwrap();
        db.set_today(Some(d("2026-12-02")));
        db.conn().execute_batch(sql).unwrap();
        for p in db.all::<AgencyLeavePolicy>().unwrap() {
            assert!(p.month_carry_forward);
            assert_eq!((p.max_month_carry_forward, p.carry_rules_from), (0.0, None));
        }
        for line in want.lines().filter(|l| l.starts_with(variant)) {
            let f: Vec<&str> = line.split(' ').collect();
            let got = db
                .paid_leave_balance(f[1].parse().unwrap(), d(f[2]))
                .unwrap()
                .map_or("-".to_owned(), |b| format!("{:?}", b.balance));
            assert_eq!(got, f[3], "{line}");
            checked += 1;
        }
    }
    assert_eq!(checked, 414);
}

/// Comp off (#14) is its own ledger: it never lapses or carries forward, and a credit or a
/// comp-off day leaves the paid-leave lapses and carry-forwards exactly as they were.
#[test]
fn comp_off_does_not_change_carry_forward_or_lapses() {
    use worksy_core::models::LedgerKind;
    let input = rules((true, 2.0), (true, 5.0));
    let run = |with_comp_off: bool| {
        let (t, db, e) = setup(&input, "2026-03-15", "2025-01-01");
        if with_comp_off {
            db.credit_comp_off(e, d("2025-03-15"), 3.0, "Worked Sunday", "admin")
                .unwrap();
            db.credit_comp_off(e, d("2025-12-20"), 2.0, "Worked Sunday", "admin")
                .unwrap();
            mark(&db, e, "2025-06-02", S::CompOff);
        }
        materialize(&db, e, "2026-03-02");
        let carried: Vec<(String, f64)> = db
            .select::<LeaveTransaction>("employee_id = ?1 AND type = 'CARRY_FORWARD'", [e])
            .unwrap()
            .iter()
            .map(|t| (t.date.to_string(), t.amount))
            .collect();
        let pl = db
            .select::<LeaveTransaction>(
                "employee_id = ?1 AND type IN ('LAPSE', 'CARRY_FORWARD')",
                [e],
            )
            .unwrap();
        assert!(pl.iter().all(|t| t.ledger_kind == LedgerKind::PaidLeave));
        let balances: Vec<f64> = ["2025-03-31", "2025-12-31", "2026-01-01", "2026-03-15"]
            .iter()
            .map(|day| balance(&db, e, day))
            .collect();
        let comp_off = db.comp_off_balance(e, d("2026-03-15")).unwrap();
        (t, lapses(&db, e), carried, balances, comp_off)
    };
    let (_a, lapses_without, carried_without, balances_without, _) = run(false);
    let (_b, lapses_with, carried_with, balances_with, comp_off) = run(true);
    assert!(!lapses_without.is_empty() && !carried_without.is_empty());
    assert_eq!(lapses_with, lapses_without);
    assert_eq!(carried_with, carried_without);
    assert_eq!(balances_with, balances_without);
    assert_eq!(comp_off, 4.0, "5 credited, 1 taken, nothing lapsed");
}

/// The leave page's year balance (#13) counts lapses: available and the year-end projection
/// take them off, and the ledger lists them.
#[test]
fn year_balance_projection_and_ledger_count_lapses() {
    let (_t, db, e) = setup(
        &rules((false, 0.0), (false, 0.0)),
        "2026-03-15",
        "2025-01-01",
    );
    let b = db.leave_balance(e, 2026).unwrap();
    assert_eq!(
        (b.accrued, b.lapsed, b.available, b.projected_year_end),
        (3.0, 2.0, 1.0, 0.0),
        "January and February lapsed; March is left; with no carry every later month end lapses \
         its accrual too, so nothing is left at year end"
    );
    let ledger: Vec<(T, String, f64)> = db
        .leave_ledger(e, 2026)
        .unwrap()
        .iter()
        .filter(|t| t.kind == T::Lapse)
        .map(|t| (t.kind, t.date.to_string(), t.amount))
        .collect();
    assert_eq!(
        ledger,
        [
            (T::Lapse, "2026-01-31".into(), -1.0),
            (T::Lapse, "2026-02-28".into(), -1.0),
        ]
    );

    let last = db.leave_balance(e, 2025).unwrap();
    assert_eq!(
        (
            last.accrued,
            last.lapsed,
            last.available,
            last.projected_year_end
        ),
        (12.0, 12.0, 0.0, 0.0)
    );
}

/// The projection models the month cap and the year rule over the months still to come (#143):
/// March's 3 days lapse down to the cap of 2 and so does every later month, then year end keeps
/// what the year rule lets through.
#[test]
fn projection_applies_future_month_cap_and_year_rule() {
    let (_t, db, e) = setup(&rules((true, 2.0), (true, 0.0)), "2026-03-15", "2025-01-01");
    let b = db.leave_balance(e, 2026).unwrap();
    assert_eq!(
        (b.lapsed, b.available),
        (2.0, 3.0),
        "2 carried in; January and February lapsed 1 each"
    );
    assert_eq!(
        b.projected_year_end, 2.0,
        "2 carried in + 12 accrue - 2 lapsed; 1 more lapses at each of the 10 month ends from March"
    );
}

#[test]
fn mid_month_transfer_respects_historical_carry_rules_and_diff_leave_years() {
    // 1. Different carry rules: A lapses monthly, B carries monthly.
    // Transfer effective Nov 16 -> Oct 31 lapsed under A; Nov 30 carries under B!
    let (_t, db, e) = setup(
        &rules((false, 0.0), (false, 0.0)),
        "2026-12-15",
        "2026-10-01",
    );
    let agency_b = db
        .create_agency(&AgencyInput {
            name: "Carry B".into(),
            agency_number: String::new(),
        })
        .unwrap()
        .id;
    db.create_leave_policy(agency_b, &rules((true, 0.0), (true, 0.0)))
        .unwrap();
    db.transfer_employee(
        e,
        agency_b,
        d("2026-11-16"),
        TransferMode::CarryOver,
        "admin",
    )
    .unwrap();
    // Oct accrued 1.0 and lapsed on Oct 31 under A. Nov accrued 1.0 under A and carried on
    // Nov 30 under B + Dec accrued 1.0 under B = 2.0 on Dec 15!
    assert_eq!(balance(&db, e, "2026-10-31"), 1.0);
    assert_eq!(balance(&db, e, "2026-11-15"), 1.0);
    assert_eq!(balance(&db, e, "2026-12-15"), 2.0);
    mark(&db, e, "2026-12-05", S::PaidLeave);
    assert_eq!(lapses(&db, e), [("2026-10-31".into(), -1.0)]);

    // 2. Different leave years: A is Jan-Dec, B is Apr-Mar.
    // E joins 2026-01-01 in A (1/mo, carries), transfers to B (2/mo, Apr-Mar) on 2026-11-16.
    // Jan-Nov = 11.0 carried into B's Apr-Mar cycle without dropping Jan-Mar!
    let (_t2, db2, e2) = setup(&rules((true, 0.0), (true, 0.0)), "2026-12-15", "2026-01-01");
    let mut b_apr_mar = rules((true, 0.0), (true, 0.0));
    b_apr_mar.leaves_per_month = 2.0;
    (
        b_apr_mar.leave_year_start_month,
        b_apr_mar.leave_year_end_month,
    ) = (4, 3);
    let agency_b2 = db2
        .create_agency(&AgencyInput {
            name: "AprMar B".into(),
            agency_number: String::new(),
        })
        .unwrap()
        .id;
    db2.create_leave_policy(agency_b2, &b_apr_mar).unwrap();
    db2.transfer_employee(
        e2,
        agency_b2,
        d("2026-11-16"),
        TransferMode::CarryOver,
        "admin",
    )
    .unwrap();
    assert_eq!(balance(&db2, e2, "2026-11-15"), 11.0);
    assert_eq!(balance(&db2, e2, "2026-11-20"), 11.0);
    assert_eq!(balance(&db2, e2, "2026-12-15"), 13.0);
}

fn agency_b(db: &Db) -> i64 {
    let b = db
        .create_agency(&AgencyInput {
            name: "Fresh B".into(),
            agency_number: String::new(),
        })
        .unwrap()
        .id;
    db.create_leave_policy(b, &rules((true, 0.0), (true, 0.0)))
        .unwrap();
    b
}

#[test]
fn start_afresh_transfer_resets_usable_balance_but_keeps_old_ledger() {
    // A carries monthly and yearly; Jan-Nov 1 = 11 accrued by Nov 15.
    let (_t, db, e) = setup(&rules((true, 0.0), (true, 0.0)), "2026-12-15", "2026-01-01");
    let b = agency_b(&db);
    db.transfer_employee(e, b, d("2026-11-16"), TransferMode::StartAfresh, "admin")
        .unwrap();
    let ledger = |db: &Db| -> Vec<(String, f64)> {
        let mut rows: Vec<_> = db
            .select::<LeaveTransaction>("employee_id = ?1 AND date < '2026-11-16'", [e])
            .unwrap()
            .into_iter()
            .map(|t| (t.date.to_string(), t.amount))
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        rows
    };
    // Old agency's balance stays readable for dates before the transfer.
    assert_eq!(balance(&db, e, "2026-11-15"), 11.0);
    // New agency: nothing usable on the transfer date, then only its own accrual.
    assert_eq!(balance(&db, e, "2026-11-16"), 0.0);
    assert_eq!(balance(&db, e, "2026-11-30"), 0.0);
    assert_eq!(balance(&db, e, "2026-12-15"), 1.0);
    // No carry-forward row was written on the transfer date.
    assert!(
        db.select::<LeaveTransaction>(
            "employee_id = ?1 AND type = 'CARRY_FORWARD' AND date = '2026-11-16'",
            [e]
        )
        .unwrap()
        .is_empty()
    );
    // PL on the transfer day finds no balance: it is loss of pay, and the old ledger is untouched.
    let r = mark(&db, e, "2026-11-20", S::PaidLeave);
    assert_eq!(r.loss_of_pay, 1.0);
    let old = ledger(&db);
    assert_eq!(old.len(), 11);
    assert_eq!(old.iter().map(|r| r.1).sum::<f64>(), 11.0);
}

#[test]
fn carry_over_transfer_keeps_balance_on_the_transfer_date() {
    let (_t, db, e) = setup(&rules((true, 0.0), (true, 0.0)), "2026-12-15", "2026-01-01");
    let b = agency_b(&db);
    db.transfer_employee(e, b, d("2026-11-16"), TransferMode::CarryOver, "admin")
        .unwrap();
    assert_eq!(balance(&db, e, "2026-11-16"), 11.0);
    assert_eq!(balance(&db, e, "2026-12-15"), 12.0);
}

#[test]
fn start_afresh_on_a_new_leave_year_day_does_not_carry_the_old_balance() {
    let (_t, db, e) = setup(&rules((true, 0.0), (true, 0.0)), "2027-01-20", "2026-01-01");
    let b = agency_b(&db);
    db.transfer_employee(e, b, d("2027-01-01"), TransferMode::StartAfresh, "admin")
        .unwrap();
    assert_eq!(balance(&db, e, "2026-12-31"), 12.0);
    assert_eq!(balance(&db, e, "2027-01-20"), 1.0);
}

#[test]
fn carry_over_after_start_afresh_does_not_double_count() {
    let (_t, db, e) = setup(&rules((true, 0.0), (true, 0.0)), "2026-12-15", "2026-01-01");
    let b = agency_b(&db);
    db.transfer_employee(e, b, d("2026-05-16"), TransferMode::StartAfresh, "admin")
        .unwrap();
    // B gives Jun, Jul and Aug accruals before the next move.
    let mut apr_mar = rules((true, 0.0), (true, 0.0));
    (apr_mar.leave_year_start_month, apr_mar.leave_year_end_month) = (4, 3);
    let c = db
        .create_agency(&AgencyInput {
            name: "AprMar C".into(),
            agency_number: String::new(),
        })
        .unwrap()
        .id;
    db.create_leave_policy(c, &apr_mar).unwrap();
    db.transfer_employee(e, c, d("2026-08-16"), TransferMode::CarryOver, "admin")
        .unwrap();
    assert_eq!(balance(&db, e, "2026-08-15"), 3.0);
    assert_eq!(balance(&db, e, "2026-08-16"), 3.0);
}
