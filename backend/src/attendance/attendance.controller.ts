import {
  Controller, Get, Post, Delete, Param, Body, Query, UseGuards, Request,
} from '@nestjs/common';
import { AttendanceService } from './attendance.service';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';
import { RolesGuard, Roles } from '../auth/roles.guard';
import { AttendanceStatus } from '../entities';

import { IsString, IsArray, IsNotEmpty, IsOptional } from 'class-validator';

class MarkAttendanceDto {
  @IsString()
  @IsNotEmpty()
  date!: string;

  @IsArray()
  records!: { employee_id: number; status: AttendanceStatus; remarks?: string }[];
}

@Controller('attendance')
@UseGuards(JwtAuthGuard)
export class AttendanceController {
  constructor(private readonly attendanceService: AttendanceService) {}

  @Post('mark')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  mark(@Body() dto: MarkAttendanceDto, @Request() req: any) {
    const records = Array.isArray(dto?.records) ? dto.records : [];
    return this.attendanceService.markAttendance(dto.date, records, req.user.username);
  }

  @Get('date/:date')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  getByDate(@Param('date') date: string) {
    return this.attendanceService.getAttendanceByDate(date);
  }

  @Delete('record/:id')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  deleteRecord(@Param('id') id: string, @Request() req: any) {
    return this.attendanceService.deleteAttendanceRecord(+id, req.user.username);
  }

  @Get('history/:employeeId/:date')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  getHistory(@Param('employeeId') employeeId: string, @Param('date') date: string) {
    return this.attendanceService.getAttendanceHistory(+employeeId, date);
  }

  @Get('month-summary')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  getMonthSummary(@Query('year') year: string, @Query('month') month: string) {
    return this.attendanceService.getMonthSummary(+year, +month);
  }

  @Get('employee/:employeeId/monthly')
  getEmployeeMonthly(
    @Param('employeeId') employeeId: string,
    @Query('year') year: string,
    @Query('month') month: string,
    @Request() req: any,
  ) {
    // Employees can only see their own attendance
    if (req.user.role === 'EMPLOYEE' && req.user.employee_id !== +employeeId) {
      return { error: 'Forbidden', statusCode: 403 };
    }
    return this.attendanceService.getEmployeeMonthlyAttendance(+employeeId, +year, +month);
  }
}
