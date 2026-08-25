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
exports.LeaveService = void 0;
const common_1 = require("@nestjs/common");
const typeorm_1 = require("@nestjs/typeorm");
const typeorm_2 = require("typeorm");
const entities_1 = require("../entities");
let LeaveService = class LeaveService {
    leaveTypeRepo;
    leaveBalanceRepo;
    leaveRequestRepo;
    attendanceRepo;
    dataSource;
    constructor(leaveTypeRepo, leaveBalanceRepo, leaveRequestRepo, attendanceRepo, dataSource) {
        this.leaveTypeRepo = leaveTypeRepo;
        this.leaveBalanceRepo = leaveBalanceRepo;
        this.leaveRequestRepo = leaveRequestRepo;
        this.attendanceRepo = attendanceRepo;
        this.dataSource = dataSource;
    }
    async getBalances(employeeId, year) {
        const currentYear = year || new Date().getFullYear();
        const balances = await this.leaveBalanceRepo.find({
            where: { employee_id: employeeId, year: currentYear },
            relations: { leave_type: true },
        });
        return {
            success: true,
            year: currentYear,
            balances: balances.map((b) => ({
                id: b.id,
                leave_type: b.leave_type?.code,
                leave_type_name: b.leave_type?.name,
                total: Number(b.total_balance),
                used: Number(b.used),
                pending: Number(b.pending),
                available: Number(b.total_balance) - Number(b.used) - Number(b.pending),
            })),
        };
    }
    async applyLeave(employeeId, dto) {
        const leaveType = await this.leaveTypeRepo.findOne({
            where: { code: dto.leave_type_code, active: true },
        });
        if (!leaveType) {
            throw new common_1.NotFoundException('Leave type not found');
        }
        const start = new Date(dto.start_date);
        const end = new Date(dto.end_date);
        const days = Math.floor((end.getTime() - start.getTime()) / (1000 * 60 * 60 * 24)) + 1;
        if (days <= 0) {
            throw new common_1.BadRequestException('Invalid date range');
        }
        const year = start.getFullYear();
        const balance = await this.leaveBalanceRepo.findOne({
            where: {
                employee_id: employeeId,
                leave_type_id: leaveType.id,
                year,
            },
        });
        if (!balance) {
            throw new common_1.BadRequestException('No leave balance found for this leave type');
        }
        const available = Number(balance.total_balance) -
            Number(balance.used) -
            Number(balance.pending);
        if (available < days && !leaveType.allow_negative_balance) {
            throw new common_1.BadRequestException(`Insufficient leave balance. Available: ${available}, Requested: ${days}`);
        }
        return this.dataSource.transaction(async (manager) => {
            const request = manager.create(entities_1.LeaveRequest, {
                employee_id: employeeId,
                leave_type_id: leaveType.id,
                start_date: dto.start_date,
                end_date: dto.end_date,
                days,
                reason: dto.reason,
                status: entities_1.LeaveRequestStatus.PENDING,
            });
            await manager.save(request);
            balance.pending = Number(balance.pending) + days;
            await manager.save(balance);
            return {
                success: true,
                message: `Leave request submitted. ${days} day(s) pending approval.`,
                request: {
                    id: request.id,
                    leave_type: leaveType.code,
                    start_date: dto.start_date,
                    end_date: dto.end_date,
                    days,
                    status: request.status,
                },
            };
        });
    }
    async getLeaveRequests(employeeId) {
        const requests = await this.leaveRequestRepo.find({
            where: { employee_id: employeeId },
            relations: { leave_type: true },
            order: { created_at: 'DESC' },
        });
        return {
            success: true,
            data: requests.map((r) => ({
                id: r.id,
                leave_type: r.leave_type?.code,
                leave_type_name: r.leave_type?.name,
                start_date: r.start_date,
                end_date: r.end_date,
                days: Number(r.days),
                reason: r.reason,
                status: r.status,
                created_at: r.created_at,
            })),
        };
    }
    async updateLeaveStatus(requestId, approverId, status, comment) {
        const request = await this.leaveRequestRepo.findOne({
            where: { id: requestId },
            relations: { leave_type: true },
        });
        if (!request) {
            throw new common_1.NotFoundException('Leave request not found');
        }
        if (request.status !== entities_1.LeaveRequestStatus.PENDING) {
            throw new common_1.BadRequestException('This request has already been processed');
        }
        return this.dataSource.transaction(async (manager) => {
            request.status = status;
            request.approved_by_id = approverId;
            request.approved_at = new Date();
            request.approval_comment = comment || null;
            await manager.save(request);
            const year = new Date(request.start_date).getFullYear();
            const balance = await this.leaveBalanceRepo.findOne({
                where: {
                    employee_id: request.employee_id,
                    leave_type_id: request.leave_type_id,
                    year,
                },
            });
            if (balance) {
                balance.pending = Math.max(0, Number(balance.pending) - Number(request.days));
                if (status === entities_1.LeaveRequestStatus.APPROVED) {
                    balance.used = Number(balance.used) + Number(request.days);
                    const start = new Date(request.start_date);
                    const end = new Date(request.end_date);
                    for (let d = new Date(start); d <= end; d.setDate(d.getDate() + 1)) {
                        const dateStr = d.toISOString().split('T')[0];
                        let attendanceRecord = await manager.findOne(entities_1.AttendanceRecord, {
                            where: { employee_id: request.employee_id, date: dateStr },
                        });
                        const leaveStatus = request.leave_type?.code === 'COMP_OFF'
                            ? entities_1.AttendanceStatus.COMP_OFF
                            : entities_1.AttendanceStatus.PAID_LEAVE;
                        if (attendanceRecord) {
                            attendanceRecord.status = leaveStatus;
                            await manager.save(attendanceRecord);
                        }
                        else {
                            attendanceRecord = manager.create(entities_1.AttendanceRecord, {
                                employee_id: request.employee_id,
                                date: dateStr,
                                status: leaveStatus,
                            });
                            await manager.save(attendanceRecord);
                        }
                    }
                }
                await manager.save(balance);
            }
            return {
                success: true,
                message: `Leave request ${status.toLowerCase()}`,
                request: {
                    id: request.id,
                    status: request.status,
                },
            };
        });
    }
    async getLeaveTypes() {
        const types = await this.leaveTypeRepo.find({ where: { active: true } });
        return { success: true, data: types };
    }
};
exports.LeaveService = LeaveService;
exports.LeaveService = LeaveService = __decorate([
    (0, common_1.Injectable)(),
    __param(0, (0, typeorm_1.InjectRepository)(entities_1.LeaveType)),
    __param(1, (0, typeorm_1.InjectRepository)(entities_1.LeaveBalance)),
    __param(2, (0, typeorm_1.InjectRepository)(entities_1.LeaveRequest)),
    __param(3, (0, typeorm_1.InjectRepository)(entities_1.AttendanceRecord)),
    __metadata("design:paramtypes", [typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.Repository,
        typeorm_2.DataSource])
], LeaveService);
//# sourceMappingURL=leave.service.js.map