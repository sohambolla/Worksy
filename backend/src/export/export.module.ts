import { Module } from '@nestjs/common';
import { TypeOrmModule } from '@nestjs/typeorm';
import { ExportService } from './export.service';
import { ExportController } from './export.controller';
import { Employee, AttendanceRecord, LeaveTransaction, AttendanceFlag } from '../entities';
import { AuthModule } from '../auth/auth.module';

@Module({
  imports: [
    TypeOrmModule.forFeature([Employee, AttendanceRecord, LeaveTransaction, AttendanceFlag]),
    AuthModule,
  ],
  controllers: [ExportController],
  providers: [ExportService],
})
export class ExportModule {}
