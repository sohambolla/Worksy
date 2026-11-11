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
exports.LeaveController = void 0;
const common_1 = require("@nestjs/common");
const platform_express_1 = require("@nestjs/platform-express");
const leave_service_1 = require("./leave.service");
const jwt_auth_guard_1 = require("../auth/jwt-auth.guard");
const roles_guard_1 = require("../auth/roles.guard");
let LeaveController = class LeaveController {
    leaveService;
    constructor(leaveService) {
        this.leaveService = leaveService;
    }
    async getBalance(employeeId, year, req) {
        if (req.user.role === 'EMPLOYEE' && req.user.employee_id !== +employeeId) {
            return { error: 'Forbidden', statusCode: 403 };
        }
        return this.leaveService.getProjectedBalance(+employeeId, year ? +year : undefined);
    }
    async getAllBalances(year) {
        return this.leaveService.getAllLeaveBalances(year ? +year : undefined);
    }
    async downloadOpeningBalanceTemplate() {
        const workbook = await this.leaveService.createOpeningBalanceImportTemplate();
        return new common_1.StreamableFile(workbook);
    }
    previewOpeningBalances(file, asOfDate) {
        if (!file)
            throw new common_1.BadRequestException('Choose an Excel workbook to preview.');
        if (!file.originalname.toLowerCase().endsWith('.xlsx')) {
            throw new common_1.BadRequestException('Please upload an .xlsx Excel workbook.');
        }
        return this.leaveService.previewOpeningBalanceImport(file.buffer, asOfDate);
    }
    importOpeningBalances(body, req) {
        return this.leaveService.importOpeningBalances(body?.as_of_date, body?.balances, req.user.username);
    }
    async addAccrual(body, req) {
        return this.leaveService.addAccrual({ ...body, created_by: req.user.username });
    }
    async deductLeave(body, req) {
        return this.leaveService.deductLeave({ ...body, created_by: req.user.username });
    }
    async addAdjustment(body, req) {
        return this.leaveService.addAdjustment({ ...body, created_by: req.user.username });
    }
    async initializeLeaves(employeeId, year, req) {
        return this.leaveService.initializeLeaves(+employeeId, year ? +year : undefined, req.user.username);
    }
};
exports.LeaveController = LeaveController;
__decorate([
    (0, common_1.Get)('balance/:employeeId'),
    __param(0, (0, common_1.Param)('employeeId')),
    __param(1, (0, common_1.Query)('year')),
    __param(2, (0, common_1.Request)()),
    __metadata("design:type", Function),
    __metadata("design:paramtypes", [String, String, Object]),
    __metadata("design:returntype", Promise)
], LeaveController.prototype, "getBalance", null);
__decorate([
    (0, common_1.Get)('all-balances'),
    (0, common_1.UseGuards)(roles_guard_1.RolesGuard),
    (0, roles_guard_1.Roles)('ADMIN'),
    __param(0, (0, common_1.Query)('year')),
    __metadata("design:type", Function),
    __metadata("design:paramtypes", [String]),
    __metadata("design:returntype", Promise)
], LeaveController.prototype, "getAllBalances", null);
__decorate([
    (0, common_1.Get)('opening-balances/template'),
    (0, common_1.UseGuards)(roles_guard_1.RolesGuard),
    (0, roles_guard_1.Roles)('ADMIN'),
    (0, common_1.Header)('Content-Type', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet'),
    (0, common_1.Header)('Content-Disposition', 'attachment; filename="worksy-existing-leave-balances.xlsx"'),
    __metadata("design:type", Function),
    __metadata("design:paramtypes", []),
    __metadata("design:returntype", Promise)
], LeaveController.prototype, "downloadOpeningBalanceTemplate", null);
__decorate([
    (0, common_1.Post)('opening-balances/preview'),
    (0, common_1.UseGuards)(roles_guard_1.RolesGuard),
    (0, roles_guard_1.Roles)('ADMIN'),
    (0, common_1.UseInterceptors)((0, platform_express_1.FileInterceptor)('file', { limits: { fileSize: 5 * 1024 * 1024 } })),
    __param(0, (0, common_1.UploadedFile)()),
    __param(1, (0, common_1.Body)('as_of_date')),
    __metadata("design:type", Function),
    __metadata("design:paramtypes", [Object, String]),
    __metadata("design:returntype", void 0)
], LeaveController.prototype, "previewOpeningBalances", null);
__decorate([
    (0, common_1.Post)('opening-balances/import'),
    (0, common_1.UseGuards)(roles_guard_1.RolesGuard),
    (0, roles_guard_1.Roles)('ADMIN'),
    __param(0, (0, common_1.Body)()),
    __param(1, (0, common_1.Request)()),
    __metadata("design:type", Function),
    __metadata("design:paramtypes", [Object, Object]),
    __metadata("design:returntype", void 0)
], LeaveController.prototype, "importOpeningBalances", null);
__decorate([
    (0, common_1.Post)('accrual'),
    (0, common_1.UseGuards)(roles_guard_1.RolesGuard),
    (0, roles_guard_1.Roles)('ADMIN'),
    __param(0, (0, common_1.Body)()),
    __param(1, (0, common_1.Request)()),
    __metadata("design:type", Function),
    __metadata("design:paramtypes", [Object, Object]),
    __metadata("design:returntype", Promise)
], LeaveController.prototype, "addAccrual", null);
__decorate([
    (0, common_1.Post)('deduct'),
    (0, common_1.UseGuards)(roles_guard_1.RolesGuard),
    (0, roles_guard_1.Roles)('ADMIN'),
    __param(0, (0, common_1.Body)()),
    __param(1, (0, common_1.Request)()),
    __metadata("design:type", Function),
    __metadata("design:paramtypes", [Object, Object]),
    __metadata("design:returntype", Promise)
], LeaveController.prototype, "deductLeave", null);
__decorate([
    (0, common_1.Post)('adjustment'),
    (0, common_1.UseGuards)(roles_guard_1.RolesGuard),
    (0, roles_guard_1.Roles)('ADMIN'),
    __param(0, (0, common_1.Body)()),
    __param(1, (0, common_1.Request)()),
    __metadata("design:type", Function),
    __metadata("design:paramtypes", [Object, Object]),
    __metadata("design:returntype", Promise)
], LeaveController.prototype, "addAdjustment", null);
__decorate([
    (0, common_1.Post)('initialize/:employeeId'),
    (0, common_1.UseGuards)(roles_guard_1.RolesGuard),
    (0, roles_guard_1.Roles)('ADMIN'),
    __param(0, (0, common_1.Param)('employeeId')),
    __param(1, (0, common_1.Query)('year')),
    __param(2, (0, common_1.Request)()),
    __metadata("design:type", Function),
    __metadata("design:paramtypes", [String, String, Object]),
    __metadata("design:returntype", Promise)
], LeaveController.prototype, "initializeLeaves", null);
exports.LeaveController = LeaveController = __decorate([
    (0, common_1.Controller)('leaves'),
    (0, common_1.UseGuards)(jwt_auth_guard_1.JwtAuthGuard),
    __metadata("design:paramtypes", [leave_service_1.LeaveService])
], LeaveController);
//# sourceMappingURL=leave.controller.js.map