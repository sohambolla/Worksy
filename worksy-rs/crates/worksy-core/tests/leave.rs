//! Leave management through the core facade: balances, the ledger, manual entries and
//! initialize. Manual entries re-run #12's paid-leave reconciliation for the days they affect.

use worksy_core::models::{AttendanceRecord, AttendanceStatus as S, Date, LeaveTransaction};
use worksy_core::{AgencyInput, Db, EmployeeInput, Error, Mark, PolicyInput};

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

/// A fresh database, today 2026-03-10, an agency accruing 1 day a month, one employee who
/// joined 2026-01-01.
fn setup() -> (tempfile::TempDir, Db, i64) {
    let tmp = tempfile::tempdir().unwrap();
    let db = Db::create(&tmp.path().join("worksy.sqlite")).unwrap();
    db.set_today(Some(d("2026-03-10")));
    let agency = db
        .create_agency(&AgencyInput {
            name: "Agency".into(),
            agency_number: String::new(),
        })
        .unwrap();
    db.create_leave_policy(
        agency.id,
        &PolicyInput {
            leaves_per_month: 1.0,
            leave_year_start_month: 1,
            leave_year_end_month: 12,
            carry_forward: false,
            max_carry_forward: 0.0,
            month_carry_forward: true,
            max_month_carry_forward: 0.0,
        },
    )
    .unwrap();
    let e = db
        .create_employee(&EmployeeInput {
            full_name: "Asha Rao".into(),
            email: "asha@example.com".into(),
            phone: "9876543210".into(),
            agency_id: Some(agency.id),
            date_of_joining: "2026-01-01".into(),
            ..EmployeeInput::default()
        })
        .unwrap()
        .employee
        .id;
    (tmp, db, e)
}

fn mark_pl(db: &Db, id: i64, date: &str) {
    let m = Mark {
        employee_id: id,
        status: S::PaidLeave,
        attendance_type: None,
        remarks: None,
    };
    db.mark_attendance(d(date), &[m], "admin").unwrap();
}

fn lop(db: &Db, id: i64, date: &str) -> f64 {
    db.select::<AttendanceRecord>("employee_id = ?1 AND date = ?2", (id, date))
        .unwrap()[0]
        .loss_of_pay
}

