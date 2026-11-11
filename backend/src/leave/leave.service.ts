import { Injectable, NotFoundException, BadRequestException } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import * as ExcelJS from 'exceljs';
import {
  LeaveTransaction, LeaveTransactionType,
  Employee, AgencyLeavePolicy,
} from '../entities';

const DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;
const roundDays = (value: number) => Math.round(value * 100) / 100;

interface OpeningBalanceInput {
  employee_id: number;
  balance: number;
  row?: number;
}

export interface OpeningBalancePreviewRow {
  row: number;
  employee_id?: number;
  employee_name?: string;
  agency_name?: string;
  opening_balance?: number;
  current_ledger_balance?: number;
  adjustment?: number;
  error?: string;
}

const normalizeHeader = (value: unknown) => (typeof value === 'string' ? value : '')
  .toLowerCase()
  .replace(/[^a-z0-9]/g, '');
const normalizeEmployeeName = (value: string) => value.trim().toLowerCase().replace(/\s+/g, ' ');

const cellText = (value: unknown): string => {
  if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean') {
    return String(value).trim();
  }
  if (typeof value !== 'object' || value === null) return '';

  const cellValue = value as Record<string, unknown>;
  if (typeof cellValue.text === 'string') return cellValue.text.trim();
  if ('result' in cellValue) return cellText(cellValue.result);
  if (Array.isArray(cellValue.richText)) {
    return cellValue.richText
      .map((part) => {
        if (typeof part === 'object' && part !== null && 'text' in part && typeof part.text === 'string') {
          return part.text;
        }
        return '';
      })
      .join('')
      .trim();
  }
  return '';
};

const parseBalance = (value: unknown): number | null => {
  let scalar = value;
  if (typeof scalar === 'object' && scalar !== null) {
    const cellValue = scalar as Record<string, unknown>;
    if ('result' in cellValue) scalar = cellValue.result;
    else if ('text' in cellValue) scalar = cellValue.text;
  }
  if (typeof scalar === 'string') scalar = scalar.replace(/,/g, '').trim();
  if (scalar === '' || scalar === null || scalar === undefined) return null;
  if (typeof scalar !== 'string' && typeof scalar !== 'number') return null;
  const parsed = Number(scalar);
  return Number.isFinite(parsed) ? parsed : null;
};

@Injectable()
export class LeaveService {
  constructor(
    @InjectRepository(LeaveTransaction)
    private readonly txnRepo: Repository<LeaveTransaction>,
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
    @InjectRepository(AgencyLeavePolicy)
    private readonly policyRepo: Repository<AgencyLeavePolicy>,
  ) {}

  /**
   * Calculate total leave balance for an employee in a given year
   * from the transaction ledger.
   */
  async getLeaveBalance(employeeId: number, year?: number): Promise<{
    employee_id: number;
    year: number;
    total_accrued: number;
    total_deducted: number;
    leaves_taken?: number;
    total_adjustments: number;
    manual_adjustments?: number;
    carry_forward: number;
    available_balance: number;
    balance?: number;
    transactions: LeaveTransaction[];
  }> {
    const currentYear = year || new Date().getFullYear();

    const transactions = await this.txnRepo.find({
      where: { employee_id: employeeId, year: currentYear },
      order: { created_at: 'ASC' },
    });

    let totalAccrued = 0;
    let totalDeducted = 0;
    let totalAdjustments = 0;
    let carryForward = 0;

    for (const txn of transactions) {
      switch (txn.type) {
        case LeaveTransactionType.ACCRUAL:
          totalAccrued += txn.amount;
          break;
        case LeaveTransactionType.DEDUCTION:
          totalDeducted += Math.abs(txn.amount);
          break;
        case LeaveTransactionType.ADJUSTMENT:
          totalAdjustments += txn.amount;
          break;
        case LeaveTransactionType.OPENING_BALANCE:
          // The opening-balance ledger entry is the correction from the old system's
          // snapshot to Worksy's existing ledger as of the migration date.
          totalAdjustments += txn.amount;
          break;
        case LeaveTransactionType.CARRY_FORWARD:
          carryForward += txn.amount;
          break;
      }
    }

    const availableBalance = carryForward + totalAccrued - totalDeducted + totalAdjustments;

    return {
      employee_id: employeeId,
      year: currentYear,
      total_accrued: totalAccrued,
      total_deducted: totalDeducted,
      leaves_taken: totalDeducted,
      total_adjustments: totalAdjustments,
      manual_adjustments: totalAdjustments,
      carry_forward: carryForward,
      available_balance: Math.round(availableBalance * 100) / 100,
      balance: Math.round(availableBalance * 100) / 100,
      transactions,
    };
  }

