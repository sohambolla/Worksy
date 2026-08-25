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
exports.RegularizationService = void 0;
const common_1 = require("@nestjs/common");
const typeorm_1 = require("@nestjs/typeorm");
const typeorm_2 = require("typeorm");
const entities_1 = require("../entities");
let RegularizationService = class RegularizationService {
    regRepo;
    attendanceRepo;
    leaveBalanceRepo;
    leaveTypeRepo;
    dataSource;
    constructor(regRepo, attendanceRepo, leaveBalanceRepo, leaveTypeRepo, dataSource) {
        this.regRepo = regRepo;
        this.attendanceRepo = attendanceRepo;
        this.leaveBalanceRepo = leaveBalanceRepo;
        this.leaveTypeRepo = leaveTypeRepo;
        this.dataSource = dataSource;
    }
    async submitRequest(employeeId, dto) {
        const existing = await this.regRepo.findOne({
            where: {
                employee_id: employeeId,
                date: dto.date,
                status: entities_1.RegularizationRequestStatus.PENDING,
            },
        });
        if (existing) {
            throw new common_1.BadRequestException('A pending regularization request already exists for this date');
        }
        let leaveTypeId;
        if (dto.type === entities_1.RegularizationType.LEAVE_REGULARIZATION ||
            dto.type === entities_1.RegularizationType.COMP_OFF_REGULARIZATION) {
            const code = dto.type === entities_1.RegularizationType.COMP_OFF_REGULARIZATION
                ? 'COMP_OFF'
                : dto.leave_type_code || 'PAID_LEAVE';
            const leaveType = await this.leaveTypeRepo.findOne({
                where: { code, active: true },
            });
            if (!leaveType) {
                throw new common_1.NotFoundException('Leave type not found');
            }
            leaveTypeId = leaveType.id;
            const year = new Date(dto.date).getFullYear();
            const balance = await this.leaveBalanceRepo.findOne({
                where: { employee_id: employeeId, leave_type_id: leaveType.id, year },
            });
            if (balance) {
                const available = Number(balance.total_balance) -
                    Number(balance.used) -
                    Number(balance.pending);
                if (available < 1 && !leaveType.allow_negative_balance) {
                    throw new common_1.BadRequestException(`Insufficient ${leaveType.name} balance. Available: ${available}`);
                }
            }
        }
        const request = this.regRepo.create({
            employee_id: employeeId,
            date: dto.date,
            type: dto.type,
            reason: dto.reason,
            expected_check_in: dto.expected_check_in
                ? new Date(dto.expected_check_in)
                : undefined,
            expected_check_out: dto.expected_check_out
                ? new Date(dto.expected_check_out)
                : undefined,
            leave_type_id: leaveTypeId,
            status: entities_1.RegularizationRequestStatus.PENDING,
        });
        await this.regRepo.save(request);
        return {
            success: true,
            message: 'Regularization request submitted successfully',
            request: {
                id: request.id,
                date: request.date,
                type: request.type,
                status: request.status,
            },
        };
    }
    async getRequests(employeeId) {
        const requests = await this.regRepo.find({
            where: { employee_id: employeeId },
            order: { created_at: 'DESC' },
        });
        return { success: true, data: requests };
    }
    async updateStatus(requestId, approverId, status, comment) {
        const request = await this.regRepo.findOne({ where: { id: requestId } });
        if (!request) {
            throw new common_1.NotFoundException('Regularization request not found');
        }
        if (request.status !== entities_1.RegularizationRequestStatus.PENDING) {
            throw new common_1.BadRequestException('This request has already been processed');
        }
        return this.dataSource.transaction(async (manager) => {
            request.status = status;
            request.approved_by_id = approverId;
            request.approved_at = new Date();
            request.approval_comment = comment || null;
            await manager.save(request);
            if (status === entities_1.RegularizationRequestStatus.APPROVED) {
                if (request.type === entities_1.RegularizationType.ATTENDANCE_CORRECTION &&
                    request.expected_check_out) {
                    const record = await manager.findOne(entities_1.AttendanceRecord, {
                        where: { employee_id: request.employee_id, date: request.date },
                    });
                    if (record && request.expected_check_out) {
                        record.check_out_at = request.expected_check_out;
                        if (record.check_in_at) {
                            const totalMinutes = Math.floor((request.expected_check_out.getTime() -
                                new Date(record.check_in_at).getTime()) /
                                (1000 * 60));
                            record.total_minutes = totalMinutes;
                            record.status =
                                totalMinutes >= 420
                                    ? entities_1.AttendanceStatus.PRESENT
                                    : totalMinutes >= 240
                                        ? entities_1.AttendanceStatus.HALF_DAY
                                        : entities_1.AttendanceStatus.HALF_DAY;
                        }
                        await manager.save(record);
                    }
                }
                else if (request.type === entities_1.RegularizationType.LEAVE_REGULARIZATION ||
                    request.type === entities_1.RegularizationType.COMP_OFF_REGULARIZATION) {
                    const leaveStatus = request.type === entities_1.RegularizationType.COMP_OFF_REGULARIZATION
                        ? entities_1.AttendanceStatus.COMP_OFF
                        : entities_1.AttendanceStatus.PAID_LEAVE;
                    let record = await manager.findOne(entities_1.AttendanceRecord, {
                        where: { employee_id: request.employee_id, date: request.date },
                    });
                    if (record) {
                        record.status = leaveStatus;
                        await manager.save(record);
                    }
                    else {
                        record = manager.create(entities_1.AttendanceRecord, {
                            employee_id: request.employee_id,
                            date: request.date,
                            status: leaveStatus,
                        });
                        await manager.save(record);
                    }
                    if (request.leave_type_id) {
                        const year = new Date(request.date).getFullYear();
                        const balance = await manager.findOne(entities_1.LeaveBalance, {
                            where: {
                                employee_id: request.employee_id,
                                leave_type_id: request.leave_type_id,
                                year,
                            },
                        });
                        if (balance) {
                            balance.used = Number(balance.used) + 1;
                            await manager.save(balance);
                        }
                    }
                }
            }
            return {
                success: true,
                message: `Regularization request ${status.toLowerCase()}`,
            };
        });
    }
};
exports.RegularizationService = RegularizationService;
exports.RegularizationService = RegularizationService = __decorate([
    (0, common_1.Injectable)(),
    __param(0, (0, typeorm_1.InjectRepository)(entities_1.RegularizationRequest)),
    __param(1, (0, typeorm_1.InjectRepository)(entities_1.AttendanceRecord)),
    __param(2, (0, typeorm_1.InjectRepository)(entities_1.LeaveBalance)),
    __param(3, (0, typeorm_1.InjectRepository)(entities_1.LeaveType)),
    __metadata("design:paramtypes", [typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.DataSource])
], RegularizationService);
//# sourceMappingURL=regularization.service.js.map