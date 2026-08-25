export declare class LeaveType {
    id: string;
    code: string;
    name: string;
    description?: string;
    default_annual_balance: number;
    allow_negative_balance: boolean;
    requires_approval: boolean;
    active: boolean;
    created_at: Date;
    updated_at: Date;
}
