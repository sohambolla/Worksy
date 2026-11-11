import { Employee } from './employee.entity';
export declare enum AttendanceStatus {
    PRESENT = "PRESENT",
    ON_SITE = "ON_SITE",
    PAID_LEAVE = "PAID_LEAVE",
    ABSENT = "ABSENT",
    HALF_DAY = "HALF_DAY",
    HOLIDAY = "HOLIDAY"
}
export declare class AttendanceRecord {
    id: number;
    employee_id: number;
    employee: Employee;
    date: string;
    status: AttendanceStatus;
    marked_by: string | null;
    remarks: string | null;
    created_at: Date;
    updated_at: Date;
}
