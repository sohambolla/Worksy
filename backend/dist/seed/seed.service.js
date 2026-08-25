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
var SeedService_1;
Object.defineProperty(exports, "__esModule", { value: true });
exports.SeedService = void 0;
const common_1 = require("@nestjs/common");
const typeorm_1 = require("@nestjs/typeorm");
const typeorm_2 = require("typeorm");
const bcrypt = __importStar(require("bcrypt"));
const entities_1 = require("../entities");
let SeedService = SeedService_1 = class SeedService {
    orgRepo;
    employeeRepo;
    leaveTypeRepo;
    leaveBalanceRepo;
    announcementRepo;
    logger = new common_1.Logger(SeedService_1.name);
    constructor(orgRepo, employeeRepo, leaveTypeRepo, leaveBalanceRepo, announcementRepo) {
        this.orgRepo = orgRepo;
        this.employeeRepo = employeeRepo;
        this.leaveTypeRepo = leaveTypeRepo;
        this.leaveBalanceRepo = leaveBalanceRepo;
        this.announcementRepo = announcementRepo;
    }
    async onModuleInit() {
        await this.seed();
    }
    async seed() {
        const orgCount = await this.orgRepo.count();
        if (orgCount > 0) {
            this.logger.log('Database already seeded, skipping...');
            return;
        }
        this.logger.log('🌱 Seeding database...');
        const org = this.orgRepo.create({
            name: 'Worksy Technologies',
            timezone: 'Asia/Kolkata',
            required_working_hours: 7,
            half_day_threshold_hours: 4,
            end_of_day_cutoff: '17:10',
            sunday_holiday: true,
            second_saturday_holiday: true,
            fourth_saturday_holiday: true,
        });
        await this.orgRepo.save(org);
        this.logger.log('✅ Organization created');
        const paidLeave = this.leaveTypeRepo.create({
            code: 'PAID_LEAVE',
            name: 'Paid Leave',
            description: 'Annual paid leave',
            default_annual_balance: 12,
            requires_approval: true,
        });
        await this.leaveTypeRepo.save(paidLeave);
        const compOff = this.leaveTypeRepo.create({
            code: 'COMP_OFF',
            name: 'Compensatory Off',
            description: 'Compensatory off for working on holidays',
            default_annual_balance: 0,
            requires_approval: true,
        });
        await this.leaveTypeRepo.save(compOff);
        this.logger.log('✅ Leave types created');
        const passwordHash = await bcrypt.hash('worksy123', 10);
        const employees = [
            {
                employee_code: 'EMP-8492',
                first_name: 'Alex',
                last_name: 'Rivera',
                email: 'alex.rivera@worksy.com',
                phone: '+91 9876543210',
                department: 'Field Operations',
                designation: 'Senior Site Technician',
                date_of_birth: '1995-03-15',
                joining_date: '2023-01-10',
                role: entities_1.EmployeeRole.EMPLOYEE,
            },
            {
                employee_code: 'EMP-1001',
                first_name: 'Soham',
                last_name: 'Patil',
                email: 'soham.patil@worksy.com',
                phone: '+91 9876543211',
                department: 'Engineering',
                designation: 'Software Developer',
                date_of_birth: '1998-08-22',
                joining_date: '2024-06-15',
                role: entities_1.EmployeeRole.EMPLOYEE,
            },
            {
                employee_code: 'HR-001',
                first_name: 'Priya',
                last_name: 'Sharma',
                email: 'priya.sharma@worksy.com',
                phone: '+91 9876543212',
                department: 'Human Resources',
                designation: 'HR Manager',
                date_of_birth: '1990-12-05',
                joining_date: '2022-03-01',
                role: entities_1.EmployeeRole.HR,
            },
            {
                employee_code: 'ADMIN-001',
                first_name: 'Admin',
                last_name: 'User',
                email: 'admin@worksy.com',
                phone: '+91 9876543213',
                department: 'Administration',
                designation: 'System Administrator',
                date_of_birth: '1988-06-20',
                joining_date: '2021-01-01',
                role: entities_1.EmployeeRole.ADMIN,
            },
        ];
        for (const empData of employees) {
            const emp = this.employeeRepo.create({
                ...empData,
                password_hash: passwordHash,
                organization_id: org.id,
            });
            const savedEmp = await this.employeeRepo.save(emp);
            const currentYear = new Date().getFullYear();
            const plBalance = this.leaveBalanceRepo.create({
                employee_id: savedEmp.id,
                leave_type_id: paidLeave.id,
                year: currentYear,
                total_balance: 12,
                used: 0,
                pending: 0,
            });
            await this.leaveBalanceRepo.save(plBalance);
            const coBalance = this.leaveBalanceRepo.create({
                employee_id: savedEmp.id,
                leave_type_id: compOff.id,
                year: currentYear,
                total_balance: 2,
                used: 0,
                pending: 0,
            });
            await this.leaveBalanceRepo.save(coBalance);
        }
        this.logger.log('✅ Employees created with leave balances');
        const announcements = [
            {
                title: 'Independence Day Holiday',
                content: 'The office will remain closed on 15th August 2026 on account of Independence Day. Enjoy the holiday!',
                is_important: true,
            },
            {
                title: 'New Attendance Policy Update',
                content: 'Starting from this month, the required working hours are 7 hours per day. Half-day threshold is 4 hours. End-of-day cutoff for attendance evaluation is 5:10 PM.',
                is_important: true,
            },
            {
                title: 'Team Outing Planned',
                content: 'A team outing is being planned for the last Saturday of August. More details to follow. Stay tuned!',
                is_important: false,
            },
        ];
        for (const ann of announcements) {
            const announcement = this.announcementRepo.create(ann);
            await this.announcementRepo.save(announcement);
        }
        this.logger.log('✅ Announcements created');
        this.logger.log('🎉 Database seeding complete!');
    }
};
exports.SeedService = SeedService;
exports.SeedService = SeedService = SeedService_1 = __decorate([
    (0, common_1.Injectable)(),
    __param(0, (0, typeorm_1.InjectRepository)(entities_1.Organization)),
    __param(1, (0, typeorm_1.InjectRepository)(entities_1.Employee)),
    __param(2, (0, typeorm_1.InjectRepository)(entities_1.LeaveType)),
    __param(3, (0, typeorm_1.InjectRepository)(entities_1.LeaveBalance)),
    __param(4, (0, typeorm_1.InjectRepository)(entities_1.Announcement)),
    __metadata("design:paramtypes", [typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository])
], SeedService);
//# sourceMappingURL=seed.service.js.map