import { Organization } from './organization.entity';
import { AttendanceRecord } from './attendance-record.entity';
import { LeaveBalance } from './leave-balance.entity';
import { LeaveRequest } from './leave-request.entity';
export declare enum EmployeeRole {
    EMPLOYEE = "EMPLOYEE",
    MANAGER = "MANAGER",
    HR = "HR",
    ADMIN = "ADMIN"
}
export declare class Employee {
    id: string;
    employee_code: string;
    first_name: string;
    last_name: string;
    email: string;
    phone?: string;
    password_hash: string;
    department?: string;
    designation?: string;
    date_of_birth?: string;
    joining_date?: string;
    role: EmployeeRole;
    manager_id?: string;
    profile_photo_url?: string;
    active: boolean;
    organization_id?: string;
    organization?: Organization;
    attendance_records: AttendanceRecord[];
    leave_balances: LeaveBalance[];
    leave_requests: LeaveRequest[];
    created_at: Date;
    updated_at: Date;
    get full_name(): string;
}
