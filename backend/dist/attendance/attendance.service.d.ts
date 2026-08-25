import { Repository } from 'typeorm';
import { AttendanceRecord, AttendanceStatus, AttendanceType, AttendanceLocation, Employee, Organization } from '../entities';
import { EventsGateway } from '../events/events.gateway';
export declare class CheckInDto {
    attendance_type: AttendanceType;
    client_site_name?: string;
    latitude: number;
    longitude: number;
    accuracy: number;
    device_id?: string;
    device_model?: string;
}
export declare class CheckOutDto {
    latitude: number;
    longitude: number;
    accuracy: number;
    device_id?: string;
    device_model?: string;
}
export declare class AttendanceService {
    private readonly attendanceRepo;
    private readonly locationRepo;
    private readonly employeeRepo;
    private readonly orgRepo;
    private readonly eventsGateway;
    constructor(attendanceRepo: Repository<AttendanceRecord>, locationRepo: Repository<AttendanceLocation>, employeeRepo: Repository<Employee>, orgRepo: Repository<Organization>, eventsGateway: EventsGateway);
    getOrgSettings(employeeId: string): Promise<Organization>;
    checkIn(employeeId: string, dto: CheckInDto): Promise<{
        success: boolean;
        message: string;
        record: AttendanceRecord | null;
    }>;
    checkOut(employeeId: string, dto: CheckOutDto): Promise<{
        success: boolean;
        message: string;
        record: AttendanceRecord | null;
    }>;
    calculateAttendanceStatus(totalMinutes: number, org: Organization): AttendanceStatus;
    getTodayAttendance(employeeId: string): Promise<{
        success: boolean;
        record: null;
        status: string;
        live_minutes?: undefined;
    } | {
        success: boolean;
        record: AttendanceRecord;
        status: string;
        live_minutes: number;
    } | {
        success: boolean;
        record: AttendanceRecord;
        status: AttendanceStatus;
        live_minutes?: undefined;
    }>;
    getAttendanceByDate(employeeId: string, date: string): Promise<{
        success: boolean;
        record: AttendanceRecord;
    }>;
    getHistory(employeeId: string, page?: number, limit?: number): Promise<{
        success: boolean;
        data: AttendanceRecord[];
        total: number;
        page: number;
        pages: number;
    }>;
    private getTodayDate;
    private getAttendanceWithLocations;
    evaluateEndOfDay(): Promise<void>;
}
