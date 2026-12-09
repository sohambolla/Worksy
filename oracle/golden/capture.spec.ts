/**
 * Regenerates oracle/golden/<area>/*.json by running each case against the real
 * NestJS services on a fresh sql.js DB (or a copy of oracle/fixture.sqlite).
 * Backend code is imported, never modified. See oracle/golden/README.md for how to run.
 */
import * as fs from 'fs';
import * as path from 'path';
import * as bcrypt from 'bcrypt';
import * as ExcelJS from 'exceljs';
import { validate } from 'class-validator';
import { DataSource } from 'typeorm';
import {
  Agency, AgencyLeavePolicy, AttendanceFlag, AttendanceHistory, AttendanceRecord,
  AttendanceReportApproval, Employee, LeaveTransaction, User,
} from '../../backend/src/entities';
import { AttendanceService } from '../../backend/src/attendance/attendance.service';
import { LeaveService } from '../../backend/src/leave/leave.service';
import { EmployeeService } from '../../backend/src/employee/employee.service';
import { SeedService } from '../../backend/src/seed/seed.service';
import { CreateEmployeeDto } from '../../backend/src/employee/dto/employee.dto';

const AS_OF = '2026-12-02';
const NOW = '2026-12-02T06:30:00.000Z'; // 12:00 Asia/Kolkata, so local and UTC dates agree
const OUT = __dirname;
const FIXTURE = path.join(__dirname, '..', 'fixture.sqlite');
const ENTITIES = [Agency, AgencyLeavePolicy, Employee, AttendanceRecord, AttendanceHistory,
  LeaveTransaction, AttendanceFlag, AttendanceReportApproval, User];

type Json = any;
interface Step { call: string; args: Json; pick?: (result: Json) => Json; expect?: Json; superseded_by?: string; superseded_reason?: string }
interface Case {
  area: string;
  name: string;
  source: string;
  description: string;
  superseded_by?: string;
  superseded_reason?: string;
  setup: Json;
  steps: Step[];
  state?: string[];
  passwords?: string[];
  static?: boolean; // expectations copied from a spec that can no longer run
}

// ---------- setup helpers ----------
const agency = (id: number, name: string) => ({ id, name, agency_number: null, manager_email: null, active: true });
const policy = (id: number, agencyId: number, o: Partial<Record<string, Json>> = {}) => ({
  id, agency_id: agencyId, leaves_per_month: 1, paid_leave_deduction_days: 1, allow_negative_balance: false,
  leave_year_start_month: 1, leave_year_end_month: 12, carry_forward: false, max_carry_forward: 0, active: true, ...o,
});
const employee = (id: number, agencyId: number, name: string, joining = '2026-01-01') => ({
  id, full_name: name, email: `${name.toLowerCase().replace(/\s/g, '')}@example.com`, phone: '1234567890',
  agency_id: agencyId, date_of_joining: joining, profile_photo: null, active: true,
});
const empty = () => ({ agencies: [], policies: [], employees: [], users: [], attendance_records: [], leave_transactions: [] });
const oneEmployee = (name: string, pol: Partial<Record<string, Json>>, joining?: string) => ({
  ...empty(), agencies: [agency(1, name)], policies: [policy(1, 1, pol)], employees: [employee(1, 1, name, joining)],
});
const ledgerOnly = (rows: Json[]) => ({
  ...empty(), agencies: [agency(1, 'Ledger Agency')], employees: [employee(1, 1, 'Ledger Employee')],
  leave_transactions: rows.map((r, i) => ({ id: i + 1, employee_id: 1, attendance_record_id: null, remarks: null, created_by: 'admin', ...r })),
});
const PL = 'PAID_LEAVE';
const LEDGER = ['attendance_records', 'attendance_history', 'leave_transactions'];
const SPEC = {
  att: 'backend/src/attendance/attendance.service.spec.ts',
  leave: 'backend/src/leave/leave.service.spec.ts',
  emp: 'backend/src/employee/employee.service.spec.ts',
  seed: 'backend/src/seed/seed.service.spec.ts',
  engine: 'backend/test/attendance-engine.spec.ts',
};
const PNG_1PX = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/bT8AAAAASUVORK5CYII=';
const EMP_HEADER = ['Full Name', 'Email', 'Phone', 'Agency Name', 'Date of Joining', 'Profile Photo URL or Inserted Image (Optional)'];
const EMP_ROW = ['Soham Bolla', 'soham.bolla@example.com', '5245262546', 'Genie', '2026-10-17'];
const VALID_EMPLOYEE = {
  full_name: 'Soham Bolla', email: 'soham.bolla@example.com', phone: '5245262546', agency_name: 'Genie',
  agency_number: '1234', date_of_joining: '2026-10-17', profile_photo: 'https://example.com/soham.jpg',
};
const dayAndStats = (date: string) => (r: Json) => ({
  day: r.days.find((d: Json) => d.date === date),
  employees: r.employees.map((e: Json) => ({ id: e.id, stats: e.stats })),
});

