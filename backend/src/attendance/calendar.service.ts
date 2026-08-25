import { Injectable } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository, Between } from 'typeorm';
import {
  AttendanceRecord,
  AttendanceStatus,
  Holiday,
  LeaveRequest,
  LeaveRequestStatus,
  Organization,
  Employee,
} from '../entities';

export interface CalendarDay {
  date: string;
  day_of_week: number; // 0=Sun, 6=Sat
  type: 'WORKING_DAY' | 'HOLIDAY' | 'CUSTOM_HOLIDAY';
  status: string | null;
  attendance_type?: string | null;
  check_in_at?: string | null;
  check_out_at?: string | null;
  total_minutes?: number | null;
  client_site_name?: string | null;
  holiday_name?: string | null;
}

@Injectable()
export class CalendarService {
  constructor(
    @InjectRepository(AttendanceRecord)
    private readonly attendanceRepo: Repository<AttendanceRecord>,
    @InjectRepository(Holiday)
    private readonly holidayRepo: Repository<Holiday>,
    @InjectRepository(LeaveRequest)
    private readonly leaveRequestRepo: Repository<LeaveRequest>,
    @InjectRepository(Organization)
    private readonly orgRepo: Repository<Organization>,
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
  ) {}

  /**
   * Generate calendar data for a given month
   */
  async getCalendar(
    employeeId: string,
    year: number,
    month: number,
  ): Promise<{ month: string; days: CalendarDay[] }> {
    // Get org settings
    const employee = await this.employeeRepo.findOne({
      where: { id: employeeId },
      relations: { organization: true },
    });
    const org =
      employee?.organization ||
      (await this.orgRepo.findOne({ where: { active: true } })) ||
      ({
        sunday_holiday: true,
        second_saturday_holiday: true,
        fourth_saturday_holiday: true,
      } as Organization);

    // Get all days in the month
    const daysInMonth = new Date(year, month, 0).getDate();
    const monthStr = `${year}-${String(month).padStart(2, '0')}`;
    const startDate = `${monthStr}-01`;
    const endDate = `${monthStr}-${String(daysInMonth).padStart(2, '0')}`;

    // Fetch attendance records for the month
    const attendanceRecords = await this.attendanceRepo.find({
      where: {
        employee_id: employeeId,
        date: Between(startDate, endDate),
      },
    });
    const attendanceMap = new Map<string, AttendanceRecord>();
    for (const rec of attendanceRecords) {
      attendanceMap.set(rec.date, rec);
    }

    // Fetch custom holidays for the month
    const holidays = await this.holidayRepo.find({
      where: {
        date: Between(startDate, endDate),
        active: true,
      },
    });
    const holidayMap = new Map<string, Holiday>();
    for (const h of holidays) {
      holidayMap.set(h.date, h);
    }

    // Fetch approved leave requests that overlap with this month
    const leaveRequests = await this.leaveRequestRepo.find({
      where: {
        employee_id: employeeId,
        status: LeaveRequestStatus.APPROVED,
        start_date: Between(startDate, endDate),
      },
      relations: { leave_type: true },
    });
    const leaveMap = new Map<string, LeaveRequest>();
    for (const lr of leaveRequests) {
      // Expand leave range into individual dates
      const start = new Date(lr.start_date);
      const end = new Date(lr.end_date);
      for (let d = new Date(start); d <= end; d.setDate(d.getDate() + 1)) {
        const dateStr = d.toISOString().split('T')[0];
        leaveMap.set(dateStr, lr);
      }
    }

    // Build calendar days
    const days: CalendarDay[] = [];
    for (let day = 1; day <= daysInMonth; day++) {
      const dateObj = new Date(year, month - 1, day);
      const dateStr = `${monthStr}-${String(day).padStart(2, '0')}`;
      const dayOfWeek = dateObj.getDay(); // 0=Sun, 6=Sat

      // Check if it's a dynamic holiday
      const isHolidayDay = this.isDynamicHoliday(dateObj, org);
      const customHoliday = holidayMap.get(dateStr);
      const attendance = attendanceMap.get(dateStr);
      const leave = leaveMap.get(dateStr);

      let type: 'WORKING_DAY' | 'HOLIDAY' | 'CUSTOM_HOLIDAY' = 'WORKING_DAY';
      let status: string | null = null;
      let holidayName: string | null = null;

      // Holiday priority: check holidays first
      if (isHolidayDay) {
        type = 'HOLIDAY';
        status = 'HOLIDAY';
        if (dayOfWeek === 0) holidayName = 'Sunday';
        else if (dayOfWeek === 6) {
          const saturdayNum = this.getSaturdayNumber(dateObj);
          holidayName = `${saturdayNum}${this.getOrdinalSuffix(saturdayNum)} Saturday`;
        }
      } else if (customHoliday) {
        type = 'CUSTOM_HOLIDAY';
        status = 'HOLIDAY';
        holidayName = customHoliday.name;
      } else if (leave) {
        // Approved leave
        status = leave.leave_type?.code === 'COMP_OFF' ? 'COMP_OFF' : 'PAID_LEAVE';
      } else if (attendance) {
        // Has attendance record
        status = attendance.status;
      } else {
        // No record — check if this date is in the past
        const today = new Date();
        today.setHours(0, 0, 0, 0);
        if (dateObj < today) {
          status = 'ABSENT';
        }
        // Future dates: status stays null
      }

      let checkInStr: string | null = null;
      if (attendance?.check_in_at) {
        checkInStr =
          typeof attendance.check_in_at === 'string'
            ? attendance.check_in_at
            : attendance.check_in_at.toISOString();
      }

      let checkOutStr: string | null = null;
      if (attendance?.check_out_at) {
        checkOutStr =
          typeof attendance.check_out_at === 'string'
            ? attendance.check_out_at
            : attendance.check_out_at.toISOString();
      }

      days.push({
        date: dateStr,
        day_of_week: dayOfWeek,
        type,
        status,
        attendance_type: attendance?.attendance_type || null,
        check_in_at: checkInStr,
        check_out_at: checkOutStr,
        total_minutes: attendance?.total_minutes || null,
        client_site_name: attendance?.client_site_name || null,
        holiday_name: holidayName,
      });
    }

    return { month: monthStr, days };
  }

  /**
   * Check if a date is a dynamic holiday (Sunday, 2nd Saturday, 4th Saturday)
   */
  isDynamicHoliday(date: Date, org: Organization): boolean {
    const dayOfWeek = date.getDay();

    // Sunday
    if (dayOfWeek === 0 && org.sunday_holiday) {
      return true;
    }

    // Saturday — check which Saturday of the month
    if (dayOfWeek === 6) {
      const saturdayNum = this.getSaturdayNumber(date);
      if (saturdayNum === 2 && org.second_saturday_holiday) return true;
      if (saturdayNum === 4 && org.fourth_saturday_holiday) return true;
    }

    return false;
  }

  /**
   * Get which Saturday of the month this date is (1st, 2nd, 3rd, 4th, 5th)
   */
  getSaturdayNumber(date: Date): number {
    const dayOfMonth = date.getDate();
    return Math.ceil(dayOfMonth / 7);
  }

  /**
   * Get ordinal suffix (st, nd, rd, th)
   */
  private getOrdinalSuffix(n: number): string {
    if (n === 1) return 'st';
    if (n === 2) return 'nd';
    if (n === 3) return 'rd';
    return 'th';
  }
}
