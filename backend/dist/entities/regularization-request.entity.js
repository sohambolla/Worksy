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
Object.defineProperty(exports, "__esModule", { value: true });
exports.RegularizationRequest = exports.RegularizationRequestStatus = exports.RegularizationType = void 0;
const typeorm_1 = require("typeorm");
const employee_entity_1 = require("./employee.entity");
var RegularizationType;
(function (RegularizationType) {
    RegularizationType["ATTENDANCE_CORRECTION"] = "ATTENDANCE_CORRECTION";
    RegularizationType["LEAVE_REGULARIZATION"] = "LEAVE_REGULARIZATION";
    RegularizationType["COMP_OFF_REGULARIZATION"] = "COMP_OFF_REGULARIZATION";
})(RegularizationType || (exports.RegularizationType = RegularizationType = {}));
var RegularizationRequestStatus;
(function (RegularizationRequestStatus) {
    RegularizationRequestStatus["PENDING"] = "PENDING";
    RegularizationRequestStatus["APPROVED"] = "APPROVED";
    RegularizationRequestStatus["REJECTED"] = "REJECTED";
})(RegularizationRequestStatus || (exports.RegularizationRequestStatus = RegularizationRequestStatus = {}));
let RegularizationRequest = class RegularizationRequest {
    id;
    employee_id;
    employee;
    date;
    type;
    expected_check_in;
    expected_check_out;
    leave_type_id;
    reason;
    status;
    approved_by_id;
    approved_at;
    approval_comment;
    created_at;
    updated_at;
};
exports.RegularizationRequest = RegularizationRequest;
__decorate([
    (0, typeorm_1.PrimaryGeneratedColumn)('uuid'),
    __metadata("design:type", String)
], RegularizationRequest.prototype, "id", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar' }),
    __metadata("design:type", String)
], RegularizationRequest.prototype, "employee_id", void 0);
__decorate([
    (0, typeorm_1.ManyToOne)(() => employee_entity_1.Employee),
    (0, typeorm_1.JoinColumn)({ name: 'employee_id' }),
    __metadata("design:type", employee_entity_1.Employee)
], RegularizationRequest.prototype, "employee", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar' }),
    __metadata("design:type", String)
], RegularizationRequest.prototype, "date", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar' }),
    __metadata("design:type", String)
], RegularizationRequest.prototype, "type", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'datetime', nullable: true }),
    __metadata("design:type", Date)
], RegularizationRequest.prototype, "expected_check_in", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'datetime', nullable: true }),
    __metadata("design:type", Date)
], RegularizationRequest.prototype, "expected_check_out", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar', nullable: true }),
    __metadata("design:type", String)
], RegularizationRequest.prototype, "leave_type_id", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar' }),
    __metadata("design:type", String)
], RegularizationRequest.prototype, "reason", void 0);
__decorate([
    (0, typeorm_1.Column)({
        type: 'varchar',
        default: RegularizationRequestStatus.PENDING,
    }),
    __metadata("design:type", String)
], RegularizationRequest.prototype, "status", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar', nullable: true }),
    __metadata("design:type", String)
], RegularizationRequest.prototype, "approved_by_id", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'datetime', nullable: true }),
    __metadata("design:type", Date)
], RegularizationRequest.prototype, "approved_at", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar', nullable: true }),
    __metadata("design:type", Object)
], RegularizationRequest.prototype, "approval_comment", void 0);
__decorate([
    (0, typeorm_1.CreateDateColumn)(),
    __metadata("design:type", Date)
], RegularizationRequest.prototype, "created_at", void 0);
__decorate([
    (0, typeorm_1.UpdateDateColumn)(),
    __metadata("design:type", Date)
], RegularizationRequest.prototype, "updated_at", void 0);
exports.RegularizationRequest = RegularizationRequest = __decorate([
    (0, typeorm_1.Entity)('regularization_requests')
], RegularizationRequest);
//# sourceMappingURL=regularization-request.entity.js.map