fn refusal<T: std::fmt::Debug>(r: worksy_core::Result<T>) -> String {
    match r {
        Err(Error::Refused(m)) => m,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn balance_materializes_this_years_accruals_and_projects_the_year() {
    let (_t, db, e) = setup();
    let b = db.leave_balance(e, 2026).unwrap();
    assert_eq!((b.accrued, b.available), (3.0, 3.0), "January to March");
    assert_eq!((b.eligible_months, b.projected_year_end), (Some(12), 12.0));
    assert_eq!(db.leave_balance(e, 2026).unwrap(), b, "only once");
    let ledger = db.leave_ledger(e, 2026).unwrap();
    assert_eq!(ledger.len(), 3);
    assert_eq!(
        ledger[0].remarks.as_deref(),
        Some("Monthly accrual for January 2026")
    );
}

#[test]
fn a_debit_turns_later_paid_leave_into_loss_of_pay_and_a_credit_covers_it_again() {
    let (_t, db, e) = setup();
    mark_pl(&db, e, "2026-03-05");
    assert_eq!(lop(&db, e, "2026-03-05"), 0.0);
    assert_eq!(
        db.paid_leave_balance(e, d("2026-03-05"))
            .unwrap()
            .map(|b| b.balance),
        Some(2.0)
    );

    // Debit everything before it: the paid leave is no longer covered.
    let t = db
        .deduct_leave(e, 3.0, d("2026-03-02"), "Encashed", "admin")
        .unwrap();
    assert_eq!((t.amount, t.remarks.as_deref()), (-3.0, Some("Encashed")));
    assert_eq!(t.created_by.as_deref(), Some("admin"));
    assert_eq!(lop(&db, e, "2026-03-05"), 1.0);
    assert_eq!(
        db.paid_leave_balance(e, d("2026-03-05"))
            .unwrap()
            .map(|b| b.balance),
        Some(0.0)
    );

    // A credit on the same day as the leave covers it again.
    db.add_accrual(e, 1.5, d("2026-03-05"), "Comp for overtime", "admin")
        .unwrap();
    assert_eq!(lop(&db, e, "2026-03-05"), 0.0);
    // A debit may take only what is left after that day's leave.
    assert_eq!(
        refusal(db.add_adjustment(e, -1.0, d("2026-03-05"), "Correction", "admin")),
        "Insufficient leave balance: 0.50 available, 1.00 required"
    );
    db.add_adjustment(e, -0.5, d("2026-03-05"), "Correction", "admin")
        .unwrap();
    assert_eq!(lop(&db, e, "2026-03-05"), 0.0);

    let b = db.leave_balance(e, 2026).unwrap();
    // The leave was refunded (+1) when it lost cover and deducted again (−1) after.
    assert_eq!((b.accrued, b.deducted, b.adjustments), (4.5, 5.0, 0.5));
    assert_eq!(b.available, 0.0);
}

#[test]
fn a_reason_is_required_and_a_refusal_writes_nothing() {
    let (_t, db, e) = setup();
    db.leave_balance(e, 2026).unwrap();
    let before = db.all::<LeaveTransaction>().unwrap().len();
    assert_eq!(
        refusal(db.add_accrual(e, 1.0, d("2026-03-02"), "  ", "admin")),
        "Give a reason for the leave entry"
    );
    assert_eq!(
        refusal(db.deduct_leave(e, 5.0, d("2026-03-02"), "Too much", "admin")),
        "Insufficient leave balance: 3.00 available, 5.00 required"
    );
    // A manual deduction on a paid-leave day would take it twice: the reconciliation refuses
    // and the entry is rolled back with it.
    mark_pl(&db, e, "2026-03-05");
    let before_pl = db.all::<LeaveTransaction>().unwrap().len();
    assert!(before_pl > before);
    assert_eq!(
        refusal(db.deduct_leave(e, 1.0, d("2026-03-05"), "Twice", "admin")),
        "Leave already deducted for this employee on 2026-03-05"
    );
    db.conn()
        .execute(
            "UPDATE leave_transactions SET type = 'ADJUSTMENT' WHERE attendance_record_id IS NOT NULL",
            [],
        )
        .unwrap();
    assert_eq!(
        refusal(db.deduct_leave(e, 0.5, d("2026-03-05"), "Twice", "admin")),
        "Leave has already been deducted for Asha Rao on 2026-03-05"
    );
    assert_eq!(db.all::<LeaveTransaction>().unwrap().len(), before_pl);
}

#[test]
fn initialize_writes_missing_months_once_and_needs_a_policy() {
    let (_t, db, e) = setup();
    assert_eq!(db.initialize_leaves(e, 2026, "admin").unwrap(), 3);
    assert_eq!(db.initialize_leaves(e, 2026, "admin").unwrap(), 0);
    assert_eq!(db.initialize_leaves(e, 2027, "admin").unwrap(), 0, "future");
    let none = db
        .create_employee(&EmployeeInput {
            full_name: "No Policy".into(),
            email: "np@example.com".into(),
            phone: "9876543211".into(),
            agency_name: "Other".into(),
            date_of_joining: "2026-01-01".into(),
            ..EmployeeInput::default()
        })
        .unwrap()
        .employee
        .id;
    assert_eq!(
        refusal(db.initialize_leaves(none, 2026, "admin")),
        "No active leave policy for this agency"
    );
    let b = db.leave_balance(none, 2026).unwrap();
    assert_eq!((b.leaves_per_month, b.eligible_months), (0.0, None));
}

#[test]
fn balances_search_and_filter_by_agency() {
    let (_t, db, e) = setup();
    let all = db.leave_balances(2026, "", None).unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].employee_id, e);
    assert!(db.leave_balances(2026, "nobody", None).unwrap().is_empty());
    let agency = db.agencies("").unwrap()[0].id;
    assert_eq!(
        db.leave_balances(2026, "asha", Some(agency)).unwrap().len(),
        1
    );
    assert!(
        db.leave_balances(2026, "", Some(agency + 99))
            .unwrap()
            .is_empty()
    );
}

/// Comp-off rows share the ledger table (#14) but never count toward paid leave.
#[test]
fn comp_off_entries_stay_out_of_paid_leave() {
    let (_tmp, db, id) = setup();
    let before = db.leave_balance(id, 2026).unwrap().available;
    let ledger = db.leave_ledger(id, 2026).unwrap().len();
    db.credit_comp_off(id, d("2026-03-02"), 2.0, "Worked Sunday", "admin")
        .unwrap();
    assert_eq!(db.leave_balance(id, 2026).unwrap().available, before);
    assert_eq!(db.leave_ledger(id, 2026).unwrap().len(), ledger);
    db.deduct_leave(id, before, d("2026-03-02"), "Taken", "admin")
        .unwrap();
}

