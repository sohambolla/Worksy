//! Loads every `oracle/golden/**/*.json` case and checks its shape, and replays the areas
//! that core implements so far (`seed`, `calendar`, `employee`, part of `attendance`).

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

/// An empty baseline database at `path` filled with the case's setup tables.
/// `users.password` is plain text and stored as its bcrypt hash.
pub fn setup_db(setup: &Setup, path: &Path) -> worksy_core::Db {
    let Setup::Tables {
        agencies,
        policies,
        employees,
        users,
        attendance_records,
        leave_transactions,
    } = setup
    else {
        panic!("fixture setups open a copy of oracle/fixture.sqlite instead");
    };
    let db = worksy_core::Db::create(path).unwrap();
    let tables = [
        ("agencies", agencies),
        ("agency_leave_policies", policies),
        ("employees", employees),
        ("users", users),
        ("attendance_records", attendance_records),
        ("leave_transactions", leave_transactions),
    ];
    for (table, rows) in tables {
        for row in rows {
            let mut cols = Vec::new();
            let mut values = Vec::new();
            for (col, v) in row {
                let (col, v) = match (col.as_str(), v) {
                    ("password", Value::String(p)) => {
                        ("password_hash", bcrypt::hash(p, 4).unwrap().into())
                    }
                    _ => (col.as_str(), sql_value(v)),
                };
                cols.push(format!("\"{col}\""));
                values.push(v);
            }
            let marks = vec!["?"; cols.len()].join(", ");
            let sql = format!(
                "INSERT INTO \"{table}\" ({}) VALUES ({marks})",
                cols.join(", ")
            );
            db.conn()
                .execute(&sql, rusqlite::params_from_iter(values))
                .unwrap();
        }
    }
    db
}

fn sql_value(v: &Value) -> rusqlite::types::Value {
    use rusqlite::types::Value as Sql;
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(i64::from(*b)),
        Value::Number(n) => n
            .as_i64()
            .map_or_else(|| Sql::Real(n.as_f64().unwrap()), Sql::Integer),
        Value::String(s) => Sql::Text(s.clone()),
        other => panic!("no SQL value for {other}"),
    }
}

/// `seed/*` are all superseded by US 7: no production mode, `admin`/`admin` with a forced
/// change when no admin exists, and an existing admin left as it is. So each case checks
/// that rule on its own setup instead of its recorded `expect`/`expect_state`.
#[test]
fn seed_cases_follow_us_7() {
    use worksy_core::models::{User, UserRole};
    let tmp = tempfile::tempdir().unwrap();
    let cases: Vec<_> = load_golden()
        .into_iter()
        .filter(|(_, c)| c.area == "seed")
        .collect();
    assert_eq!(cases.len(), 3);
    for (path, case) in cases {
        assert_eq!(
            case.superseded_by.as_deref(),
            Some("US 7"),
            "{}",
            path.display()
        );
        let db = setup_db(
            &case.setup,
            &tmp.path().join(format!("{}.sqlite", case.name)),
        );
        let before = db.all::<User>().unwrap();
        let had_admin = before.iter().any(|u| u.role == UserRole::Admin);

        assert_eq!(db.seed_admin().unwrap(), !had_admin, "{}", case.name);

        let after = db.all::<User>().unwrap();
        if had_admin {
            assert_eq!(after, before, "{}: existing admin changed", case.name);
            let s = db.login("admin", "admin").unwrap();
            assert!(!s.must_change_password, "{}", case.name);
        } else {
            assert_eq!(after.len(), before.len() + 1, "{}", case.name);
            let s = db.login("admin", "admin").unwrap();
            assert!(s.must_change_password, "{}", case.name);
        }
    }
}

