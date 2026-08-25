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
exports.CalendarService = void 0;
const common_1 = require("@nestjs/common");
const typeorm_1 = require("@nestjs/typeorm");
const typeorm_2 = require("typeorm");
const entities_1 = require("../entities");
let CalendarService = class CalendarService {
    attendanceRepo;
    holidayRepo;
    leaveRequestRepo;
    orgRepo;
    employeeRepo;
    constructor(attendanceRepo, holidayRepo, leaveRequestRepo, orgRepo, employeeRepo) {
        this.attendanceRepo = attendanceRepo;
        this.holidayRepo = holidayRepo;
        this.leaveRequestRepo = leaveRequestRepo;
        this.orgRepo = orgRepo;
        this.employeeRepo = employeeRepo;
    }
    async getCalendar(employeeId, year, month) {
        const employee = await this.employeeRepo.findOne({
            where: { id: employeeId },
            relations: { organization: true },
        });
        const org = employee?.organization ||
            (await this.orgRepo.findOne({ where: { active: true } })) ||
            {
                sunday_holiday: true,
                second_saturday_holiday: true,
                fourth_saturday_holiday: true,
            };
        const daysInMonth = new Date(year, month, 0).getDate();
        const monthStr = `${year}-${String(month).padStart(2, '0')}`;
        const startDate = `${monthStr}-01`;
        const endDate = `${monthStr}-${String(daysInMonth).padStart(2, '0')}`;
        const attendanceRecords = await this.attendanceRepo.find({
            where: {
                employee_id: employeeId,
                date: (0, typeorm_2.Between)(startDate, endDate),
            },
        });
        const attendanceMap = new Map();
        for (const rec of attendanceRecords) {
            attendanceMap.set(rec.date, rec);
        }
        const holidays = await this.holidayRepo.find({
            where: {
                date: (0, typeorm_2.Between)(startDate, endDate),
                active: true,
            },
        });
        const holidayMap = new Map();
        for (const h of holidays) {
            holidayMap.set(h.date, h);
        }
        const leaveRequests = await this.leaveRequestRepo.find({
            where: {
                employee_id: employeeId,
                status: entities_1.LeaveRequestStatus.APPROVED,
                start_date: (0, typeorm_2.Between)(startDate, endDate),
            },
            relations: { leave_type: true },
        });
        const leaveMap = new Map();
        for (const lr of leaveRequests) {
            const start = new Date(lr.start_date);
            const end = new Date(lr.end_date);
            for (let d = new Date(start); d <= end; d.setDate(d.getDate() + 1)) {
                const dateStr = d.toISOString().split('T')[0];
                leaveMap.set(dateStr, lr);
            }
        }
        const days = [];
        for (let day = 1; day <= daysInMonth; day++) {
            const dateObj = new Date(year, month - 1, day);
            const dateStr = `${monthStr}-${String(day).padStart(2, '0')}`;
            const dayOfWeek = dateObj.getDay();
            const isHolidayDay = this.isDynamicHoliday(dateObj, org);
            const customHoliday = holidayMap.get(dateStr);
            const attendance = attendanceMap.get(dateStr);
            const leave = leaveMap.get(dateStr);
            let type = 'WORKING_DAY';
            let status = null;
            let holidayName = null;
            if (isHolidayDay) {
                type = 'HOLIDAY';
                status = 'HOLIDAY';
                if (dayOfWeek === 0)
                    holidayName = 'Sunday';
                else if (dayOfWeek === 6) {
                    const saturdayNum = this.getSaturdayNumber(dateObj);
                    holidayName = `${saturdayNum}${this.getOrdinalSuffix(saturdayNum)} Saturday`;
                }
            }
            else if (customHoliday) {
                type = 'CUSTOM_HOLIDAY';
                status = 'HOLIDAY';
                holidayName = customHoliday.name;
            }
            else if (leave) {
                status = leave.leave_type?.code === 'COMP_OFF' ? 'COMP_OFF' : 'PAID_LEAVE';
            }
            else if (attendance) {
                status = attendance.status;
            }
            else {
                const today = new Date();
                today.setHours(0, 0, 0, 0);
                if (dateObj < today) {
                    status = 'ABSENT';
                }
            }
            let checkInStr = null;
            if (attendance?.check_in_at) {
                checkInStr =
                    typeof attendance.check_in_at === 'string'
                        ? attendance.check_in_at
                        : attendance.check_in_at.toISOString();
            }
            let checkOutStr = null;
            if (attendance?.check_out_at) {
                checkOutStr =
                    typeof attendance.check_out_at === 'string'
                        ? attendance.check_out_at
                        : attendance.check_out_at.toISOString();
            }
            days.push({
                date: dateStr,
                day_of_week: dayOfWeek,
                type,
                status,
                attendance_type: attendance?.attendance_type || null,
                check_in_at: checkInStr,
                check_out_at: checkOutStr,
                total_minutes: attendance?.total_minutes || null,
                client_site_name: attendance?.client_site_name || null,
                holiday_name: holidayName,
            });
        }
        return { month: monthStr, days };
    }
    isDynamicHoliday(date, org) {
        const dayOfWeek = date.getDay();
        if (dayOfWeek === 0 && org.sunday_holiday) {
            return true;
        }
        if (dayOfWeek === 6) {
            const saturdayNum = this.getSaturdayNumber(date);
            if (saturdayNum === 2 && org.second_saturday_holiday)
                return true;
            if (saturdayNum === 4 && org.fourth_saturday_holiday)
                return true;
        }
        return false;
    }
    getSaturdayNumber(date) {
        const dayOfMonth = date.getDate();
        return Math.ceil(dayOfMonth / 7);
    }
    getOrdinalSuffix(n) {
        if (n === 1)
            return 'st';
        if (n === 2)
            return 'nd';
        if (n === 3)
            return 'rd';
        return 'th';
    }
};
exports.CalendarService = CalendarService;
exports.CalendarService = CalendarService = __decorate([
    (0, common_1.Injectable)(),
    __param(0, (0, typeorm_1.InjectRepository)(entities_1.AttendanceRecord)),
    __param(1, (0, typeorm_1.InjectRepository)(entities_1.Holiday)),
    __param(2, (0, typeorm_1.InjectRepository)(entities_1.LeaveRequest)),
    __param(3, (0, typeorm_1.InjectRepository)(entities_1.Organization)),
    __param(4, (0, typeorm_1.InjectRepository)(entities_1.Employee)),
    __metadata("design:paramtypes", [typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository])
], CalendarService);
//# sourceMappingURL=calendar.service.js.map