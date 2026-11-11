import { BadRequestException, Injectable, NotFoundException } from '@nestjs/common';
import { InjectDataSource, InjectRepository } from '@nestjs/typeorm';
import { DataSource, EntityManager, Repository } from 'typeorm';
import {
  AgencyLeavePolicy,
  AttendanceHistory,
  AttendanceHistoryAction,
  AttendanceRecord,
  AttendanceStatus,
  Employee,
  LeaveTransaction,
  LeaveTransactionType,
} from '../entities';

interface AttendanceInput {
  employee_id: number;
  status: AttendanceStatus;
  remarks?: string;
}

const DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;
const roundDays = (value: number) => Math.round(value * 100) / 100;

const validDate = (date: string) => {
  if (!DATE_PATTERN.test(date)) return false;
  const parsed = new Date(`${date}T00:00:00.000Z`);
  return !Number.isNaN(parsed.getTime()) && parsed.toISOString().slice(0, 10) === date;
};

const formatMonth = (year: number, month: number) => `${year}-${String(month).padStart(2, '0')}-01`;

@Injectable()
export class AttendanceService {
  constructor(
    @InjectRepository(AttendanceRecord)
    private readonly attendanceRepo: Repository<AttendanceRecord>,
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
    @InjectDataSource()
    private readonly dataSource: DataSource,
  ) {}

  /** Mark or update attendance and reconcile the linked Paid Leave ledger entry atomically. */
  async markAttendance(date: string, records: AttendanceInput[], markedBy: string) {
    if (!validDate(date)) throw new BadRequestException('Attendance date must be a valid YYYY-MM-DD date');
    const employeeIds = records.map((record) => record.employee_id);
    if (new Set(employeeIds).size !== employeeIds.length) {
      throw new BadRequestException('Each employee can only be included once per attendance date');
    }

    for (const record of records) {
      if (!Object.values(AttendanceStatus).includes(record.status)) {
        throw new BadRequestException(`Invalid attendance status: ${record.status}`);
      }
      if (!Number.isInteger(record.employee_id) || record.employee_id <= 0) {
        throw new BadRequestException('employee_id must be a positive integer');
      }
    }

    return this.dataSource.transaction(async (manager) => {
      const attendanceRepo = manager.getRepository(AttendanceRecord);
      const employeeRepo = manager.getRepository(Employee);
      const historyRepo = manager.getRepository(AttendanceHistory);
      const results: AttendanceRecord[] = [];

      for (const input of records) {
        const employee = await employeeRepo.findOne({ where: { id: input.employee_id } });
        if (!employee) throw new NotFoundException(`Employee ${input.employee_id} not found`);

        const existing = await attendanceRepo.findOne({
          where: { employee_id: input.employee_id, date },
        });
        const before = existing?.status ?? null;
        const attendance = existing || attendanceRepo.create({
          employee_id: input.employee_id,
          date,
        });
        attendance.status = input.status;
        attendance.marked_by = markedBy;
        if (input.remarks !== undefined) attendance.remarks = input.remarks || null;
        const saved = await attendanceRepo.save(attendance);

        await this.reconcilePaidLeave(manager, employee, saved, input.status === AttendanceStatus.PAID_LEAVE, markedBy);
        await historyRepo.save(historyRepo.create({
          attendance_record_id: saved.id,
          employee_id: saved.employee_id,
          date: saved.date,
          status_before: before,
          status_after: saved.status,
          action: before === null ? AttendanceHistoryAction.MARKED : AttendanceHistoryAction.UPDATED,
          changed_by: markedBy,
          remarks: saved.remarks,
        }));
        results.push(saved);
      }

      return results;
    });
  }

  /** Remove attendance while retaining a history row and reversing any Paid Leave debit. */
  async deleteAttendanceRecord(recordId: number, changedBy: string) {
    return this.dataSource.transaction(async (manager) => {
      const attendanceRepo = manager.getRepository(AttendanceRecord);
      const employeeRepo = manager.getRepository(Employee);
      const historyRepo = manager.getRepository(AttendanceHistory);
      const record = await attendanceRepo.findOne({ where: { id: recordId } });
      if (!record) throw new NotFoundException('Attendance record not found');

      const employee = await employeeRepo.findOne({ where: { id: record.employee_id } });
      if (!employee) throw new NotFoundException('Employee not found');
      await this.reconcilePaidLeave(manager, employee, record, false, changedBy);
      await historyRepo.save(historyRepo.create({
        attendance_record_id: record.id,
        employee_id: record.employee_id,
        date: record.date,
        status_before: record.status,
        status_after: null,
        action: AttendanceHistoryAction.DELETED,
        changed_by: changedBy,
        remarks: record.remarks,
      }));
      await attendanceRepo.remove(record);
      return { message: 'Attendance record deleted', record_id: recordId };
    });
  }

