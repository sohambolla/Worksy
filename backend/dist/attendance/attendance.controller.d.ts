import { AttendanceService, CheckInDto, CheckOutDto } from './attendance.service';
import { CalendarService } from './calendar.service';
export declare class AttendanceController {
    private readonly attendanceService;
    private readonly calendarService;
    constructor(attendanceService: AttendanceService, calendarService: CalendarService);
    checkIn(req: any, dto: CheckInDto): Promise<{
        success: boolean;
        message: string;
        record: import("../entities").AttendanceRecord | null;
    }>;
    checkOut(req: any, dto: CheckOutDto): Promise<{
        success: boolean;
        message: string;
        record: import("../entities").AttendanceRecord | null;
    }>;
    getToday(req: any): Promise<{
        success: boolean;
        record: null;
        status: string;
        live_minutes?: undefined;
    } | {
        success: boolean;
        record: import("../entities").AttendanceRecord;
        status: string;
        live_minutes: number;
    } | {
        success: boolean;
        record: import("../entities").AttendanceRecord;
        status: import("../entities").AttendanceStatus;
        live_minutes?: undefined;
    }>;
    getCalendar(req: any, month: string): Promise<{
        month: string;
        days: import("./calendar.service").CalendarDay[];
    }>;
    getHistory(req: any, page?: string, limit?: string): Promise<{
        success: boolean;
        data: import("../entities").AttendanceRecord[];
        total: number;
        page: number;
        pages: number;
    }>;
    getByDate(req: any, date: string): Promise<{
        success: boolean;
        record: import("../entities").AttendanceRecord;
    }>;
}
