import {
  Controller,
  Post,
  Get,
  Body,
  Query,
  Param,
  UseGuards,
  Req,
} from '@nestjs/common';
import { AttendanceService, CheckInDto, CheckOutDto } from './attendance.service';
import { CalendarService } from './calendar.service';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';

@Controller('attendance')
@UseGuards(JwtAuthGuard)
export class AttendanceController {
  constructor(
    private readonly attendanceService: AttendanceService,
    private readonly calendarService: CalendarService,
  ) {}

  @Post('check-in')
  async checkIn(@Req() req: any, @Body() dto: CheckInDto) {
    return this.attendanceService.checkIn(req.user.sub, dto);
  }

  @Post('check-out')
  async checkOut(@Req() req: any, @Body() dto: CheckOutDto) {
    return this.attendanceService.checkOut(req.user.sub, dto);
  }

  @Get('today')
  async getToday(@Req() req: any) {
    return this.attendanceService.getTodayAttendance(req.user.sub);
  }

  @Get('calendar')
  async getCalendar(@Req() req: any, @Query('month') month: string) {
    // month format: YYYY-MM
    if (!month || !/^\d{4}-\d{2}$/.test(month)) {
      const now = new Date();
      month = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}`;
    }
    const [year, m] = month.split('-').map(Number);
    return this.calendarService.getCalendar(req.user.sub, year, m);
  }

  @Get('history')
  async getHistory(
    @Req() req: any,
    @Query('page') page?: string,
    @Query('limit') limit?: string,
  ) {
    return this.attendanceService.getHistory(
      req.user.sub,
      page ? parseInt(page) : 1,
      limit ? parseInt(limit) : 20,
    );
  }

  @Get(':date')
  async getByDate(@Req() req: any, @Param('date') date: string) {
    return this.attendanceService.getAttendanceByDate(req.user.sub, date);
  }
}
