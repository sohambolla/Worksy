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
exports.AttendanceRecord = exports.RegularizationStatus = exports.AttendanceType = exports.AttendanceStatus = void 0;
const typeorm_1 = require("typeorm");
const employee_entity_1 = require("./employee.entity");
const attendance_location_entity_1 = require("./attendance-location.entity");
var AttendanceStatus;
(function (AttendanceStatus) {
    AttendanceStatus["PRESENT"] = "PRESENT";
    AttendanceStatus["HALF_DAY"] = "HALF_DAY";
    AttendanceStatus["ABSENT"] = "ABSENT";
    AttendanceStatus["MISSING_CHECKOUT"] = "MISSING_CHECKOUT";
    AttendanceStatus["PAID_LEAVE"] = "PAID_LEAVE";
    AttendanceStatus["COMP_OFF"] = "COMP_OFF";
    AttendanceStatus["HOLIDAY"] = "HOLIDAY";
    AttendanceStatus["WFH"] = "WFH";
    AttendanceStatus["WORKING"] = "WORKING";
})(AttendanceStatus || (exports.AttendanceStatus = AttendanceStatus = {}));
var AttendanceType;
(function (AttendanceType) {
    AttendanceType["OFFICE"] = "OFFICE";
    AttendanceType["WORK_FROM_HOME"] = "WORK_FROM_HOME";
    AttendanceType["CLIENT_SITE"] = "CLIENT_SITE";
    AttendanceType["FIELD_WORK"] = "FIELD_WORK";
    AttendanceType["BUSINESS_TRAVEL"] = "BUSINESS_TRAVEL";
    AttendanceType["OTHER"] = "OTHER";
})(AttendanceType || (exports.AttendanceType = AttendanceType = {}));
var RegularizationStatus;
(function (RegularizationStatus) {
    RegularizationStatus["NONE"] = "NONE";
    RegularizationStatus["PENDING"] = "PENDING";
    RegularizationStatus["APPROVED"] = "APPROVED";
    RegularizationStatus["REJECTED"] = "REJECTED";
})(RegularizationStatus || (exports.RegularizationStatus = RegularizationStatus = {}));
let AttendanceRecord = class AttendanceRecord {
    id;
    employee_id;
    employee;
    date;
    attendance_type;
    check_in_at;
    check_out_at;
    total_minutes;
    status;
    client_site_name;
    regularization_status;
    locations;
    created_at;
    updated_at;
};
exports.AttendanceRecord = AttendanceRecord;
__decorate([
    (0, typeorm_1.PrimaryGeneratedColumn)('uuid'),
    __metadata("design:type", String)
], AttendanceRecord.prototype, "id", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar' }),
    __metadata("design:type", String)
], AttendanceRecord.prototype, "employee_id", void 0);
__decorate([
    (0, typeorm_1.ManyToOne)(() => employee_entity_1.Employee, (emp) => emp.attendance_records),
    (0, typeorm_1.JoinColumn)({ name: 'employee_id' }),
    __metadata("design:type", employee_entity_1.Employee)
], AttendanceRecord.prototype, "employee", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar' }),
    __metadata("design:type", String)
], AttendanceRecord.prototype, "date", void 0);
__decorate([
    (0, typeorm_1.Column)({
        type: 'varchar',
        default: AttendanceType.OFFICE,
    }),
    __metadata("design:type", String)
], AttendanceRecord.prototype, "attendance_type", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'datetime', nullable: true }),
    __metadata("design:type", Object)
], AttendanceRecord.prototype, "check_in_at", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'datetime', nullable: true }),
    __metadata("design:type", Object)
], AttendanceRecord.prototype, "check_out_at", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'int', nullable: true }),
    __metadata("design:type", Object)
], AttendanceRecord.prototype, "total_minutes", void 0);
__decorate([
    (0, typeorm_1.Column)({
        type: 'varchar',
        default: AttendanceStatus.ABSENT,
    }),
    __metadata("design:type", String)
], AttendanceRecord.prototype, "status", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar', nullable: true }),
    __metadata("design:type", Object)
], AttendanceRecord.prototype, "client_site_name", void 0);
__decorate([
    (0, typeorm_1.Column)({
        type: 'varchar',
        default: RegularizationStatus.NONE,
    }),
    __metadata("design:type", String)
], AttendanceRecord.prototype, "regularization_status", void 0);
__decorate([
    (0, typeorm_1.OneToMany)(() => attendance_location_entity_1.AttendanceLocation, (loc) => loc.attendance_record),
    __metadata("design:type", Array)
], AttendanceRecord.prototype, "locations", void 0);
__decorate([
    (0, typeorm_1.CreateDateColumn)(),
    __metadata("design:type", Date)
], AttendanceRecord.prototype, "created_at", void 0);
__decorate([
    (0, typeorm_1.UpdateDateColumn)(),
    __metadata("design:type", Date)
], AttendanceRecord.prototype, "updated_at", void 0);
exports.AttendanceRecord = AttendanceRecord = __decorate([
    (0, typeorm_1.Entity)('attendance_records')
], AttendanceRecord);
//# sourceMappingURL=attendance-record.entity.js.map