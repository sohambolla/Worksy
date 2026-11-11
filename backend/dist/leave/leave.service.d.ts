import { Repository } from 'typeorm';
import { LeaveTransaction, Employee, AgencyLeavePolicy } from '../entities';
interface OpeningBalanceInput {
    employee_id: number;
    balance: number;
    row?: number;
}
export interface OpeningBalancePreviewRow {
    row: number;
    employee_id?: number;
    employee_name?: string;
    agency_name?: string;
    opening_balance?: number;
    current_ledger_balance?: number;
    adjustment?: number;
    error?: string;
}
export declare class LeaveService {
    private readonly txnRepo;
    private readonly employeeRepo;
    private readonly policyRepo;
    constructor(txnRepo: Repository<LeaveTransaction>, employeeRepo: Repository<Employee>, policyRepo: Repository<AgencyLeavePolicy>);
    getLeaveBalance(employeeId: number, year?: number): Promise<{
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
        transactions: LeaveTransaction[];
    }>;
    getProjectedBalance(employeeId: number, year?: number): Promise<{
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
        transactions: LeaveTransaction[];
    } | {
        leaves_per_month: number;
        total_eligible_months: number;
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
        transactions: LeaveTransaction[];
    }>;
    addAccrual(data: {
        employee_id: number;
        amount: number;
        date: string;
        year: number;
        remarks?: string;
        created_by?: string;
    }): Promise<LeaveTransaction>;
    deductLeave(data: {
        employee_id: number;
        amount: number;
        date: string;
        year: number;
        remarks?: string;
        created_by?: string;
    }): Promise<LeaveTransaction>;
    addAdjustment(data: {
        employee_id: number;
        amount: number;
        date: string;
        year: number;
        remarks?: string;
        created_by?: string;
    }): Promise<LeaveTransaction>;
    private assertAvailableLeave;
    initializeLeaves(employeeId: number, year?: number, createdBy?: string): Promise<{
        message: string;
        transactions: LeaveTransaction[];
    }>;
    createOpeningBalanceImportTemplate(): Promise<Buffer>;
    previewOpeningBalanceImport(buffer: Buffer, asOfDate: string): Promise<{
        as_of_date: string;
        total_rows: number;
        valid_rows: number;
        error_count: number;
        rows: OpeningBalancePreviewRow[];
    }>;
    importOpeningBalances(asOfDate: string, inputs: OpeningBalanceInput[], createdBy: string): Promise<{
        imported: number;
        as_of_date: string;
        rows: {
            employee_id: number;
            employee_name: string;
            opening_balance: number;
            adjustment: number;
        }[];
    }>;
    private validateOpeningBalanceDate;
    getAllLeaveBalances(year?: number): Promise<{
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
        transactions: LeaveTransaction[];
    }[]>;
}
export {};
