import { Module } from '@nestjs/common';
import { TypeOrmModule } from '@nestjs/typeorm';
import { AttendanceService } from './attendance.service';
import { AttendanceController } from './attendance.controller';
import { CalendarService } from './calendar.service';
import {
  AttendanceRecord,
  AttendanceLocation,
  Employee,
  Organization,
  Holiday,
  LeaveRequest,
  RegularizationRequest,
} from '../entities';

@Module({
  imports: [
    TypeOrmModule.forFeature([
      AttendanceRecord,
      AttendanceLocation,
      Employee,
      Organization,
      Holiday,
      LeaveRequest,
      RegularizationRequest,
    ]),
  ],
  controllers: [AttendanceController],
  providers: [AttendanceService, CalendarService],
  exports: [AttendanceService, CalendarService],
})
export class AttendanceModule {}
