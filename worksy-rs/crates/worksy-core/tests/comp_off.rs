//! The comp-off ledger and HDCO (#14) through the core facade, on a temp copy of
//! `oracle/fixture.sqlite`: manual credits and adjustments, comp off and HDCO taking what the
//! comp-off balance covers with the rest loss of pay, and later days rechecked.

use worksy_core::models::{
    AttendanceRecord, AttendanceStatus as S, Date, LeaveTransaction, LeaveTransactionType as T,
    LedgerKind,
};
use worksy_core::{DayCount, Db, Mark};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

/// Employee 3 is active, joined 2025-09-01 and has no comp off.
const E: i64 = 3;

fn fixture() -> (tempfile::TempDir, Db) {
    let tmp = tempfile::tempdir().unwrap();
    let report = worksy_core::migrate(FIXTURE.as_ref(), &tmp.path().join("data"), false).unwrap();
    let db = Db::open(&report.target).unwrap();
    db.set_today(Some(d("2026-12-02")));
    (tmp, db)
}

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

fn mark(db: &Db, date: &str, status: S) -> worksy_core::Result<Vec<AttendanceRecord>> {
    let m = Mark {
        employee_id: E,
        status,
        attendance_type: None,
        remarks: None,
    };
    db.mark_attendance(d(date), &[m], "admin")
}

fn credit(db: &Db, date: &str, days: f64) {
    db.credit_comp_off(E, d(date), days, "Worked a weekly off", "admin")
        .unwrap();
}

fn record(db: &Db, date: &str) -> AttendanceRecord {
    db.select::<AttendanceRecord>("employee_id = ?1 AND date = ?2", (E, date))
        .unwrap()
        .pop()
        .unwrap()
}

/// The record's net entries in `ledger`.
fn net(db: &Db, r: &AttendanceRecord, ledger: &str) -> f64 {
    db.select::<LeaveTransaction>(
        "attendance_record_id = ?1 AND ledger_kind = ?2",
        (r.id, ledger),
    )
    .unwrap()
    .iter()
    .map(|t| t.amount)
    .sum()
}

/// (status, loss of pay, net comp-off entries) of employee 3's record on `date`.
fn state(db: &Db, date: &str) -> (S, f64, f64) {
    let r = record(db, date);
    (r.status, r.loss_of_pay, net(db, &r, "COMP_OFF"))
}

fn balance(db: &Db, date: &str) -> f64 {
    db.comp_off_balance(E, d(date)).unwrap()
}

#[test]
fn migration_keeps_every_old_row_in_the_paid_leave_ledger() {
    let (_t, db) = fixture();
    let all = db.all::<LeaveTransaction>().unwrap();
    assert!(!all.is_empty());
    assert!(all.iter().all(|t| t.ledger_kind == LedgerKind::PaidLeave));
    // Every employee's paid-leave balance is the whole ledger, as before the column existed.
    let sum = |sql: &str, e: i64| -> f64 {
        db.conn()
            .query_row(sql, [e], |r| r.get::<_, Option<f64>>(0))
            .unwrap()
            .unwrap_or(0.0)
    };
    for e in [3, 6, 13, 22, 24] {
        let all = "SELECT sum(amount) FROM leave_transactions WHERE employee_id = ?1";
        let pl = "SELECT sum(amount) FROM leave_transactions WHERE employee_id = ?1 AND ledger_kind = 'PL'";
        assert_eq!(sum(all, e), sum(pl, e), "employee {e}");
        assert_eq!(db.comp_off_balance(e, d("2026-12-31")).unwrap(), 0.0);
    }
}

#[test]
fn comp_off_without_balance_is_loss_of_pay() {
    let (_t, db) = fixture();
    mark(&db, "2026-12-07", S::CompOff).unwrap();
    assert_eq!(state(&db, "2026-12-07"), (S::CompOff, 1.0, 0.0));
    let c = DayCount::of(&record(&db, "2026-12-07"));
    assert_eq!((c.comp_off, c.absent, c.payable()), (0.0, 1.0, 0.0));
}

#[test]
fn comp_off_with_balance_draws_one_day_and_stays_paid() {
    let (_t, db) = fixture();
    credit(&db, "2026-11-29", 1.0);
    mark(&db, "2026-12-07", S::CompOff).unwrap();
    assert_eq!(state(&db, "2026-12-07"), (S::CompOff, 0.0, -1.0));
    assert_eq!(balance(&db, "2026-12-07"), 0.0);
    let c = DayCount::of(&record(&db, "2026-12-07"));
    assert_eq!((c.comp_off, c.absent, c.payable()), (1.0, 0.0, 1.0));
    // The paid-leave ledger is untouched.
    assert_eq!(net(&db, &record(&db, "2026-12-07"), "PL"), 0.0);
    // The next one is loss of pay.
    mark(&db, "2026-12-08", S::CompOff).unwrap();
    assert_eq!(state(&db, "2026-12-08"), (S::CompOff, 1.0, 0.0));
}

