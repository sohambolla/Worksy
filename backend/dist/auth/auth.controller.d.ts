import { AuthService } from './auth.service';
import { RegisterDto, LoginDto, RefreshDto } from './dto/auth.dto';
export declare class AuthController {
    private readonly authService;
    constructor(authService: AuthService);
    register(body: RegisterDto): Promise<{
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
            role: import("../entities").EmployeeRole;
            organization: {
                id: string;
                name: string;
                timezone: string;
            } | null;
        };
    }>;
    login(body: LoginDto): Promise<{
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
            role: import("../entities").EmployeeRole;
            profile_photo_url: string | undefined;
            organization: {
                id: string;
                name: string;
                timezone: string;
            } | null;
        };
    }>;
    refresh(body: RefreshDto): Promise<{
        success: boolean;
        access_token: string;
        refresh_token: string;
    }>;
    getProfile(req: any): Promise<{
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
        role: import("../entities").EmployeeRole;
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
