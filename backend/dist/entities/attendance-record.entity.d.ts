import { Employee } from './employee.entity';
import { AttendanceLocation } from './attendance-location.entity';
export declare enum AttendanceStatus {
    PRESENT = "PRESENT",
    HALF_DAY = "HALF_DAY",
    ABSENT = "ABSENT",
    MISSING_CHECKOUT = "MISSING_CHECKOUT",
    PAID_LEAVE = "PAID_LEAVE",
    COMP_OFF = "COMP_OFF",
    HOLIDAY = "HOLIDAY",
    WFH = "WFH",
    WORKING = "WORKING"
}
export declare enum AttendanceType {
    OFFICE = "OFFICE",
    WORK_FROM_HOME = "WORK_FROM_HOME",
    CLIENT_SITE = "CLIENT_SITE",
    FIELD_WORK = "FIELD_WORK",
    BUSINESS_TRAVEL = "BUSINESS_TRAVEL",
    OTHER = "OTHER"
}
export declare enum RegularizationStatus {
    NONE = "NONE",
    PENDING = "PENDING",
    APPROVED = "APPROVED",
    REJECTED = "REJECTED"
}
export declare class AttendanceRecord {
    id: string;
    employee_id: string;
    employee: Employee;
    date: string;
    attendance_type: AttendanceType;
    check_in_at?: Date | null;
    check_out_at?: Date | null;
    total_minutes?: number | null;
    status: AttendanceStatus;
    client_site_name?: string | null;
    regularization_status: RegularizationStatus;
    locations: AttendanceLocation[];
    created_at: Date;
    updated_at: Date;
}