  async getAttendanceHistory(employeeId: number, date: string) {
    return this.dataSource.getRepository(AttendanceHistory).find({
      where: { employee_id: employeeId, date },
      order: { created_at: 'ASC', id: 'ASC' },
    });
  }

  /** Get all attendance records for a specific date with employee details. */
  async getAttendanceByDate(date: string) {
    const allEmployees = await this.employeeRepo.find({
      where: { active: true },
      relations: { agency: true },
      order: { full_name: 'ASC' },
    });
    const records = await this.attendanceRepo.find({
      where: { date },
      relations: { employee: { agency: true } },
    });
    const recordMap = new Map<number, AttendanceRecord>();
    records.forEach((record) => recordMap.set(record.employee_id, record));
    const result = allEmployees.map((employee) => {
      const record = recordMap.get(employee.id);
      return {
        employee_id: employee.id,
        employee_name: employee.full_name,
        agency_name: employee.agency?.name || '',
        date,
        status: record?.status || null,
        record_id: record?.id || null,
        remarks: record?.remarks || null,
      };
    });

    const paidLeave = records.filter((record) => record.status === AttendanceStatus.PAID_LEAVE).length;
    const onSite = records.filter((record) => record.status === AttendanceStatus.ON_SITE).length;
    const holiday = records.filter((record) => record.status === AttendanceStatus.HOLIDAY).length;
    const present = records.filter((record) =>
      record.status === AttendanceStatus.PRESENT
      || record.status === AttendanceStatus.ON_SITE
      || record.status === AttendanceStatus.PAID_LEAVE,
    ).length;
    const absent = records.filter((record) => record.status === AttendanceStatus.ABSENT).length;
    const halfDay = records.filter((record) => record.status === AttendanceStatus.HALF_DAY).length;

    return {
      date,
      total_employees: allEmployees.length,
      present,
      paid_leave: paidLeave,
      on_site: onSite,
      absent,
      half_day: halfDay,
      holiday,
      unmarked: allEmployees.length - records.length,
      records: result,
    };
  }

  /** Get attendance for a single employee for a given month. */
  async getEmployeeMonthlyAttendance(employeeId: number, year: number, month: number) {
    const employee = await this.employeeRepo.findOne({
      where: { id: employeeId },
      relations: { agency: true },
    });
    if (!employee) throw new NotFoundException('Employee not found');
    const startDate = `${year}-${String(month).padStart(2, '0')}-01`;
    const lastDay = new Date(year, month, 0).getDate();
    const endDate = `${year}-${String(month).padStart(2, '0')}-${String(lastDay).padStart(2, '0')}`;
    const records = await this.attendanceRepo
      .createQueryBuilder('a')
      .where('a.employee_id = :eid', { eid: employeeId })
      .andWhere('a.date >= :start AND a.date <= :end', { start: startDate, end: endDate })
      .orderBy('a.date', 'ASC')
      .getMany();
    const paidLeave = records.filter((record) => record.status === AttendanceStatus.PAID_LEAVE).length;
    const onSite = records.filter((record) => record.status === AttendanceStatus.ON_SITE).length;
    const holiday = records.filter((record) => record.status === AttendanceStatus.HOLIDAY).length;
    const present = records.filter((record) =>
      record.status === AttendanceStatus.PRESENT
      || record.status === AttendanceStatus.ON_SITE
      || record.status === AttendanceStatus.PAID_LEAVE,
    ).length;
    const absent = records.filter((record) => record.status === AttendanceStatus.ABSENT).length;
    const halfDay = records.filter((record) => record.status === AttendanceStatus.HALF_DAY).length;

    return {
      employee: { id: employee.id, full_name: employee.full_name, agency_name: employee.agency?.name || '' },
      year,
      month,
      records,
      summary: { present, paid_leave: paidLeave, on_site: onSite, absent, half_day: halfDay, holiday, total_days: lastDay },
    };
  }

