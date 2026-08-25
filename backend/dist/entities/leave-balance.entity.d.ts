import { Employee } from './employee.entity';
import { LeaveType } from './leave-type.entity';
export declare class LeaveBalance {
    id: string;
    employee_id: string;
    employee: Employee;
    leave_type_id: string;
    leave_type: LeaveType;
    year: number;
    total_balance: number;
    used: number;
    pending: number;
    get available(): number;
    created_at: Date;
    updated_at: Date;
}
