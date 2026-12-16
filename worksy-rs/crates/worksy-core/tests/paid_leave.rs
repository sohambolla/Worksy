//! Paid-leave reconciliation with loss of pay (#12) through the core facade: paid leave and
//! HDPL take what the balance covers, the rest is loss of pay; changes and deletes reconcile
//! in the same transaction as the record and its history.

use worksy_core::models::{AttendanceRecord, AttendanceStatus as S, Date, LeaveTransaction};
use worksy_core::{AgencyInput, DayCount, Db, EmployeeInput, Mark, PolicyInput};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

/// A fresh database, today pinned to 2026-12-02, with one agency whose policy accrues
/// `per_month` from January to December, and one employee who joined on 2026-01-01.
fn setup(per_month: f64) -> (tempfile::TempDir, Db, i64) {
    let tmp = tempfile::tempdir().unwrap();
    let db = Db::create(&tmp.path().join("worksy.sqlite")).unwrap();
    db.set_today(Some(d("2026-12-02")));
    let agency = db
        .create_agency(&AgencyInput {
            name: "Agency".into(),
            agency_number: String::new(),
        })
        .unwrap();
    db.create_leave_policy(
        agency.id,
        &PolicyInput {
            leaves_per_month: per_month,
            leave_year_start_month: 1,
            leave_year_end_month: 12,
            carry_forward: false,
            max_carry_forward: 0.0,
            ..PolicyInput::default()
        },
    )
    .unwrap();
    let e = employee(&db, "Asha Rao", "asha@example.com", Some(agency.id));
    (tmp, db, e)
}

fn employee(db: &Db, name: &str, email: &str, agency: Option<i64>) -> i64 {
    db.create_employee(&EmployeeInput {
        full_name: name.into(),
        email: email.into(),
        phone: "9876543210".into(),
        agency_id: agency,
        agency_name: "No Policy".into(),
        date_of_joining: "2026-01-01".into(),
        ..EmployeeInput::default()
    })
    .unwrap()
    .employee
    .id
}

fn mark(db: &Db, id: i64, date: &str, status: S) -> worksy_core::Result<Vec<AttendanceRecord>> {
    let m = Mark {
        employee_id: id,
        status,
        attendance_type: None,
        remarks: None,
    };
    db.mark_attendance(d(date), &[m], "admin")
}

fn record(db: &Db, id: i64, date: &str) -> AttendanceRecord {
    db.select::<AttendanceRecord>("employee_id = ?1 AND date = ?2", (id, date))
        .unwrap()
        .pop()
        .unwrap()
}

/// The record's linked ledger entries, net.
fn deducted(db: &Db, r: &AttendanceRecord) -> f64 {
    db.select::<LeaveTransaction>("attendance_record_id = ?1", [r.id])
        .unwrap()
        .iter()
        .map(|t| t.amount)
        .sum()
}

/// (status, loss of pay, net ledger) of the employee's record on `date`.
fn state(db: &Db, id: i64, date: &str) -> (S, f64, f64) {
    let r = record(db, id, date);
    (r.status, r.loss_of_pay, deducted(db, &r))
}

#[test]
fn paid_leave_past_the_balance_is_loss_of_pay_not_refused() {
    let (_t, db, e) = setup(0.25);
    mark(&db, e, "2026-01-15", S::PaidLeave).unwrap();
    assert_eq!(state(&db, e, "2026-01-15"), (S::PaidLeave, 0.75, -0.25));
    mark(&db, e, "2026-01-16", S::PaidLeave).unwrap();
    assert_eq!(
        state(&db, e, "2026-01-16"),
        (S::PaidLeave, 1.0, 0.0),
        "no deduction"
    );
    assert_eq!(
        db.paid_leave_balance(e, d("2026-01-31"))
            .unwrap()
            .map(|b| b.balance),
        Some(0.0)
    );
}

#[test]
fn hdpl_deducts_half_and_a_short_balance_is_loss_of_pay() {
    let (_t, db, e) = setup(1.0);
    mark(&db, e, "2026-01-05", S::HalfDayPl).unwrap();
    mark(&db, e, "2026-01-06", S::HalfDayPl).unwrap();
    mark(&db, e, "2026-01-07", S::HalfDayPl).unwrap();
    assert_eq!(state(&db, e, "2026-01-05"), (S::HalfDayPl, 0.0, -0.5));
    assert_eq!(state(&db, e, "2026-01-06"), (S::HalfDayPl, 0.0, -0.5));
    assert_eq!(
        state(&db, e, "2026-01-07"),
        (S::HalfDayPl, 0.5, 0.0),
        "zero balance"
    );

    let (_t, db, e) = setup(0.25);
    mark(&db, e, "2026-01-05", S::HalfDayPl).unwrap();
    assert_eq!(
        state(&db, e, "2026-01-05"),
        (S::HalfDayPl, 0.25, -0.25),
        "0.25 left"
    );
}

