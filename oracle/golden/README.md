# Oracle: golden cases

Inputs and expected outputs recorded from the current NestJS backend, for the Rust
core-facade tests to replay (#1, Testing Decisions → Seam 1). One JSON file per case:
`oracle/golden/<area>/<nn>-<slug>.json`.

| Area | Cases | From |
|---|---|---|
| `attendance` | 9 | `backend/src/attendance/attendance.service.spec.ts` (paid-leave reconciliation, accrual, carry-forward) |
| `leave` | 6 | `backend/src/leave/leave.service.spec.ts` |
| `employee` | 10 | `backend/src/employee/employee.service.spec.ts` |
| `seed` | 3 | `backend/src/seed/seed.service.spec.ts` |
| `calendar` | 6 | `backend/test/attendance-engine.spec.ts` (Tests 5–8, 11, 12) |
| `fixture` | 5 | `oracle/fixture.sqlite`, real anonymized data |

Jest status when captured (2026-12-02): all 27 tests in the four `src/` specs pass.
`test/attendance-engine.spec.ts` cannot run any more (it imports `CalendarService` and
`Organization`, which no longer exist), so its cases are copied from its assertions
(`"origin": "copied-from-spec"`).

## Skipped on purpose

- `backend/src/auth/jwt-secret.spec.ts` (all 3 cases): the rewrite has no JWT, only an in-memory session.
- The HTTP response-shape part of `employee.service.spec.ts` › createEmployee
  (`response.employee`, `initial_credentials`): the rewrite has no HTTP; the facade returns Rust
  types. The one-transaction agency + employee + user part is kept as `employee/06`, checked
  through database state.
- Engine spec Tests 1–2b (PRESENT / HALF DAY from worked minutes): the admin-only desktop has no
  check-in/out.
- Mocked repositories were replaced by the state they stand for: e.g. a mocked `find` that
  returns two ledger rows becomes two `leave_transactions` in `setup`, and mocked
  `createEmployee` calls become real employee rows in `expect_state`. No mock-call assertions are kept.

## Superseded cases

Kept in the set as a record of old behaviour. A harness for the new rules should skip them (or
assert the new behaviour instead). The tag is on the case, or on one step when only that step is affected.

| Case | `superseded_by` | Why |
|---|---|---|
| `attendance/03` | #24 (US 102) | The 9 days over the yearly carry cap are written as a `LAPSE` entry dated the leave year's last day; balances are unchanged |
| `attendance/08` | #12 (US 74) | Over-balance PL is saved: the balance it has is deducted and the uncovered part is loss of pay |
| `attendance/09` | US 71 | PL is its own column, not counted in Present (step 3 also #15, below) |
| `seed/01`–`03` | US 7 | Seed is `admin/admin` + forced change when no admin exists; no production mode |
| `calendar/01`–`03` | US 78 | Sunday and 2nd/4th Saturday become Weekly Off, not Holiday |
| `fixture/*` step 2, `attendance/09` step 3 | #15 | Replayed as the monthly report: PAID_LEAVE leaves Present (US 71), unmarked working days are Absent (US 72, US 77) and unmarked Sundays and 2nd/4th Saturdays are Weekly Off (US 78) |
| `employee/07` | #69 | The template gains four optional payroll columns (Emp ID, Department, Designation, Project Code) after the photo column, and an instruction line about them |
| `leave/01`, `leave/02` projection steps | #143 | The year-end projection takes off the lapses still to come: with no carry-forward the 3.75 days (01) and the 4.25 days (02) lapse at year end, so 01 projects 0 and 02 projects 15 (its 12 months of accruals still ignore the opening balance) |

## JSON shape

```jsonc
{
  "name": "07-pl-rejected-when-same-date-deduction-exists",   // = file name without .json
  "area": "attendance",
  "source": "backend/src/...spec.ts › <jest test name>",
  "description": "One-line summary of what is checked.",
  "superseded_by": "US 74",          // optional, story number in #1
  "superseded_reason": "...",        // optional, present with superseded_by
  "origin": "captured",              // or "copied-from-spec" (calendar)
  "as_of": "2026-12-02",             // the facade's "today"
  "setup": { ... },                  // see below
  "steps": [
    {
      "call": "mark_attendance",
      "args": { "date": "2026-01-15", "records": [{ "employee_id": 1, "status": "PAID_LEAVE" }], "marked_by": "admin" },
      "expect": { "error": "Leave has already been deducted for Same Date on 2026-01-15" }
      // or "expect": { "result": <value> }
      // optional per-step "superseded_by" / "superseded_reason"
    }
  ],
  "expect_state": { ... }            // optional, DB contents after the last step
}
```

### `setup`

Either `{ "fixture": "oracle/fixture.sqlite" }` (open a temporary copy of that file), or an empty
baseline-schema database filled with these tables, all keys always present:

- `agencies`: `id, name, agency_number, manager_email, active`
- `policies` (table `agency_leave_policies`): `id, agency_id, leaves_per_month, paid_leave_deduction_days,
  allow_negative_balance, leave_year_start_month, leave_year_end_month, carry_forward, max_carry_forward, active`
- `employees`: `id, full_name, email, phone, agency_id, date_of_joining, profile_photo, active`
- `users`: `id, username, password, role, employee_id, must_change_password, active`. `password` is
  plain text; store `bcrypt(password)` in `password_hash`.
- `attendance_records`: `id, employee_id, date, status, marked_by, remarks`
- `leave_transactions`: `id, employee_id, attendance_record_id, type, amount, date, year, remarks, created_by`

Column names and values are the stored ones (JSON booleans → `0/1`). IDs are given; rows the
backend creates during the steps get the next autoincrement IDs (1, 2, ... on an empty table),
and some `args` and expected values refer to them (e.g. `delete_attendance` `record_id: 1`).
`created_at`/`updated_at` are omitted everywhere.

### Clock and timezone

`as_of` is the facade's today. Captures ran with the clock at `2026-12-02T06:30:00Z`
(12:00 in `Asia/Kolkata`, the Windows install's zone), so the UTC and local dates agree.
Accrual materialization depends on it: e.g. `attendance/03` has accruals up to `2026-12-01`.

### `calls`

`args` keys are the backend's parameter names.

| `call` | `args` | Backend method |
|---|---|---|
| `mark_attendance` | `date, records[{employee_id, status, remarks?}], marked_by` | `AttendanceService.markAttendance` |
| `delete_attendance` | `record_id, changed_by` | `AttendanceService.deleteAttendanceRecord` |
| `attendance_by_date` | `date` | `AttendanceService.getAttendanceByDate` (result without `records`) |
| `month_summary` | `year, month` | `AttendanceService.getMonthSummary` (result trimmed to `{day, employees[{id, stats}]}`) |
| `employee_monthly_attendance` | `employee_id, year, month` | `AttendanceService.getEmployeeMonthlyAttendance` (trimmed to `{summary, statuses: {date: status}}`) |
| `projected_balance` | `employee_id, year` | `LeaveService.getProjectedBalance` (materializes accruals) |
| `add_adjustment` / `deduct_leave` / `add_accrual` | `employee_id, amount, date, year` | `LeaveService.addAdjustment` / `deductLeave` / `addAccrual` |
| `opening_balance_preview` | `as_of_date, workbook` | `LeaveService.previewOpeningBalanceImport` |
| `opening_balance_import` | `as_of_date, rows[{employee_id, balance}], created_by` | `LeaveService.importOpeningBalances` |
| `validate_employee` | `input` | `CreateEmployeeDto` validation; result `{errors: [{field, messages[]}]}` |
| `create_employee` | `input` | `EmployeeService.createEmployee`; result is just `"ok"`, check `expect_state` |
| `employee_import_template` | `{}` | `EmployeeService.createEmployeeImportTemplate`, read back as a `workbook` |
| `import_employees` | `workbook` | `EmployeeService.importEmployeesFromExcel` (trimmed to `{created, errors}`) |
| `seed_admin` | `env{NODE_ENV?, INITIAL_ADMIN_PASSWORD?}` | `SeedService.onModuleInit`; result `"ok"` |
| `calendar_day` | `date` | result `{weekday (0=Sun), saturday_number?, non_working, kind?}` |
| `next_month` / `days_in_month` | `year, month` | plain date math |

A `workbook` is `{ "sheets": [{ "name", "rows": [[cell, ...], ...] }], "images"?: [...] }`. Rows
start at row 1. An image is `{ sheet, tl: {col, row}, br: {col, row}, extension, base64 | zero_bytes }`.
Anchors are zero-based (ExcelJS), so `tl {col: 5, row: 1}` is cell F2. `zero_bytes: N` means N zero bytes.

### Comparing

- `expect.error`: the error message, exactly.
- `expect.result`: the listed keys must match (deep). The Rust return type may carry more
  fields, so map names as needed. Display names (`employee_name`, `agency_name`) are included.
- `expect_state`: exact table contents for the tables listed, with these columns:
  - `attendance_records` (by `id`), `attendance_history` (in insert order, no `id`)
  - `leave_transactions` (no `id`): compare as a multiset. The file sorts by
    `employee_id, date, type, attendance_record_id, amount, remarks`. `remarks` are
    backend-generated text and part of the expected data.
  - `agencies`, `employees`, `users` (by `id`). `users.password` is the plain-text candidate that
    `bcrypt`-verifies against the stored hash (`null` if none did).
- Amounts are plain JSON numbers. Compare with a 1e-9 tolerance.

## Regenerating

`capture.spec.ts` builds each case on a fresh sql.js database (or an in-memory copy of
`fixture.sqlite`; the file itself is never written), runs the real services and rewrites the
JSON. It imports backend code and changes none of it. It needs `npm ci` in `backend/`.

```bash
TZ=Asia/Kolkata node backend/node_modules/jest/bin/jest.js --rootDir oracle/golden --config \
  '{"testEnvironment":"node","testRegex":"capture\\.spec\\.ts$","modulePaths":["<rootDir>/../../backend/node_modules"],"transform":{"^.+\\.ts$":["<rootDir>/../../backend/node_modules/ts-jest",{"tsconfig":"<rootDir>/../../backend/tsconfig.json"}]}}'
```

Output is deterministic: two runs give byte-identical files.