// ---------- cases (paid-leave reconciliation and accrual/carry-forward first) ----------
const CASES: Case[] = [
  {
    area: 'attendance', name: '01-pl-deducts-exactly-one-day-regardless-of-policy-deduction',
    source: `${SPEC.att} › counts Paid Leave as present and deducts exactly one leave for every employee (deduction part)`,
    description: 'PL marked on 2026-02-15 for two employees whose policies say 0.5 and 1.5 deduction days: each ledger gets exactly -1.',
    setup: {
      ...empty(),
      agencies: [agency(1, 'Agency A'), agency(2, 'Agency B')],
      policies: [policy(1, 1, { leaves_per_month: 1.25, paid_leave_deduction_days: 0.5 }),
        policy(2, 2, { leaves_per_month: 2, paid_leave_deduction_days: 1.5, allow_negative_balance: true })],
      employees: [employee(1, 1, 'Agency A'), employee(2, 2, 'Agency B')],
    },
    steps: [{ call: 'mark_attendance', args: { date: '2026-02-15', records: [{ employee_id: 1, status: PL }, { employee_id: 2, status: PL }], marked_by: 'admin' } }],
    state: LEDGER,
  },
  {
    area: 'attendance', name: '02-joining-month-credited-then-one-pl-deducted',
    source: `${SPEC.att} › credits the joining month and subtracts one Paid Leave from the accrued total`,
    description: 'Joined 2026-09-17, PL on 2026-12-01 (as_of - 1 day): accruals for Sep..Dec at 1.25 = 5.0, ledger balance 4.0.',
    setup: oneEmployee('Recent Joiner', { leaves_per_month: 1.25 }, '2026-09-17'),
    steps: [{ call: 'mark_attendance', args: { date: '2026-12-01', records: [{ employee_id: 1, status: PL }], marked_by: 'admin' } }],
    state: LEDGER,
  },
  {
    area: 'attendance', name: '03-policy-accrual-and-carry-forward-cap-before-pl',
    source: `${SPEC.att} › accrues by agency policy and caps carry-forward before applying PL`,
    description: 'Joined 2025-01-01, 1/month, carry_forward on with max 3. PL on 2026-01-15: 12 accruals in 2025, carry 3 into 2026, 2026 accruals up to as_of month, 2026 balance 12 + 3 - 1 = 14.',
    setup: oneEmployee('Carry Forward', { carry_forward: true, max_carry_forward: 3 }, '2025-01-01'),
    steps: [{ call: 'mark_attendance', args: { date: '2026-01-15', records: [{ employee_id: 1, status: PL }], marked_by: 'admin' } }],
    state: LEDGER,
  },
  {
    area: 'attendance', name: '04-historical-pl-correction-reconciles-next-year-carry-forward',
    source: `${SPEC.att} › reconciles the next leave-year carry-forward after a historical PL correction`,
    description: 'Uncapped carry. PL on 2025-06-15 makes the 2026-01-01 carry 11; changing it to PRESENT refunds it and the carry becomes 12 (delta row +1).',
    setup: oneEmployee('Historical Correction', { carry_forward: true }, '2025-01-01'),
    steps: [
      { call: 'mark_attendance', args: { date: '2025-06-15', records: [{ employee_id: 1, status: PL }], marked_by: 'admin' } },
      { call: 'mark_attendance', args: { date: '2025-06-15', records: [{ employee_id: 1, status: 'PRESENT' }], marked_by: 'admin' } },
    ],
    state: LEDGER,
  },
  {
    area: 'attendance', name: '05-pl-reversed-on-edit-and-delete-history-kept',
    source: `${SPEC.att} › reverses PL on edits and deletes while retaining attendance and leave history`,
    description: 'PL -> PRESENT -> PL -> delete on 2026-01-20. Linked ledger nets to 0 with two ADJUSTMENT refunds; history MARKED, UPDATED, UPDATED, DELETED.',
    setup: oneEmployee('Correction', { leaves_per_month: 2 }),
    steps: [
      { call: 'mark_attendance', args: { date: '2026-01-20', records: [{ employee_id: 1, status: PL }], marked_by: 'admin' } },
      { call: 'mark_attendance', args: { date: '2026-01-20', records: [{ employee_id: 1, status: 'PRESENT' }], marked_by: 'admin' } },
      { call: 'mark_attendance', args: { date: '2026-01-20', records: [{ employee_id: 1, status: PL }], marked_by: 'admin' } },
      { call: 'delete_attendance', args: { record_id: 1, changed_by: 'admin' } },
    ],
    state: LEDGER,
  },
  {
    area: 'attendance', name: '06-duplicate-employee-in-batch-rejected-and-resave-not-double-deducted',
    source: `${SPEC.att} › rejects repeated employees in one batch and does not double-deduct a repeated save`,
    description: 'Same employee twice in one batch is rejected with nothing saved; saving the same PL twice leaves one record and one -1 deduction.',
    setup: oneEmployee('Duplicate Check', {}),
    steps: [
      { call: 'mark_attendance', args: { date: '2026-01-15', records: [{ employee_id: 1, status: PL }, { employee_id: 1, status: PL }], marked_by: 'admin' } },
      { call: 'mark_attendance', args: { date: '2026-01-15', records: [{ employee_id: 1, status: PL }], marked_by: 'admin' } },
      { call: 'mark_attendance', args: { date: '2026-01-15', records: [{ employee_id: 1, status: PL }], marked_by: 'admin' } },
    ],
    state: LEDGER,
  },
  {
    area: 'attendance', name: '07-pl-rejected-when-same-date-deduction-exists',
    source: `${SPEC.att} › rejects PL when another leave deduction already exists for the same employee and date`,
    description: 'A manual -0.5 DEDUCTION already exists on 2026-01-15; PL on that date is rejected and nothing changes.',
    setup: {
      ...oneEmployee('Same Date', { leaves_per_month: 2 }),
      leave_transactions: [{ id: 1, employee_id: 1, attendance_record_id: null, type: 'DEDUCTION', amount: -0.5, date: '2026-01-15', year: 2026, remarks: 'Manual leave deduction', created_by: 'admin' }],
    },
    steps: [{ call: 'mark_attendance', args: { date: '2026-01-15', records: [{ employee_id: 1, status: PL }], marked_by: 'admin' } }],
    state: LEDGER,
  },
  {
    area: 'attendance', name: '08-insufficient-balance-blocks-pl-even-with-legacy-allow-negative',
    source: `${SPEC.att} › blocks insufficient balance even when a saved legacy policy permits negative balances`,
    description: 'Policies accrue 0.25/month; PL on 2026-01-15 needs 1. Rejected for both employees, including the one whose policy has allow_negative_balance; nothing saved.',
    superseded_by: '#12',
    superseded_reason: 'US 74: over-balance PL is saved, not rejected. The balance it has (0.25) is deducted and the uncovered 0.75 day is loss of pay.',
    setup: {
      ...empty(),
      agencies: [agency(1, 'No Credit'), agency(2, 'Negative Allowed')],
      policies: [policy(1, 1, { leaves_per_month: 0.25 }), policy(2, 2, { leaves_per_month: 0.25, allow_negative_balance: true })],
      employees: [employee(1, 1, 'No Credit'), employee(2, 2, 'Negative Allowed')],
    },
    steps: [
      { call: 'mark_attendance', args: { date: '2026-01-15', records: [{ employee_id: 1, status: PL }], marked_by: 'admin' } },
      { call: 'mark_attendance', args: { date: '2026-01-15', records: [{ employee_id: 2, status: PL }], marked_by: 'admin' } },
    ],
    state: LEDGER,
  },
  {
    area: 'attendance', name: '09-pl-counted-as-present-in-date-and-month-reports',
    source: `${SPEC.att} › counts Paid Leave as present and deducts exactly one leave for every employee (present-count part)`,
    description: 'After two PL marks on 2026-02-15 the date report and month summary count both as present (and as paid_leave).',
    superseded_by: 'US 71',
    superseded_reason: 'Paid Leave becomes its own column and is no longer counted inside Present.',
    setup: {
      ...empty(),
      agencies: [agency(1, 'Agency A'), agency(2, 'Agency B')],
      policies: [policy(1, 1, { leaves_per_month: 1.25, paid_leave_deduction_days: 0.5 }),
        policy(2, 2, { leaves_per_month: 2, paid_leave_deduction_days: 1.5, allow_negative_balance: true })],
      employees: [employee(1, 1, 'Agency A'), employee(2, 2, 'Agency B')],
    },
    steps: [
      { call: 'mark_attendance', args: { date: '2026-02-15', records: [{ employee_id: 1, status: PL }, { employee_id: 2, status: PL }], marked_by: 'admin' } },
      { call: 'attendance_by_date', args: { date: '2026-02-15' }, pick: (r) => ({ ...r, records: undefined }) },
      { call: 'month_summary', args: { year: 2026, month: 2 }, pick: dayAndStats('2026-02-15') },
    ],
  },

  // ---------- leave ----------
  {
    area: 'leave', name: '01-projected-balance-materializes-current-year-accruals-once',
    source: `${SPEC.leave} › calculates and materializes current year monthly accruals once`,
    description: 'Joined 2026-10-17 at 1.25/month: projected balance as of 2026-12-02 creates Oct, Nov, Dec accruals (3.75); a second call creates none.',
    setup: oneEmployee('Accrual Employee', { leaves_per_month: 1.25 }, '2026-10-17'),
    steps: [
      { call: 'projected_balance', args: { employee_id: 1, year: 2026 } },
      { call: 'projected_balance', args: { employee_id: 1, year: 2026 } },
    ],
    state: ['leave_transactions'],
  },
  {
    area: 'leave', name: '02-opening-balance-imported-once-and-blocks-re-accrual',
    source: `${SPEC.leave} › imports a current balance once and avoids re-accruing months covered by the snapshot`,
    description: 'Opening balance 4.25 as of 2026-12-02: preview has 1 valid row, import writes one OPENING_BALANCE row, balance is 4.25 with no accruals, a second preview flags the row as already applied.',
    setup: oneEmployee('Migration Employee', { leaves_per_month: 1.25 }),
    steps: [
      { call: 'opening_balance_preview', args: { as_of_date: AS_OF, workbook: { sheets: [{ name: 'Balances', rows: [['Full Name', 'Leave Balance (Days)'], ['Migration Employee', 4.25]] }] } } },
      { call: 'opening_balance_import', args: { as_of_date: AS_OF, rows: [{ employee_id: 1, balance: 4.25 }], created_by: 'admin' } },
      { call: 'projected_balance', args: { employee_id: 1, year: 2026 } },
      { call: 'opening_balance_preview', args: { as_of_date: AS_OF, workbook: { sheets: [{ name: 'Balances', rows: [['Full Name', 'Leave Balance (Days)'], ['Migration Employee', 4.25]] }] } } },
    ],
    state: ['leave_transactions'],
  },
  {
    area: 'leave', name: '03-manual-debit-below-zero-rejected',
    source: `${SPEC.leave} › rejects a manual debit that would take the balance below zero`,
    description: 'Ledger has +0.5 on 2026-01-01 and +2 on 2026-02-01; a -1 adjustment dated 2026-01-15 only sees 0.5 and is rejected.',
    setup: ledgerOnly([{ type: 'ACCRUAL', amount: 0.5, date: '2026-01-01', year: 2026 }, { type: 'ACCRUAL', amount: 2, date: '2026-02-01', year: 2026 }]),
    steps: [{ call: 'add_adjustment', args: { employee_id: 1, amount: -1, date: '2026-01-15', year: 2026 } }],
    state: ['leave_transactions'],
  },
  {
    area: 'leave', name: '04-direct-deduction-over-balance-rejected',
    source: `${SPEC.leave} › rejects a direct leave deduction that exceeds the available balance`,
    description: 'Balance 1.0, deduction of 1.25 is rejected.',
    setup: ledgerOnly([{ type: 'ACCRUAL', amount: 1, date: '2026-01-01', year: 2026 }]),
    steps: [{ call: 'deduct_leave', args: { employee_id: 1, amount: 1.25, date: '2026-01-15', year: 2026 } }],
    state: ['leave_transactions'],
  },
  {
    area: 'leave', name: '05-deduction-of-exact-balance-allowed',
    source: `${SPEC.leave} › allows a debit that uses exactly the available balance`,
    description: 'Balance 1.0, deduction of 1 is saved as a -1 DEDUCTION.',
    setup: ledgerOnly([{ type: 'ACCRUAL', amount: 1, date: '2026-01-01', year: 2026 }]),
    steps: [{ call: 'deduct_leave', args: { employee_id: 1, amount: 1, date: '2026-01-15', year: 2026 } }],
    state: ['leave_transactions'],
  },
  {
    area: 'leave', name: '06-negative-accrual-rejected',
    source: `${SPEC.leave} › does not allow the accrual endpoint to create a negative leave transaction`,
    description: 'Accrual of -1 is rejected.',
    setup: ledgerOnly([]),
    steps: [{ call: 'add_accrual', args: { employee_id: 1, amount: -1, date: '2026-01-15', year: 2026 } }],
    state: ['leave_transactions'],
  },

  // ---------- employee ----------
  {
    area: 'employee', name: '01-valid-email-and-ten-digit-phone-accepted',
    source: `${SPEC.emp} › employee create validation accepts a valid email and ten digit phone number`,
    description: 'Create-employee input validation passes.',
    setup: empty(),
    steps: [{ call: 'validate_employee', args: { input: VALID_EMPLOYEE } }],
  },
  {
    area: 'employee', name: '02-malformed-email-rejected',
    source: `${SPEC.emp} › employee create validation rejects malformed email addresses`,
    description: 'Email without a TLD fails validation on the email field.',
    setup: empty(),
    steps: [{ call: 'validate_employee', args: { input: { ...VALID_EMPLOYEE, email: 'Sohamboll@gmail' } } }],
  },
  ...['123456789', '12345678901', '12345a7890'].map((phone, i): Case => ({
    area: 'employee', name: `0${3 + i}-phone-${phone}-rejected`,
    source: `${SPEC.emp} › employee create validation rejects phone value ${phone}`,
    description: 'Phone must be exactly 10 digits.',
    setup: empty(),
    steps: [{ call: 'validate_employee', args: { input: { ...VALID_EMPLOYEE, phone } } }],
  })),
  {
    area: 'employee', name: '06-create-employee-with-new-agency-in-one-transaction',
    source: `${SPEC.emp} › EmployeeService.createEmployee creates a new agency with the employee in one transaction (response-shape part dropped)`,
    description: 'No agencies exist. Creating an employee with agency_name " Genie " creates agency "Genie" (1234), the employee linked to it, and an EMPLOYEE user "sohambolla" whose password is the phone number and must be changed.',
    setup: empty(),
    steps: [{ call: 'create_employee', args: { input: { ...VALID_EMPLOYEE, agency_name: ' Genie ' } }, pick: () => 'ok' }],
    state: ['agencies', 'employees', 'users'],
    passwords: ['5245262546'],
  },
  {
    area: 'employee', name: '07-import-template-has-photo-column-and-instructions',
    source: `${SPEC.emp} › EmployeeService employee import photos includes profile-photo instructions in the downloadable employee template`,
    description: 'The employee import template has an Employees header row with the photo column and an Instructions sheet.',
    superseded_by: '#69',
    superseded_reason: 'The template gains four optional payroll columns (Emp ID, Department, Designation, Project Code) after the photo column, and an instruction line about them after the required columns',
    setup: empty(),
    steps: [{ call: 'employee_import_template', args: {} }],
  },
  {
    area: 'employee', name: '08-import-passes-photo-url-to-employee',
    source: `${SPEC.emp} › EmployeeService employee import photos passes an optional profile-photo URL from the workbook into the employee record`,
    description: 'One workbook row with an HTTPS photo URL creates one employee carrying that URL.',
    setup: empty(),
    steps: [{
      call: 'import_employees',
      args: { workbook: { sheets: [{ name: 'Employees', rows: [EMP_HEADER, [...EMP_ROW, 'https://example.com/soham.jpg']] }] } },
      pick: (r) => ({ created: r.created, errors: r.errors }),
    }],
    state: ['agencies', 'employees'],
  },
  {
    area: 'employee', name: '09-import-inserted-png-under-100kb',
    source: `${SPEC.emp} › EmployeeService employee import photos imports a JPEG or PNG image inserted in the employee photo column when it is below 100 KB`,
    description: 'A 1x1 PNG anchored in the photo cell of row 2 becomes a data:image/png;base64 profile photo.',
    setup: empty(),
    steps: [{
      call: 'import_employees',
      args: { workbook: {
        sheets: [{ name: 'Employees', rows: [EMP_HEADER, [...EMP_ROW, '']] }],
        images: [{ sheet: 'Employees', tl: { col: 5, row: 1 }, br: { col: 6, row: 2 }, extension: 'png', base64: PNG_1PX }],
      } },
      pick: (r) => ({ created: r.created, errors: r.errors }),
    }],
    state: ['agencies', 'employees'],
  },
  {
    area: 'employee', name: '10-import-skips-row-with-inserted-image-of-100kb',
    source: `${SPEC.emp} › EmployeeService employee import photos skips an Excel row when an inserted profile image is 100 KB or larger`,
    description: 'An inserted image of exactly 102400 bytes skips the row with an error; nothing is created.',
    setup: empty(),
    steps: [{
      call: 'import_employees',
      args: { workbook: {
        sheets: [{ name: 'Employees', rows: [EMP_HEADER, [...EMP_ROW, '']] }],
        images: [{ sheet: 'Employees', tl: { col: 5, row: 1 }, br: { col: 6, row: 2 }, extension: 'png', zero_bytes: 102400 }],
      } },
      pick: (r) => ({ created: r.created, errors: r.errors }),
    }],
    state: ['agencies', 'employees'],
  },

  // ---------- seed (all superseded: no production mode in the rewrite) ----------
  {
    area: 'seed', name: '01-production-first-admin-requires-initial-password',
    source: `${SPEC.seed} › requires an initial password before creating the first production admin`,
    description: 'No users, NODE_ENV=production, no INITIAL_ADMIN_PASSWORD: startup fails and no admin is created.',
    superseded_by: 'US 7',
    superseded_reason: 'Rewrite seeds admin/admin with a forced password change when no admin exists; there is no production mode.',
    setup: empty(),
    steps: [{ call: 'seed_admin', args: { env: { NODE_ENV: 'production' } } }],
    state: ['users'],
  },
  {
    area: 'seed', name: '02-production-rejects-default-admin-password-without-replacement',
    source: `${SPEC.seed} › rejects an existing default admin password in production without a replacement`,
    description: 'Existing admin/admin, NODE_ENV=production, INITIAL_ADMIN_PASSWORD too short (the spec\'s config returns "production" for every key): startup fails, admin unchanged.',
    superseded_by: 'US 7',
    superseded_reason: 'No production mode; an existing admin is left as is.',
    setup: { ...empty(), users: [{ id: 1, username: 'admin', password: 'admin', role: 'ADMIN', employee_id: null, must_change_password: false, active: true }] },
    steps: [{ call: 'seed_admin', args: { env: { NODE_ENV: 'production', INITIAL_ADMIN_PASSWORD: 'production' } } }],
    state: ['users'],
    passwords: ['admin', 'production'],
  },
  {
    area: 'seed', name: '03-production-replaces-default-admin-password',
    source: `${SPEC.seed} › replaces an existing default admin password with the configured production password`,
    description: 'Existing admin/admin, NODE_ENV=production, valid INITIAL_ADMIN_PASSWORD: password replaced and must_change_password set.',
    superseded_by: 'US 7',
    superseded_reason: 'No production mode; an existing admin is left as is.',
    setup: { ...empty(), users: [{ id: 1, username: 'admin', password: 'admin', role: 'ADMIN', employee_id: null, must_change_password: false, active: true }] },
    steps: [{ call: 'seed_admin', args: { env: { NODE_ENV: 'production', INITIAL_ADMIN_PASSWORD: 'A-secure-initial-password' } } }],
    state: ['users'],
    passwords: ['admin', 'A-secure-initial-password'],
  },

  // ---------- calendar (engine spec: CalendarService no longer exists, expectations copied) ----------
  {
    area: 'calendar', name: '01-sundays-are-holiday', static: true,
    source: `${SPEC.engine} › Test 5: should mark every Sunday as a HOLIDAY`,
    description: 'Sundays 2026-08-02 and 2026-08-09 are non-working.',
    superseded_by: 'US 78', superseded_reason: 'Sundays become Weekly Off, not Holiday.',
    setup: empty(),
    steps: [
      { call: 'calendar_day', args: { date: '2026-08-02' }, expect: { result: { weekday: 0, non_working: true, kind: 'HOLIDAY' } } },
      { call: 'calendar_day', args: { date: '2026-08-09' }, expect: { result: { weekday: 0, non_working: true, kind: 'HOLIDAY' } } },
    ],
  },
  {
    area: 'calendar', name: '02-second-saturday-is-holiday', static: true,
    source: `${SPEC.engine} › Test 6: should mark 2nd Saturday as a HOLIDAY`,
    description: '2026-08-08 is the 2nd Saturday of August 2026 and is non-working.',
    superseded_by: 'US 78', superseded_reason: '2nd Saturday becomes Weekly Off, not Holiday.',
    setup: empty(),
    steps: [{ call: 'calendar_day', args: { date: '2026-08-08' }, expect: { result: { weekday: 6, saturday_number: 2, non_working: true, kind: 'HOLIDAY' } } }],
  },
  {
    area: 'calendar', name: '03-fourth-saturday-is-holiday', static: true,
    source: `${SPEC.engine} › Test 7: should mark 4th Saturday as a HOLIDAY`,
    description: '2026-08-22 is the 4th Saturday of August 2026 and is non-working.',
    superseded_by: 'US 78', superseded_reason: '4th Saturday becomes Weekly Off, not Holiday.',
    setup: empty(),
    steps: [{ call: 'calendar_day', args: { date: '2026-08-22' }, expect: { result: { weekday: 6, saturday_number: 4, non_working: true, kind: 'HOLIDAY' } } }],
  },
  {
    area: 'calendar', name: '04-first-third-fifth-saturdays-are-working-days', static: true,
    source: `${SPEC.engine} › Test 8: should mark 1st, 3rd, and 5th Saturdays as normal working days`,
    description: '2026-08-01, 2026-08-15 and 2026-08-29 (1st, 3rd, 5th Saturdays) are working days.',
    setup: empty(),
    steps: [
      { call: 'calendar_day', args: { date: '2026-08-01' }, expect: { result: { weekday: 6, saturday_number: 1, non_working: false } } },
      { call: 'calendar_day', args: { date: '2026-08-15' }, expect: { result: { weekday: 6, saturday_number: 3, non_working: false } } },
      { call: 'calendar_day', args: { date: '2026-08-29' }, expect: { result: { weekday: 6, saturday_number: 5, non_working: false } } },
    ],
  },
  {
    area: 'calendar', name: '05-december-rolls-over-to-january', static: true,
    source: `${SPEC.engine} › Test 11: should correctly handle month and year transitions`,
    description: 'The month after December 2026 is January 2027.',
    setup: empty(),
    steps: [{ call: 'next_month', args: { year: 2026, month: 12 }, expect: { result: { year: 2027, month: 1 } } }],
  },
  {
    area: 'calendar', name: '06-february-days-in-leap-and-common-years', static: true,
    source: `${SPEC.engine} › Test 12: should handle February days correctly for leap and non-leap years`,
    description: 'February has 29 days in 2024 and 2028, 28 in 2025 and 2026.',
    setup: empty(),
    steps: [[2024, 29], [2025, 28], [2026, 28], [2028, 29]].map(([year, days]) => ({
      call: 'days_in_month', args: { year, month: 2 }, expect: { result: days },
    })),
  },

  // ---------- fixture parity (real anonymized data) ----------
  ...[
    [3, 'carry-forward and one PL deduction'],
    [6, 'carry-forward and two PL deductions'],
    [13, 'opening-balance import followed by a PL deduction'],
    [22, 'agency 3: adjustment, carry-forward and a PL deduction'],
    [24, 'agency 9 (one inactive and one active policy): adjustment, carry-forward, PL deduction'],
  ].map(([id, what], i): Case => ({
    area: 'fixture', name: `0${i + 1}-employee-${id}-balance-and-november-2026`,
    source: 'oracle/fixture.sqlite (captured from the NestJS services, not from a Jest spec)',
    description: `Employee ${id} (${what}). Projected 2026 leave balance as of ${AS_OF} and the November 2026 monthly attendance summary.`,
    setup: { fixture: 'oracle/fixture.sqlite' },
    steps: [
      { call: 'projected_balance', args: { employee_id: id, year: 2026 } },
      {
        call: 'employee_monthly_attendance', args: { employee_id: id, year: 2026, month: 11 },
        pick: (r) => ({ summary: r.summary, statuses: Object.fromEntries(r.records.map((x: Json) => [x.date, x.status])) }),
        superseded_by: 'US 71',
        superseded_reason: 'summary.present counts PAID_LEAVE days; under US 71 they move to their own column. statuses and the other counts stay valid.',
      },
    ],
  })),
];