#[test]
fn hdco_with_full_partial_and_zero_balance() {
    let (_t, db) = fixture();
    credit(&db, "2026-11-29", 0.75);
    mark(&db, "2026-12-07", S::HalfDayCo).unwrap();
    assert_eq!(state(&db, "2026-12-07"), (S::HalfDayCo, 0.0, -0.5), "full");
    let c = DayCount::of(&record(&db, "2026-12-07"));
    assert_eq!(
        (c.present, c.comp_off, c.absent, c.payable()),
        (0.5, 0.5, 0.0, 1.0)
    );

    mark(&db, "2026-12-08", S::HalfDayCo).unwrap();
    assert_eq!(
        state(&db, "2026-12-08"),
        (S::HalfDayCo, 0.25, -0.25),
        "partial"
    );
    let c = DayCount::of(&record(&db, "2026-12-08"));
    assert_eq!(
        (c.present, c.comp_off, c.absent, c.payable()),
        (0.5, 0.25, 0.25, 0.75)
    );

    mark(&db, "2026-12-09", S::HalfDayCo).unwrap();
    assert_eq!(state(&db, "2026-12-09"), (S::HalfDayCo, 0.5, 0.0), "zero");
    let c = DayCount::of(&record(&db, "2026-12-09"));
    assert_eq!((c.comp_off, c.absent, c.payable()), (0.0, 0.5, 0.5));
    assert_eq!(balance(&db, "2026-12-31"), 0.0);
}

#[test]
fn a_credit_covers_earlier_loss_of_pay_from_its_date_on() {
    let (_t, db) = fixture();
    mark(&db, "2026-12-07", S::CompOff).unwrap();
    mark(&db, "2026-12-10", S::HalfDayCo).unwrap();
    // Dated after the first day: only the later one is covered.
    credit(&db, "2026-12-08", 1.0);
    assert_eq!(state(&db, "2026-12-07"), (S::CompOff, 1.0, 0.0));
    assert_eq!(state(&db, "2026-12-10"), (S::HalfDayCo, 0.0, -0.5));
    // Dated before both: the first day takes what is left, the second keeps its half.
    credit(&db, "2026-12-01", 0.5);
    assert_eq!(state(&db, "2026-12-07"), (S::CompOff, 0.5, -0.5));
    assert_eq!(state(&db, "2026-12-10"), (S::HalfDayCo, 0.0, -0.5));
    assert_eq!(balance(&db, "2026-12-31"), 0.5);
}

#[test]
fn deleting_or_changing_a_comp_off_day_refunds_it_to_later_days() {
    let (_t, db) = fixture();
    credit(&db, "2026-11-29", 1.0);
    mark(&db, "2026-12-07", S::CompOff).unwrap();
    mark(&db, "2026-12-08", S::CompOff).unwrap();
    assert_eq!(state(&db, "2026-12-08"), (S::CompOff, 1.0, 0.0));

    // Changing the first to HDCO frees half a day for the second.
    mark(&db, "2026-12-07", S::HalfDayCo).unwrap();
    assert_eq!(state(&db, "2026-12-07"), (S::HalfDayCo, 0.0, -0.5));
    assert_eq!(state(&db, "2026-12-08"), (S::CompOff, 0.5, -0.5));

    // Deleting it frees the rest.
    let first = record(&db, "2026-12-07");
    db.delete_attendance(first.id, "admin").unwrap();
    assert_eq!(net(&db, &first, "COMP_OFF"), 0.0, "refunded");
    assert_eq!(state(&db, "2026-12-08"), (S::CompOff, 0.0, -1.0));

    // Present takes nothing; the refund is an adjustment linked to the record.
    mark(&db, "2026-12-08", S::Present).unwrap();
    assert_eq!(state(&db, "2026-12-08"), (S::Present, 0.0, 0.0));
    let refund = db.comp_off_history(E).unwrap().pop().expect("the refund");
    assert_eq!(
        (refund.kind, refund.amount, refund.ledger_kind),
        (T::Adjustment, 1.0, LedgerKind::CompOff)
    );
    assert_eq!(balance(&db, "2026-12-31"), 1.0);
}