#[test]
fn switching_pl_hdpl_and_half_day_reconciles_the_difference() {
    let (_t, db, e) = setup(1.0);
    let day = "2026-01-10";
    let steps = [
        (S::PaidLeave, 0.0, -1.0),
        (S::HalfDayPl, 0.0, -0.5),
        (S::HalfDay, 0.5, 0.0),
        (S::HalfDayPl, 0.0, -0.5),
        (S::PaidLeave, 0.0, -1.0),
        (S::Present, 0.0, 0.0),
        (S::Absent, 1.0, 0.0),
    ];
    for (status, lop, net) in steps {
        mark(&db, e, day, status).unwrap();
        assert_eq!(state(&db, e, day), (status, lop, net), "{status:?}");
    }
    // PL -> HDPL and HDPL -> half day refund 0.5 each, PL -> present the whole day.
    let refunds: Vec<f64> = db
        .select::<LeaveTransaction>("type = 'ADJUSTMENT'", [])
        .unwrap()
        .iter()
        .map(|t| t.amount)
        .collect();
    assert_eq!(refunds, [0.5, 0.5, 1.0]);
}

#[test]
fn freeing_balance_covers_a_later_loss_of_pay_day_and_taking_it_back_does_not() {
    let (_t, db, e) = setup(1.0);
    mark(&db, e, "2026-01-10", S::PaidLeave).unwrap();
    mark(&db, e, "2026-01-20", S::PaidLeave).unwrap();
    assert_eq!(state(&db, e, "2026-01-20"), (S::PaidLeave, 1.0, 0.0));

    // Deleting the 10th frees the day for the 20th.
    let tenth = record(&db, e, "2026-01-10");
    db.delete_attendance(tenth.id, "admin").unwrap();
    assert_eq!(deducted(&db, &tenth), 0.0, "refunded");
    assert_eq!(state(&db, e, "2026-01-20"), (S::PaidLeave, 0.0, -1.0));

    // Marking the 10th again takes it back: the earlier day comes first.
    mark(&db, e, "2026-01-10", S::PaidLeave).unwrap();
    assert_eq!(state(&db, e, "2026-01-10"), (S::PaidLeave, 0.0, -1.0));
    assert_eq!(state(&db, e, "2026-01-20"), (S::PaidLeave, 1.0, 0.0));
}

#[test]
fn a_refused_mark_rolls_back_every_record_history_and_ledger_row() {
    let (_t, db, e) = setup(1.0);
    let other = employee(&db, "No Policy", "np@example.com", None);
    let count = |table: &str| -> i64 {
        db.conn()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    };
    let before = [
        "attendance_records",
        "attendance_history",
        "leave_transactions",
    ]
    .map(count);
    let marks = [e, other].map(|id| Mark {
        employee_id: id,
        status: S::PaidLeave,
        attendance_type: None,
        remarks: None,
    });
    let err = db
        .mark_attendance(d("2026-01-10"), &marks, "admin")
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "No active leave policy for No Policy's agency"
    );
    let after = [
        "attendance_records",
        "attendance_history",
        "leave_transactions",
    ]
    .map(count);
    assert_eq!(
        after, before,
        "the first employee's PL and accruals are rolled back too"
    );
}

#[test]
fn opening_balance_and_joining_date_still_refuse() {
    let (_t, db, e) = setup(1.0);
    db.conn()
        .execute(
            "INSERT INTO leave_transactions (employee_id, type, amount, date, year) \
             VALUES (?1, 'OPENING_BALANCE', 5, '2026-03-31', 2026)",
            [e],
        )
        .unwrap();
    assert_eq!(
        mark(&db, e, "2026-03-31", S::HalfDayPl)
            .unwrap_err()
            .to_string(),
        "Paid Leave on or before 2026-03-31 is already included in Asha Rao's imported balance"
    );
    assert_eq!(
        mark(&db, e, "2025-12-31", S::PaidLeave)
            .unwrap_err()
            .to_string(),
        "Paid Leave on or before 2026-03-31 is already included in Asha Rao's imported balance"
    );
    mark(&db, e, "2026-04-02", S::PaidLeave).unwrap();
    assert_eq!(
        state(&db, e, "2026-04-02").1,
        0.0,
        "opening balance covers it"
    );
    assert!(
        db.select::<LeaveTransaction>("type = 'ACCRUAL' AND date <= '2026-03-31'", [])
            .unwrap()
            .is_empty(),
        "no accruals inside the opening balance"
    );
}

