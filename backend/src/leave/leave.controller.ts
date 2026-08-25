import {
  Controller,
  Get,
  Post,
  Patch,
  Body,
  Param,
  Query,
  UseGuards,
  Req,
} from '@nestjs/common';
import { LeaveService } from './leave.service';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';
import { LeaveRequestStatus } from '../entities';

@Controller('leaves')
@UseGuards(JwtAuthGuard)
export class LeaveController {
  constructor(private readonly leaveService: LeaveService) {}

  @Get('types')
  async getLeaveTypes() {
    return this.leaveService.getLeaveTypes();
  }

  @Get('balance')
  async getBalances(@Req() req: any, @Query('year') year?: string) {
    return this.leaveService.getBalances(
      req.user.sub,
      year ? parseInt(year) : undefined,
    );
  }

  @Get()
  async getLeaveRequests(@Req() req: any) {
    return this.leaveService.getLeaveRequests(req.user.sub);
  }

  @Post()
  async applyLeave(
    @Req() req: any,
    @Body()
    body: {
      leave_type_code: string;
      start_date: string;
      end_date: string;
      reason: string;
    },
  ) {
    return this.leaveService.applyLeave(req.user.sub, body);
  }

  @Patch(':id/approve')
  async approveLeave(
    @Req() req: any,
    @Param('id') id: string,
    @Body() body: { comment?: string },
  ) {
    return this.leaveService.updateLeaveStatus(
      id,
      req.user.sub,
      LeaveRequestStatus.APPROVED,
      body.comment,
    );
  }

  @Patch(':id/reject')
  async rejectLeave(
    @Req() req: any,
    @Param('id') id: string,
    @Body() body: { comment?: string },
  ) {
    return this.leaveService.updateLeaveStatus(
      id,
      req.user.sub,
      LeaveRequestStatus.REJECTED,
      body.comment,
    );
  }
}
