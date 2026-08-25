import {
  Controller,
  Get,
  Post,
  Patch,
  Body,
  Param,
  UseGuards,
  Req,
} from '@nestjs/common';
import { RegularizationService } from './regularization.service';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';
import {
  RegularizationType,
  RegularizationRequestStatus,
} from '../entities';

@Controller('regularization')
@UseGuards(JwtAuthGuard)
export class RegularizationController {
  constructor(
    private readonly regularizationService: RegularizationService,
  ) {}

  @Post()
  async submit(
    @Req() req: any,
    @Body()
    body: {
      date: string;
      type: RegularizationType;
      reason: string;
      expected_check_in?: string;
      expected_check_out?: string;
      leave_type_code?: string;
    },
  ) {
    return this.regularizationService.submitRequest(req.user.sub, body);
  }

  @Get()
  async getRequests(@Req() req: any) {
    return this.regularizationService.getRequests(req.user.sub);
  }

  @Patch(':id/approve')
  async approve(
    @Req() req: any,
    @Param('id') id: string,
    @Body() body: { comment?: string },
  ) {
    return this.regularizationService.updateStatus(
      id,
      req.user.sub,
      RegularizationRequestStatus.APPROVED,
      body.comment,
    );
  }

  @Patch(':id/reject')
  async reject(
    @Req() req: any,
    @Param('id') id: string,
    @Body() body: { comment?: string },
  ) {
    return this.regularizationService.updateStatus(
      id,
      req.user.sub,
      RegularizationRequestStatus.REJECTED,
      body.comment,
    );
  }
}