// ---------- runner ----------
const VOLATILE = new Set(['created_at', 'updated_at', 'password_hash', 'transactions']);
const clean = (v: Json): Json => {
  if (Array.isArray(v)) return v.map(clean);
  if (v instanceof Date) return v.toISOString();
  if (v && typeof v === 'object') {
    return Object.fromEntries(Object.entries(v).filter(([k, x]) => !VOLATILE.has(k) && x !== undefined).map(([k, x]) => [k, clean(x)]));
  }
  return v;
};

async function openDb(setup: Json) {
  const ds = new DataSource(setup.fixture
    ? { type: 'sqljs', entities: ENTITIES, database: fs.readFileSync(FIXTURE), synchronize: false } // in-memory copy, file untouched
    : { type: 'sqljs', entities: ENTITIES, synchronize: true });
  await ds.initialize();
  if (setup.fixture) return ds;
  const insert = async (entity: Json, rows: Json[]) => { if (rows.length) await ds.getRepository(entity).insert(rows); };
  await insert(Agency, setup.agencies);
  await insert(AgencyLeavePolicy, setup.policies);
  await insert(Employee, setup.employees);
  await insert(User, await Promise.all(setup.users.map(async ({ password, ...u }: Json) => ({ ...u, password_hash: await bcrypt.hash(password, 4) }))));
  await insert(AttendanceRecord, setup.attendance_records);
  await insert(LeaveTransaction, setup.leave_transactions);
  return ds;
}