  /** Get monthly summary for attendance calendar highlighting. */
  async getMonthSummary(year: number, month: number) {
    const startDate = `${year}-${String(month).padStart(2, '0')}-01`;
    const lastDay = new Date(year, month, 0).getDate();
    const endDate = `${year}-${String(month).padStart(2, '0')}-${String(lastDay).padStart(2, '0')}`;
    const employees = await this.employeeRepo.find({
      where: { active: true },
      relations: { agency: true },
      order: { full_name: 'ASC' },
    });
    const dates: string[] = [];
    const dayMap: Record<string, any> = {};
    for (let day = 1; day <= lastDay; day++) {
      const date = `${year}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
      dates.push(date);
      dayMap[date] = { date, present: 0, paid_leave: 0, on_site: 0, absent: 0, half_day: 0, holiday: 0, marked: 0, total: employees.length };
    }
    const allRecords = await this.attendanceRepo
      .createQueryBuilder('a')
      .where('a.date >= :start AND a.date <= :end', { start: startDate, end: endDate })
      .getMany();
    const employeeLookup: Record<number, Record<string, AttendanceStatus>> = {};
    for (const record of allRecords) {
      if (!employeeLookup[record.employee_id]) employeeLookup[record.employee_id] = {};
      employeeLookup[record.employee_id][record.date] = record.status;
      if (!dayMap[record.date]) continue;
      dayMap[record.date].marked++;
      if (record.status === AttendanceStatus.PRESENT) dayMap[record.date].present++;
      else if (record.status === AttendanceStatus.ON_SITE) {
        dayMap[record.date].present++;
        dayMap[record.date].on_site++;
      }
      else if (record.status === AttendanceStatus.PAID_LEAVE) {
        dayMap[record.date].present++;
        dayMap[record.date].paid_leave++;
      } else if (record.status === AttendanceStatus.ABSENT) dayMap[record.date].absent++;
      else if (record.status === AttendanceStatus.HALF_DAY) dayMap[record.date].half_day++;
      else if (record.status === AttendanceStatus.HOLIDAY) dayMap[record.date].holiday++;
    }
    const employeeRows = employees.map((employee) => {
      const records = employeeLookup[employee.id] || {};
      let present = 0;
      let paidLeave = 0;
      let onSite = 0;
      let absent = 0;
      let halfDay = 0;
      let holiday = 0;
      for (const status of Object.values(records)) {
        if (status === AttendanceStatus.PRESENT) present++;
        else if (status === AttendanceStatus.ON_SITE) { present++; onSite++; }
        else if (status === AttendanceStatus.PAID_LEAVE) { present++; paidLeave++; }
        else if (status === AttendanceStatus.ABSENT) absent++;
        else if (status === AttendanceStatus.HALF_DAY) halfDay++;
        else if (status === AttendanceStatus.HOLIDAY) holiday++;
      }
      return {
        id: employee.id,
        full_name: employee.full_name,
        agency_name: employee.agency?.name || '',
        stats: { present, paid_leave: paidLeave, on_site: onSite, absent, half_day: halfDay, holiday },
        records,
      };
    });
    return {
      year,
      month,
      days_in_month: lastDay,
      dates,
      total_employees: employees.length,
      days: Object.values(dayMap),
      employees: employeeRows,
    };
  }

  private async reconcilePaidLeave(
    manager: EntityManager,
    employee: Employee,
    attendance: AttendanceRecord,
    isPaidLeave: boolean,
    changedBy: string,
  ) {
    const transactionRepo = manager.getRepository(LeaveTransaction);
    const linkedTransactions = await transactionRepo.find({
      where: { attendance_record_id: attendance.id },
    });
    const existingNetDeduction = roundDays(linkedTransactions.reduce((sum, txn) => sum + txn.amount, 0));
    let desiredNetDeduction = 0;
    let policy = await manager.getRepository(AgencyLeavePolicy).findOne({
      where: { agency_id: employee.agency_id, active: true },
    });

    if (isPaidLeave) {
      if (!validDate(attendance.date)) throw new BadRequestException('Paid leave requires a valid YYYY-MM-DD date');
      const openingBalance = await transactionRepo.findOne({
        where: { employee_id: employee.id, type: LeaveTransactionType.OPENING_BALANCE },
      });
      if (openingBalance && attendance.date <= openingBalance.date) {
        throw new BadRequestException(
          `Paid Leave on or before ${openingBalance.date} is already included in ${employee.full_name}'s imported balance`,
        );
      }
      const dateDeductions = await transactionRepo.find({
        where: {
          employee_id: employee.id,
          type: LeaveTransactionType.DEDUCTION,
          date: attendance.date,
        },
      });
      if (dateDeductions.some((txn) => txn.attendance_record_id !== attendance.id)) {
        throw new BadRequestException(`Leave has already been deducted for ${employee.full_name} on ${attendance.date}`);
      }
      if (!policy) throw new BadRequestException(`No active leave policy for ${employee.full_name}'s agency`);
      await this.ensurePolicyAccruals(manager, employee, policy, attendance.date);
      desiredNetDeduction = -1;
    }

    const delta = roundDays(desiredNetDeduction - existingNetDeduction);
    if (!delta) return;

    if (delta < 0 && policy) {
      const transactions = await transactionRepo.find({ where: { employee_id: employee.id } });
      const cycle = this.getLeaveCycle(attendance.date, policy);
      const currentBalance = roundDays(transactions
        .filter((txn) => txn.date >= cycle.start && txn.date <= attendance.date)
        .reduce((sum, txn) => sum + txn.amount, 0));
      if (currentBalance + delta < -0.0001) {
        throw new BadRequestException(
          `Insufficient paid leave balance for ${employee.full_name}: ${currentBalance.toFixed(2)} available, ${Math.abs(delta).toFixed(2)} required`,
        );
      }
    }

    const year = Number(attendance.date.slice(0, 4));
    const reversal = delta > 0;
    const transaction = transactionRepo.create({
      employee_id: employee.id,
      attendance_record_id: attendance.id,
      type: reversal ? LeaveTransactionType.ADJUSTMENT : LeaveTransactionType.DEDUCTION,
      amount: delta,
      date: attendance.date,
      year,
      remarks: reversal
        ? `Paid Leave correction/refund for attendance record ${attendance.id}`
        : `Paid Leave deduction of ${Math.abs(delta).toFixed(2)} day(s) under agency policy #${policy?.id ?? 'unknown'} for attendance record ${attendance.id}`,
      created_by: changedBy,
    });
    await transactionRepo.save(transaction);

    if (policy) {
      const today = new Date().toISOString().slice(0, 10);
      const currentMonth = Number(today.slice(5, 7));
      const wrapsYear = policy.leave_year_start_month > policy.leave_year_end_month;
      const inPolicyCycle = wrapsYear
        ? currentMonth >= policy.leave_year_start_month || currentMonth <= policy.leave_year_end_month
        : currentMonth >= policy.leave_year_start_month && currentMonth <= policy.leave_year_end_month;
      if (attendance.date < today && inPolicyCycle) {
        await this.ensurePolicyAccruals(manager, employee, policy, today);
      }
    }
  }

  /** Materialize agency accrual and carry-forward entries before checking Paid Leave availability. */
  private async ensurePolicyAccruals(
    manager: EntityManager,
    employee: Employee,
    policy: AgencyLeavePolicy,
    date: string,
  ) {
    const cycle = this.getLeaveCycle(date, policy);
    const joinDate = employee.date_of_joining;
    if (date < joinDate) throw new BadRequestException('Paid leave cannot be marked before the employee joining date');
    const joinMonth = Number(joinDate.slice(5, 7));
    const joinYear = Number(joinDate.slice(0, 4));
    const wrapsYear = policy.leave_year_start_month > policy.leave_year_end_month;
    let firstCycleYear: number;
    if (wrapsYear) {
      firstCycleYear = joinMonth >= policy.leave_year_start_month
        ? joinYear
        : joinMonth <= policy.leave_year_end_month ? joinYear - 1 : joinYear;
    } else if (joinMonth < policy.leave_year_start_month) {
      firstCycleYear = joinYear;
    } else if (joinMonth > policy.leave_year_end_month) {
      firstCycleYear = joinYear + 1;
    } else {
      firstCycleYear = joinYear;
    }
    if (firstCycleYear > cycle.startYear) {
      throw new BadRequestException('Employee is not yet eligible for this agency leave year');
    }

    const transactionRepo = manager.getRepository(LeaveTransaction);
    const openingBalance = await transactionRepo.findOne({
      where: { employee_id: employee.id, type: LeaveTransactionType.OPENING_BALANCE },
    });
    for (let cycleYear = firstCycleYear; cycleYear <= cycle.startYear; cycleYear++) {
      const cycleStart = formatMonth(cycleYear, policy.leave_year_start_month);
      const cycleEndYear = wrapsYear ? cycleYear + 1 : cycleYear;
      const cycleEnd = `${cycleEndYear}-${String(policy.leave_year_end_month).padStart(2, '0')}-${String(new Date(cycleEndYear, policy.leave_year_end_month, 0).getDate()).padStart(2, '0')}`;
      const isTargetCycle = cycleYear === cycle.startYear;
      const cutoff = isTargetCycle ? date : cycleEnd;

      if (cycleYear > firstCycleYear && policy.carry_forward) {
        const previousCycleYear = cycleYear - 1;
        const previousStart = formatMonth(previousCycleYear, policy.leave_year_start_month);
        const previousEndYear = wrapsYear ? previousCycleYear + 1 : previousCycleYear;
        const previousEnd = `${previousEndYear}-${String(policy.leave_year_end_month).padStart(2, '0')}-${String(new Date(previousEndYear, policy.leave_year_end_month, 0).getDate()).padStart(2, '0')}`;
        const previousTransactions = await transactionRepo.find({ where: { employee_id: employee.id } });
        const previousBalance = roundDays(previousTransactions
          .filter((txn) => txn.date >= previousStart && txn.date <= previousEnd)
          .reduce((sum, txn) => sum + txn.amount, 0));
        const carry = Math.max(0, policy.max_carry_forward > 0
          ? Math.min(previousBalance, policy.max_carry_forward)
          : previousBalance);
        const existingCarry = roundDays(previousTransactions
          .filter((txn) => txn.type === LeaveTransactionType.CARRY_FORWARD && txn.date === cycleStart)
          .reduce((sum, txn) => sum + txn.amount, 0));
        const carryDelta = roundDays(carry - existingCarry);
        if (carryDelta) {
          await transactionRepo.save(transactionRepo.create({
            employee_id: employee.id,
            attendance_record_id: null,
            type: LeaveTransactionType.CARRY_FORWARD,
            amount: carryDelta,
            date: cycleStart,
            year: cycleYear,
            remarks: `Agency policy #${policy.id} carry-forward reconciliation from ${previousCycleYear}`,
            created_by: 'system',
          }));
        }
      }

      const monthlyAccruals = await transactionRepo.find({
        where: { employee_id: employee.id, type: LeaveTransactionType.ACCRUAL },
      });
      let year = cycleYear;
      let month = policy.leave_year_start_month;
      while (formatMonth(year, month) <= cutoff) {
        const accrualDate = formatMonth(year, month);
        if ((!openingBalance || accrualDate > openingBalance.date)
          && accrualDate.slice(0, 7) >= joinDate.slice(0, 7)
          && !monthlyAccruals.some((txn) => txn.date === accrualDate)) {
          const accrual = transactionRepo.create({
            employee_id: employee.id,
            attendance_record_id: null,
            type: LeaveTransactionType.ACCRUAL,
            amount: policy.leaves_per_month,
            date: accrualDate,
            year,
            remarks: `Monthly accrual under agency policy #${policy.id} for ${accrualDate.slice(0, 7)}`,
            created_by: 'system',
          });
          monthlyAccruals.push(await transactionRepo.save(accrual));
        }
        month++;
        if (month > 12) { month = 1; year++; }
      }
    }
  }

  private getLeaveCycle(date: string, policy: AgencyLeavePolicy) {
    const year = Number(date.slice(0, 4));
    const month = Number(date.slice(5, 7));
    const startMonth = policy.leave_year_start_month;
    const endMonth = policy.leave_year_end_month;
    if (startMonth < 1 || startMonth > 12 || endMonth < 1 || endMonth > 12) {
      throw new BadRequestException('Agency leave policy has invalid leave-year months');
    }
    const wrapsYear = startMonth > endMonth;
    const withinCycle = wrapsYear
      ? month >= startMonth || month <= endMonth
      : month >= startMonth && month <= endMonth;
    if (!withinCycle) throw new BadRequestException('Paid leave date is outside the agency leave year');
    const startYear = wrapsYear && month < startMonth ? year - 1 : year;
    const endYear = wrapsYear && month >= startMonth ? year + 1 : startYear;
    return {
      startYear,
      start: formatMonth(startYear, startMonth),
      end: `${endYear}-${String(endMonth).padStart(2, '0')}-${String(new Date(endYear, endMonth, 0).getDate()).padStart(2, '0')}`,
    };
  }
}
