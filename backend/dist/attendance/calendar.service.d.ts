import { Repository } from 'typeorm';
import { AttendanceRecord, Holiday, LeaveRequest, Organization, Employee } from '../entities';
export interface CalendarDay {
    date: string;
    day_of_week: number;
    type: 'WORKING_DAY' | 'HOLIDAY' | 'CUSTOM_HOLIDAY';
    status: string | null;
    attendance_type?: string | null;
    check_in_at?: string | null;
    check_out_at?: string | null;
    total_minutes?: number | null;
    client_site_name?: string | null;
    holiday_name?: string | null;
}
export declare class CalendarService {
    private readonly attendanceRepo;
    private readonly holidayRepo;
    private readonly leaveRequestRepo;
    private readonly orgRepo;
    private readonly employeeRepo;
    constructor(attendanceRepo: Repository<AttendanceRecord>, holidayRepo: Repository<Holiday>, leaveRequestRepo: Repository<LeaveRequest>, orgRepo: Repository<Organization>, employeeRepo: Repository<Employee>);
    getCalendar(employeeId: string, year: number, month: number): Promise<{
        month: string;
        days: CalendarDay[];
    }>;
    isDynamicHoliday(date: Date, org: Organization): boolean;
    getSaturdayNumber(date: Date): number;
    private getOrdinalSuffix;
}
