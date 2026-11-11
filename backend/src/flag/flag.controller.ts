import {
  Controller, Get, Post, Put, Param, Body, Query, UseGuards, Request,
} from '@nestjs/common';
import { FlagService } from './flag.service';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';
import { RolesGuard, Roles } from '../auth/roles.guard';
import { FlagStatus } from '../entities';

@Controller('flags')
@UseGuards(JwtAuthGuard)
export class FlagController {
  constructor(private readonly flagService: FlagService) {}

  @Post()
  async createFlag(@Body() body: { date: string; reason: string }, @Request() req: any) {
    if (!req.user.employee_id) {
      return { error: 'Only employees can create flags', statusCode: 403 };
    }
    return this.flagService.createFlag(req.user.employee_id, body.date, body.reason);
  }

  @Get()
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  getAll(@Query('status') status: string) {
    return this.flagService.getAllFlags(status || undefined);
  }

  @Get('counts')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  getCounts() {
    return this.flagService.getFlagCounts();
  }

  @Get('my')
  getMyFlags(@Request() req: any) {
    if (!req.user.employee_id) return [];
    return this.flagService.getEmployeeFlags(req.user.employee_id);
  }

  @Put(':id')
  @UseGuards(RolesGuard)
  @Roles('ADMIN')
  updateFlag(
    @Param('id') id: string,
    @Body() body: { status: FlagStatus; resolution_note?: string },
    @Request() req: any,
  ) {
    return this.flagService.updateFlagStatus(+id, body.status, body.resolution_note, req.user.username);
  }
}
