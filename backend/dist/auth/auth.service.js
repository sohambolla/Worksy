"use strict";
var __createBinding = (this && this.__createBinding) || (Object.create ? (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    var desc = Object.getOwnPropertyDescriptor(m, k);
    if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
      desc = { enumerable: true, get: function() { return m[k]; } };
    }
    Object.defineProperty(o, k2, desc);
}) : (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    o[k2] = m[k];
}));
var __setModuleDefault = (this && this.__setModuleDefault) || (Object.create ? (function(o, v) {
    Object.defineProperty(o, "default", { enumerable: true, value: v });
}) : function(o, v) {
    o["default"] = v;
});
var __decorate = (this && this.__decorate) || function (decorators, target, key, desc) {
    var c = arguments.length, r = c < 3 ? target : desc === null ? desc = Object.getOwnPropertyDescriptor(target, key) : desc, d;
    if (typeof Reflect === "object" && typeof Reflect.decorate === "function") r = Reflect.decorate(decorators, target, key, desc);
    else for (var i = decorators.length - 1; i >= 0; i--) if (d = decorators[i]) r = (c < 3 ? d(r) : c > 3 ? d(target, key, r) : d(target, key)) || r;
    return c > 3 && r && Object.defineProperty(target, key, r), r;
};
var __importStar = (this && this.__importStar) || (function () {
    var ownKeys = function(o) {
        ownKeys = Object.getOwnPropertyNames || function (o) {
            var ar = [];
            for (var k in o) if (Object.prototype.hasOwnProperty.call(o, k)) ar[ar.length] = k;
            return ar;
        };
        return ownKeys(o);
    };
    return function (mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) for (var k = ownKeys(mod), i = 0; i < k.length; i++) if (k[i] !== "default") __createBinding(result, mod, k[i]);
        __setModuleDefault(result, mod);
        return result;
    };
})();
var __metadata = (this && this.__metadata) || function (k, v) {
    if (typeof Reflect === "object" && typeof Reflect.metadata === "function") return Reflect.metadata(k, v);
};
var __param = (this && this.__param) || function (paramIndex, decorator) {
    return function (target, key) { decorator(target, key, paramIndex); }
};
Object.defineProperty(exports, "__esModule", { value: true });
exports.AuthService = void 0;
const common_1 = require("@nestjs/common");
const jwt_1 = require("@nestjs/jwt");
const typeorm_1 = require("@nestjs/typeorm");
const typeorm_2 = require("typeorm");
const bcrypt = __importStar(require("bcrypt"));
const entities_1 = require("../entities");
let AuthService = class AuthService {
    employeeRepo;
    jwtService;
    dataSource;
    constructor(employeeRepo, jwtService, dataSource) {
        this.employeeRepo = employeeRepo;
        this.jwtService = jwtService;
        this.dataSource = dataSource;
    }
    async register(dto) {
        const existing = await this.employeeRepo.findOne({
            where: [{ employee_code: dto.employee_code }, { email: dto.email }],
        });
        if (existing) {
            throw new common_1.BadRequestException('An employee with this code or email already exists.');
        }
        const org = await this.dataSource.getRepository(entities_1.Organization).findOne({ where: { active: true } });
        const passwordHash = await bcrypt.hash(dto.password, 10);
        return this.dataSource.transaction(async (manager) => {
            const emp = manager.create(entities_1.Employee, {
                employee_code: dto.employee_code,
                first_name: dto.name,
                last_name: dto.surname,
                email: dto.email,
                phone: dto.phone,
                password_hash: passwordHash,
                department: dto.department || 'Operations',
                designation: dto.designation || 'Staff Member',
                role: entities_1.EmployeeRole.EMPLOYEE,
                organization_id: org?.id,
            });
            const savedEmp = await manager.save(emp);
            const leaveTypes = await manager.find(entities_1.LeaveType, { where: { active: true } });
            const currentYear = new Date().getFullYear();
            for (const lt of leaveTypes) {
                const bal = manager.create(entities_1.LeaveBalance, {
                    employee_id: savedEmp.id,
                    leave_type_id: lt.id,
                    year: currentYear,
                    total_balance: lt.code === 'PAID_LEAVE' ? 12 : lt.code === 'COMP_OFF' ? 2 : 0,
                    used: 0,
                    pending: 0,
                });
                await manager.save(bal);
            }
            const payload = {
                sub: savedEmp.id,
                employee_code: savedEmp.employee_code,
                role: savedEmp.role,
            };
            const accessToken = this.jwtService.sign(payload);
            const refreshToken = this.jwtService.sign(payload, { expiresIn: '7d' });
            return {
                success: true,
                message: 'Account created successfully',
                access_token: accessToken,
                refresh_token: refreshToken,
                user: {
                    id: savedEmp.id,
                    employee_code: savedEmp.employee_code,
                    name: `${savedEmp.first_name} ${savedEmp.last_name}`,
                    email: savedEmp.email,
                    department: savedEmp.department,
                    designation: savedEmp.designation,
                    role: savedEmp.role,
                    organization: org ? { id: org.id, name: org.name, timezone: org.timezone } : null,
                },
            };
        });
    }
    async login(employeeCode, password) {
        const employee = await this.employeeRepo.findOne({
            where: { employee_code: employeeCode, active: true },
            relations: { organization: true },
        });
        if (!employee) {
            throw new common_1.UnauthorizedException('Invalid employee code or password');
        }
        const isPasswordValid = await bcrypt.compare(password, employee.password_hash);
        if (!isPasswordValid) {
            throw new common_1.UnauthorizedException('Invalid employee code or password');
        }
        const payload = {
            sub: employee.id,
            employee_code: employee.employee_code,
            role: employee.role,
        };
        const accessToken = this.jwtService.sign(payload);
        const refreshToken = this.jwtService.sign(payload, { expiresIn: '7d' });
        return {
            success: true,
            message: 'Login successful',
            access_token: accessToken,
            refresh_token: refreshToken,
            user: {
                id: employee.id,
                employee_code: employee.employee_code,
                name: `${employee.first_name} ${employee.last_name}`,
                email: employee.email,
                department: employee.department,
                designation: employee.designation,
                role: employee.role,
                profile_photo_url: employee.profile_photo_url,
                organization: employee.organization
                    ? {
                        id: employee.organization.id,
                        name: employee.organization.name,
                        timezone: employee.organization.timezone,
                    }
                    : null,
            },
        };
    }
    async refreshToken(token) {
        try {
            const decoded = this.jwtService.verify(token);
            const employee = await this.employeeRepo.findOne({
                where: { id: decoded.sub, active: true },
            });
            if (!employee) {
                throw new common_1.UnauthorizedException('Invalid refresh token');
            }
            const payload = {
                sub: employee.id,
                employee_code: employee.employee_code,
                role: employee.role,
            };
            return {
                success: true,
                access_token: this.jwtService.sign(payload),
                refresh_token: this.jwtService.sign(payload, { expiresIn: '7d' }),
            };
        }
        catch {
            throw new common_1.UnauthorizedException('Invalid or expired refresh token');
        }
    }
    async getProfile(employeeId) {
        const employee = await this.employeeRepo.findOne({
            where: { id: employeeId, active: true },
            relations: { organization: true },
        });
        if (!employee) {
            throw new common_1.UnauthorizedException('Employee not found');
        }
        return {
            id: employee.id,
            employee_code: employee.employee_code,
            name: `${employee.first_name} ${employee.last_name}`,
            first_name: employee.first_name,
            last_name: employee.last_name,
            email: employee.email,
            phone: employee.phone,
            department: employee.department,
            designation: employee.designation,
            date_of_birth: employee.date_of_birth,
            joining_date: employee.joining_date,
            role: employee.role,
            profile_photo_url: employee.profile_photo_url,
            organization: employee.organization
                ? {
                    id: employee.organization.id,
                    name: employee.organization.name,
                    timezone: employee.organization.timezone,
                    required_working_hours: employee.organization.required_working_hours,
                    half_day_threshold_hours: employee.organization.half_day_threshold_hours,
                    end_of_day_cutoff: employee.organization.end_of_day_cutoff,
                }
                : null,
        };
    }
};
exports.AuthService = AuthService;
exports.AuthService = AuthService = __decorate([
    (0, common_1.Injectable)(),
    __param(0, (0, typeorm_1.InjectRepository)(entities_1.Employee)),
    __metadata("design:paramtypes", [typeorm_2.Repository,
        jwt_1.JwtService,
        typeorm_2.DataSource])
], AuthService);
//# sourceMappingURL=auth.service.js.map