#[test]
fn switching_between_paid_leave_and_comp_off_moves_ledgers() {
    let (_t, db) = fixture();
    credit(&db, "2026-11-29", 1.0);
    let pl_before = db
        .paid_leave_balance(E, d("2026-12-07"))
        .unwrap()
        .unwrap()
        .balance;
    assert!(pl_before >= 1.0, "employee 3 has paid leave: {pl_before}");
    mark(&db, "2026-12-07", S::PaidLeave).unwrap();
    let r = record(&db, "2026-12-07");
    assert_eq!((net(&db, &r, "PL"), net(&db, &r, "COMP_OFF")), (-1.0, 0.0));
    mark(&db, "2026-12-07", S::CompOff).unwrap();
    assert_eq!((net(&db, &r, "PL"), net(&db, &r, "COMP_OFF")), (0.0, -1.0));
    assert_eq!(
        db.paid_leave_balance(E, d("2026-12-07"))
            .unwrap()
            .map(|b| b.balance),
        Some(pl_before)
    );
    mark(&db, "2026-12-07", S::HalfDayPl).unwrap();
    assert_eq!((net(&db, &r, "PL"), net(&db, &r, "COMP_OFF")), (-0.5, 0.0));
    assert_eq!(balance(&db, "2026-12-07"), 1.0);
}

#[test]
fn adjustments_correct_the_balance_and_never_take_it_below_zero() {
    let (_t, db) = fixture();
    credit(&db, "2026-11-29", 2.0);
    mark(&db, "2026-12-07", S::CompOff).unwrap();
    // A cut dated before the day uncovers it.
    db.adjust_comp_off(E, d("2026-11-30"), -1.5, "Credited twice", "admin")
        .unwrap();
    assert_eq!(state(&db, "2026-12-07"), (S::CompOff, 0.5, -0.5));
    assert_eq!(balance(&db, "2026-12-31"), 0.0);

    // Below zero is refused, and nothing is written.
    let before = db.all::<LeaveTransaction>().unwrap();
    let err = db
        .adjust_comp_off(E, d("2026-12-31"), -0.5, "Oops", "admin")
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "That leaves Employee 3's comp-off balance below 0 (-0.5)"
    );
    assert_eq!(db.all::<LeaveTransaction>().unwrap(), before);
    assert_eq!(state(&db, "2026-12-07"), (S::CompOff, 0.5, -0.5));

    // A positive adjustment covers the day again.
    db.adjust_comp_off(E, d("2026-12-01"), 0.5, "Missed half day", "admin")
        .unwrap();
    assert_eq!(state(&db, "2026-12-07"), (S::CompOff, 0.0, -1.0));
}

#[test]
fn credits_need_days_a_note_and_a_date_after_joining() {
    let (_t, db) = fixture();
    let err = |r: worksy_core::Result<LeaveTransaction>| r.unwrap_err().to_string();
    let on = d("2026-11-29");
    assert_eq!(
        err(db.credit_comp_off(E, on, 0.0, "x", "admin")),
        "Credit at least some comp off: days must be more than 0"
    );
    assert_eq!(
        err(db.credit_comp_off(E, on, -1.0, "x", "admin")),
        "Credit at least some comp off: days must be more than 0"
    );
    assert_eq!(
        err(db.adjust_comp_off(E, on, 0.0, "x", "admin")),
        "An adjustment can't be 0 days"
    );
    assert_eq!(
        err(db.credit_comp_off(E, on, 1.0, "  ", "admin")),
        "Add a note saying why"
    );
    assert_eq!(
        err(db.credit_comp_off(E, d("2025-08-31"), 1.0, "x", "admin")),
        "Employee 3 joined on 2025-09-01: comp off can't be dated before that"
    );
    assert_eq!(
        err(db.credit_comp_off(99_999, on, 1.0, "x", "admin")),
        "Employee not found"
    );
    assert!(db.comp_off_history(E).unwrap().is_empty());
}

#[test]
fn history_and_balances_per_employee() {
    let (_t, db) = fixture();
    credit(&db, "2026-11-29", 1.0);
    db.credit_comp_off(4, d("2026-11-22"), 0.5, "Sunday", "admin")
        .unwrap();
    mark(&db, "2026-12-07", S::CompOff).unwrap();
    credit(&db, "2026-11-01", 1.0);

    let h = db.comp_off_history(E).unwrap();
    let rows: Vec<_> = h
        .iter()
        .map(|t| (t.date.to_string(), t.kind, t.amount))
        .collect();
    assert_eq!(
        rows,
        [
            ("2026-11-01".into(), T::Credit, 1.0),
            ("2026-11-29".into(), T::Credit, 1.0),
            ("2026-12-07".into(), T::Deduction, -1.0),
        ]
    );
    assert_eq!(h[0].remarks.as_deref(), Some("Worked a weekly off"));
    assert_eq!(h[0].created_by.as_deref(), Some("admin"));

    let all = db.comp_off_balances(d("2026-12-31")).unwrap();
    let of = |e: i64| all.iter().find(|b| b.employee_id == e).unwrap().balance;
    assert_eq!((of(3), of(4), of(5)), (1.0, 0.5, 0.0));
    // On a date before the credits.
    let early = db.comp_off_balances(d("2026-10-31")).unwrap();
    assert!(early.iter().all(|b| b.balance == 0.0));
}