async function buildWorkbook(spec: Json) {
  const wb = new ExcelJS.Workbook();
  for (const sheet of spec.sheets) wb.addWorksheet(sheet.name).addRows(sheet.rows);
  for (const img of spec.images ?? []) {
    const buffer = img.zero_bytes ? Buffer.alloc(img.zero_bytes) : Buffer.from(img.base64, 'base64');
    const id = wb.addImage({ buffer: buffer as any, extension: img.extension });
    wb.getWorksheet(img.sheet)!.addImage(id, { tl: img.tl, br: img.br } as any);
  }
  return Buffer.from(await wb.xlsx.writeBuffer());
}

async function readWorkbook(buffer: Buffer) {
  const wb = new ExcelJS.Workbook();
  await wb.xlsx.load(buffer as any);
  return {
    sheets: wb.worksheets.map((ws) => {
      const rows: Json[] = [];
      ws.eachRow((row) => rows.push((row.values as Json[]).slice(1)));
      return { name: ws.name, rows };
    }),
  };
}

async function call(ds: DataSource, name: string, a: Json) {
  const repo = (e: Json) => ds.getRepository(e) as any;
  const attendance = new AttendanceService(repo(AttendanceRecord), repo(Employee), ds);
  const leave = new LeaveService(repo(LeaveTransaction), repo(Employee), repo(AgencyLeavePolicy));
  const employees = new EmployeeService(repo(Employee), repo(User), ds);
  switch (name) {
    case 'mark_attendance': return attendance.markAttendance(a.date, a.records, a.marked_by);
    case 'delete_attendance': return attendance.deleteAttendanceRecord(a.record_id, a.changed_by);
    case 'attendance_by_date': return attendance.getAttendanceByDate(a.date);
    case 'month_summary': return attendance.getMonthSummary(a.year, a.month);
    case 'employee_monthly_attendance': return attendance.getEmployeeMonthlyAttendance(a.employee_id, a.year, a.month);
    case 'projected_balance': return leave.getProjectedBalance(a.employee_id, a.year);
    case 'add_adjustment': return leave.addAdjustment(a);
    case 'deduct_leave': return leave.deductLeave(a);
    case 'add_accrual': return leave.addAccrual(a);
    case 'opening_balance_preview': return leave.previewOpeningBalanceImport(await buildWorkbook(a.workbook), a.as_of_date);
    case 'opening_balance_import': return leave.importOpeningBalances(a.as_of_date, a.rows, a.created_by);
    case 'validate_employee': {
      const errors = await validate(Object.assign(new CreateEmployeeDto(), a.input));
      return { errors: errors.map((e) => ({ field: e.property, messages: Object.values(e.constraints ?? {}) })) };
    }
    case 'create_employee': return employees.createEmployee(a.input);
    case 'employee_import_template': return readWorkbook(await employees.createEmployeeImportTemplate());
    case 'import_employees': return employees.importEmployeesFromExcel(await buildWorkbook(a.workbook));
    case 'seed_admin': {
      const seed = new SeedService({ get: (k: string) => a.env[k] } as any, repo(User));
      await seed.onModuleInit();
      return 'ok';
    }
    default: throw new Error(`unknown call ${name}`);
  }
}