#[test]
fn non_finite_and_huge_amounts_are_refused_and_leave_the_ledger_intact() {
    let (_t, db, e) = setup();
    let ledger = |db: &Db| {
        db.select::<LeaveTransaction>("employee_id = ?1", [e])
            .unwrap()
            .len()
    };
    db.initialize_leaves(e, 2026, "admin").unwrap();
    let before = ledger(&db);
    for amount in [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        1e300,
        -1e300,
        366.5,
    ] {
        assert!(
            matches!(
                db.add_adjustment(e, amount, d("2026-03-05"), "Bad", "admin"),
                Err(Error::Refused(_))
            ),
            "adjustment {amount}"
        );
    }
    assert!(
        db.add_accrual(e, 1e300, d("2026-03-05"), "Bad", "admin")
            .is_err()
    );
    assert_eq!(ledger(&db), before);
    db.leave_balances(2026, "", None).unwrap();
    // The limit itself is allowed.
    db.add_adjustment(e, 366.0, d("2026-03-05"), "Max", "admin")
        .unwrap();
}

/// Regression (#122 / M3): a manual accrual dated on the 1st of a month must add to, not replace,
/// that month's automatic policy accrual.
#[test]
fn manual_accrual_on_the_first_adds_to_monthly_policy_accrual() {
    let (_t, db, e) = setup();
    db.set_today(Some(d("2026-12-10")));
    db.conn()
        .execute(
            "UPDATE employees SET date_of_joining = '2026-12-01' WHERE id = ?1",
            [e],
        )
        .unwrap();

    db.add_accrual(e, 2.0, d("2026-12-01"), "Bonus leave", "admin")
        .unwrap();

    assert_eq!(
        db.paid_leave_balance(e, d("2026-12-06"))
            .unwrap()
            .map(|b| b.balance),
        Some(3.0)
    );

    mark_pl(&db, e, "2026-12-07");
    mark_pl(&db, e, "2026-12-08");
    mark_pl(&db, e, "2026-12-09");
    assert_eq!(lop(&db, e, "2026-12-07"), 0.0);
    assert_eq!(lop(&db, e, "2026-12-08"), 0.0);
    assert_eq!(lop(&db, e, "2026-12-09"), 0.0);

    let b = db.leave_balance(e, 2026).unwrap();
    assert_eq!((b.accrued, b.deducted, b.available), (3.0, 3.0, 0.0));
    assert_eq!(db.initialize_leaves(e, 2026, "admin").unwrap(), 0);
    assert_eq!(db.leave_balance(e, 2026).unwrap(), b);
}

/// `initialize_leaves` and `ensure_policy_accruals` deduplicate only policy accruals and never
/// write a second policy accrual for the same month regardless of call order.
#[test]
fn initialize_and_policy_accruals_never_duplicate_after_manual_accrual_on_first() {
    let (_t, db, e) = setup();
    db.set_today(Some(d("2026-12-10")));
    db.conn()
        .execute(
            "UPDATE employees SET date_of_joining = '2026-12-01' WHERE id = ?1",
            [e],
        )
        .unwrap();

    db.add_accrual(
        e,
        2.0,
        d("2026-12-01"),
        "Monthly accrual lookalike",
        "system",
    )
    .unwrap();

    assert_eq!(db.initialize_leaves(e, 2026, "admin").unwrap(), 1);
    assert_eq!(db.initialize_leaves(e, 2026, "admin").unwrap(), 0);

    let b = db.leave_balance(e, 2026).unwrap();
    assert_eq!((b.accrued, b.available), (3.0, 3.0));

    mark_pl(&db, e, "2026-12-07");
    mark_pl(&db, e, "2026-12-08");
    mark_pl(&db, e, "2026-12-09");
    assert_eq!(lop(&db, e, "2026-12-09"), 0.0);

    let accruals = db
        .select::<LeaveTransaction>(
            "employee_id = ?1 AND type = 'ACCRUAL' AND ledger_kind = 'PL'",
            [e],
        )
        .unwrap();
    assert_eq!(accruals.len(), 2);
}
