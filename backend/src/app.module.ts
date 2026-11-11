import { Module } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { TypeOrmModule } from '@nestjs/typeorm';
import { AuthModule } from './auth/auth.module';
import { AgencyModule } from './agency/agency.module';
import { EmployeeModule } from './employee/employee.module';
import { AttendanceModule } from './attendance/attendance.module';
import { LeaveModule } from './leave/leave.module';
import { FlagModule } from './flag/flag.module';
import { ExportModule } from './export/export.module';
import { SeedModule } from './seed/seed.module';
import { HealthController } from './health.controller';
import { InitialProductionSchema1793577600000 } from './migrations/1793577600000-initial-production-schema';

import {
  User,
  Agency,
  AgencyLeavePolicy,
  Employee,
  AttendanceRecord,
  AttendanceHistory,
  LeaveTransaction,
  AttendanceFlag,
  AttendanceReportApproval,
} from './entities';

const allEntities = [
  User,
  Agency,
  AgencyLeavePolicy,
  Employee,
  AttendanceRecord,
  AttendanceHistory,
  LeaveTransaction,
  AttendanceFlag,
  AttendanceReportApproval,
];

@Module({
  imports: [
    ConfigModule.forRoot({
      isGlobal: true,
      envFilePath: '.env',
    }),

    TypeOrmModule.forRootAsync({
      imports: [ConfigModule],
      useFactory: (config: ConfigService) => {
        const production = config.get<string>('NODE_ENV') === 'production';
        const dbType = config.get<string>('DB_TYPE', 'sqljs');

        if (production && dbType !== 'postgres') {
          throw new Error('Production requires DB_TYPE=postgres to prevent using a local SQL.js database.');
        }

        if (dbType === 'postgres') {
          const requiredSetting = (key: string, developmentDefault: string) => {
            const configuredValue = config.get<string>(key)?.trim();
            if (production && (!configuredValue || /replace-with|your-|placeholder|example\.(com|net|org)/i.test(configuredValue))) {
              throw new Error(`${key} must be set to a real, non-placeholder value before starting the production API.`);
            }
            return configuredValue || developmentDefault;
          };

          return {
            type: 'postgres' as const,
            host: requiredSetting('DB_HOST', 'localhost'),
            port: Number(config.get<string>('DB_PORT', '5432')),
            username: requiredSetting('DB_USERNAME', 'postgres'),
            password: requiredSetting('DB_PASSWORD', 'postgres'),
            database: requiredSetting('DB_NAME', 'worksy'),
            entities: allEntities,
            synchronize: false,
            migrations: [InitialProductionSchema1793577600000],
            migrationsRun: production,
            migrationsTableName: 'worksy_migrations',
            logging: false,
          };
        }

        return {
          type: 'sqljs' as const,
          location: config.get<string>('DB_PATH', 'worksy.sqlite'),
          autoSave: true,
          entities: allEntities,
          synchronize: true,
          logging: false,
        };
      },
      inject: [ConfigService],
    }),

    // Feature modules
    AuthModule,
    AgencyModule,
    EmployeeModule,
    AttendanceModule,
    LeaveModule,
    FlagModule,
    ExportModule,
    SeedModule,
  ],
  controllers: [HealthController],
})
export class AppModule {}
