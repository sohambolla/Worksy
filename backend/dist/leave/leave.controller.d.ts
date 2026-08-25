import { LeaveService } from './leave.service';
import { LeaveRequestStatus } from '../entities';
export declare class LeaveController {
    private readonly leaveService;
    constructor(leaveService: LeaveService);
    getLeaveTypes(): Promise<{
        success: boolean;
        data: import("../entities").LeaveType[];
    }>;
    getBalances(req: any, year?: string): Promise<{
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
    getLeaveRequests(req: any): Promise<{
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
    applyLeave(req: any, body: {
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
    approveLeave(req: any, id: string, body: {
        comment?: string;
    }): Promise<{
        success: boolean;
        message: string;
        request: {
            id: string;
            status: LeaveRequestStatus;
        };
    }>;
    rejectLeave(req: any, id: string, body: {
        comment?: string;
    }): Promise<{
        success: boolean;
        message: string;
        request: {
            id: string;
            status: LeaveRequestStatus;
        };
    }>;
}
