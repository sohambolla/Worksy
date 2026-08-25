import { EmployeeService } from './employee.service';
export declare class EmployeeController {
    private readonly employeeService;
    constructor(employeeService: EmployeeService);
    getAllEmployees(): Promise<{
        success: boolean;
        data: import("../entities").Employee[];
    }>;
    getBirthdays(): Promise<{
        success: boolean;
        today: any[];
        upcoming: any[];
    }>;
    getAnnouncements(): Promise<{
        success: boolean;
        data: import("../entities").Announcement[];
    }>;
    getSites(): Promise<{
        success: boolean;
        data: import("../entities").ClientSite[];
    }>;
    getHolidays(month?: string): Promise<{
        success: boolean;
        data: import("../entities").Holiday[];
    }>;
}