/// `calendar/*` replayed through the facade. The setups hold no holidays (the old engine had
/// none), so the seeded list is cleared first. `01`–`03` are superseded by US 78: Sundays
/// and 2nd/4th Saturdays are Weekly Off, not Holiday.
#[test]
fn calendar_cases() {
    use chrono::Datelike;
    use worksy_core::DayKind;
    let tmp = tempfile::tempdir().unwrap();
    let cases: Vec<_> = load_golden()
        .into_iter()
        .filter(|(_, c)| c.area == "calendar")
        .collect();
    assert_eq!(cases.len(), 6);
    for (_, case) in cases {
        let db = setup_db(
            &case.setup,
            &tmp.path().join(format!("{}.sqlite", case.name)),
        );
        db.conn().execute("DELETE FROM holidays", []).unwrap();
        let us_78 = case.superseded_by.as_deref() == Some("US 78");
        for step in &case.steps {
            let Expect::Result(expected) = &step.expect else {
                panic!("{}: calendar steps expect results", case.name)
            };
            let arg = |k: &str| step.args[k].as_i64().unwrap();
            let got = match step.call.as_str() {
                "calendar_day" => {
                    let date: worksy_core::models::Date =
                        step.args["date"].as_str().unwrap().parse().unwrap();
                    let weekday = date.0.weekday().num_days_from_sunday();
                    let mut v = serde_json::json!({ "weekday": weekday });
                    if weekday == 6 {
                        v["saturday_number"] = worksy_core::nth_in_month(date).into();
                    }
                    let kind = match db.day_kind(date).unwrap() {
                        DayKind::Working => None,
                        DayKind::WeeklyOff => Some("WEEKLY_OFF"),
                        DayKind::Holiday(_) => Some("HOLIDAY"),
                    };
                    v["non_working"] = kind.is_some().into();
                    if let Some(k) = kind {
                        v["kind"] = k.into();
                    }
                    v
                }
                "next_month" => {
                    let (year, month) =
                        worksy_core::next_month(arg("year") as i32, arg("month") as u32);
                    serde_json::json!({ "year": year, "month": month })
                }
                "days_in_month" => {
                    worksy_core::days_in_month(arg("year") as i32, arg("month") as u32).into()
                }
                other => panic!("{}: unexpected call {other}", case.name),
            };
            let mut expected = expected.clone();
            if us_78 {
                assert_eq!(expected["kind"], "HOLIDAY", "{}", case.name);
                expected["kind"] = "WEEKLY_OFF".into();
            }
            assert_eq!(got, expected, "{} {:?}", case.name, step.args);
        }
    }
}

/// The golden `input` object as the facade's input.
fn employee_input(v: &Value) -> worksy_core::EmployeeInput {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    worksy_core::EmployeeInput {
        full_name: s("full_name"),
        email: s("email"),
        phone: s("phone"),
        agency_id: v.get("agency_id").and_then(Value::as_i64),
        agency_name: s("agency_name"),
        agency_number: s("agency_number"),
        date_of_joining: s("date_of_joining"),
        profile_photo: s("profile_photo"),
    }
}

/// `table`'s rows with the golden columns only, `active`-style flags as JSON booleans.
/// `users.password` becomes the candidate that verifies against `password_hash`.
fn state_rows(db: &worksy_core::Db, table: &str, want: &[Row]) -> Vec<Row> {
    let cols: Vec<&String> = want.first().map(|r| r.keys().collect()).unwrap_or_default();
    let mut stmt = db
        .conn()
        .prepare(&format!("SELECT * FROM \"{table}\" ORDER BY id"))
        .unwrap();
    let names: Vec<String> = stmt.column_names().map(str::to_owned).collect();
    let mut rows = stmt.query([]).unwrap();
    let mut out = Vec::new();
    while let Some(r) = rows.next().unwrap() {
        let mut row = Row::new();
        for (i, name) in names.iter().enumerate() {
            let v: rusqlite::types::Value = r.get(i).unwrap();
            let v = match v {
                rusqlite::types::Value::Null => Value::Null,
                rusqlite::types::Value::Integer(n) => n.into(),
                rusqlite::types::Value::Real(f) => f.into(),
                rusqlite::types::Value::Text(t) => t.into(),
                rusqlite::types::Value::Blob(_) => panic!("blob in {table}.{name}"),
            };
            row.insert(name.clone(), v);
        }
        out.push(row);
    }
    out.into_iter()
        .zip(want)
        .map(|(row, w)| {
            cols.iter()
                .map(|&c| {
                    let v = match c.as_str() {
                        "password" => {
                            let hash = row["password_hash"].as_str().unwrap();
                            let candidate = w[c].as_str().unwrap_or("");
                            if bcrypt::verify(candidate, hash).unwrap_or(false) {
                                w[c].clone()
                            } else {
                                Value::Null
                            }
                        }
                        _ => match (&w[c], &row[c]) {
                            (Value::Bool(_), Value::Number(n)) => (n.as_i64() == Some(1)).into(),
                            (_, v) => v.clone(),
                        },
                    };
                    (c.clone(), v)
                })
                .collect()
        })
        .collect()
}

