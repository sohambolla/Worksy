import { Module } from '@nestjs/common';
import { TypeOrmModule } from '@nestjs/typeorm';
import { EmployeeService } from './employee.service';
import { EmployeeController } from './employee.controller';
import { Employee, Announcement, ClientSite, Holiday } from '../entities';

@Module({
  imports: [
    TypeOrmModule.forFeature([Employee, Announcement, ClientSite, Holiday]),
  ],
  controllers: [EmployeeController],
  providers: [EmployeeService],
  exports: [EmployeeService],
})
export class EmployeeModule {}
