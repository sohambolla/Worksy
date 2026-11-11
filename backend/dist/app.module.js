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
const auth_module_1 = require("./auth/auth.module");
const agency_module_1 = require("./agency/agency.module");
const employee_module_1 = require("./employee/employee.module");
const attendance_module_1 = require("./attendance/attendance.module");
const leave_module_1 = require("./leave/leave.module");
const flag_module_1 = require("./flag/flag.module");
const export_module_1 = require("./export/export.module");
const seed_module_1 = require("./seed/seed.module");
const health_controller_1 = require("./health.controller");
const _1793577600000_initial_production_schema_1 = require("./migrations/1793577600000-initial-production-schema");
const entities_1 = require("./entities");
const allEntities = [
    entities_1.User,
    entities_1.Agency,
    entities_1.AgencyLeavePolicy,
    entities_1.Employee,
    entities_1.AttendanceRecord,
    entities_1.AttendanceHistory,
    entities_1.LeaveTransaction,
    entities_1.AttendanceFlag,
    entities_1.AttendanceReportApproval,
];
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
                    const production = config.get('NODE_ENV') === 'production';
                    const dbType = config.get('DB_TYPE', 'sqljs');
                    if (production && dbType !== 'postgres') {
                        throw new Error('Production requires DB_TYPE=postgres to prevent using a local SQL.js database.');
                    }
                    if (dbType === 'postgres') {
                        const requiredSetting = (key, developmentDefault) => {
                            const configuredValue = config.get(key)?.trim();
                            if (production && (!configuredValue || /replace-with|your-|placeholder|example\.(com|net|org)/i.test(configuredValue))) {
                                throw new Error(`${key} must be set to a real, non-placeholder value before starting the production API.`);
                            }
                            return configuredValue || developmentDefault;
                        };
                        return {
                            type: 'postgres',
                            host: requiredSetting('DB_HOST', 'localhost'),
                            port: Number(config.get('DB_PORT', '5432')),
                            username: requiredSetting('DB_USERNAME', 'postgres'),
                            password: requiredSetting('DB_PASSWORD', 'postgres'),
                            database: requiredSetting('DB_NAME', 'worksy'),
                            entities: allEntities,
                            synchronize: false,
                            migrations: [_1793577600000_initial_production_schema_1.InitialProductionSchema1793577600000],
                            migrationsRun: production,
                            migrationsTableName: 'worksy_migrations',
                            logging: false,
                        };
                    }
                    return {
                        type: 'sqljs',
                        location: config.get('DB_PATH', 'worksy.sqlite'),
                        autoSave: true,
                        entities: allEntities,
                        synchronize: true,
                        logging: false,
                    };
                },
                inject: [config_1.ConfigService],
            }),
            auth_module_1.AuthModule,
            agency_module_1.AgencyModule,
            employee_module_1.EmployeeModule,
            attendance_module_1.AttendanceModule,
            leave_module_1.LeaveModule,
            flag_module_1.FlagModule,
            export_module_1.ExportModule,
            seed_module_1.SeedModule,
        ],
        controllers: [health_controller_1.HealthController],
    })
], AppModule);
//# sourceMappingURL=app.module.js.map