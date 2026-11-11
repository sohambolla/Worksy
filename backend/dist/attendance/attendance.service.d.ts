import { DataSource, Repository } from 'typeorm';
import { AttendanceHistory, AttendanceRecord, AttendanceStatus, Employee } from '../entities';
interface AttendanceInput {
    employee_id: number;
    status: AttendanceStatus;
    remarks?: string;
}
export declare class AttendanceService {
    private readonly attendanceRepo;
    private readonly employeeRepo;
    private readonly dataSource;
    constructor(attendanceRepo: Repository<AttendanceRecord>, employeeRepo: Repository<Employee>, dataSource: DataSource);
    markAttendance(date: string, records: AttendanceInput[], markedBy: string): Promise<AttendanceRecord[]>;
    deleteAttendanceRecord(recordId: number, changedBy: string): Promise<{
        message: string;
        record_id: number;
    }>;
    getAttendanceHistory(employeeId: number, date: string): Promise<AttendanceHistory[]>;
    getAttendanceByDate(date: string): Promise<{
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
    getEmployeeMonthlyAttendance(employeeId: number, year: number, month: number): Promise<{
        employee: {
            id: number;
            full_name: string;
            agency_name: string;
        };
        year: number;
        month: number;
        records: AttendanceRecord[];
        summary: {
            present: number;
            paid_leave: number;
            on_site: number;
            absent: number;
            half_day: number;
            holiday: number;
            total_days: number;
        };
    }>;
    getMonthSummary(year: number, month: number): Promise<{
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
    private reconcilePaidLeave;
    private ensurePolicyAccruals;
    private getLeaveCycle;
}
export {};
