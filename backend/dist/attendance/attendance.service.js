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
exports.AttendanceService = exports.CheckOutDto = exports.CheckInDto = void 0;
const common_1 = require("@nestjs/common");
const typeorm_1 = require("@nestjs/typeorm");
const typeorm_2 = require("typeorm");
const class_validator_1 = require("class-validator");
const entities_1 = require("../entities");
const events_gateway_1 = require("../events/events.gateway");
class CheckInDto {
    attendance_type;
    client_site_name;
    latitude;
    longitude;
    accuracy;
    device_id;
    device_model;
}
exports.CheckInDto = CheckInDto;
__decorate([
    (0, class_validator_1.IsEnum)(entities_1.AttendanceType),
    __metadata("design:type", String)
], CheckInDto.prototype, "attendance_type", void 0);
__decorate([
    (0, class_validator_1.IsOptional)(),
    (0, class_validator_1.IsString)(),
    __metadata("design:type", String)
], CheckInDto.prototype, "client_site_name", void 0);
__decorate([
    (0, class_validator_1.IsNumber)(),
    __metadata("design:type", Number)
], CheckInDto.prototype, "latitude", void 0);
__decorate([
    (0, class_validator_1.IsNumber)(),
    __metadata("design:type", Number)
], CheckInDto.prototype, "longitude", void 0);
__decorate([
    (0, class_validator_1.IsNumber)(),
    __metadata("design:type", Number)
], CheckInDto.prototype, "accuracy", void 0);
__decorate([
    (0, class_validator_1.IsOptional)(),
    (0, class_validator_1.IsString)(),
    __metadata("design:type", String)
], CheckInDto.prototype, "device_id", void 0);
__decorate([
    (0, class_validator_1.IsOptional)(),
    (0, class_validator_1.IsString)(),
    __metadata("design:type", String)
], CheckInDto.prototype, "device_model", void 0);
class CheckOutDto {
    latitude;
    longitude;
    accuracy;
    device_id;
    device_model;
}
exports.CheckOutDto = CheckOutDto;
__decorate([
    (0, class_validator_1.IsNumber)(),
    __metadata("design:type", Number)
], CheckOutDto.prototype, "latitude", void 0);
__decorate([
    (0, class_validator_1.IsNumber)(),
    __metadata("design:type", Number)
], CheckOutDto.prototype, "longitude", void 0);
__decorate([
    (0, class_validator_1.IsNumber)(),
    __metadata("design:type", Number)
], CheckOutDto.prototype, "accuracy", void 0);
__decorate([
    (0, class_validator_1.IsOptional)(),
    (0, class_validator_1.IsString)(),
    __metadata("design:type", String)
], CheckOutDto.prototype, "device_id", void 0);
__decorate([
    (0, class_validator_1.IsOptional)(),
    (0, class_validator_1.IsString)(),
    __metadata("design:type", String)
], CheckOutDto.prototype, "device_model", void 0);
let AttendanceService = class AttendanceService {
    attendanceRepo;
    locationRepo;
    employeeRepo;
    orgRepo;
    eventsGateway;
    constructor(attendanceRepo, locationRepo, employeeRepo, orgRepo, eventsGateway) {
        this.attendanceRepo = attendanceRepo;
        this.locationRepo = locationRepo;
        this.employeeRepo = employeeRepo;
        this.orgRepo = orgRepo;
        this.eventsGateway = eventsGateway;
    }
    async getOrgSettings(employeeId) {
        const employee = await this.employeeRepo.findOne({
            where: { id: employeeId },
            relations: { organization: true },
        });
        if (employee?.organization) {
            return employee.organization;
        }
        const org = await this.orgRepo.findOne({ where: { active: true } });
        return (org ||
            {
                required_working_hours: 7,
                half_day_threshold_hours: 4,
                end_of_day_cutoff: '17:10',
                timezone: 'Asia/Kolkata',
                sunday_holiday: true,
                second_saturday_holiday: true,
                fourth_saturday_holiday: true,
            });
    }
    async checkIn(employeeId, dto) {
        const today = this.getTodayDate();
        const existing = await this.attendanceRepo.findOne({
            where: { employee_id: employeeId, date: today },
        });
        if (existing && existing.check_in_at) {
            throw new common_1.BadRequestException('You have already checked in today. Please check out first.');
        }
        if ((dto.attendance_type === entities_1.AttendanceType.CLIENT_SITE ||
            dto.attendance_type === entities_1.AttendanceType.FIELD_WORK) &&
            !dto.client_site_name) {
            throw new common_1.BadRequestException('Client/Site name is required for Client Site or Field Work attendance.');
        }
        const serverTimestamp = new Date();
        let record;
        if (existing) {
            existing.check_in_at = serverTimestamp;
            existing.attendance_type = dto.attendance_type;
            existing.client_site_name = dto.client_site_name || null;
            existing.status = entities_1.AttendanceStatus.WORKING;
            record = await this.attendanceRepo.save(existing);
        }
        else {
            record = this.attendanceRepo.create({
                employee_id: employeeId,
                date: today,
                attendance_type: dto.attendance_type,
                check_in_at: serverTimestamp,
                client_site_name: dto.client_site_name || null,
                status: entities_1.AttendanceStatus.WORKING,
            });
            record = await this.attendanceRepo.save(record);
        }
        const location = this.locationRepo.create({
            attendance_id: record.id,
            employee_id: employeeId,
            event_type: entities_1.LocationEventType.CHECK_IN,
            latitude: dto.latitude,
            longitude: dto.longitude,
            accuracy: dto.accuracy,
            captured_at: serverTimestamp,
            device_id: dto.device_id,
            device_model: dto.device_model,
        });
        await this.locationRepo.save(location);
        const fullRecord = await this.getAttendanceWithLocations(record.id);
        this.eventsGateway.notifyAttendanceUpdate(employeeId, {
            type: 'CHECK_IN',
            record: fullRecord,
        });
        return {
            success: true,
            message: `Checked in successfully at ${serverTimestamp.toLocaleTimeString('en-IN', { timeZone: 'Asia/Kolkata', hour: '2-digit', minute: '2-digit' })}`,
            record: fullRecord,
        };
    }
    async checkOut(employeeId, dto) {
        const today = this.getTodayDate();
        const record = await this.attendanceRepo.findOne({
            where: { employee_id: employeeId, date: today },
        });
        if (!record || !record.check_in_at) {
            throw new common_1.BadRequestException('No check-in found for today. Please check in first.');
        }
        if (record.check_out_at) {
            throw new common_1.BadRequestException('You have already checked out today.');
        }
        const serverTimestamp = new Date();
        const org = await this.getOrgSettings(employeeId);
        const checkInTime = new Date(record.check_in_at).getTime();
        const checkOutTime = serverTimestamp.getTime();
        const totalMinutes = Math.floor((checkOutTime - checkInTime) / (1000 * 60));
        const status = this.calculateAttendanceStatus(totalMinutes, org);
        record.check_out_at = serverTimestamp;
        record.total_minutes = totalMinutes;
        record.status = status;
        await this.attendanceRepo.save(record);
        const location = this.locationRepo.create({
            attendance_id: record.id,
            employee_id: employeeId,
            event_type: entities_1.LocationEventType.CHECK_OUT,
            latitude: dto.latitude,
            longitude: dto.longitude,
            accuracy: dto.accuracy,
            captured_at: serverTimestamp,
            device_id: dto.device_id,
            device_model: dto.device_model,
        });
        await this.locationRepo.save(location);
        const hours = Math.floor(totalMinutes / 60);
        const mins = totalMinutes % 60;
        const fullRecord = await this.getAttendanceWithLocations(record.id);
        this.eventsGateway.notifyAttendanceUpdate(employeeId, {
            type: 'CHECK_OUT',
            record: fullRecord,
        });
        return {
            success: true,
            message: `Checked out. Working duration: ${hours}h ${mins}m. Status: ${status}`,
            record: fullRecord,
        };
    }
    calculateAttendanceStatus(totalMinutes, org) {
        const requiredMinutes = Number(org.required_working_hours) * 60;
        const halfDayMinutes = Number(org.half_day_threshold_hours) * 60;
        if (totalMinutes >= requiredMinutes) {
            return entities_1.AttendanceStatus.PRESENT;
        }
        else if (totalMinutes >= halfDayMinutes) {
            return entities_1.AttendanceStatus.HALF_DAY;
        }
        else {
            return entities_1.AttendanceStatus.HALF_DAY;
        }
    }
    async getTodayAttendance(employeeId) {
        const today = this.getTodayDate();
        const record = await this.attendanceRepo.findOne({
            where: { employee_id: employeeId, date: today },
            relations: { locations: true },
        });
        if (!record) {
            return { success: true, record: null, status: 'NOT_CHECKED_IN' };
        }
        if (record.check_in_at && !record.check_out_at) {
            const now = new Date();
            const checkInTime = new Date(record.check_in_at).getTime();
            const liveMinutes = Math.floor((now.getTime() - checkInTime) / (1000 * 60));
            return {
                success: true,
                record,
                status: 'WORKING',
                live_minutes: liveMinutes,
            };
        }
        return { success: true, record, status: record.status };
    }
    async getAttendanceByDate(employeeId, date) {
        const record = await this.attendanceRepo.findOne({
            where: { employee_id: employeeId, date },
            relations: { locations: true },
        });
        if (!record) {
            throw new common_1.NotFoundException(`No attendance record found for ${date}`);
        }
        return { success: true, record };
    }
    async getHistory(employeeId, page = 1, limit = 20) {
        const [records, total] = await this.attendanceRepo.findAndCount({
            where: { employee_id: employeeId },
            relations: { locations: true },
            order: { date: 'DESC' },
            skip: (page - 1) * limit,
            take: limit,
        });
        return {
            success: true,
            data: records,
            total,
            page,
            pages: Math.ceil(total / limit),
        };
    }
    getTodayDate() {
        const now = new Date();
        const istOffset = 5.5 * 60 * 60 * 1000;
        const istDate = new Date(now.getTime() + istOffset);
        return istDate.toISOString().split('T')[0];
    }
    async getAttendanceWithLocations(id) {
        return this.attendanceRepo.findOne({
            where: { id },
            relations: { locations: true },
        });
    }
    async evaluateEndOfDay() {
        const today = this.getTodayDate();
        const employees = await this.employeeRepo.find({ where: { active: true } });
        const org = await this.orgRepo.findOne({ where: { active: true } });
        if (!org)
            return;
        for (const employee of employees) {
            const record = await this.attendanceRepo.findOne({
                where: { employee_id: employee.id, date: today },
            });
            if (!record) {
                const absentRecord = this.attendanceRepo.create({
                    employee_id: employee.id,
                    date: today,
                    status: entities_1.AttendanceStatus.ABSENT,
                });
                await this.attendanceRepo.save(absentRecord);
            }
            else if (record.check_in_at && !record.check_out_at) {
                record.status = entities_1.AttendanceStatus.MISSING_CHECKOUT;
                await this.attendanceRepo.save(record);
            }
        }
    }
};
exports.AttendanceService = AttendanceService;
exports.AttendanceService = AttendanceService = __decorate([
    (0, common_1.Injectable)(),
    __param(0, (0, typeorm_1.InjectRepository)(entities_1.AttendanceRecord)),
    __param(1, (0, typeorm_1.InjectRepository)(entities_1.AttendanceLocation)),
    __param(2, (0, typeorm_1.InjectRepository)(entities_1.Employee)),
    __param(3, (0, typeorm_1.InjectRepository)(entities_1.Organization)),
    __metadata("design:paramtypes", [typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        events_gateway_1.EventsGateway])
], AttendanceService);
//# sourceMappingURL=attendance.service.js.map