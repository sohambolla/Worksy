//! Loads every `oracle/golden/**/*.json` case and checks its shape. Replaying the cases
//! against the facade comes in later tickets.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../oracle/golden");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub name: String,
    pub area: String,
    pub source: String,
    pub description: String,
    pub superseded_by: Option<String>,
    pub superseded_reason: Option<String>,
    pub origin: Origin,
    pub as_of: String,
    pub setup: Setup,
    pub steps: Vec<Step>,
    pub expect_state: Option<BTreeMap<String, Vec<Row>>>,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    Captured,
    CopiedFromSpec,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Setup {
    Fixture {
        fixture: String,
    },
    Tables {
        agencies: Vec<Row>,
        policies: Vec<Row>,
        employees: Vec<Row>,
        users: Vec<Row>,
        attendance_records: Vec<Row>,
        leave_transactions: Vec<Row>,
    },
}

pub type Row = serde_json::Map<String, Value>;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub call: String,
    pub args: serde_json::Map<String, Value>,
    pub expect: Expect,
    pub superseded_by: Option<String>,
    pub superseded_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Expect {
    Result(Value),
    Error(String),
}

/// Every golden case with its path, sorted by path.
pub fn load_golden() -> Vec<(PathBuf, Case)> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(GOLDEN)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .flat_map(|d| std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()))
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            let case =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            (p, case)
        })
        .collect()
}

const CALLS: &[&str] = &[
    "mark_attendance",
    "delete_attendance",
    "attendance_by_date",
    "month_summary",
    "employee_monthly_attendance",
    "projected_balance",
    "add_adjustment",
    "deduct_leave",
    "add_accrual",
    "opening_balance_preview",
    "opening_balance_import",
    "validate_employee",
    "create_employee",
    "employee_import_template",
    "import_employees",
    "seed_admin",
    "calendar_day",
    "next_month",
    "days_in_month",
];

#[test]
fn every_golden_case_parses_and_has_the_documented_shape() {
    let cases = load_golden();
    assert!(cases.len() >= 39, "found only {} cases", cases.len());
    let mut names = std::collections::HashSet::new();
    for (path, c) in &cases {
        let at = path.display();
        let dir = path
            .parent()
            .and_then(Path::file_name)
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(
            c.name,
            path.file_stem().unwrap().to_str().unwrap(),
            "{at}: name"
        );
        assert_eq!(c.area, dir, "{at}: area");
        assert!(
            names.insert((c.area.clone(), c.name.clone())),
            "{at}: duplicate"
        );
        assert!(!c.source.is_empty() && !c.description.is_empty(), "{at}");
        assert!(
            c.as_of.parse::<worksy_core::models::Date>().is_ok(),
            "{at}: as_of {}",
            c.as_of
        );
        assert_eq!(
            c.superseded_by.is_some(),
            c.superseded_reason.is_some(),
            "{at}: superseded"
        );
        assert_eq!(
            c.origin == Origin::CopiedFromSpec,
            c.area == "calendar",
            "{at}: origin"
        );
        if let Setup::Fixture { fixture } = &c.setup {
            assert_eq!(fixture, "oracle/fixture.sqlite", "{at}");
        }
        assert!(!c.steps.is_empty(), "{at}: no steps");
        for s in &c.steps {
            assert!(
                CALLS.contains(&s.call.as_str()),
                "{at}: unknown call {}",
                s.call
            );
            assert_eq!(
                s.superseded_by.is_some(),
                s.superseded_reason.is_some(),
                "{at}: step superseded"
            );
        }
        for table in c.expect_state.iter().flat_map(|s| s.keys()) {
            assert!(
                worksy_core::TABLES.contains(&table.as_str()),
                "{at}: expect_state table {table}"
            );
        }
    }
}
