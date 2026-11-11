import { Repository, DataSource } from 'typeorm';
import { Employee, User, UserRole } from '../entities';
export declare class EmployeeService {
    private readonly employeeRepo;
    private readonly userRepo;
    private readonly dataSource;
    constructor(employeeRepo: Repository<Employee>, userRepo: Repository<User>, dataSource: DataSource);
    createEmployee(data: {
        full_name: string;
        email: string;
        phone: string;
        agency_id?: number;
        agency_name?: string;
        agency_number?: string;
        date_of_joining: string;
        profile_photo?: string | null;
    }): Promise<{
        employee: Employee;
        user: {
            id: number;
            username: string;
            role: UserRole;
        };
        initial_credentials: {
            username: string;
            default_password: string;
        };
    }>;
    createEmployeeImportTemplate(): Promise<Buffer>;
    importEmployeesFromExcel(buffer: Buffer): Promise<{
        created: number;
        credentials: {
            employee_name: string;
            username: string;
            default_password: string;
        }[];
        errors: {
            row: number;
            message: string;
        }[];
    }>;
    getAllEmployees(): Promise<Employee[]>;
    getEmployeeById(id: number): Promise<Employee>;
    updateEmployee(id: number, data: Partial<Employee>): Promise<Employee>;
    deactivateEmployee(id: number): Promise<{
        success: boolean;
        message: string;
    }>;
    searchEmployees(query: string): Promise<Employee[]>;
    getEmployeesByAgency(agencyId: number): Promise<Employee[]>;
}