  /**
   * Calculate projected year-end leave based on agency policy
   */
  async getProjectedBalance(employeeId: number, year?: number) {
    const currentYear = year || new Date().getFullYear();
    const emp = await this.employeeRepo.findOne({
      where: { id: employeeId },
      relations: { agency: true },
    });
    if (!emp) throw new NotFoundException('Employee not found');

    const policy = await this.policyRepo.findOne({
      where: { agency_id: emp.agency_id, active: true },
    });

    if (!policy) {
      const balance = await this.getLeaveBalance(employeeId, currentYear);
      return {
        ...balance,
        leaves_per_month: 0,
        projected_year_end: balance.available_balance,
        employee_name: emp.full_name,
        agency_name: emp.agency?.name || '',
        date_of_joining: emp.date_of_joining,
      };
    }

    // Materialize the current year's monthly accruals before returning the live balance.
    // The method is idempotent, so opening the leave view repeatedly will not double-credit leave.
    if (currentYear === new Date().getFullYear()) {
      await this.initializeLeaves(employeeId, currentYear, 'system');
    }
    const balance = await this.getLeaveBalance(employeeId, currentYear);

    // Calculate months of accrual for the year
    const joiningDate = new Date(emp.date_of_joining);
    const yearStartMonth = policy.leave_year_start_month; // 1-12
    const yearEndMonth = policy.leave_year_end_month;     // 1-12

    let startMonth: number;
    if (joiningDate.getFullYear() === currentYear) {
      startMonth = Math.max(joiningDate.getMonth() + 1, yearStartMonth);
    } else if (joiningDate.getFullYear() < currentYear) {
      startMonth = yearStartMonth;
    } else {
      startMonth = 13; // Not yet joined
    }

    const totalMonths = yearEndMonth >= startMonth ? yearEndMonth - startMonth + 1 : 0;
    const projectedTotal = totalMonths * policy.leaves_per_month;

    return {
      ...balance,
      leaves_per_month: policy.leaves_per_month,
      total_eligible_months: totalMonths,
      projected_year_end: Math.round((balance.carry_forward + projectedTotal - balance.total_deducted + balance.total_adjustments) * 100) / 100,
      employee_name: emp.full_name,
      agency_name: emp.agency?.name || '',
      date_of_joining: emp.date_of_joining,
    };
  }

  /**
   * Admin: Add leave accrual for an employee
   */
  async addAccrual(data: {
    employee_id: number;
    amount: number;
    date: string;
    year: number;
    remarks?: string;
    created_by?: string;
  }) {
    if (!Number.isFinite(data.amount) || data.amount <= 0) {
      throw new BadRequestException('Leave accrual must be greater than zero');
    }
    const txn = this.txnRepo.create({
      employee_id: data.employee_id,
      type: LeaveTransactionType.ACCRUAL,
      amount: data.amount,
      date: data.date,
      year: data.year,
      remarks: data.remarks || 'Manual accrual',
      created_by: data.created_by || null,
    });
    return this.txnRepo.save(txn);
  }

  /**
   * Admin: Deduct leave for an employee
   */
  async deductLeave(data: {
    employee_id: number;
    amount: number;
    date: string;
    year: number;
    remarks?: string;
    created_by?: string;
  }) {
    // Check for duplicate deduction on same date
    const existing = await this.txnRepo.findOne({
      where: {
        employee_id: data.employee_id,
        type: LeaveTransactionType.DEDUCTION,
        date: data.date,
      },
    });
    if (existing) {
      throw new BadRequestException(`Leave already deducted for this employee on ${data.date}`);
    }

    const amount = Math.abs(data.amount);
    await this.assertAvailableLeave(data.employee_id, data.year, data.date, amount);

    const txn = this.txnRepo.create({
      employee_id: data.employee_id,
      type: LeaveTransactionType.DEDUCTION,
      amount: -amount,
      date: data.date,
      year: data.year,
      remarks: data.remarks || 'Leave taken',
      created_by: data.created_by || null,
    });
    return this.txnRepo.save(txn);
  }

