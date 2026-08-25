"use strict";
var __decorate = (this && this.__decorate) || function (decorators, target, key, desc) {
    var c = arguments.length, r = c < 3 ? target : desc === null ? desc = Object.getOwnPropertyDescriptor(target, key) : desc, d;
    if (typeof Reflect === "object" && typeof Reflect.decorate === "function") r = Reflect.decorate(decorators, target, key, desc);
    else for (var i = decorators.length - 1; i >= 0; i--) if (d = decorators[i]) r = (c < 3 ? d(r) : c > 3 ? d(target, key, r) : d(target, key)) || r;
    return c > 3 && r && Object.defineProperty(target, key, r), r;
};
var __metadata = (this && this.__metadata) || function (k, v) {
    if (typeof Reflect === "object" && typeof Reflect.metadata === "function") return Reflect.metadata(k, v);
};
var __param = (this && this.__param) || function (paramIndex, decorator) {
    return function (target, key) { decorator(target, key, paramIndex); }
};
Object.defineProperty(exports, "__esModule", { value: true });
exports.EmployeeService = void 0;
const common_1 = require("@nestjs/common");
const typeorm_1 = require("@nestjs/typeorm");
const typeorm_2 = require("typeorm");
const entities_1 = require("../entities");
let EmployeeService = class EmployeeService {
    employeeRepo;
    announcementRepo;
    siteRepo;
    holidayRepo;
    constructor(employeeRepo, announcementRepo, siteRepo, holidayRepo) {
        this.employeeRepo = employeeRepo;
        this.announcementRepo = announcementRepo;
        this.siteRepo = siteRepo;
        this.holidayRepo = holidayRepo;
    }
    async getAllEmployees() {
        const employees = await this.employeeRepo.find({
            where: { active: true },
            select: {
                id: true,
                employee_code: true,
                first_name: true,
                last_name: true,
                email: true,
                phone: true,
                department: true,
                designation: true,
                date_of_birth: true,
                joining_date: true,
                role: true,
                profile_photo_url: true,
            },
        });
        return { success: true, data: employees };
    }
    async getBirthdays() {
        const employees = await this.employeeRepo.find({
            where: { active: true },
            select: {
                id: true,
                first_name: true,
                last_name: true,
                department: true,
                date_of_birth: true,
                profile_photo_url: true,
            },
        });
        const today = new Date();
        const currentMonth = today.getMonth() + 1;
        const currentDay = today.getDate();
        const todayBirthdays = [];
        const upcomingBirthdays = [];
        employees.forEach((emp) => {
            if (!emp.date_of_birth)
                return;
            const dob = new Date(emp.date_of_birth);
            const dobMonth = dob.getMonth() + 1;
            const dobDay = dob.getDate();
            const item = {
                id: emp.id,
                name: `${emp.first_name} ${emp.last_name}`,
                department: emp.department,
                profile_photo_url: emp.profile_photo_url,
                date_of_birth: emp.date_of_birth,
                birthdayFormatted: dob.toLocaleDateString('en-US', { month: 'short', day: 'numeric' }),
            };
            if (dobMonth === currentMonth && dobDay === currentDay) {
                todayBirthdays.push(item);
            }
            else if ((dobMonth === currentMonth && dobDay > currentDay) ||
                dobMonth === (currentMonth % 12) + 1) {
                upcomingBirthdays.push(item);
            }
        });
        return {
            success: true,
            today: todayBirthdays,
            upcoming: upcomingBirthdays,
        };
    }
    async getAnnouncements() {
        const announcements = await this.announcementRepo.find({
            where: { active: true },
            order: { created_at: 'DESC' },
        });
        return { success: true, data: announcements };
    }
    async getSites() {
        const sites = await this.siteRepo.find({
            where: { active: true },
        });
        return { success: true, data: sites };
    }
    async getHolidays(month) {
        const holidays = await this.holidayRepo.find({
            where: { active: true },
            order: { date: 'ASC' },
        });
        return { success: true, data: holidays };
    }
};
exports.EmployeeService = EmployeeService;
exports.EmployeeService = EmployeeService = __decorate([
    (0, common_1.Injectable)(),
    __param(0, (0, typeorm_1.InjectRepository)(entities_1.Employee)),
    __param(1, (0, typeorm_1.InjectRepository)(entities_1.Announcement)),
    __param(2, (0, typeorm_1.InjectRepository)(entities_1.ClientSite)),
    __param(3, (0, typeorm_1.InjectRepository)(entities_1.Holiday)),
    __metadata("design:paramtypes", [typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository])
], EmployeeService);
//# sourceMappingURL=employee.service.js.map