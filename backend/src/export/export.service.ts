import { Injectable } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import * as ExcelJS from 'exceljs';
import { AttendanceFlag, AttendanceRecord, AttendanceStatus, Employee, LeaveTransaction } from '../entities';

@Injectable()
export class ExportService {
  constructor(
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
    @InjectRepository(AttendanceRecord)
    private readonly attendanceRepo: Repository<AttendanceRecord>,
    @InjectRepository(LeaveTransaction)
    private readonly leaveRepo: Repository<LeaveTransaction>,
    @InjectRepository(AttendanceFlag)
    private readonly flagRepo: Repository<AttendanceFlag>,
  ) {}

  /**
   * Monthly attendance sheet: one row per employee, daily columns
   */
  async generateMonthlyAttendanceSheet(year: number, month: number, agencyId?: number): Promise<Buffer> {
    const wb = new ExcelJS.Workbook();
    const ws = wb.addWorksheet(`Attendance ${year}-${String(month).padStart(2, '0')}`);

    const lastDay = new Date(year, month, 0).getDate();
    const employees = await this.employeeRepo.find({
      where: agencyId ? { active: true, agency_id: agencyId } : { active: true },
      relations: { agency: true },
      order: { full_name: 'ASC' },
    });

    // Headers
    const headers = ['#', 'Employee Name', 'Agency'];
    for (let d = 1; d <= lastDay; d++) headers.push(String(d));
    headers.push('Present', 'On Site', 'Paid Leave', 'Holiday', 'Absent', 'Half Day', 'Working Days');

    ws.addRow(headers);
    const headerRow = ws.getRow(1);
    headerRow.font = { bold: true, color: { argb: 'FFFFFFFF' } };
    headerRow.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF1E3A5F' } };
    headerRow.alignment = { horizontal: 'center' };

    // Fetch all records for the month
    const startDate = `${year}-${String(month).padStart(2, '0')}-01`;
    const endDate = `${year}-${String(month).padStart(2, '0')}-${String(lastDay).padStart(2, '0')}`;

    const records = await this.attendanceRepo
      .createQueryBuilder('a')
      .where('a.date >= :start AND a.date <= :end', { start: startDate, end: endDate })
      .getMany();

    // Build lookup: employee_id -> date -> status
    const lookup: Record<number, Record<string, string>> = {};
    for (const r of records) {
      if (!lookup[r.employee_id]) lookup[r.employee_id] = {};
      lookup[r.employee_id][r.date] = r.status;
    }

    let rowIdx = 1;
    for (const emp of employees) {
      const empRecords = lookup[emp.id] || {};
      const row: any[] = [rowIdx, emp.full_name, emp.agency?.name || ''];

      let present = 0, onSite = 0, paidLeave = 0, holiday = 0, absent = 0, halfDay = 0;

      for (let d = 1; d <= lastDay; d++) {
        const dateStr = `${year}-${String(month).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
        const status = empRecords[dateStr];
        if (status === AttendanceStatus.PRESENT) { row.push('Present'); present++; }
        else if (status === AttendanceStatus.ON_SITE) { row.push('On Site'); present++; onSite++; }
        else if (status === AttendanceStatus.PAID_LEAVE) { row.push('Paid Leave'); present++; paidLeave++; }
        else if (status === AttendanceStatus.ABSENT) { row.push('Absent'); absent++; }
        else if (status === AttendanceStatus.HALF_DAY) { row.push('Half Day'); halfDay++; }
        else if (status === AttendanceStatus.HOLIDAY) { row.push('Holiday'); holiday++; }
        else { row.push('-'); }
      }

      row.push(present, onSite, paidLeave, holiday, absent, halfDay, present + halfDay * 0.5);

      const dataRow = ws.addRow(row);
      dataRow.alignment = { horizontal: 'center' };

      // Color code cells
      for (let d = 1; d <= lastDay; d++) {
        const cell = dataRow.getCell(3 + d);
        const val = cell.value;
        if (val === 'Present') cell.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF10B981' } };
        else if (val === 'On Site') cell.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF06B6D4' } };
        else if (val === 'Paid Leave') cell.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF8B5CF6' } };
        else if (val === 'Absent') cell.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FFEC4899' } };
        else if (val === 'Half Day') cell.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FFFFC107' } };
        else if (val === 'Holiday') cell.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FFEF4444' } };
      }

      rowIdx++;
    }

    // Auto width
    ws.columns.forEach((col) => {
      col.width = col.width && col.width > 5 ? col.width : 14;
    });
    if (ws.columns[1]) ws.columns[1].width = 25;
    if (ws.columns[2]) ws.columns[2].width = 20;

    const buffer = await wb.xlsx.writeBuffer();
    return Buffer.from(buffer);
  }

  /**
   * Employee master data export
   */
  async generateEmployeeMasterSheet(): Promise<Buffer> {
    const wb = new ExcelJS.Workbook();
    const ws = wb.addWorksheet('Employee Master Data');

    const headers = ['ID', 'Full Name', 'Email', 'Phone', 'Agency', 'Agency Number', 'Date of Joining', 'Status'];
    ws.addRow(headers);
    const headerRow = ws.getRow(1);
    headerRow.font = { bold: true, color: { argb: 'FFFFFFFF' } };
    headerRow.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF1E3A5F' } };

    const employees = await this.employeeRepo.find({
      relations: { agency: true },
      order: { full_name: 'ASC' },
    });

    for (const emp of employees) {
      ws.addRow([
        emp.id,
        emp.full_name,
        emp.email,
        emp.phone,
        emp.agency?.name || '',
        emp.agency?.agency_number || '',
        emp.date_of_joining,
        emp.active ? 'Active' : 'Inactive',
      ]);
    }

    ws.columns.forEach((col, i) => {
      col.width = [6, 25, 25, 15, 20, 15, 15, 10][i] || 12;
    });

    const buffer = await wb.xlsx.writeBuffer();
    return Buffer.from(buffer);
  }

  /**
   * Leave balance report
   */
  async generateLeaveReport(year: number): Promise<Buffer> {
    const wb = new ExcelJS.Workbook();
    const ws = wb.addWorksheet(`Leave Balances ${year}`);

    const headers = ['ID', 'Employee Name', 'Agency', 'Date of Joining', 'Accrued', 'Deducted', 'Adjustments', 'Carry Forward', 'Available Balance'];
    ws.addRow(headers);
    const headerRow = ws.getRow(1);
    headerRow.font = { bold: true, color: { argb: 'FFFFFFFF' } };
    headerRow.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF1E3A5F' } };

    const employees = await this.employeeRepo.find({
      where: { active: true },
      relations: { agency: true },
      order: { full_name: 'ASC' },
    });

    for (const emp of employees) {
      const transactions = await this.leaveRepo.find({
        where: { employee_id: emp.id, year },
      });

      let accrued = 0, deducted = 0, adjustments = 0, carry = 0;
      for (const t of transactions) {
        if (t.type === 'ACCRUAL') accrued += t.amount;
        else if (t.type === 'DEDUCTION') deducted += Math.abs(t.amount);
        else if (t.type === 'ADJUSTMENT' || t.type === 'OPENING_BALANCE') adjustments += t.amount;
        else if (t.type === 'CARRY_FORWARD') carry += t.amount;
      }

      ws.addRow([
        emp.id,
        emp.full_name,
        emp.agency?.name || '',
        emp.date_of_joining,
        accrued,
        deducted,
        adjustments,
        carry,
        Math.round((carry + accrued - deducted + adjustments) * 100) / 100,
      ]);
    }

    ws.columns.forEach((col, i) => {
      col.width = [6, 25, 20, 15, 10, 10, 12, 14, 16][i] || 12;
    });

    const buffer = await wb.xlsx.writeBuffer();
    return Buffer.from(buffer);
  }

  /**
   * Flag report
   */
  async generateFlagReport(): Promise<Buffer> {
    const wb = new ExcelJS.Workbook();
    const ws = wb.addWorksheet('Attendance Flags');

    const headers = ['ID', 'Employee Name', 'Agency', 'Date', 'Reason', 'Status', 'Resolution Note', 'Resolved By', 'Created At'];
    ws.addRow(headers);
    const headerRow = ws.getRow(1);
    headerRow.font = { bold: true, color: { argb: 'FFFFFFFF' } };
    headerRow.fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF1E3A5F' } };

    const flags = await this.flagRepo.find({
      relations: { employee: { agency: true } },
      order: { created_at: 'DESC' },
    });

    for (const f of flags) {
      ws.addRow([
        f.id,
        f.employee?.full_name || '',
        f.employee?.agency?.name || '',
        f.date,
        f.reason,
        f.status,
        f.resolution_note || '',
        f.resolved_by || '',
        f.created_at?.toISOString?.() || '',
      ]);
    }

    ws.columns.forEach((col, i) => {
      col.width = [6, 25, 20, 12, 30, 15, 30, 15, 20][i] || 12;
    });

    const buffer = await wb.xlsx.writeBuffer();
    return Buffer.from(buffer);
  }
}
