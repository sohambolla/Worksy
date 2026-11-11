import {
  BadRequestException, Controller, Get, Post, Param, Body, Query, UseGuards, Request,
  Header, UploadedFile, UseInterceptors, StreamableFile,
} from '@nestjs/common';
import { FileInterceptor } from '@nestjs/platform-express';
import { LeaveService } from './leave.service';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';
import { RolesGuard, Roles } from '../auth/roles.guard';

@Controller('leaves')
@UseGuards(JwtAuthGuard)
export class LeaveController {
  constructor(private readonly leaveService: LeaveService) {}

  @Get('balance/:employeeId')
  async getBalance(
    @Param('employeeId') employeeId: string,
    @Query('year') year: string,
    @Request() req: any,
  ) {
    if (req.user.role === 'EMPLOYEE' && req.user.employee_id !== +employeeId) {
      return { error: 'Forbidden', statusCode: 403 };
    }
    return this.leaveService.getProjectedBalance(+employeeId, year ? +year : undefined);
  }

  @Get('all-balances')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  async getAllBalances(@Query('year') year: string) {
    return this.leaveService.getAllLeaveBalances(year ? +year : undefined);
  }

  @Get('opening-balances/template')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  @Header('Content-Type', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet')
  @Header('Content-Disposition', 'attachment; filename="worksy-existing-leave-balances.xlsx"')
  async downloadOpeningBalanceTemplate() {
    const workbook = await this.leaveService.createOpeningBalanceImportTemplate();
    return new StreamableFile(workbook);
  }

  @Post('opening-balances/preview')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  @UseInterceptors(FileInterceptor('file', { limits: { fileSize: 5 * 1024 * 1024 } }))
  previewOpeningBalances(
    @UploadedFile() file: { originalname: string; buffer: Buffer } | undefined,
    @Body('as_of_date') asOfDate: string,
  ) {
    if (!file) throw new BadRequestException('Choose an Excel workbook to preview.');
    if (!file.originalname.toLowerCase().endsWith('.xlsx')) {
      throw new BadRequestException('Please upload an .xlsx Excel workbook.');
    }
    return this.leaveService.previewOpeningBalanceImport(file.buffer, asOfDate);
  }

  @Post('opening-balances/import')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  importOpeningBalances(@Body() body: any, @Request() req: any) {
    return this.leaveService.importOpeningBalances(
      body?.as_of_date,
      body?.balances,
      req.user.username,
    );
  }

  @Post('accrual')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  async addAccrual(@Body() body: any, @Request() req: any) {
    return this.leaveService.addAccrual({ ...body, created_by: req.user.username });
  }

  @Post('deduct')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  async deductLeave(@Body() body: any, @Request() req: any) {
    return this.leaveService.deductLeave({ ...body, created_by: req.user.username });
  }

  @Post('adjustment')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  async addAdjustment(@Body() body: any, @Request() req: any) {
    return this.leaveService.addAdjustment({ ...body, created_by: req.user.username });
  }

  @Post('initialize/:employeeId')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  async initializeLeaves(
    @Param('employeeId') employeeId: string,
    @Query('year') year: string,
    @Request() req: any,
  ) {
    return this.leaveService.initializeLeaves(+employeeId, year ? +year : undefined, req.user.username);
  }
}
