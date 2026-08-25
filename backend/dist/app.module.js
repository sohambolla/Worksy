"use strict";
var __decorate = (this && this.__decorate) || function (decorators, target, key, desc) {
    var c = arguments.length, r = c < 3 ? target : desc === null ? desc = Object.getOwnPropertyDescriptor(target, key) : desc, d;
    if (typeof Reflect === "object" && typeof Reflect.decorate === "function") r = Reflect.decorate(decorators, target, key, desc);
    else for (var i = decorators.length - 1; i >= 0; i--) if (d = decorators[i]) r = (c < 3 ? d(r) : c > 3 ? d(target, key, r) : d(target, key)) || r;
    return c > 3 && r && Object.defineProperty(target, key, r), r;
};
Object.defineProperty(exports, "__esModule", { value: true });
exports.AppModule = void 0;
const common_1 = require("@nestjs/common");
const config_1 = require("@nestjs/config");
const typeorm_1 = require("@nestjs/typeorm");
const schedule_1 = require("@nestjs/schedule");
const auth_module_1 = require("./auth/auth.module");
const attendance_module_1 = require("./attendance/attendance.module");
const leave_module_1 = require("./leave/leave.module");
const regularization_module_1 = require("./regularization/regularization.module");
const employee_module_1 = require("./employee/employee.module");
const events_module_1 = require("./events/events.module");
const seed_module_1 = require("./seed/seed.module");
const health_controller_1 = require("./health.controller");
const entities_1 = require("./entities");
let AppModule = class AppModule {
};
exports.AppModule = AppModule;
exports.AppModule = AppModule = __decorate([
    (0, common_1.Module)({
        imports: [
            config_1.ConfigModule.forRoot({
                isGlobal: true,
                envFilePath: '.env',
            }),
            typeorm_1.TypeOrmModule.forRootAsync({
                imports: [config_1.ConfigModule],
                useFactory: (config) => {
                    const dbType = config.get('DB_TYPE', 'sqljs');
                    if (dbType === 'postgres') {
                        return {
                            type: 'postgres',
                            host: config.get('DB_HOST', 'localhost'),
                            port: config.get('DB_PORT', 5432),
                            username: config.get('DB_USERNAME', 'postgres'),
                            password: config.get('DB_PASSWORD', 'postgres'),
                            database: config.get('DB_NAME', 'worksy'),
                            entities: [
                                entities_1.Organization,
                                entities_1.Employee,
                                entities_1.AttendanceRecord,
                                entities_1.AttendanceLocation,
                                entities_1.LeaveType,
                                entities_1.LeaveBalance,
                                entities_1.LeaveRequest,
                                entities_1.RegularizationRequest,
                                entities_1.Holiday,
                                entities_1.Announcement,
                                entities_1.ClientSite,
                                entities_1.AuditLog,
                            ],
                            synchronize: true,
                            logging: false,
                        };
                    }
                    return {
                        type: 'sqljs',
                        location: 'worksy.sqlite',
                        autoSave: true,
                        entities: [
                            entities_1.Organization,
                            entities_1.Employee,
                            entities_1.AttendanceRecord,
                            entities_1.AttendanceLocation,
                            entities_1.LeaveType,
                            entities_1.LeaveBalance,
                            entities_1.LeaveRequest,
                            entities_1.RegularizationRequest,
                            entities_1.Holiday,
                            entities_1.Announcement,
                            entities_1.ClientSite,
                            entities_1.AuditLog,
                        ],
                        synchronize: true,
                        logging: false,
                    };
                },
                inject: [config_1.ConfigService],
            }),
            schedule_1.ScheduleModule.forRoot(),
            auth_module_1.AuthModule,
            attendance_module_1.AttendanceModule,
            leave_module_1.LeaveModule,
            regularization_module_1.RegularizationModule,
            employee_module_1.EmployeeModule,
            events_module_1.EventsModule,
            seed_module_1.SeedModule,
        ],
        controllers: [health_controller_1.HealthController],
    })
], AppModule);
//# sourceMappingURL=app.module.js.map