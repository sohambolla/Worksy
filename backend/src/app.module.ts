import { Module } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { TypeOrmModule } from '@nestjs/typeorm';
import { ScheduleModule } from '@nestjs/schedule';
import { AuthModule } from './auth/auth.module';
import { AttendanceModule } from './attendance/attendance.module';
import { LeaveModule } from './leave/leave.module';
import { RegularizationModule } from './regularization/regularization.module';
import { EmployeeModule } from './employee/employee.module';
import { EventsModule } from './events/events.module';
import { SeedModule } from './seed/seed.module';
import { HealthController } from './health.controller';

// Import all entities
import {
  Organization,
  Employee,
  AttendanceRecord,
  AttendanceLocation,
  LeaveType,
  LeaveBalance,
  LeaveRequest,
  RegularizationRequest,
  Holiday,
  Announcement,
  ClientSite,
  AuditLog,
} from './entities';

@Module({
  imports: [
    // Environment configuration
    ConfigModule.forRoot({
      isGlobal: true,
      envFilePath: '.env',
    }),

    // Database connection: PostgreSQL or local sqljs
    TypeOrmModule.forRootAsync({
      imports: [ConfigModule],
      useFactory: (config: ConfigService) => {
        const dbType = config.get<string>('DB_TYPE', 'sqljs');

        if (dbType === 'postgres') {
          return {
            type: 'postgres' as const,
            host: config.get<string>('DB_HOST', 'localhost'),
            port: config.get<number>('DB_PORT', 5432),
            username: config.get<string>('DB_USERNAME', 'postgres'),
            password: config.get<string>('DB_PASSWORD', 'postgres'),
            database: config.get<string>('DB_NAME', 'worksy'),
            entities: [
              Organization,
              Employee,
              AttendanceRecord,
              AttendanceLocation,
              LeaveType,
              LeaveBalance,
              LeaveRequest,
              RegularizationRequest,
              Holiday,
              Announcement,
              ClientSite,
              AuditLog,
            ],
            synchronize: true,
            logging: false,
          };
        }

        return {
          type: 'sqljs' as const,
          location: 'worksy.sqlite',
          autoSave: true,
          entities: [
            Organization,
            Employee,
            AttendanceRecord,
            AttendanceLocation,
            LeaveType,
            LeaveBalance,
            LeaveRequest,
            RegularizationRequest,
            Holiday,
            Announcement,
            ClientSite,
            AuditLog,
          ],
          synchronize: true,
          logging: false,
        } as any;
      },
      inject: [ConfigService],
    }),

    // Schedule module for cron jobs (end-of-day evaluation)
    ScheduleModule.forRoot(),

    // Feature modules
    AuthModule,
    AttendanceModule,
    LeaveModule,
    RegularizationModule,
    EmployeeModule,
    EventsModule,
    SeedModule,
  ],
  controllers: [HealthController],
})
export class AppModule {}