const sortBy = (keys: string[]) => (x: Json, y: Json) => {
  for (const k of keys) {
    if (x[k] === y[k]) continue;
    if (x[k] === null) return -1;
    if (y[k] === null) return 1;
    return x[k] < y[k] ? -1 : 1;
  }
  return 0;
};

async function dumpState(ds: DataSource, tables: string[], passwords: string[]) {
  const q = (sql: string) => ds.query(sql);
  const bool = (rows: Json[], keys: string[]) => rows.map((r) => ({ ...r, ...Object.fromEntries(keys.map((k) => [k, !!r[k]])) }));
  const out: Json = {};
  for (const t of tables) {
    if (t === 'attendance_records') out[t] = await q('SELECT id, employee_id, date, status, marked_by, remarks FROM attendance_records ORDER BY id');
    if (t === 'attendance_history') out[t] = await q('SELECT attendance_record_id, employee_id, date, status_before, status_after, action, changed_by, remarks FROM attendance_history ORDER BY id');
    if (t === 'leave_transactions') {
      out[t] = (await q('SELECT employee_id, attendance_record_id, type, amount, date, year, remarks, created_by FROM leave_transactions'))
        .sort(sortBy(['employee_id', 'date', 'type', 'attendance_record_id', 'amount', 'remarks']));
    }
    if (t === 'agencies') out[t] = bool(await q('SELECT id, name, agency_number, manager_email, active FROM agencies ORDER BY id'), ['active']);
    if (t === 'employees') out[t] = bool(await q('SELECT id, full_name, email, phone, agency_id, date_of_joining, profile_photo, active FROM employees ORDER BY id'), ['active']);
    if (t === 'users') {
      const users = await q('SELECT id, username, password_hash, role, employee_id, must_change_password, active FROM users ORDER BY id');
      out[t] = [];
      for (const { password_hash, ...u } of bool(users, ['must_change_password', 'active'])) {
        let password = null;
        for (const p of passwords) if (await bcrypt.compare(p, password_hash)) password = p;
        out[t].push({ ...u, password });
      }
    }
  }
  return out;
}

