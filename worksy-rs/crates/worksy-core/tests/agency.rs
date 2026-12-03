//! Agencies and leave policies through the core facade, on a copy of the fixture.
//! The old `AgencyService` had no Jest tests and `oracle/golden` has no agency cases, so the
//! expectations come from `backend/src/agency`.

use std::path::Path;

use worksy_core::{AgencyInput, Db, Error, PolicyInput};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../oracle/fixture.sqlite"
);

fn fixture_db(dir: &Path) -> Db {
    let report = worksy_core::migrate(Path::new(FIXTURE), dir, false).unwrap();
    Db::open(&report.target).unwrap()
}

fn refusal<T: std::fmt::Debug>(r: worksy_core::Result<T>) -> String {
    match r {
        Err(Error::Refused(m)) => m,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn names(db: &Db, q: &str) -> Vec<String> {
    db.agencies(q)
        .unwrap()
        .into_iter()
        .map(|a| a.name)
        .collect()
}

fn agency(name: &str, number: &str) -> AgencyInput {
    AgencyInput {
        name: name.into(),
        agency_number: number.into(),
    }
}

#[test]
fn lists_and_searches_active_agencies_by_name() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    assert_eq!(
        names(&db, ""),
        ["Agency 3", "Agency 4", "Agency 6", "Agency 9"]
    );
    assert_eq!(names(&db, "  aGeNcY 6 "), ["Agency 6"]);
    assert_eq!(names(&db, "Agency 1"), Vec::<String>::new(), "inactive");
    assert_eq!(names(&db, "%"), Vec::<String>::new(), "no LIKE wildcards");
}

#[test]
fn create_trims_and_refuses_blank_and_duplicate_names() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let a = db.create_agency(&agency("  Acme  ", "  ")).unwrap();
    assert_eq!(
        (a.name.as_str(), a.agency_number, a.active),
        ("Acme", None, true)
    );
    let b = db.create_agency(&agency("Bolt", " AGY-1 ")).unwrap();
    assert_eq!(b.agency_number.as_deref(), Some("AGY-1"));

    assert_eq!(
        refusal(db.create_agency(&agency("   ", ""))),
        "Agency name is required"
    );
    assert_eq!(
        refusal(db.create_agency(&agency("Acme", ""))),
        "Agency \"Acme\" already exists"
    );
    // Deleted agencies keep their name.
    assert_eq!(
        refusal(db.create_agency(&agency("Agency 1", ""))),
        "Agency \"Agency 1\" already exists"
    );
}

#[test]
fn update_changes_name_and_number() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let a = db.update_agency(3, &agency("Agency Three", "")).unwrap();
    assert_eq!((a.name.as_str(), a.agency_number), ("Agency Three", None));
    // Keeping its own name is fine; taking another's is not.
    db.update_agency(3, &agency("Agency Three", "X")).unwrap();
    assert_eq!(
        refusal(db.update_agency(3, &agency("Agency 4", ""))),
        "Agency \"Agency 4\" already exists"
    );
    assert_eq!(
        refusal(db.update_agency(999, &agency("Z", ""))),
        "Agency not found"
    );
    assert_eq!(
        refusal(db.update_agency(3, &agency("", ""))),
        "Agency name is required"
    );
}

#[test]
fn delete_is_soft_and_refused_while_active_employees_are_assigned() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    assert_eq!(
        refusal(db.delete_agency(9)),
        "Cannot delete this agency while 1 active employee is assigned. Reassign or deactivate them first."
    );
    assert_eq!(
        refusal(db.delete_agency(6)),
        "Cannot delete this agency while 16 active employees are assigned. Reassign or deactivate them first."
    );
    // Agency 4 has only an inactive employee.
    let policies_before = db.leave_policies().unwrap().len();
    db.delete_agency(4).unwrap();
    assert_eq!(names(&db, ""), ["Agency 3", "Agency 6", "Agency 9"]);
    assert_eq!(
        db.leave_policies().unwrap().len(),
        policies_before,
        "history kept"
    );
    assert_eq!(refusal(db.delete_agency(4)), "Agency not found");
    assert_eq!(refusal(db.delete_agency(999)), "Agency not found");
}

