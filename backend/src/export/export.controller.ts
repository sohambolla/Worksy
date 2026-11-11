import { Controller, Get, Query, Res, UseGuards } from '@nestjs/common';
import type { Response } from 'express';
import { ExportService } from './export.service';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';
import { RolesGuard, Roles } from '../auth/roles.guard';

@Controller('export')
@UseGuards(JwtAuthGuard, RolesGuard)
@Roles('ADMIN')
export class ExportController {
  constructor(private readonly exportService: ExportService) {}

  @Get('attendance')
  async exportAttendance(
    @Query('year') year: string,
    @Query('month') month: string,
    @Query('agencyId') agencyId: string,
    @Res() res: Response,
  ) {
    const y = parseInt(year) || new Date().getFullYear();
    const m = parseInt(month) || new Date().getMonth() + 1;
    const agency = Number.parseInt(agencyId, 10);
    const buffer = await this.exportService.generateMonthlyAttendanceSheet(y, m, Number.isInteger(agency) && agency > 0 ? agency : undefined);

    res.setHeader('Content-Type', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet');
    res.setHeader('Content-Disposition', `attachment; filename=attendance_${y}_${String(m).padStart(2, '0')}.xlsx`);
    res.send(buffer);
  }

  @Get('employees')
  async exportEmployees(@Res() res: Response) {
    const buffer = await this.exportService.generateEmployeeMasterSheet();

    res.setHeader('Content-Type', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet');
    res.setHeader('Content-Disposition', 'attachment; filename=employee_master_data.xlsx');
    res.send(buffer);
  }

  @Get('leaves')
  async exportLeaves(@Query('year') year: string, @Res() res: Response) {
    const y = parseInt(year) || new Date().getFullYear();
    const buffer = await this.exportService.generateLeaveReport(y);

    res.setHeader('Content-Type', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet');
    res.setHeader('Content-Disposition', `attachment; filename=leave_report_${y}.xlsx`);
    res.send(buffer);
  }

  @Get('flags')
  async exportFlags(@Res() res: Response) {
    const buffer = await this.exportService.generateFlagReport();

    res.setHeader('Content-Type', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet');
    res.setHeader('Content-Disposition', 'attachment; filename=attendance_flags.xlsx');
    res.send(buffer);
  }
}
