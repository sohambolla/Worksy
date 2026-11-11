import { StreamableFile } from '@nestjs/common';
import { LeaveService } from './leave.service';
export declare class LeaveController {
    private readonly leaveService;
    constructor(leaveService: LeaveService);
    getBalance(employeeId: string, year: string, req: any): Promise<{
        leaves_per_month: number;
        projected_year_end: number;
        employee_name: string;
        agency_name: string;
        date_of_joining: string;
        employee_id: number;
        year: number;
        total_accrued: number;
        total_deducted: number;
        leaves_taken?: number;
        total_adjustments: number;
        manual_adjustments?: number;
        carry_forward: number;
        available_balance: number;
        balance?: number;
        transactions: import("../entities").LeaveTransaction[];
    } | {
        error: string;
        statusCode: number;
    }>;
    getAllBalances(year: string): Promise<{
        employee_name: string;
        agency_name: string;
        date_of_joining: string;
        leaves_per_month: number;
        employee_id: number;
        year: number;
        total_accrued: number;
        total_deducted: number;
        leaves_taken?: number;
        total_adjustments: number;
        manual_adjustments?: number;
        carry_forward: number;
        available_balance: number;
        balance?: number;
        transactions: import("../entities").LeaveTransaction[];
    }[]>;
    downloadOpeningBalanceTemplate(): Promise<StreamableFile>;
    previewOpeningBalances(file: {
        originalname: string;
        buffer: Buffer;
    } | undefined, asOfDate: string): Promise<{
        as_of_date: string;
        total_rows: number;
        valid_rows: number;
        error_count: number;
        rows: import("./leave.service").OpeningBalancePreviewRow[];
    }>;
    importOpeningBalances(body: any, req: any): Promise<{
        imported: number;
        as_of_date: string;
        rows: {
            employee_id: number;
            employee_name: string;
            opening_balance: number;
            adjustment: number;
        }[];
    }>;
    addAccrual(body: any, req: any): Promise<import("../entities").LeaveTransaction>;
    deductLeave(body: any, req: any): Promise<import("../entities").LeaveTransaction>;
    addAdjustment(body: any, req: any): Promise<import("../entities").LeaveTransaction>;
    initializeLeaves(employeeId: string, year: string, req: any): Promise<{
        message: string;
        transactions: import("../entities").LeaveTransaction[];
    }>;
}