  /**
   * Admin: Add manual adjustment
   */
  async addAdjustment(data: {
    employee_id: number;
    amount: number;
    date: string;
    year: number;
    remarks?: string;
    created_by?: string;
  }) {
    if (data.amount < 0) {
      await this.assertAvailableLeave(data.employee_id, data.year, data.date, Math.abs(data.amount));
    }
    const txn = this.txnRepo.create({
      employee_id: data.employee_id,
      type: LeaveTransactionType.ADJUSTMENT,
      amount: data.amount,
      date: data.date,
      year: data.year,
      remarks: data.remarks || 'Manual adjustment',
      created_by: data.created_by || null,
    });
    return this.txnRepo.save(txn);
  }

  private async assertAvailableLeave(employeeId: number, year: number, date: string, amount: number) {
    if (!Number.isFinite(amount) || amount <= 0) {
      throw new BadRequestException('Leave deduction must be greater than zero');
    }
    const transactions = await this.txnRepo.find({ where: { employee_id: employeeId, year } });
    const available = Math.round(transactions
      .filter((transaction) => transaction.date <= date)
      .reduce((sum, transaction) => sum + transaction.amount, 0) * 100) / 100;
    if (available - amount < -0.0001) {
      throw new BadRequestException(
        `Insufficient leave balance: ${available.toFixed(2)} available, ${amount.toFixed(2)} required`,
      );
    }
  }

  /**
   * Bulk initialize accruals for an employee based on policy
   */
  async initializeLeaves(employeeId: number, year?: number, createdBy?: string) {
    const currentYear = year || new Date().getFullYear();
    const emp = await this.employeeRepo.findOne({
      where: { id: employeeId },
      relations: { agency: true },
    });
    if (!emp) throw new NotFoundException('Employee not found');

    const policy = await this.policyRepo.findOne({
      where: { agency_id: emp.agency_id, active: true },
    });
    if (!policy) throw new BadRequestException('No active leave policy for this agency');

    const now = new Date();
    const actualYear = now.getFullYear();
    if (currentYear > actualYear) {
      return { message: 'Employee has not yet joined', transactions: [] };
    }
    const monthLimit = currentYear < actualYear ? 12 : now.getMonth() + 1;
    const openingBalance = await this.txnRepo.findOne({
      where: { employee_id: employeeId, type: LeaveTransactionType.OPENING_BALANCE },
      order: { date: 'DESC' },
    });

    const transactions: LeaveTransaction[] = [];

    // Accruals are earned each calendar month. The leave-year start/end controls the
    // balance cycle, but must not suppress months on either side of a year boundary.
    for (let m = 1; m <= monthLimit; m++) {
      const dateStr = `${currentYear}-${String(m).padStart(2, '0')}-01`;
      // The employee receives the full monthly entitlement for their joining month.
      const accrualMonth = dateStr.slice(0, 7);
      const joiningMonth = emp.date_of_joining.slice(0, 7);
      if (accrualMonth < joiningMonth || policy.leaves_per_month <= 0) continue;
      // An imported balance already includes accrued leave through its snapshot date.
      if (openingBalance && dateStr <= openingBalance.date) continue;

      // Check if accrual already exists for this month
      const existing = await this.txnRepo.findOne({
        where: {
          employee_id: employeeId,
          type: LeaveTransactionType.ACCRUAL,
          date: dateStr,
          year: currentYear,
        },
      });

      if (!existing) {
        const txn = this.txnRepo.create({
          employee_id: employeeId,
          type: LeaveTransactionType.ACCRUAL,
          amount: policy.leaves_per_month,
          date: dateStr,
          year: currentYear,
          remarks: `Monthly accrual for ${new Date(currentYear, m - 1).toLocaleString('default', { month: 'long' })} ${currentYear}`,
          created_by: createdBy || 'system',
        });
        transactions.push(await this.txnRepo.save(txn));
      }
    }

    return { message: `Initialized ${transactions.length} accruals`, transactions };
  }