/// The golden `workbook` (sheets of text rows, plus images anchored by their top-left cell)
/// as an .xlsx file.
fn golden_xlsx(v: &Value) -> Vec<u8> {
    use base64::Engine;
    let mut wb = rust_xlsxwriter::Workbook::new();
    for sheet in v["sheets"].as_array().unwrap() {
        let name = sheet["name"].as_str().unwrap();
        let ws = wb.add_worksheet().set_name(name).unwrap();
        for (r, row) in (0u32..).zip(sheet["rows"].as_array().unwrap()) {
            for (c, cell) in (0u16..).zip(row.as_array().unwrap()) {
                let text = cell.as_str().unwrap();
                if !text.is_empty() {
                    ws.write_string(r, c, text).unwrap();
                }
            }
        }
        let images = v
            .get("images")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        for img in images.filter(|i| i["sheet"] == name) {
            assert_eq!(img["extension"], "png");
            let bytes = match img.get("base64") {
                Some(b) => base64::engine::general_purpose::STANDARD
                    .decode(b.as_str().unwrap())
                    .unwrap(),
                // The capture inserted N zero bytes; rust_xlsxwriter needs a real image
                // header, so this is a 1x1 PNG padded with zeros to the same N bytes.
                None => {
                    let mut png = base64::engine::general_purpose::STANDARD
                        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/bT8AAAAASUVORK5CYII=")
                        .unwrap();
                    png.resize(img["zero_bytes"].as_u64().unwrap() as usize, 0);
                    png
                }
            };
            let (row, col) = (
                img["tl"]["row"].as_u64().unwrap(),
                img["tl"]["col"].as_u64().unwrap(),
            );
            let image = rust_xlsxwriter::Image::new_from_buffer(&bytes).unwrap();
            ws.insert_image(row as u32, col as u16, &image).unwrap();
        }
    }
    wb.save_to_buffer().unwrap()
}

/// An .xlsx file's sheets as the golden `workbook` shape: names and rows of text.
fn workbook_json(xlsx: &[u8]) -> Value {
    use calamine::Reader;
    let mut wb = calamine::Xlsx::new(std::io::Cursor::new(xlsx)).unwrap();
    let sheets: Vec<Value> = wb
        .sheet_names()
        .into_iter()
        .map(|name| {
            let range = wb.worksheet_range(&name).unwrap();
            let rows: Vec<Value> = range
                .rows()
                .map(|r| r.iter().map(|c| Value::from(c.to_string())).collect())
                .collect();
            serde_json::json!({ "name": name, "rows": rows })
        })
        .collect();
    serde_json::json!({ "sheets": sheets })
}

/// `employee/01`-`10` replayed through the facade. None is superseded.
#[test]
fn employee_cases() {
    let tmp = tempfile::tempdir().unwrap();
    let cases: Vec<_> = load_golden()
        .into_iter()
        .filter(|(_, c)| c.area == "employee")
        .collect();
    assert_eq!(cases.len(), 10);
    let mut replayed = 0;
    for (_, case) in cases {
        assert!(case.superseded_by.is_none(), "{}", case.name);
        let db = setup_db(
            &case.setup,
            &tmp.path().join(format!("{}.sqlite", case.name)),
        );
        for step in &case.steps {
            let input = || employee_input(&step.args["input"]);
            let got = match step.call.as_str() {
                "validate_employee" => {
                    let errors: Vec<Value> = input()
                        .validate()
                        .into_iter()
                        .map(|e| serde_json::json!({ "field": e.field, "messages": [e.message] }))
                        .collect();
                    Ok(serde_json::json!({ "errors": errors }))
                }
                "create_employee" => db
                    .create_employee(&input())
                    .map(|_| Value::from("ok"))
                    .map_err(|e| e.to_string()),
                "employee_import_template" => worksy_core::employee_import_template()
                    .map(|x| workbook_json(&x))
                    .map_err(|e| e.to_string()),
                "import_employees" => db
                    .import_employees(&golden_xlsx(&step.args["workbook"]))
                    .map(|r| {
                        let errors: Vec<Value> = r
                            .errors()
                            .into_iter()
                            .map(|(row, message)| serde_json::json!({ "row": row, "message": message }))
                            .collect();
                        serde_json::json!({ "created": r.created(), "errors": errors })
                    })
                    .map_err(|e| e.to_string()),
                other => panic!("{}: unexpected call {other}", case.name),
            };
            match &step.expect {
                Expect::Result(want) => assert_eq!(got.as_ref(), Ok(want), "{}", case.name),
                Expect::Error(want) => assert_eq!(got.as_ref(), Err(want), "{}", case.name),
            }
        }
        for (table, want) in case.expect_state.iter().flatten() {
            assert_eq!(&state_rows(&db, table, want), want, "{} {table}", case.name);
            let count: i64 = db
                .conn()
                .query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(count as usize, want.len(), "{} {table} rows", case.name);
        }
        replayed += 1;
    }
    assert_eq!(replayed, 10);
}

