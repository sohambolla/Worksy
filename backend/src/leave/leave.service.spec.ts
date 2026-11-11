import { LeaveService } from './leave.service';
import { DataSource } from 'typeorm';
import * as ExcelJS from 'exceljs';
import {
  Agency,
  AgencyLeavePolicy,
  AttendanceFlag,
  AttendanceHistory,
  AttendanceRecord,
  Employee,
  LeaveTransaction,
} from '../entities';

describe('LeaveService non-negative balance rules', () => {
  let service: LeaveService;
  let transactions: {
    find: jest.Mock;
    findOne: jest.Mock;
    create: jest.Mock;
    save: jest.Mock;
  };

  beforeEach(() => {
    transactions = {
      find: jest.fn(),
      findOne: jest.fn(),
      create: jest.fn((value) => value),
      save: jest.fn(async (value) => value),
    };
    service = new LeaveService(transactions as any, {} as any, {} as any);
  });

  it('rejects a manual debit that would take the balance below zero', async () => {
    transactions.find.mockResolvedValue([
      { amount: 0.5, date: '2026-01-01' },
      { amount: 2, date: '2026-02-01' },
    ]);

    await expect(service.addAdjustment({
      employee_id: 1,
      amount: -1,
      date: '2026-01-15',
      year: 2026,
    })).rejects.toThrow(/Insufficient leave balance/);
    expect(transactions.save).not.toHaveBeenCalled();
  });

  it('rejects a direct leave deduction that exceeds the available balance', async () => {
    transactions.findOne.mockResolvedValue(null);
    transactions.find.mockResolvedValue([{ amount: 1, date: '2026-01-01' }]);

    await expect(service.deductLeave({
      employee_id: 1,
      amount: 1.25,
      date: '2026-01-15',
      year: 2026,
    })).rejects.toThrow(/Insufficient leave balance/);
    expect(transactions.save).not.toHaveBeenCalled();
  });

  it('allows a debit that uses exactly the available balance', async () => {
    transactions.findOne.mockResolvedValue(null);
    transactions.find.mockResolvedValue([{ amount: 1, date: '2026-01-01' }]);

    await service.deductLeave({
      employee_id: 1,
      amount: 1,
      date: '2026-01-15',
      year: 2026,
    });

    expect(transactions.save).toHaveBeenCalledWith(expect.objectContaining({ amount: -1 }));
  });

  it('does not allow the accrual endpoint to create a negative leave transaction', async () => {
    await expect(service.addAccrual({
      employee_id: 1,
      amount: -1,
      date: '2026-01-15',
      year: 2026,
    })).rejects.toThrow(/accrual must be greater than zero/i);
    expect(transactions.save).not.toHaveBeenCalled();
  });
});