  async createOpeningBalanceImportTemplate(): Promise<Buffer> {
    const workbook = new ExcelJS.Workbook();
    workbook.creator = 'Worksy';
    const worksheet = workbook.addWorksheet('Balances');
    worksheet.columns = [
      { header: 'Full Name', key: 'full_name', width: 32 },
      { header: 'Leave Balance (Days)', key: 'balance', width: 24 },
    ];
    worksheet.getRow(1).font = { bold: true, color: { argb: 'FFFFFFFF' } };
    worksheet.getRow(1).fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF5145CD' } };
    worksheet.views = [{ state: 'frozen', ySplit: 1 }];

    const employees = await this.employeeRepo.find({
      where: { active: true },
      relations: { agency: true },
      order: { full_name: 'ASC' },
    });
    for (const employee of employees) {
      worksheet.addRow([employee.full_name, '']);
    }

    const instructions = workbook.addWorksheet('Instructions');
    instructions.addRows([
      ['Existing leave balance import'],
      ['Fill Leave Balance (Days) with each employee’s remaining balance from the old system.'],
      ['Keep each Full Name exactly as shown so Worksy can match it to the employee record.'],
      ['Delete rows for employees that are not part of this migration.'],
      ['Names must uniquely match an active employee. Unmatched or duplicate names will be flagged in the preview.'],
      ['Select the date those balances are accurate as of in Worksy before previewing the workbook.'],
      ['The import is one-time per employee. It reconciles Worksy’s existing ledger to the supplied balance.'],
      ['Leave already included in the imported balance will not be accrued again for months through the selected date.'],
      ['Balances must be zero or positive and may have up to two decimal places.'],
      ['Preview and correct every error before confirming the import.'],
    ]);
    instructions.getRow(1).font = { bold: true, size: 14 };
    instructions.getColumn(1).width = 115;

    return Buffer.from(await workbook.xlsx.writeBuffer());
  }