/// `table`'s rows as JSON objects, every column, by id.
fn all_rows(db: &worksy_core::Db, table: &str) -> Vec<Row> {
    let mut stmt = db
        .conn()
        .prepare(&format!("SELECT * FROM \"{table}\" ORDER BY id"))
        .unwrap();
    let names: Vec<String> = stmt.column_names().map(str::to_owned).collect();
    let mut rows = stmt.query([]).unwrap();
    let mut out = Vec::new();
    while let Some(r) = rows.next().unwrap() {
        let mut row = Row::new();
        for (i, name) in names.iter().enumerate() {
            let v = match r.get::<_, rusqlite::types::Value>(i).unwrap() {
                rusqlite::types::Value::Null => Value::Null,
                rusqlite::types::Value::Integer(n) => n.into(),
                rusqlite::types::Value::Real(f) => f.into(),
                rusqlite::types::Value::Text(t) => t.into(),
                rusqlite::types::Value::Blob(_) => panic!("blob in {table}.{name}"),
            };
            row.insert(name.clone(), v);
        }
        out.push(row);
    }
    out
}

/// `row` cut to `cols`, numbers as rounded text so amounts compare within 1e-9.
fn key_of(row: &Row, cols: &[&String]) -> Vec<String> {
    cols.iter()
        .map(|&c| match &row[c] {
            Value::Number(n) => format!("{:.9}", n.as_f64().unwrap()),
            v => v.to_string(),
        })
        .collect()
}

/// Checks `expect_state`: records by id, history in insert order, the ledger as a multiset.
/// Ledger rows of a type in `skip` are left out.
fn assert_attendance_state(
    db: &worksy_core::Db,
    name: &str,
    want: &BTreeMap<String, Vec<Row>>,
    skip: &[&str],
) {
    for (table, want) in want {
        let mut got = all_rows(db, table);
        got.retain(|r| {
            r.get("type")
                .and_then(Value::as_str)
                .is_none_or(|t| !skip.contains(&t))
        });
        assert_eq!(got.len(), want.len(), "{name} {table} rows");
        let Some(first) = want.first() else { continue };
        let cols: Vec<&String> = first.keys().collect();
        let mut got: Vec<_> = got.iter().map(|r| key_of(r, &cols)).collect();
        let mut want: Vec<_> = want.iter().map(|r| key_of(r, &cols)).collect();
        if table == "leave_transactions" {
            got.sort();
            want.sort();
        }
        assert_eq!(got, want, "{name} {table}");
    }
}

/// Runs one `attendance` step through the facade: its result as the golden JSON, or the
/// refusal's message.
fn attendance_step(db: &worksy_core::Db, step: &Step) -> Result<Value, String> {
    let arg = |k: &str| &step.args[k];
    match step.call.as_str() {
        "mark_attendance" => {
            let marks: Vec<_> = arg("records")
                .as_array()
                .unwrap()
                .iter()
                .map(|r| worksy_core::Mark {
                    employee_id: r["employee_id"].as_i64().unwrap(),
                    status: r["status"].as_str().unwrap().parse().unwrap(),
                    attendance_type: None,
                    remarks: r.get("remarks").and_then(Value::as_str).map(str::to_owned),
                })
                .collect();
            let date = arg("date").as_str().unwrap().parse().unwrap();
            db.mark_attendance(date, &marks, arg("marked_by").as_str().unwrap())
                .map(|saved| {
                    saved
                        .iter()
                        .map(|r| {
                            serde_json::json!({
                                "id": r.id, "employee_id": r.employee_id,
                                "date": r.date.to_string(), "status": r.status.as_str(),
                                "marked_by": r.marked_by, "remarks": r.remarks,
                            })
                        })
                        .collect()
                })
                .map_err(|e| e.to_string())
        }
        "delete_attendance" => {
            let id = arg("record_id").as_i64().unwrap();
            db.delete_attendance(id, arg("changed_by").as_str().unwrap())
                .map(|()| serde_json::json!({ "message": "Attendance record deleted", "record_id": id }))
                .map_err(|e| e.to_string())
        }
        other => panic!("unexpected call {other}"),
    }
}