describe('LeaveService calculated accruals', () => {
  let dataSource: DataSource;
  let agencyRepository: ReturnType<DataSource['getRepository']>;
  let policyRepository: ReturnType<DataSource['getRepository']>;
  let employeeRepository: ReturnType<DataSource['getRepository']>;
  let transactionRepository: ReturnType<DataSource['getRepository']>;

  beforeAll(async () => {
    dataSource = new DataSource({
      type: 'sqljs',
      entities: [
        Agency,
        AgencyLeavePolicy,
        Employee,
        AttendanceRecord,
        AttendanceHistory,
        AttendanceFlag,
        LeaveTransaction,
      ],
      synchronize: true,
    });
    await dataSource.initialize();
    agencyRepository = dataSource.getRepository(Agency);
    policyRepository = dataSource.getRepository(AgencyLeavePolicy);
    employeeRepository = dataSource.getRepository(Employee);
    transactionRepository = dataSource.getRepository(LeaveTransaction);
  });

  beforeEach(async () => {
    await transactionRepository.clear();
    await employeeRepository.clear();
    await policyRepository.clear();
    await agencyRepository.clear();
  });

  afterAll(async () => {
    if (dataSource?.isInitialized) await dataSource.destroy();
  });

  it('calculates and materializes current year monthly accruals once', async () => {
    const now = new Date();
    const year = now.getFullYear();
    const currentMonth = now.getMonth() + 1;
    const joiningMonth = Math.max(1, currentMonth - 2);
    const dateOfJoining = `${year}-${String(joiningMonth).padStart(2, '0')}-17`;
    const expectedAccrualMonths = Math.max(0, currentMonth - joiningMonth + 1);
    const agency = await agencyRepository.save(agencyRepository.create({
      name: 'Accrual Agency',
      agency_number: null,
      active: true,
    } as any));
    await policyRepository.save(policyRepository.create({
      agency_id: agency.id,
      leaves_per_month: 1.25,
      paid_leave_deduction_days: 1,
      allow_negative_balance: false,
      leave_year_start_month: 1,
      leave_year_end_month: 12,
      carry_forward: false,
      max_carry_forward: 0,
      active: true,
    } as any));
    const employee = await employeeRepository.save(employeeRepository.create({
      full_name: 'Accrual Employee',
      email: 'accrual@example.com',
      phone: '1234567890',
      agency_id: agency.id,
      date_of_joining: dateOfJoining,
      active: true,
    } as any));
    const service = new LeaveService(
      transactionRepository as any,
      employeeRepository as any,
      policyRepository as any,
    );

    const balance = await service.getProjectedBalance(employee.id, year);
    const repeatedBalance = await service.getProjectedBalance(employee.id, year);
    const accruals = await transactionRepository.find({
      where: { employee_id: employee.id, type: 'ACCRUAL' as any },
    });

    expect(balance.total_accrued).toBe(expectedAccrualMonths * 1.25);
    expect(balance.available_balance).toBe(expectedAccrualMonths * 1.25);
    expect(repeatedBalance.total_accrued).toBe(balance.total_accrued);
    expect(accruals).toHaveLength(expectedAccrualMonths);
  });

  it('imports a current balance once and avoids re-accruing months covered by the snapshot', async () => {
    const now = new Date();
    const year = now.getFullYear();
    const asOfDate = now.toISOString().slice(0, 10);
    const agency = await agencyRepository.save(agencyRepository.create({
      name: 'Migration Agency',
      agency_number: null,
      active: true,
    } as any));
    await policyRepository.save(policyRepository.create({
      agency_id: agency.id,
      leaves_per_month: 1.25,
      paid_leave_deduction_days: 1,
      allow_negative_balance: false,
      leave_year_start_month: 1,
      leave_year_end_month: 12,
      carry_forward: false,
      max_carry_forward: 0,
      active: true,
    } as any));
    const employee = await employeeRepository.save(employeeRepository.create({
      full_name: 'Migration Employee',
      email: 'migration@example.com',
      phone: '1234567890',
      agency_id: agency.id,
      date_of_joining: `${year}-01-01`,
      active: true,
    } as any));
    const service = new LeaveService(
      transactionRepository as any,
      employeeRepository as any,
      policyRepository as any,
    );

    const workbook = new ExcelJS.Workbook();
    await workbook.xlsx.load(await service.createOpeningBalanceImportTemplate() as any);
    workbook.getWorksheet('Balances')!.getRow(2).getCell(2).value = 4.25;
    const preview = await service.previewOpeningBalanceImport(
      Buffer.from(await workbook.xlsx.writeBuffer()),
      asOfDate,
    );

    expect(preview.valid_rows).toBe(1);
    expect(preview.error_count).toBe(0);
    expect(preview.rows[0].opening_balance).toBe(4.25);

    const imported = await service.importOpeningBalances(asOfDate, [
      { employee_id: employee.id, balance: 4.25 },
    ], 'admin');
    const balance = await service.getProjectedBalance(employee.id, year);
    const repeatedPreview = await service.previewOpeningBalanceImport(
      Buffer.from(await workbook.xlsx.writeBuffer()),
      asOfDate,
    );

    expect(imported.imported).toBe(1);
    expect(balance.available_balance).toBe(4.25);
    expect(repeatedPreview.error_count).toBe(1);
    expect(repeatedPreview.rows[0].error).toMatch(/already been applied/i);
    expect(await transactionRepository.count({
      where: { employee_id: employee.id, type: 'ACCRUAL' as any },
    })).toBe(0);
  });
});
