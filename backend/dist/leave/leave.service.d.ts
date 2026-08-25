import { Repository, DataSource } from 'typeorm';
import { LeaveType, LeaveBalance, LeaveRequest, LeaveRequestStatus, AttendanceRecord } from '../entities';
export declare class LeaveService {
    private readonly leaveTypeRepo;
    private readonly leaveBalanceRepo;
    private readonly leaveRequestRepo;
    private readonly attendanceRepo;
    private readonly dataSource;
    constructor(leaveTypeRepo: Repository<LeaveType>, leaveBalanceRepo: Repository<LeaveBalance>, leaveRequestRepo: Repository<LeaveRequest>, attendanceRepo: Repository<AttendanceRecord>, dataSource: DataSource);
    getBalances(employeeId: string, year?: number): Promise<{
        success: boolean;
        year: number;
        balances: {
            id: string;
            leave_type: string;
            leave_type_name: string;
            total: number;
            used: number;
            pending: number;
            available: number;
        }[];
    }>;
    applyLeave(employeeId: string, dto: {
        leave_type_code: string;
        start_date: string;
        end_date: string;
        reason: string;
    }): Promise<{
        success: boolean;
        message: string;
        request: {
            id: string;
            leave_type: string;
            start_date: string;
            end_date: string;
            days: number;
            status: LeaveRequestStatus;
        };
    }>;
    getLeaveRequests(employeeId: string): Promise<{
        success: boolean;
        data: {
            id: string;
            leave_type: string;
            leave_type_name: string;
            start_date: string;
            end_date: string;
            days: number;
            reason: string | undefined;
            status: LeaveRequestStatus;
            created_at: Date;
        }[];
    }>;
    updateLeaveStatus(requestId: string, approverId: string, status: LeaveRequestStatus, comment?: string): Promise<{
        success: boolean;
        message: string;
        request: {
            id: string;
            status: LeaveRequestStatus;
        };
    }>;
    getLeaveTypes(): Promise<{
        success: boolean;
        data: LeaveType[];
    }>;
}
