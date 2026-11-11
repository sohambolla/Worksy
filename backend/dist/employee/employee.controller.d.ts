import { EmployeeService } from './employee.service';
import { CreateEmployeeDto, UpdateEmployeeDto } from './dto/employee.dto';
export declare class EmployeeController {
    private readonly employeeService;
    constructor(employeeService: EmployeeService);
    create(dto: CreateEmployeeDto): Promise<{
        employee: import("../entities").Employee;
        user: {
            id: number;
            username: string;
            role: import("../entities").UserRole;
        };
        initial_credentials: {
            username: string;
            default_password: string;
        };
    }>;
    importFromExcel(file?: {
        originalname: string;
        buffer: Buffer;
    }): Promise<{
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
    importTemplate(): Promise<Buffer<ArrayBufferLike>>;
    findAll(): Promise<import("../entities").Employee[]>;
    search(q: string): Promise<import("../entities").Employee[]>;
    byAgency(agencyId: string): Promise<import("../entities").Employee[]>;
    findOne(id: string): Promise<import("../entities").Employee>;
    update(id: string, dto: UpdateEmployeeDto): Promise<import("../entities").Employee>;
    deactivate(id: string): Promise<{
        success: boolean;
        message: string;
    }>;
}