#[test]
fn editing_before_the_opening_balance_skips_leave_already_inside_it() {
    let (_t, db, e) = setup(1.0);
    mark(&db, e, "2026-05-11", S::PaidLeave).unwrap();
    db.conn()
        .execute(
            "INSERT INTO leave_transactions (employee_id, type, amount, date, year) \
             VALUES (?1, 'OPENING_BALANCE', 5, '2026-06-30', 2026)",
            [e],
        )
        .unwrap();
    let before = state(&db, e, "2026-05-11");
    mark(&db, e, "2026-05-04", S::Present).unwrap();
    assert_eq!(
        state(&db, e, "2026-05-11"),
        before,
        "the old PL is left alone"
    );
    for date in ["2026-05-12", "2026-06-30"] {
        for status in [S::PaidLeave, S::HalfDayPl] {
            assert_eq!(
                mark(&db, e, date, status).unwrap_err().to_string(),
                "Paid Leave on or before 2026-06-30 is already included in Asha Rao's imported balance",
                "new {status:?} on {date} is still refused"
            );
        }
    }
}

#[test]
fn day_counts_follow_the_pay_rules() {
    let (_t, db, e) = setup(0.25);
    mark(&db, e, "2026-01-05", S::HalfDayPl).unwrap(); // 0.25 covered
    mark(&db, e, "2026-01-06", S::HalfDay).unwrap();
    mark(&db, e, "2026-01-07", S::PaidLeave).unwrap(); // nothing left
    let count = |date| DayCount::of(&record(&db, e, date));
    let hdpl = count("2026-01-05");
    assert_eq!(
        (hdpl.present, hdpl.paid_leave, hdpl.absent),
        (0.5, 0.25, 0.25)
    );
    let half = count("2026-01-06");
    assert_eq!(
        (half.half_day, half.absent, half.payable()),
        (1.0, 0.5, 0.5)
    );
    let pl = count("2026-01-07");
    assert_eq!((pl.paid_leave, pl.absent, pl.payable()), (0.0, 1.0, 0.0));

    let (_t, db, e) = setup(1.0);
    mark(&db, e, "2026-01-05", S::HalfDayPl).unwrap();
    let full = DayCount::of(&record(&db, e, "2026-01-05"));
    assert_eq!(
        (full.present, full.paid_leave, full.payable()),
        (0.5, 0.5, 1.0)
    );
}

#[test]
fn migration_sets_loss_of_pay_for_old_absent_and_half_days() {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), tmp.path(), false).unwrap();
    let db = Db::open(&report.target).unwrap();
    let all = db.all::<AttendanceRecord>().unwrap();
    assert!(all.iter().any(|r| r.status == S::Absent));
    for r in &all {
        let want = match r.status {
            S::Absent => 1.0,
            S::HalfDay => 0.5,
            _ => 0.0,
        };
        assert_eq!(r.loss_of_pay, want, "record {}", r.id);
    }
}

