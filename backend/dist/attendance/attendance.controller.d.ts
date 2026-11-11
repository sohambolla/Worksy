import { AttendanceService } from './attendance.service';
import { AttendanceStatus } from '../entities';
declare class MarkAttendanceDto {
    date: string;
    records: {
        employee_id: number;
        status: AttendanceStatus;
        remarks?: string;
    }[];
}
export declare class AttendanceController {
    private readonly attendanceService;
    constructor(attendanceService: AttendanceService);
    mark(dto: MarkAttendanceDto, req: any): Promise<import("../entities").AttendanceRecord[]>;
    getByDate(date: string): Promise<{
        date: string;
        total_employees: number;
        present: number;
        paid_leave: number;
        on_site: number;
        absent: number;
        half_day: number;
        holiday: number;
        unmarked: number;
        records: {
            employee_id: number;
            employee_name: string;
            agency_name: string;
            date: string;
            status: AttendanceStatus | null;
            record_id: number | null;
            remarks: string | null;
        }[];
    }>;
    deleteRecord(id: string, req: any): Promise<{
        message: string;
        record_id: number;
    }>;
    getHistory(employeeId: string, date: string): Promise<import("../entities").AttendanceHistory[]>;
    getMonthSummary(year: string, month: string): Promise<{
        year: number;
        month: number;
        days_in_month: number;
        dates: string[];
        total_employees: number;
        days: any[];
        employees: {
            id: number;
            full_name: string;
            agency_name: string;
            stats: {
                present: number;
                paid_leave: number;
                on_site: number;
                absent: number;
                half_day: number;
                holiday: number;
            };
            records: Record<string, AttendanceStatus>;
        }[];
    }>;
    getEmployeeMonthly(employeeId: string, year: string, month: string, req: any): Promise<{
        employee: {
            id: number;
            full_name: string;
            agency_name: string;
        };
        year: number;
        month: number;
        records: import("../entities").AttendanceRecord[];
        summary: {
            present: number;
            paid_leave: number;
            on_site: number;
            absent: number;
            half_day: number;
            holiday: number;
            total_days: number;
        };
    }> | {
        error: string;
        statusCode: number;
    };
}
export {};