  async previewOpeningBalanceImport(buffer: Buffer, asOfDate: string) {
    this.validateOpeningBalanceDate(asOfDate);

    const workbook = new ExcelJS.Workbook();
    try {
      const excelBuffer = buffer as unknown as Parameters<typeof workbook.xlsx.load>[0];
      await workbook.xlsx.load(excelBuffer);
    } catch {
      throw new BadRequestException('Could not read this Excel file. Please upload a valid .xlsx workbook.');
    }

    const worksheet = workbook.getWorksheet('Balances') || workbook.worksheets[0];
    if (!worksheet || worksheet.rowCount < 1) {
      throw new BadRequestException('The workbook needs a Balances sheet with a header row.');
    }
    if (worksheet.rowCount > 5001) {
      throw new BadRequestException('The balance workbook can contain at most 5,000 employee rows.');
    }

    const headerIndexes = new Map<string, number>();
    const headerRow = worksheet.getRow(1);
    for (let column = 1; column <= headerRow.cellCount; column += 1) {
      headerIndexes.set(normalizeHeader(cellText(headerRow.getCell(column).value)), column);
    }
    const findColumn = (aliases: string[]) => aliases
      .map((alias) => headerIndexes.get(normalizeHeader(alias)))
      .find((column) => column !== undefined);
    const nameColumn = findColumn(['Full Name', 'Employee Name', 'Name']);
    const balanceColumn = findColumn([
      'Leave Balance (Days)', 'Leave Balance Count', 'Current Balance (Days)', 'Current Balance',
      'Opening Balance', 'Available Balance', 'Balance', 'Leaves Balance',
    ]);

    if (balanceColumn === undefined) {
      throw new BadRequestException('Missing the Leave Balance (Days) column. Download the Worksy balance template for the expected format.');
    }
    if (nameColumn === undefined) {
      throw new BadRequestException('Missing the Full Name column. Worksy matches each balance to an employee by full name.');
    }

    const employees = await this.employeeRepo.find({
      where: { active: true },
      relations: { agency: true },
    });
    const parsedRows: OpeningBalancePreviewRow[] = [];
    const seenEmployees = new Set<number>();

    for (let rowNumber = 2; rowNumber <= worksheet.rowCount; rowNumber += 1) {
      const row = worksheet.getRow(rowNumber);
      const values = Array.from({ length: row.cellCount }, (_, index) => row.getCell(index + 1).value);
      if (values.every((value) => !cellText(value))) continue;

      const name = nameColumn ? cellText(row.getCell(nameColumn).value) : '';
      const rawBalance = row.getCell(balanceColumn).value;
      const balance = parseBalance(rawBalance);
      const preview: OpeningBalancePreviewRow = { row: rowNumber, employee_name: name || undefined };

      if (!name) {
        preview.error = 'Full Name is required.';
        parsedRows.push(preview);
        continue;
      }

      const normalizedName = normalizeEmployeeName(name);
      const matches = employees.filter((employee) => normalizeEmployeeName(employee.full_name) === normalizedName);
      if (matches.length === 0) {
        preview.error = 'No active employee matches this full name. Check the spelling against the Worksy employee record.';
        parsedRows.push(preview);
        continue;
      }
      if (matches.length > 1) {
        preview.error = 'This full name matches multiple active employees. Name-only mapping is ambiguous; resolve the duplicate names before importing.';
        parsedRows.push(preview);
        continue;
      }

      const employee = matches[0];
      preview.employee_id = employee.id;
      preview.employee_name = employee.full_name;
      preview.agency_name = employee.agency?.name || '';
      if (seenEmployees.has(employee.id)) {
        preview.error = 'This employee appears more than once in the workbook.';
      } else {
        seenEmployees.add(employee.id);
      }
      if (balance === null || balance < 0 || balance > 10000 || Math.abs(balance * 100 - Math.round(balance * 100)) > 0.0001) {
        preview.error = 'Leave Balance must be from 0 to 10,000 days with up to two decimal places.';
      } else {
        preview.opening_balance = roundDays(balance);
      }
      if (preview.error) {
        parsedRows.push(preview);
        continue;
      }

      const existingImport = await this.txnRepo.findOne({
        where: { employee_id: employee.id, type: LeaveTransactionType.OPENING_BALANCE },
      });
      if (existingImport) {
        preview.error = 'A balance migration has already been applied to this employee.';
        parsedRows.push(preview);
        continue;
      }

      const existingTransactions = await this.txnRepo.find({ where: { employee_id: employee.id } });
      const ledgerBalance = roundDays(existingTransactions
        .filter((transaction) => transaction.year === Number(asOfDate.slice(0, 4)) && transaction.date <= asOfDate)
        .reduce((sum, transaction) => sum + transaction.amount, 0));
      preview.current_ledger_balance = ledgerBalance;
      preview.adjustment = roundDays((preview.opening_balance || 0) - ledgerBalance);
      parsedRows.push(preview);
    }

    const validRows = parsedRows.filter((row) => !row.error && row.employee_id !== undefined && row.opening_balance !== undefined);
    const errors = parsedRows.filter((row) => row.error);
    if (parsedRows.length === 0) {
      throw new BadRequestException('The workbook does not contain any employee balance rows.');
    }

    return {
      as_of_date: asOfDate,
      total_rows: parsedRows.length,
      valid_rows: validRows.length,
      error_count: errors.length,
      rows: parsedRows,
    };
  }

