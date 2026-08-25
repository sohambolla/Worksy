export declare class RegisterDto {
    name: string;
    surname: string;
    email: string;
    phone: string;
    employee_code: string;
    password: string;
    department?: string;
    designation?: string;
}
export declare class LoginDto {
    employeeCode: string;
    password: string;
}
export declare class RefreshDto {
    refresh_token: string;
}
