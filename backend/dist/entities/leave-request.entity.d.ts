import { Employee } from './employee.entity';
import { LeaveType } from './leave-type.entity';
export declare enum LeaveRequestStatus {
    PENDING = "PENDING",
    APPROVED = "APPROVED",
    REJECTED = "REJECTED",
    CANCELLED = "CANCELLED"
}
export declare class LeaveRequest {
    id: string;
    employee_id: string;
    employee: Employee;
    leave_type_id: string;
    leave_type: LeaveType;
    start_date: string;
    end_date: string;
    days: number;
    reason?: string;
    status: LeaveRequestStatus;
    approved_by_id?: string;
    approved_at?: Date;
    approval_comment?: string | null;
    created_at: Date;
    updated_at: Date;
}
