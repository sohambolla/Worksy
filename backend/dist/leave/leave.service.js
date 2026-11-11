"use strict";
var __createBinding = (this && this.__createBinding) || (Object.create ? (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    var desc = Object.getOwnPropertyDescriptor(m, k);
    if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
      desc = { enumerable: true, get: function() { return m[k]; } };
    }
    Object.defineProperty(o, k2, desc);
}) : (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    o[k2] = m[k];
}));
var __setModuleDefault = (this && this.__setModuleDefault) || (Object.create ? (function(o, v) {
    Object.defineProperty(o, "default", { enumerable: true, value: v });
}) : function(o, v) {
    o["default"] = v;
});
var __decorate = (this && this.__decorate) || function (decorators, target, key, desc) {
    var c = arguments.length, r = c < 3 ? target : desc === null ? desc = Object.getOwnPropertyDescriptor(target, key) : desc, d;
    if (typeof Reflect === "object" && typeof Reflect.decorate === "function") r = Reflect.decorate(decorators, target, key, desc);
    else for (var i = decorators.length - 1; i >= 0; i--) if (d = decorators[i]) r = (c < 3 ? d(r) : c > 3 ? d(target, key, r) : d(target, key)) || r;
    return c > 3 && r && Object.defineProperty(target, key, r), r;
};
var __importStar = (this && this.__importStar) || (function () {
    var ownKeys = function(o) {
        ownKeys = Object.getOwnPropertyNames || function (o) {
            var ar = [];
            for (var k in o) if (Object.prototype.hasOwnProperty.call(o, k)) ar[ar.length] = k;
            return ar;
        };
        return ownKeys(o);
    };
    return function (mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) for (var k = ownKeys(mod), i = 0; i < k.length; i++) if (k[i] !== "default") __createBinding(result, mod, k[i]);
        __setModuleDefault(result, mod);
        return result;
    };
})();
var __metadata = (this && this.__metadata) || function (k, v) {
    if (typeof Reflect === "object" && typeof Reflect.metadata === "function") return Reflect.metadata(k, v);
};
var __param = (this && this.__param) || function (paramIndex, decorator) {
    return function (target, key) { decorator(target, key, paramIndex); }
};
Object.defineProperty(exports, "__esModule", { value: true });
exports.LeaveService = void 0;
const common_1 = require("@nestjs/common");
const typeorm_1 = require("@nestjs/typeorm");
const typeorm_2 = require("typeorm");
const ExcelJS = __importStar(require("exceljs"));
const entities_1 = require("../entities");
const DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;
const roundDays = (value) => Math.round(value * 100) / 100;
const normalizeHeader = (value) => (typeof value === 'string' ? value : '')
    .toLowerCase()
    .replace(/[^a-z0-9]/g, '');
