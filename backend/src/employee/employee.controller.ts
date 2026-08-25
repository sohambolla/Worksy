import { Controller, Get, Query, UseGuards, Req } from '@nestjs/common';
import { EmployeeService } from './employee.service';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';

@Controller()
export class EmployeeController {
  constructor(private readonly employeeService: EmployeeService) {}

  @Get('employees')
  @UseGuards(JwtAuthGuard)
  async getAllEmployees() {
    return this.employeeService.getAllEmployees();
  }

  @Get('birthdays')
  @UseGuards(JwtAuthGuard)
  async getBirthdays() {
    return this.employeeService.getBirthdays();
  }

  @Get('announcements')
  @UseGuards(JwtAuthGuard)
  async getAnnouncements() {
    return this.employeeService.getAnnouncements();
  }

  @Get('sites')
  @UseGuards(JwtAuthGuard)
  async getSites() {
    return this.employeeService.getSites();
  }

  @Get('holidays')
  @UseGuards(JwtAuthGuard)
  async getHolidays(@Query('month') month?: string) {
    return this.employeeService.getHolidays(month);
  }
}
