import { Module } from '@nestjs/common';
import { TypeOrmModule } from '@nestjs/typeorm';
import { RegularizationService } from './regularization.service';
import { RegularizationController } from './regularization.controller';
import {
  RegularizationRequest,
  AttendanceRecord,
  LeaveBalance,
  LeaveType,
  Employee,
} from '../entities';

@Module({
  imports: [
    TypeOrmModule.forFeature([
      RegularizationRequest,
      AttendanceRecord,
      LeaveBalance,
      LeaveType,
      Employee,
    ]),
  ],
  controllers: [RegularizationController],
  providers: [RegularizationService],
  exports: [RegularizationService],
})
export class RegularizationModule {}
