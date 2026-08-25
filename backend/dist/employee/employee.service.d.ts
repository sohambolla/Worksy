import { Repository } from 'typeorm';
import { Employee, Announcement, ClientSite, Holiday } from '../entities';
export declare class EmployeeService {
    private readonly employeeRepo;
    private readonly announcementRepo;
    private readonly siteRepo;
    private readonly holidayRepo;
    constructor(employeeRepo: Repository<Employee>, announcementRepo: Repository<Announcement>, siteRepo: Repository<ClientSite>, holidayRepo: Repository<Holiday>);
    getAllEmployees(): Promise<{
        success: boolean;
        data: Employee[];
    }>;
    getBirthdays(): Promise<{
        success: boolean;
        today: any[];
        upcoming: any[];
    }>;
    getAnnouncements(): Promise<{
        success: boolean;
        data: Announcement[];
    }>;
    getSites(): Promise<{
        success: boolean;
        data: ClientSite[];
    }>;
    getHolidays(month?: string): Promise<{
        success: boolean;
        data: Holiday[];
    }>;
}