const normalizeEmployeeName = (value) => value.trim().toLowerCase().replace(/\s+/g, ' ');
const cellText = (value) => {
    if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean') {
        return String(value).trim();
    }
    if (typeof value !== 'object' || value === null)
        return '';
    const cellValue = value;
    if (typeof cellValue.text === 'string')
        return cellValue.text.trim();
    if ('result' in cellValue)
        return cellText(cellValue.result);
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
const parseBalance = (value) => {
    let scalar = value;
    if (typeof scalar === 'object' && scalar !== null) {
        const cellValue = scalar;
        if ('result' in cellValue)
            scalar = cellValue.result;
        else if ('text' in cellValue)
            scalar = cellValue.text;
    }
    if (typeof scalar === 'string')
        scalar = scalar.replace(/,/g, '').trim();
    if (scalar === '' || scalar === null || scalar === undefined)
        return null;
    if (typeof scalar !== 'string' && typeof scalar !== 'number')
        return null;
    const parsed = Number(scalar);
    return Number.isFinite(parsed) ? parsed : null;
};
let LeaveService = class LeaveService {
    txnRepo;
    employeeRepo;
    policyRepo;
    constructor(txnRepo, employeeRepo, policyRepo) {
        this.txnRepo = txnRepo;
        this.employeeRepo = employeeRepo;
        this.policyRepo = policyRepo;
    }
    async getLeaveBalance(employeeId, year) {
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
                case entities_1.LeaveTransactionType.ACCRUAL:
                    totalAccrued += txn.amount;
                    break;
                case entities_1.LeaveTransactionType.DEDUCTION:
                    totalDeducted += Math.abs(txn.amount);
                    break;
                case entities_1.LeaveTransactionType.ADJUSTMENT:
                    totalAdjustments += txn.amount;
                    break;
                case entities_1.LeaveTransactionType.OPENING_BALANCE:
                    totalAdjustments += txn.amount;
                    break;
                case entities_1.LeaveTransactionType.CARRY_FORWARD:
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
    async getProjectedBalance(employeeId, year) {
        const currentYear = year || new Date().getFullYear();
        const emp = await this.employeeRepo.findOne({
            where: { id: employeeId },
            relations: { agency: true },
        });
        if (!emp)
            throw new common_1.NotFoundException('Employee not found');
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
        if (currentYear === new Date().getFullYear()) {
            await this.initializeLeaves(employeeId, currentYear, 'system');
        }
        const balance = await this.getLeaveBalance(employeeId, currentYear);
        const joiningDate = new Date(emp.date_of_joining);
        const yearStartMonth = policy.leave_year_start_month;
        const yearEndMonth = policy.leave_year_end_month;
        let startMonth;
        if (joiningDate.getFullYear() === currentYear) {
            startMonth = Math.max(joiningDate.getMonth() + 1, yearStartMonth);
        }
        else if (joiningDate.getFullYear() < currentYear) {
            startMonth = yearStartMonth;
        }
        else {
            startMonth = 13;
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
    async addAccrual(data) {
        if (!Number.isFinite(data.amount) || data.amount <= 0) {
            throw new common_1.BadRequestException('Leave accrual must be greater than zero');
        }
        const txn = this.txnRepo.create({
            employee_id: data.employee_id,
            type: entities_1.LeaveTransactionType.ACCRUAL,
            amount: data.amount,
            date: data.date,
            year: data.year,
            remarks: data.remarks || 'Manual accrual',
            created_by: data.created_by || null,
        });
        return this.txnRepo.save(txn);
    }
    async deductLeave(data) {
        const existing = await this.txnRepo.findOne({
            where: {
                employee_id: data.employee_id,
                type: entities_1.LeaveTransactionType.DEDUCTION,
                date: data.date,
            },
        });
        if (existing) {
            throw new common_1.BadRequestException(`Leave already deducted for this employee on ${data.date}`);
        }
        const amount = Math.abs(data.amount);
        await this.assertAvailableLeave(data.employee_id, data.year, data.date, amount);
        const txn = this.txnRepo.create({
            employee_id: data.employee_id,
            type: entities_1.LeaveTransactionType.DEDUCTION,
            amount: -amount,
            date: data.date,
            year: data.year,
            remarks: data.remarks || 'Leave taken',
            created_by: data.created_by || null,
        });
        return this.txnRepo.save(txn);
    }
    async addAdjustment(data) {
        if (data.amount < 0) {
            await this.assertAvailableLeave(data.employee_id, data.year, data.date, Math.abs(data.amount));
        }
        const txn = this.txnRepo.create({
            employee_id: data.employee_id,
            type: entities_1.LeaveTransactionType.ADJUSTMENT,
            amount: data.amount,
            date: data.date,
            year: data.year,
            remarks: data.remarks || 'Manual adjustment',
            created_by: data.created_by || null,
        });
        return this.txnRepo.save(txn);
    }
    async assertAvailableLeave(employeeId, year, date, amount) {
        if (!Number.isFinite(amount) || amount <= 0) {
            throw new common_1.BadRequestException('Leave deduction must be greater than zero');
        }
        const transactions = await this.txnRepo.find({ where: { employee_id: employeeId, year } });
        const available = Math.round(transactions
            .filter((transaction) => transaction.date <= date)
            .reduce((sum, transaction) => sum + transaction.amount, 0) * 100) / 100;
        if (available - amount < -0.0001) {
            throw new common_1.BadRequestException(`Insufficient leave balance: ${available.toFixed(2)} available, ${amount.toFixed(2)} required`);
        }
    }
    async initializeLeaves(employeeId, year, createdBy) {
        const currentYear = year || new Date().getFullYear();
        const emp = await this.employeeRepo.findOne({
            where: { id: employeeId },
            relations: { agency: true },
        });
        if (!emp)
            throw new common_1.NotFoundException('Employee not found');
        const policy = await this.policyRepo.findOne({
            where: { agency_id: emp.agency_id, active: true },
        });
        if (!policy)
            throw new common_1.BadRequestException('No active leave policy for this agency');
        const now = new Date();
        const actualYear = now.getFullYear();
        if (currentYear > actualYear) {
            return { message: 'Employee has not yet joined', transactions: [] };
        }
        const monthLimit = currentYear < actualYear ? 12 : now.getMonth() + 1;
        const openingBalance = await this.txnRepo.findOne({
            where: { employee_id: employeeId, type: entities_1.LeaveTransactionType.OPENING_BALANCE },
            order: { date: 'DESC' },
        });
        const transactions = [];
        for (let m = 1; m <= monthLimit; m++) {
            const dateStr = `${currentYear}-${String(m).padStart(2, '0')}-01`;
            const accrualMonth = dateStr.slice(0, 7);
            const joiningMonth = emp.date_of_joining.slice(0, 7);
            if (accrualMonth < joiningMonth || policy.leaves_per_month <= 0)
                continue;
            if (openingBalance && dateStr <= openingBalance.date)
                continue;
            const existing = await this.txnRepo.findOne({
                where: {
                    employee_id: employeeId,
                    type: entities_1.LeaveTransactionType.ACCRUAL,
                    date: dateStr,
                    year: currentYear,
                },
            });
            if (!existing) {
                const txn = this.txnRepo.create({
                    employee_id: employeeId,
                    type: entities_1.LeaveTransactionType.ACCRUAL,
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
    async createOpeningBalanceImportTemplate() {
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
    async previewOpeningBalanceImport(buffer, asOfDate) {
        this.validateOpeningBalanceDate(asOfDate);
        const workbook = new ExcelJS.Workbook();
        try {
            const excelBuffer = buffer;
            await workbook.xlsx.load(excelBuffer);
        }
        catch {
            throw new common_1.BadRequestException('Could not read this Excel file. Please upload a valid .xlsx workbook.');
        }
        const worksheet = workbook.getWorksheet('Balances') || workbook.worksheets[0];
        if (!worksheet || worksheet.rowCount < 1) {
            throw new common_1.BadRequestException('The workbook needs a Balances sheet with a header row.');
        }
        if (worksheet.rowCount > 5001) {
            throw new common_1.BadRequestException('The balance workbook can contain at most 5,000 employee rows.');
        }
        const headerIndexes = new Map();
        const headerRow = worksheet.getRow(1);
        for (let column = 1; column <= headerRow.cellCount; column += 1) {
            headerIndexes.set(normalizeHeader(cellText(headerRow.getCell(column).value)), column);
        }
        const findColumn = (aliases) => aliases
            .map((alias) => headerIndexes.get(normalizeHeader(alias)))
            .find((column) => column !== undefined);
        const nameColumn = findColumn(['Full Name', 'Employee Name', 'Name']);
        const balanceColumn = findColumn([
            'Leave Balance (Days)', 'Leave Balance Count', 'Current Balance (Days)', 'Current Balance',
            'Opening Balance', 'Available Balance', 'Balance', 'Leaves Balance',
        ]);
        if (balanceColumn === undefined) {
            throw new common_1.BadRequestException('Missing the Leave Balance (Days) column. Download the Worksy balance template for the expected format.');
        }
        if (nameColumn === undefined) {
            throw new common_1.BadRequestException('Missing the Full Name column. Worksy matches each balance to an employee by full name.');
        }
        const employees = await this.employeeRepo.find({
            where: { active: true },
            relations: { agency: true },
        });
        const parsedRows = [];
        const seenEmployees = new Set();
        for (let rowNumber = 2; rowNumber <= worksheet.rowCount; rowNumber += 1) {
            const row = worksheet.getRow(rowNumber);
            const values = Array.from({ length: row.cellCount }, (_, index) => row.getCell(index + 1).value);
            if (values.every((value) => !cellText(value)))
                continue;
            const name = nameColumn ? cellText(row.getCell(nameColumn).value) : '';
            const rawBalance = row.getCell(balanceColumn).value;
            const balance = parseBalance(rawBalance);
            const preview = { row: rowNumber, employee_name: name || undefined };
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
            }
            else {
                seenEmployees.add(employee.id);
            }
            if (balance === null || balance < 0 || balance > 10000 || Math.abs(balance * 100 - Math.round(balance * 100)) > 0.0001) {
                preview.error = 'Leave Balance must be from 0 to 10,000 days with up to two decimal places.';
            }
            else {
                preview.opening_balance = roundDays(balance);
            }
            if (preview.error) {
                parsedRows.push(preview);
                continue;
            }
            const existingImport = await this.txnRepo.findOne({
                where: { employee_id: employee.id, type: entities_1.LeaveTransactionType.OPENING_BALANCE },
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
            throw new common_1.BadRequestException('The workbook does not contain any employee balance rows.');
        }
        return {
            as_of_date: asOfDate,
            total_rows: parsedRows.length,
            valid_rows: validRows.length,
            error_count: errors.length,
            rows: parsedRows,
        };
    }
    async importOpeningBalances(asOfDate, inputs, createdBy) {
        this.validateOpeningBalanceDate(asOfDate);
        if (!Array.isArray(inputs) || inputs.length === 0 || inputs.length > 5000) {
            throw new common_1.BadRequestException('Provide between 1 and 5,000 employee balances to import.');
        }
        return this.txnRepo.manager.transaction(async (manager) => {
            const seenEmployees = new Set();
            const employees = [];
            for (const input of inputs) {
                if (!Number.isInteger(input.employee_id) || input.employee_id <= 0 || seenEmployees.has(input.employee_id)) {
                    throw new common_1.BadRequestException('Each employee must have a unique, valid Employee ID. Preview the workbook again before importing.');
                }
                if (!Number.isFinite(input.balance) || input.balance < 0 || input.balance > 10000
                    || Math.abs(input.balance * 100 - Math.round(input.balance * 100)) > 0.0001) {
                    throw new common_1.BadRequestException(`Employee #${input.employee_id} has an invalid balance. Use 0 to 10,000 days with up to two decimal places.`);
                }
                seenEmployees.add(input.employee_id);
                const employee = await manager.findOne(entities_1.Employee, { where: { id: input.employee_id, active: true } });
                if (!employee)
                    throw new common_1.BadRequestException(`Employee #${input.employee_id} is no longer active.`);
                const existingImport = await manager.findOne(entities_1.LeaveTransaction, {
                    where: { employee_id: employee.id, type: entities_1.LeaveTransactionType.OPENING_BALANCE },
                });
                if (existingImport)
                    throw new common_1.BadRequestException(`A balance migration has already been applied to ${employee.full_name}.`);
                employees.push(employee);
            }
            const importedRows = [];
            for (let index = 0; index < inputs.length; index += 1) {
                const input = inputs[index];
                const employee = employees[index];
                const transactions = await manager.find(entities_1.LeaveTransaction, { where: { employee_id: employee.id } });
                const ledgerBalance = roundDays(transactions
                    .filter((transaction) => transaction.year === Number(asOfDate.slice(0, 4)) && transaction.date <= asOfDate)
                    .reduce((sum, transaction) => sum + transaction.amount, 0));
                const openingBalance = roundDays(input.balance);
                const adjustment = roundDays(openingBalance - ledgerBalance);
                await manager.save(entities_1.LeaveTransaction, manager.create(entities_1.LeaveTransaction, {
                    employee_id: employee.id,
                    attendance_record_id: null,
                    type: entities_1.LeaveTransactionType.OPENING_BALANCE,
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
    validateOpeningBalanceDate(asOfDate) {
        if (!DATE_PATTERN.test(asOfDate)) {
            throw new common_1.BadRequestException('Choose a valid balance date in YYYY-MM-DD format.');
        }
        const parsed = new Date(`${asOfDate}T00:00:00.000Z`);
        if (Number.isNaN(parsed.getTime()) || parsed.toISOString().slice(0, 10) !== asOfDate) {
            throw new common_1.BadRequestException('Choose a valid balance date.');
        }
        if (asOfDate > new Date().toISOString().slice(0, 10)) {
            throw new common_1.BadRequestException('The balance as-of date cannot be in the future.');
        }
    }
    async getAllLeaveBalances(year) {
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
};
exports.LeaveService = LeaveService;
exports.LeaveService = LeaveService = __decorate([
    (0, common_1.Injectable)(),
    __param(0, (0, typeorm_1.InjectRepository)(entities_1.LeaveTransaction)),
    __param(1, (0, typeorm_1.InjectRepository)(entities_1.Employee)),
    __param(2, (0, typeorm_1.InjectRepository)(entities_1.AgencyLeavePolicy)),
    __metadata("design:paramtypes", [typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository])
], LeaveService);
//# sourceMappingURL=leave.service.js.map