const tag = (s: Step) => (s.superseded_by ? { superseded_by: s.superseded_by, superseded_reason: s.superseded_reason } : {});

const copy = (v: Json) => JSON.parse(JSON.stringify(v)); // TypeORM insert mutates its input

async function capture(c: Case) {
  const steps: Json[] = [];
  let state: Json;
  if (c.static) {
    steps.push(...c.steps.map(({ call: name, args, expect }) => ({ call: name, args, expect })));
  } else {
    const ds = await openDb(copy(c.setup));
    try {
      for (const s of c.steps) {
        try {
          const result = await call(ds, s.call, copy(s.args));
          steps.push({ call: s.call, args: s.args, expect: { result: clean(s.pick ? s.pick(result) : result) }, ...tag(s) });
        } catch (e: any) {
          steps.push({ call: s.call, args: s.args, expect: { error: e.message }, ...tag(s) });
        }
      }
      if (c.state) state = await dumpState(ds, c.state, c.passwords ?? []);
    } finally {
      await ds.destroy();
    }
  }
  const golden = {
    name: c.name,
    area: c.area,
    source: c.source,
    description: c.description,
    ...(c.superseded_by ? { superseded_by: c.superseded_by, superseded_reason: c.superseded_reason } : {}),
    origin: c.static ? 'copied-from-spec' : 'captured',
    as_of: AS_OF,
    setup: c.setup,
    steps,
    ...(state ? { expect_state: state } : {}),
  };
  const dir = path.join(OUT, c.area);
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, `${c.name}.json`), `${JSON.stringify(golden, null, 2)}\n`);
  return golden;
}

describe('golden capture', () => {
  beforeAll(() => {
    if (process.env.TZ !== 'Asia/Kolkata') throw new Error('Run with TZ=Asia/Kolkata (the Windows install timezone)');
    jest.useFakeTimers({ now: new Date(NOW), doNotFake: ['nextTick', 'setImmediate', 'clearImmediate', 'setTimeout', 'clearTimeout', 'setInterval', 'clearInterval', 'queueMicrotask', 'hrtime', 'performance'] });
    jest.spyOn(console, 'log').mockImplementation(() => undefined);
  });
  afterAll(() => jest.useRealTimers());

  it.each(CASES.map((c) => [`${c.area}/${c.name}`, c] as const))('%s', async (_label, c) => {
    const golden = await capture(c);
    expect(golden.steps).toHaveLength(c.steps.length);
  });
});