/// `attendance/*` through the facade, with today pinned to the capture's `as_of`.
///
/// - `08` is superseded by #12 (US 74): over-balance paid leave is saved. The 0.25 day the
///   balance holds is deducted and the other 0.75 is loss of pay. The new result is checked.
/// - `09` steps 2-3 are the date and month reports, superseded by US 71 and built with the
///   monthly report (#13); its marks (step 1) replay here.
/// - `03` is superseded by #24 (US 102): the excess over the yearly carry cap is a `LAPSE`
///   entry. The rest of the ledger is as captured.
#[test]
fn attendance_cases() {
    let tmp = tempfile::tempdir().unwrap();
    let cases: Vec<_> = load_golden()
        .into_iter()
        .filter(|(_, c)| c.area == "attendance")
        .collect();
    assert_eq!(cases.len(), 9);
    for (_, case) in &cases {
        let db = setup_db(
            &case.setup,
            &tmp.path().join(format!("{}.sqlite", case.name)),
        );
        db.set_today(Some(case.as_of.parse().unwrap()));
        let superseded = case.superseded_by.as_deref();
        for step in &case.steps {
            if !matches!(step.call.as_str(), "mark_attendance" | "delete_attendance") {
                assert_eq!(superseded, Some("US 71"), "{}: {}", case.name, step.call);
                continue;
            }
            let got = attendance_step(&db, step);
            if superseded == Some("#12") {
                assert!(matches!(step.expect, Expect::Error(_)), "{}", case.name);
                assert!(got.is_ok(), "{}: now saved: {got:?}", case.name);
                continue;
            }
            match &step.expect {
                Expect::Result(want) => assert_eq!(got.as_ref(), Ok(want), "{}", case.name),
                Expect::Error(want) => assert_eq!(got.as_ref(), Err(want), "{}", case.name),
            }
        }
        if superseded == Some("#12") {
            assert_superseded_08(&db);
        } else if superseded == Some("#24") {
            let want = case.expect_state.as_ref().unwrap();
            assert_attendance_state(&db, &case.name, want, &["LAPSE"]);
            let lapses = all_rows(&db, "leave_transactions")
                .into_iter()
                .filter(|r| r["type"] == "LAPSE")
                .map(|r| (r["date"].clone(), r["amount"].as_f64().unwrap()))
                .collect::<Vec<_>>();
            assert_eq!(lapses, [("2025-12-31".into(), -9.0)], "{}", case.name);
        } else if let Some(want) = &case.expect_state {
            assert_attendance_state(&db, &case.name, want, &[]);
        }
    }
}

/// `attendance/08` under #12: each employee's 0.25 is deducted and 0.75 is loss of pay.
fn assert_superseded_08(db: &worksy_core::Db) {
    use worksy_core::models::{AttendanceRecord, LeaveTransaction, LeaveTransactionType};
    let records = db.all::<AttendanceRecord>().unwrap();
    assert_eq!(records.len(), 2);
    for r in &records {
        assert_eq!(r.loss_of_pay, 0.75, "record {}", r.id);
        let linked = db
            .select::<LeaveTransaction>("attendance_record_id = ?1", [r.id])
            .unwrap();
        assert_eq!(linked.len(), 1);
        assert_eq!(linked[0].kind, LeaveTransactionType::Deduction);
        assert_eq!(linked[0].amount, -0.25);
        assert_eq!(
            linked[0].remarks.as_deref(),
            Some(&*format!(
                "Paid Leave deduction of 0.25 day(s) under agency policy #{} for attendance record {}",
                r.employee_id, r.id
            ))
        );
        let balance = db
            .paid_leave_balance(r.employee_id, r.date)
            .unwrap()
            .map(|b| b.balance);
        assert_eq!(balance, Some(0.0), "the balance is used up, not negative");
    }
}