#[test]
fn mid_month_transfer_reconciles_each_period_under_its_own_policy() {
    let (_t, db, e) = setup(1.0);
    let agency_a = db
        .select::<worksy_core::models::Employee>("id = ?1", [e])
        .unwrap()[0]
        .agency_id;
    let policy_a = db.active_policy(agency_a).unwrap().unwrap();
    let agency_b = db
        .create_agency(&AgencyInput {
            name: "Agency B".into(),
            agency_number: String::new(),
        })
        .unwrap()
        .id;
    let policy_b = db
        .create_leave_policy(
            agency_b,
            &PolicyInput {
                leaves_per_month: 2.0,
                leave_year_start_month: 1,
                leave_year_end_month: 12,
                carry_forward: true,
                max_carry_forward: 0.0,
                month_carry_forward: true,
                max_month_carry_forward: 0.0,
            },
        )
        .unwrap();

    // Transfer from A (1/mo) to B (2/mo) effective Nov 16, after Dec 1 accrual was already
    // materialized once under A.
    db.leave_balance(e, 2026).unwrap();
    let dec_accrual_before: f64 = db
        .conn()
        .query_row(
            "SELECT amount FROM leave_transactions WHERE employee_id = ?1 AND type = 'ACCRUAL' AND date = '2026-12-01'",
            [e],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(dec_accrual_before, 1.0);

    // Mark PL on Nov 10 (under A) before transfer, then transfer, then mark PL on Nov 20 (under B).
    mark(&db, e, "2026-11-10", S::PaidLeave).unwrap();
    db.transfer_employee(
        e,
        agency_b,
        d("2026-11-16"),
        worksy_core::models::TransferMode::CarryOver,
        "admin",
    )
    .unwrap();

    // Nov 1 remains 1.0 (A's rate); Dec 1 re-materialized as 2.0 (B's rate).
    let nov_accrual: f64 = db
        .conn()
        .query_row(
            "SELECT amount FROM leave_transactions WHERE employee_id = ?1 AND type = 'ACCRUAL' AND date = '2026-11-01'",
            [e],
            |r| r.get(0),
        )
        .unwrap();
    let dec_accrual_after: f64 = db
        .conn()
        .query_row(
            "SELECT amount FROM leave_transactions WHERE employee_id = ?1 AND type = 'ACCRUAL' AND date = '2026-12-01'",
            [e],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(nov_accrual, 1.0);
    assert_eq!(dec_accrual_after, 2.0);

    // Past day Nov 10 kept A's policy in its ledger remark; Nov 20 uses B's policy and carries
    // forward A's remaining balance (11.0 accrued Jan-Nov - 1.0 used Nov 10 = 10.0 on Nov 20).
    mark(&db, e, "2026-11-20", S::PaidLeave).unwrap();
    let txns = db.all::<LeaveTransaction>().unwrap();
    let nov_10_ded = txns
        .iter()
        .find(|t| t.date == d("2026-11-10") && t.amount < 0.0)
        .unwrap();
    assert!(
        nov_10_ded
            .remarks
            .as_deref()
            .unwrap()
            .contains(&format!("policy #{}", policy_a.id)),
        "{:?}",
        nov_10_ded.remarks
    );
    let nov_20_ded = txns
        .iter()
        .find(|t| t.date == d("2026-11-20") && t.amount < 0.0)
        .unwrap();
    assert!(
        nov_20_ded
            .remarks
            .as_deref()
            .unwrap()
            .contains(&format!("policy #{}", policy_b.id)),
        "{:?}",
        nov_20_ded.remarks
    );

    // Editing a pre-transfer date (Nov 11) AFTER transfer still reconciles against A's policy,
    // and leaves Nov 20 reconciled under B's policy with zero LOP.
    mark(&db, e, "2026-11-11", S::PaidLeave).unwrap();
    let nov_11_ded = db
        .all::<LeaveTransaction>()
        .unwrap()
        .into_iter()
        .find(|t| t.date == d("2026-11-11") && t.amount < 0.0)
        .unwrap();
    assert!(
        nov_11_ded
            .remarks
            .as_deref()
            .unwrap()
            .contains(&format!("policy #{}", policy_a.id)),
        "{:?}",
        nov_11_ded.remarks
    );
    assert_eq!(state(&db, e, "2026-11-11"), (S::PaidLeave, 0.0, -1.0));
    assert_eq!(state(&db, e, "2026-11-20"), (S::PaidLeave, 0.0, -1.0));

    // Year balance: 11 * 1.0 (Jan-Nov under A) + 1 * 2.0 (Dec under B) = 13.0 accrued, 3.0 taken.
    let lb = db.leave_balance(e, 2026).unwrap();
    assert_eq!(
        (lb.accrued, lb.deducted, lb.available, lb.projected_year_end),
        (13.0, 3.0, 10.0, 10.0)
    );
}

#[test]
fn balance_counts_accruals_due_without_writing_them() {
    let (_t, db, e) = setup(1.25);
    assert_eq!(
        db.paid_leave_balance(e, d("2026-03-15"))
            .unwrap()
            .map(|b| b.balance),
        Some(3.75)
    );
    let n: i64 = db
        .conn()
        .query_row("SELECT count(*) FROM leave_transactions", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0, "nothing written");
    mark(&db, e, "2026-03-15", S::HalfDayPl).unwrap();
    assert_eq!(
        db.paid_leave_balance(e, d("2026-03-15"))
            .unwrap()
            .map(|b| b.balance),
        Some(3.25)
    );
}