  async importOpeningBalances(asOfDate: string, inputs: OpeningBalanceInput[], createdBy: string) {
    this.validateOpeningBalanceDate(asOfDate);
    if (!Array.isArray(inputs) || inputs.length === 0 || inputs.length > 5000) {
      throw new BadRequestException('Provide between 1 and 5,000 employee balances to import.');
    }

    return this.txnRepo.manager.transaction(async (manager) => {
      const seenEmployees = new Set<number>();
      const employees: Employee[] = [];
      for (const input of inputs) {
        if (!Number.isInteger(input.employee_id) || input.employee_id <= 0 || seenEmployees.has(input.employee_id)) {
          throw new BadRequestException('Each employee must have a unique, valid Employee ID. Preview the workbook again before importing.');
        }
        if (!Number.isFinite(input.balance) || input.balance < 0 || input.balance > 10000
          || Math.abs(input.balance * 100 - Math.round(input.balance * 100)) > 0.0001) {
          throw new BadRequestException(`Employee #${input.employee_id} has an invalid balance. Use 0 to 10,000 days with up to two decimal places.`);
        }
        seenEmployees.add(input.employee_id);
        const employee = await manager.findOne(Employee, { where: { id: input.employee_id, active: true } });
        if (!employee) throw new BadRequestException(`Employee #${input.employee_id} is no longer active.`);
        const existingImport = await manager.findOne(LeaveTransaction, {
          where: { employee_id: employee.id, type: LeaveTransactionType.OPENING_BALANCE },
        });
        if (existingImport) throw new BadRequestException(`A balance migration has already been applied to ${employee.full_name}.`);
        employees.push(employee);
      }

      const importedRows: { employee_id: number; employee_name: string; opening_balance: number; adjustment: number }[] = [];
      for (let index = 0; index < inputs.length; index += 1) {
        const input = inputs[index];
        const employee = employees[index];
        const transactions = await manager.find(LeaveTransaction, { where: { employee_id: employee.id } });
        const ledgerBalance = roundDays(transactions
          .filter((transaction) => transaction.year === Number(asOfDate.slice(0, 4)) && transaction.date <= asOfDate)
          .reduce((sum, transaction) => sum + transaction.amount, 0));
        const openingBalance = roundDays(input.balance);
        const adjustment = roundDays(openingBalance - ledgerBalance);
        await manager.save(LeaveTransaction, manager.create(LeaveTransaction, {
          employee_id: employee.id,
          attendance_record_id: null,
          type: LeaveTransactionType.OPENING_BALANCE,
          amount: adjustment,
          date: asOfDate,
          year: Number(asOfDate.slice(0, 4)),
          remarks: `Imported current balance snapshot of ${openingBalance.toFixed(2)} days as of ${asOfDate}; ledger reconciliation ${adjustment >= 0 ? '+' : ''}${adjustment.toFixed(2)} days`,
          created_by: createdBy,
        }));
        importedRows.push({
          employee_id: employee.id,
          employee_name: employee.full_name,
          opening_balance: openingBalance,
          adjustment,
        });
      }

      return { imported: importedRows.length, as_of_date: asOfDate, rows: importedRows };
    });
  }

  private validateOpeningBalanceDate(asOfDate: string) {
    if (!DATE_PATTERN.test(asOfDate)) {
      throw new BadRequestException('Choose a valid balance date in YYYY-MM-DD format.');
    }
    const parsed = new Date(`${asOfDate}T00:00:00.000Z`);
    if (Number.isNaN(parsed.getTime()) || parsed.toISOString().slice(0, 10) !== asOfDate) {
      throw new BadRequestException('Choose a valid balance date.');
    }
    if (asOfDate > new Date().toISOString().slice(0, 10)) {
      throw new BadRequestException('The balance as-of date cannot be in the future.');
    }
  }

  /**
   * Get all leave balances for all employees (admin view)
   */
  async getAllLeaveBalances(year?: number) {
    const currentYear = year || new Date().getFullYear();
    const employees = await this.employeeRepo.find({
      where: { active: true },
      relations: { agency: true },
      order: { full_name: 'ASC' },
    });

    const results = [];
    for (const emp of employees) {
      if (currentYear === new Date().getFullYear()) {
        await this.initializeLeaves(emp.id, currentYear, 'system');
      }
      const balance = await this.getLeaveBalance(emp.id, currentYear);
      const policy = await this.policyRepo.findOne({
        where: { agency_id: emp.agency_id, active: true },
      });

      results.push({
        ...balance,
        employee_name: emp.full_name,
        agency_name: emp.agency?.name || '',
        date_of_joining: emp.date_of_joining,
        leaves_per_month: policy?.leaves_per_month || 0,
      });
    }

    return results;
  }
}
