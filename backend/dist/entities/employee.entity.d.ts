import { Agency } from './agency.entity';
import { AttendanceRecord } from './attendance-record.entity';
import { LeaveTransaction } from './leave-transaction.entity';
import { AttendanceFlag } from './attendance-flag.entity';
export declare class Employee {
    id: number;
    full_name: string;
    email: string;
    phone: string;
    agency_id: number;
    agency: Agency;
    date_of_joining: string;
    profile_photo: string | null;
    active: boolean;
    attendance_records: AttendanceRecord[];
    leave_transactions: LeaveTransaction[];
    attendance_flags: AttendanceFlag[];
    created_at: Date;
    updated_at: Date;
}
