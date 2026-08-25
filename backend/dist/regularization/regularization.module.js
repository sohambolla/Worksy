"use strict";
var __decorate = (this && this.__decorate) || function (decorators, target, key, desc) {
    var c = arguments.length, r = c < 3 ? target : desc === null ? desc = Object.getOwnPropertyDescriptor(target, key) : desc, d;
    if (typeof Reflect === "object" && typeof Reflect.decorate === "function") r = Reflect.decorate(decorators, target, key, desc);
    else for (var i = decorators.length - 1; i >= 0; i--) if (d = decorators[i]) r = (c < 3 ? d(r) : c > 3 ? d(target, key, r) : d(target, key)) || r;
    return c > 3 && r && Object.defineProperty(target, key, r), r;
};
Object.defineProperty(exports, "__esModule", { value: true });
exports.RegularizationModule = void 0;
const common_1 = require("@nestjs/common");
const typeorm_1 = require("@nestjs/typeorm");
const regularization_service_1 = require("./regularization.service");
const regularization_controller_1 = require("./regularization.controller");
const entities_1 = require("../entities");
let RegularizationModule = class RegularizationModule {
};
exports.RegularizationModule = RegularizationModule;
exports.RegularizationModule = RegularizationModule = __decorate([
    (0, common_1.Module)({
        imports: [
            typeorm_1.TypeOrmModule.forFeature([
                entities_1.RegularizationRequest,
                entities_1.AttendanceRecord,
                entities_1.LeaveBalance,
                entities_1.LeaveType,
                entities_1.Employee,
            ]),
        ],
        controllers: [regularization_controller_1.RegularizationController],
        providers: [regularization_service_1.RegularizationService],
        exports: [regularization_service_1.RegularizationService],
    })
], RegularizationModule);
//# sourceMappingURL=regularization.module.js.map