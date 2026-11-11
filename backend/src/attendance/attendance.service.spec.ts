import { DataSource } from 'typeorm';
import {
  Agency,
  AgencyLeavePolicy,
  AttendanceFlag,
  AttendanceHistory,
  AttendanceRecord,
  AttendanceStatus,
  Employee,
  LeaveTransaction,
  LeaveTransactionType,
} from '../entities';
import { AttendanceService } from './attendance.service';

describe('AttendanceService paid leave ledger', () => {
  let dataSource: DataSource;
  let service: AttendanceService;
  let agencies: ReturnType<DataSource['getRepository']>;
  let policies: ReturnType<DataSource['getRepository']>;
  let employees: ReturnType<DataSource['getRepository']>;
  let attendance: ReturnType<DataSource['getRepository']>;
  let history: ReturnType<DataSource['getRepository']>;
  let transactions: ReturnType<DataSource['getRepository']>;

  beforeAll(async () => {
    dataSource = new DataSource({
      type: 'sqljs',
      entities: [Agency, AgencyLeavePolicy, Employee, AttendanceRecord, AttendanceHistory, LeaveTransaction, AttendanceFlag],
      synchronize: true,
    });
    await dataSource.initialize();
    agencies = dataSource.getRepository(Agency);
    policies = dataSource.getRepository(AgencyLeavePolicy);
    employees = dataSource.getRepository(Employee);
    attendance = dataSource.getRepository(AttendanceRecord);
    history = dataSource.getRepository(AttendanceHistory);
    transactions = dataSource.getRepository(LeaveTransaction);
    service = new AttendanceService(attendance as any, employees as any, dataSource);
  });

  beforeEach(async () => {
    await attendance.clear();
    await history.clear();
    await transactions.clear();
    await employees.clear();
    await policies.clear();
    await agencies.clear();
  });

  afterAll(async () => {
    await dataSource.destroy();
  });

  const createAgencyEmployee = async (options: {
    name: string;
    leavesPerMonth: number;
    deduction: number;
    allowNegative?: boolean;
    carryForward?: boolean;
    maxCarryForward?: number;
    joiningDate?: string;
  }) => {
    const agency = await agencies.save(agencies.create({
      name: options.name,
      agency_number: null,
      active: true,
    } as any));
    await policies.save(policies.create({
      agency_id: agency.id,
      leaves_per_month: options.leavesPerMonth,
      paid_leave_deduction_days: options.deduction,
      allow_negative_balance: options.allowNegative ?? false,
      leave_year_start_month: 1,
      leave_year_end_month: 12,
      carry_forward: options.carryForward ?? false,
      max_carry_forward: options.maxCarryForward ?? 0,
      active: true,
    } as any));
    const employee = await employees.save(employees.create({
      full_name: options.name,
      email: `${options.name.toLowerCase().replace(/\s/g, '')}@example.com`,
      phone: '1234567890',
      agency_id: agency.id,
      date_of_joining: options.joiningDate ?? '2026-01-01',
      active: true,
    } as any));
    return { agency, employee };
  };

  it('counts Paid Leave as present and deducts exactly one leave for every employee', async () => {
    const first = await createAgencyEmployee({ name: 'Agency A', leavesPerMonth: 1.25, deduction: 0.5 });
    const second = await createAgencyEmployee({
      name: 'Agency B', leavesPerMonth: 2, deduction: 1.5, allowNegative: true,
    });
    await service.markAttendance('2026-02-15', [
      { employee_id: first.employee.id, status: AttendanceStatus.PAID_LEAVE },
      { employee_id: second.employee.id, status: AttendanceStatus.PAID_LEAVE },
    ], 'admin');

    const firstDebits = await transactions.find({
      where: { employee_id: first.employee.id, type: LeaveTransactionType.DEDUCTION },
    });
    const secondDebits = await transactions.find({
      where: { employee_id: second.employee.id, type: LeaveTransactionType.DEDUCTION },
    });
    expect(firstDebits.reduce((sum, txn) => sum + txn.amount, 0)).toBe(-1);
    expect(secondDebits.reduce((sum, txn) => sum + txn.amount, 0)).toBe(-1);

    const dateReport = await service.getAttendanceByDate('2026-02-15');
    expect(dateReport.present).toBe(2);
    expect(dateReport.paid_leave).toBe(2);
    const monthReport = await service.getMonthSummary(2026, 2);
    expect(monthReport.days[14].present).toBe(2);
    expect(monthReport.employees.every((row) => row.stats.present === 1)).toBe(true);
  });

  it('credits the joining month and subtracts one Paid Leave from the accrued total', async () => {
    const today = new Date(`${new Date().toISOString().slice(0, 10)}T00:00:00.000Z`);
    const attendanceDate = new Date(today.getTime() - 24 * 60 * 60 * 1000).toISOString().slice(0, 10);
    const joiningDate = new Date(Date.UTC(today.getUTCFullYear(), today.getUTCMonth() - 3, 17))
      .toISOString()
      .slice(0, 10);
    const { employee } = await createAgencyEmployee({
      name: 'Recent Joiner',
      leavesPerMonth: 1.25,
      deduction: 1,
      joiningDate,
    });

    await service.markAttendance(attendanceDate, [
      { employee_id: employee.id, status: AttendanceStatus.PAID_LEAVE },
    ], 'admin');

    const employeeTransactions = await transactions.find({ where: { employee_id: employee.id } });
    const monthlyAccruals = employeeTransactions.filter((transaction) => transaction.type === LeaveTransactionType.ACCRUAL);
    const ledgerBalance = employeeTransactions.reduce((sum, transaction) => sum + transaction.amount, 0);
    const expectedAccrualDates: string[] = [];
    const accrualMonth = new Date(Date.UTC(
      Number(joiningDate.slice(0, 4)),
      Number(joiningDate.slice(5, 7)) - 1,
      1,
    ));
    const currentMonth = new Date(Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), 1));
    while (accrualMonth <= currentMonth) {
      expectedAccrualDates.push(accrualMonth.toISOString().slice(0, 10));
      accrualMonth.setUTCMonth(accrualMonth.getUTCMonth() + 1);
    }

    expect(monthlyAccruals.map((transaction) => transaction.date)).toEqual(expectedAccrualDates);
    expect(monthlyAccruals.reduce((sum, transaction) => sum + transaction.amount, 0))
      .toBe(expectedAccrualDates.length * 1.25);
    expect(ledgerBalance).toBe(expectedAccrualDates.length * 1.25 - 1);
  });

  it('blocks insufficient balance even when a saved legacy policy permits negative balances', async () => {
    const blocked = await createAgencyEmployee({ name: 'No Credit', leavesPerMonth: 0.25, deduction: 1 });
    await expect(service.markAttendance('2026-01-15', [
      { employee_id: blocked.employee.id, status: AttendanceStatus.PAID_LEAVE },
    ], 'admin')).rejects.toThrow(/Insufficient paid leave balance/);
    expect(await attendance.count()).toBe(0);
    expect(await transactions.count()).toBe(0);

    const legacyAllowed = await createAgencyEmployee({
      name: 'Negative Allowed', leavesPerMonth: 0.25, deduction: 1, allowNegative: true,
    });
    await expect(service.markAttendance('2026-01-15', [
      { employee_id: legacyAllowed.employee.id, status: AttendanceStatus.PAID_LEAVE },
    ], 'admin')).rejects.toThrow(/Insufficient paid leave balance/);
    expect(await attendance.count()).toBe(0);
    expect(await transactions.count()).toBe(0);
  });

  it('rejects repeated employees in one batch and does not double-deduct a repeated save', async () => {
    const { employee } = await createAgencyEmployee({ name: 'Duplicate Check', leavesPerMonth: 1, deduction: 1 });
    const input = { employee_id: employee.id, status: AttendanceStatus.PAID_LEAVE };
    await expect(service.markAttendance('2026-01-15', [input, input], 'admin'))
      .rejects.toThrow(/included once/);
    await service.markAttendance('2026-01-15', [input], 'admin');
    await service.markAttendance('2026-01-15', [input], 'admin');
    expect(await attendance.count()).toBe(1);
    const debits = await transactions.find({
      where: { employee_id: employee.id, type: LeaveTransactionType.DEDUCTION },
    });
    expect(debits).toHaveLength(1);
    expect(debits[0].amount).toBe(-1);
  });

  it('rejects PL when another leave deduction already exists for the same employee and date', async () => {
    const { employee } = await createAgencyEmployee({ name: 'Same Date', leavesPerMonth: 2, deduction: 1 });
    await transactions.save(transactions.create({
      employee_id: employee.id,
      attendance_record_id: null,
      type: LeaveTransactionType.DEDUCTION,
      amount: -0.5,
      date: '2026-01-15',
      year: 2026,
      remarks: 'Manual leave deduction',
      created_by: 'admin',
    } as any));
    await expect(service.markAttendance('2026-01-15', [
      { employee_id: employee.id, status: AttendanceStatus.PAID_LEAVE },
    ], 'admin')).rejects.toThrow(/already been deducted/);
    expect(await attendance.count()).toBe(0);
    expect(await transactions.count()).toBe(1);
  });

  it('reverses PL on edits and deletes while retaining attendance and leave history', async () => {
    const { employee } = await createAgencyEmployee({ name: 'Correction', leavesPerMonth: 2, deduction: 1 });
    let [record] = await service.markAttendance('2026-01-20', [
      { employee_id: employee.id, status: AttendanceStatus.PAID_LEAVE },
    ], 'admin');
    record = (await service.markAttendance('2026-01-20', [
      { employee_id: employee.id, status: AttendanceStatus.PRESENT },
    ], 'admin'))[0];
    await service.markAttendance('2026-01-20', [
      { employee_id: employee.id, status: AttendanceStatus.PAID_LEAVE },
    ], 'admin');
    await service.deleteAttendanceRecord(record.id, 'admin');

    const historyRows = await history.find({ where: { employee_id: employee.id }, order: { id: 'ASC' } });
    expect(historyRows.map((row) => row.action)).toEqual(['MARKED', 'UPDATED', 'UPDATED', 'DELETED']);
    expect(historyRows.map((row) => row.status_after)).toEqual([
      AttendanceStatus.PAID_LEAVE,
      AttendanceStatus.PRESENT,
      AttendanceStatus.PAID_LEAVE,
      null,
    ]);
    expect(await attendance.count()).toBe(0);
    const linkedTransactions = await transactions.find({ where: { attendance_record_id: record.id } });
    expect(linkedTransactions.reduce((sum, txn) => sum + txn.amount, 0)).toBe(0);
    expect(linkedTransactions.filter((txn) => txn.type === LeaveTransactionType.ADJUSTMENT)).toHaveLength(2);
  });

  it('accrues by agency policy and caps carry-forward before applying PL', async () => {
    const { employee } = await createAgencyEmployee({
      name: 'Carry Forward',
      leavesPerMonth: 1,
      deduction: 1,
      carryForward: true,
      maxCarryForward: 3,
      joiningDate: '2025-01-01',
    });
    await service.markAttendance('2026-01-15', [
      { employee_id: employee.id, status: AttendanceStatus.PAID_LEAVE },
    ], 'admin');
    const employeeTransactions = await transactions.find({ where: { employee_id: employee.id } });
    const carry = employeeTransactions.filter((txn) => txn.type === LeaveTransactionType.CARRY_FORWARD);
    const currentYearBalance = employeeTransactions
      .filter((txn) => txn.year === 2026)
      .reduce((sum, txn) => sum + txn.amount, 0);
    expect(carry).toHaveLength(1);
    expect(carry[0].amount).toBe(3);
    expect(employeeTransactions.filter((txn) => txn.type === LeaveTransactionType.ACCRUAL && txn.year === 2025))
      .toHaveLength(12);
    const accruedMonths = new Date().getUTCMonth() + 1;
    expect(currentYearBalance).toBe(accruedMonths + 2);
  });

  it('reconciles the next leave-year carry-forward after a historical PL correction', async () => {
    const currentYear = new Date().getFullYear();
    const previousYear = currentYear - 1;
    const { employee } = await createAgencyEmployee({
      name: 'Historical Correction',
      leavesPerMonth: 1,
      deduction: 1,
      carryForward: true,
      joiningDate: `${previousYear}-01-01`,
    });
    const date = `${previousYear}-06-15`;
    const [record] = await service.markAttendance(date, [
      { employee_id: employee.id, status: AttendanceStatus.PAID_LEAVE },
    ], 'admin');
    const carryDate = `${currentYear}-01-01`;
    const carryBefore = await transactions.find({
      where: { employee_id: employee.id, type: LeaveTransactionType.CARRY_FORWARD, date: carryDate },
    });
    expect(carryBefore.reduce((sum, txn) => sum + txn.amount, 0)).toBe(currentYear === new Date().getFullYear() ? 11 : 0);

    await service.markAttendance(date, [
      { employee_id: employee.id, status: AttendanceStatus.PRESENT },
    ], 'admin');
    const carryAfter = await transactions.find({
      where: { employee_id: employee.id, type: LeaveTransactionType.CARRY_FORWARD, date: carryDate },
    });
    expect(carryAfter.reduce((sum, txn) => sum + txn.amount, 0)).toBe(12);
    expect(await history.count({ where: { attendance_record_id: record.id } })).toBe(2);
  });
});
