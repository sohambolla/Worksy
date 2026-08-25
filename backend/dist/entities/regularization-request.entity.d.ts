import { Employee } from './employee.entity';
export declare enum RegularizationType {
    ATTENDANCE_CORRECTION = "ATTENDANCE_CORRECTION",
    LEAVE_REGULARIZATION = "LEAVE_REGULARIZATION",
    COMP_OFF_REGULARIZATION = "COMP_OFF_REGULARIZATION"
}
export declare enum RegularizationRequestStatus {
    PENDING = "PENDING",
    APPROVED = "APPROVED",
    REJECTED = "REJECTED"
}
export declare class RegularizationRequest {
    id: string;
    employee_id: string;
    employee: Employee;
    date: string;
    type: RegularizationType;
    expected_check_in?: Date;
    expected_check_out?: Date;
    leave_type_id?: string;
    reason: string;
    status: RegularizationRequestStatus;
    approved_by_id?: string;
    approved_at?: Date;
    approval_comment?: string | null;
    created_at: Date;
    updated_at: Date;
}
