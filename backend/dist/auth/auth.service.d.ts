import { JwtService } from '@nestjs/jwt';
import { Repository, DataSource } from 'typeorm';
import { Employee, EmployeeRole } from '../entities';
import { RegisterDto } from './dto/auth.dto';
export declare class AuthService {
    private readonly employeeRepo;
    private readonly jwtService;
    private readonly dataSource;
    constructor(employeeRepo: Repository<Employee>, jwtService: JwtService, dataSource: DataSource);
    register(dto: RegisterDto): Promise<{
        success: boolean;
        message: string;
        access_token: string;
        refresh_token: string;
        user: {
            id: string;
            employee_code: string;
            name: string;
            email: string;
            department: string | undefined;
            designation: string | undefined;
            role: EmployeeRole;
            organization: {
                id: string;
                name: string;
                timezone: string;
            } | null;
        };
    }>;
    login(employeeCode: string, password: string): Promise<{
        success: boolean;
        message: string;
        access_token: string;
        refresh_token: string;
        user: {
            id: string;
            employee_code: string;
            name: string;
            email: string;
            department: string | undefined;
            designation: string | undefined;
            role: EmployeeRole;
            profile_photo_url: string | undefined;
            organization: {
                id: string;
                name: string;
                timezone: string;
            } | null;
        };
    }>;
    refreshToken(token: string): Promise<{
        success: boolean;
        access_token: string;
        refresh_token: string;
    }>;
    getProfile(employeeId: string): Promise<{
        id: string;
        employee_code: string;
        name: string;
        first_name: string;
        last_name: string;
        email: string;
        phone: string | undefined;
        department: string | undefined;
        designation: string | undefined;
        date_of_birth: string | undefined;
        joining_date: string | undefined;
        role: EmployeeRole;
        profile_photo_url: string | undefined;
        organization: {
            id: string;
            name: string;
            timezone: string;
            required_working_hours: number;
            half_day_threshold_hours: number;
            end_of_day_cutoff: string;
        } | null;
    }>;
}
