import { AttendanceRecord } from './attendance-record.entity';
export declare enum LocationEventType {
    CHECK_IN = "CHECK_IN",
    CHECK_OUT = "CHECK_OUT"
}
export declare class AttendanceLocation {
    id: string;
    attendance_id: string;
    attendance_record: AttendanceRecord;
    employee_id: string;
    event_type: LocationEventType;
    latitude: number;
    longitude: number;
    accuracy: number;
    captured_at: Date;
    address?: string;
    device_id?: string;
    device_model?: string;
    created_at: Date;
}
