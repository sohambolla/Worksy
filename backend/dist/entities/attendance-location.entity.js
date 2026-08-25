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
exports.AttendanceLocation = exports.LocationEventType = void 0;
const typeorm_1 = require("typeorm");
const attendance_record_entity_1 = require("./attendance-record.entity");
var LocationEventType;
(function (LocationEventType) {
    LocationEventType["CHECK_IN"] = "CHECK_IN";
    LocationEventType["CHECK_OUT"] = "CHECK_OUT";
})(LocationEventType || (exports.LocationEventType = LocationEventType = {}));
let AttendanceLocation = class AttendanceLocation {
    id;
    attendance_id;
    attendance_record;
    employee_id;
    event_type;
    latitude;
    longitude;
    accuracy;
    captured_at;
    address;
    device_id;
    device_model;
    created_at;
};
exports.AttendanceLocation = AttendanceLocation;
__decorate([
    (0, typeorm_1.PrimaryGeneratedColumn)('uuid'),
    __metadata("design:type", String)
], AttendanceLocation.prototype, "id", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar' }),
    __metadata("design:type", String)
], AttendanceLocation.prototype, "attendance_id", void 0);
__decorate([
    (0, typeorm_1.ManyToOne)(() => attendance_record_entity_1.AttendanceRecord, (rec) => rec.locations),
    (0, typeorm_1.JoinColumn)({ name: 'attendance_id' }),
    __metadata("design:type", attendance_record_entity_1.AttendanceRecord)
], AttendanceLocation.prototype, "attendance_record", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar' }),
    __metadata("design:type", String)
], AttendanceLocation.prototype, "employee_id", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar' }),
    __metadata("design:type", String)
], AttendanceLocation.prototype, "event_type", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'float' }),
    __metadata("design:type", Number)
], AttendanceLocation.prototype, "latitude", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'float' }),
    __metadata("design:type", Number)
], AttendanceLocation.prototype, "longitude", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'float', nullable: true }),
    __metadata("design:type", Number)
], AttendanceLocation.prototype, "accuracy", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'datetime', nullable: true }),
    __metadata("design:type", Date)
], AttendanceLocation.prototype, "captured_at", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar', nullable: true }),
    __metadata("design:type", String)
], AttendanceLocation.prototype, "address", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar', nullable: true }),
    __metadata("design:type", String)
], AttendanceLocation.prototype, "device_id", void 0);
__decorate([
    (0, typeorm_1.Column)({ type: 'varchar', nullable: true }),
    __metadata("design:type", String)
], AttendanceLocation.prototype, "device_model", void 0);
__decorate([
    (0, typeorm_1.CreateDateColumn)(),
    __metadata("design:type", Date)
], AttendanceLocation.prototype, "created_at", void 0);
exports.AttendanceLocation = AttendanceLocation = __decorate([
    (0, typeorm_1.Entity)('attendance_locations')
], AttendanceLocation);
//# sourceMappingURL=attendance-location.entity.js.map