import { JwtService } from '@nestjs/jwt';
import { Repository } from 'typeorm';
import { Employee, User, UserRole } from '../entities';
export declare class AuthService {
    private readonly userRepo;
    private readonly employeeRepo;
    private readonly jwtService;
    constructor(userRepo: Repository<User>, employeeRepo: Repository<Employee>, jwtService: JwtService);
    login(username: string, password: string): Promise<{
        success: boolean;
        access_token: string;
        must_change_password: boolean;
        user: {
            id: number;
            username: string;
            role: UserRole;
            employee_id: number | null;
            employee: Employee | undefined;
        };
    }>;
    changePassword(userId: number, currentPassword: string, newPassword: string): Promise<{
        success: boolean;
        message: string;
    }>;
    getProfile(userId: number): Promise<{
        id: number;
        username: string;
        role: UserRole;
        employee_id: number | null;
        must_change_password: boolean;
        employee: Employee | undefined;
    }>;
    private getEmployeeProfile;
}
