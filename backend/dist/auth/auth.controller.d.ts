import { AuthService } from './auth.service';
import { LoginDto, ChangePasswordDto } from './dto/auth.dto';
export declare class AuthController {
    private readonly authService;
    constructor(authService: AuthService);
    login(dto: LoginDto): Promise<{
        success: boolean;
        access_token: string;
        must_change_password: boolean;
        user: {
            id: number;
            username: string;
            role: import("../entities").UserRole;
            employee_id: number | null;
            employee: import("../entities").Employee | undefined;
        };
    }>;
    changePassword(req: any, dto: ChangePasswordDto): Promise<{
        success: boolean;
        message: string;
    }>;
    getProfile(req: any): Promise<{
        id: number;
        username: string;
        role: import("../entities").UserRole;
        employee_id: number | null;
        must_change_password: boolean;
        employee: import("../entities").Employee | undefined;
    }>;
}
