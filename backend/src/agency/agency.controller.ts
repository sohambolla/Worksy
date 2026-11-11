import {
  Controller, Get, Post, Put, Delete, Param, Body, Query, UseGuards,
} from '@nestjs/common';
import { AgencyService } from './agency.service';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';
import { RolesGuard, Roles } from '../auth/roles.guard';
import { CreateAgencyDto, UpdateAgencyDto } from './dto/agency.dto';
import { CreateLeavePolicyDto, UpdateLeavePolicyDto } from './dto/leave-policy.dto';

@Controller('agencies')
@UseGuards(JwtAuthGuard, RolesGuard)
export class AgencyController {
  constructor(private readonly agencyService: AgencyService) {}

  @Post()
  @Roles('ADMIN')
  create(@Body() dto: CreateAgencyDto) {
    return this.agencyService.createAgency(dto.name, dto.agency_number);
  }

  @Get()
  findAll() {
    return this.agencyService.getAllAgencies();
  }

  @Get('search')
  search(@Query('q') q: string) {
    return this.agencyService.searchAgencies(q || '');
  }

  @Get(':id')
  findOne(@Param('id') id: string) {
    return this.agencyService.getAgencyById(+id);
  }

  @Put(':id')
  @Roles('ADMIN')
  update(@Param('id') id: string, @Body() dto: UpdateAgencyDto) {
    return this.agencyService.updateAgency(+id, dto);
  }

  @Delete(':id')
  @Roles('ADMIN')
  remove(@Param('id') id: string) {
    return this.agencyService.deleteAgency(+id);
  }

  // ── Leave Policies ──

  @Post('policies')
  @Roles('ADMIN')
  createPolicy(@Body() dto: CreateLeavePolicyDto) {
    return this.agencyService.createLeavePolicy(dto);
  }

  @Get('policies/all')
  getAllPolicies() {
    return this.agencyService.getAllPolicies();
  }

  @Get(':id/policy')
  getPolicy(@Param('id') id: string) {
    return this.agencyService.getActivePolicy(+id);
  }

  @Put('policies/:id')
  @Roles('ADMIN')
  updatePolicy(@Param('id') id: string, @Body() dto: UpdateLeavePolicyDto) {
    return this.agencyService.updateLeavePolicy(+id, dto);
  }
}
