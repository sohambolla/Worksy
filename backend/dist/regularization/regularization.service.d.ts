import { Repository, DataSource } from 'typeorm';
import { RegularizationRequest, RegularizationType, RegularizationRequestStatus, AttendanceRecord, LeaveBalance, LeaveType } from '../entities';
export declare class RegularizationService {
    private readonly regRepo;
    private readonly attendanceRepo;
    private readonly leaveBalanceRepo;
    private readonly leaveTypeRepo;
    private readonly dataSource;
    constructor(regRepo: Repository<RegularizationRequest>, attendanceRepo: Repository<AttendanceRecord>, leaveBalanceRepo: Repository<LeaveBalance>, leaveTypeRepo: Repository<LeaveType>, dataSource: DataSource);
    submitRequest(employeeId: string, dto: {
        date: string;
        type: RegularizationType;
        reason: string;
        expected_check_in?: string;
        expected_check_out?: string;
        leave_type_code?: string;
    }): Promise<{
        success: boolean;
        message: string;
        request: {
            id: string;
            date: string;
            type: RegularizationType;
            status: RegularizationRequestStatus;
        };
    }>;
    getRequests(employeeId: string): Promise<{
        success: boolean;
        data: RegularizationRequest[];
    }>;
    updateStatus(requestId: string, approverId: string, status: RegularizationRequestStatus, comment?: string): Promise<{
        success: boolean;
        message: string;
    }>;
}