#[test]
fn new_policy_replaces_the_active_one_and_keeps_history() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let old = db.active_policy(3).unwrap().unwrap();
    let input = PolicyInput {
        leaves_per_month: 1.5,
        leave_year_start_month: 4,
        leave_year_end_month: 3,
        carry_forward: false,
        max_carry_forward: 5.0,
        ..PolicyInput::default()
    };
    let p = db.create_leave_policy(3, &input).unwrap();
    assert_eq!(PolicyInput::from(&p), input);
    assert!(p.active);
    assert_eq!(
        (p.paid_leave_deduction_days, p.allow_negative_balance),
        (1.0, false)
    );
    assert_eq!(db.active_policy(3).unwrap(), Some(p.clone()));

    let all = db.leave_policies().unwrap();
    assert_eq!(all[0].policy, p, "newest first");
    assert_eq!(all[0].agency_name, "Agency 3");
    let old_now = all.iter().find(|l| l.policy.id == old.id).unwrap();
    assert!(!old_now.policy.active);

    let fresh = db.create_agency(&agency("Fresh", "")).unwrap();
    assert_eq!(db.active_policy(fresh.id).unwrap(), None);
    db.create_leave_policy(fresh.id, &PolicyInput::default())
        .unwrap();
    assert_eq!(
        refusal(db.create_leave_policy(999, &PolicyInput::default())),
        "Agency not found"
    );
}

#[test]
fn update_policy_in_place_and_validation() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let before = db.leave_policies().unwrap().len();
    let input = PolicyInput {
        leaves_per_month: 2.0,
        max_carry_forward: 10.0,
        ..PolicyInput::default()
    };
    let p = db.update_leave_policy(3, &input).unwrap();
    assert_eq!((p.id, p.agency_id, p.active), (3, 3, true));
    assert_eq!(PolicyInput::from(&p), input);
    assert_eq!(db.leave_policies().unwrap().len(), before);
    assert_eq!(
        refusal(db.update_leave_policy(999, &input)),
        "Leave policy not found"
    );

    for (bad, msg) in [
        (
            PolicyInput {
                leaves_per_month: -0.5,
                ..input.clone()
            },
            "Leaves per month must be 0 or more",
        ),
        (
            PolicyInput {
                leaves_per_month: f64::NAN,
                ..input.clone()
            },
            "Leaves per month must be 0 or more",
        ),
        (
            PolicyInput {
                max_carry_forward: -1.0,
                ..input.clone()
            },
            "Max carry forward must be 0 or more",
        ),
        (
            PolicyInput {
                leave_year_start_month: 0,
                ..input.clone()
            },
            "Leave year months must be from 1 to 12",
        ),
        (
            PolicyInput {
                leave_year_end_month: 13,
                ..input.clone()
            },
            "Leave year months must be from 1 to 12",
        ),
    ] {
        assert_eq!(refusal(db.update_leave_policy(3, &bad)), msg);
        assert_eq!(refusal(db.create_leave_policy(3, &bad)), msg);
    }
    assert_eq!(db.leave_policies().unwrap().len(), before, "nothing saved");
    // Zero accrual is allowed.
    db.create_leave_policy(
        3,
        &PolicyInput {
            leaves_per_month: 0.0,
            ..input
        },
    )
    .unwrap();
}

#[test]
fn fixture_policies_list_newest_first_with_agency_names() {
    let tmp = tempfile::tempdir().unwrap();
    let db = fixture_db(tmp.path());
    let all: Vec<_> = db
        .leave_policies()
        .unwrap()
        .into_iter()
        .map(|l| (l.policy.id, l.agency_name, l.policy.active))
        .collect();
    assert_eq!(
        all,
        [
            (10, "Agency 9".into(), true),
            (9, "Agency 9".into(), false),
            (6, "Agency 6".into(), true),
            (4, "Agency 4".into(), true),
            (3, "Agency 3".into(), true),
            (2, "Agency 2".into(), true),
            (1, "Agency 1".into(), true),
        ]
    );
}
