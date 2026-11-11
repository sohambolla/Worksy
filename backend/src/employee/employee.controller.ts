import {
  BadRequestException, Controller, Get, Post, Put, Delete, Param, Body, Query, UseGuards,
  Header, UploadedFile, UseInterceptors,
} from '@nestjs/common';
import { FileInterceptor } from '@nestjs/platform-express';
import { EmployeeService } from './employee.service';
import { JwtAuthGuard } from '../auth/jwt-auth.guard';
import { RolesGuard, Roles } from '../auth/roles.guard';
import { CreateEmployeeDto, UpdateEmployeeDto } from './dto/employee.dto';

@Controller('employees')
@UseGuards(JwtAuthGuard, RolesGuard)
export class EmployeeController {
  constructor(private readonly employeeService: EmployeeService) {}

  @Post()
  @Roles('ADMIN')
  create(@Body() dto: CreateEmployeeDto) {
    return this.employeeService.createEmployee(dto);
  }

  @Post('import')
  @Roles('ADMIN')
  @UseInterceptors(FileInterceptor('file', { limits: { fileSize: 5 * 1024 * 1024 } }))
  importFromExcel(@UploadedFile() file?: { originalname: string; buffer: Buffer }) {
    if (!file) throw new BadRequestException('Choose an Excel workbook to import.');
    if (!file.originalname.toLowerCase().endsWith('.xlsx')) {
      throw new BadRequestException('Please upload an .xlsx Excel workbook.');
    }
    return this.employeeService.importEmployeesFromExcel(file.buffer);
  }

  @Get('import-template')
  @Roles('ADMIN')
  @Header('Content-Type', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet')
  @Header('Content-Disposition', 'attachment; filename="worksy-employee-import-template.xlsx"')
  importTemplate() {
    return this.employeeService.createEmployeeImportTemplate();
  }

  @Get()
  @Roles('ADMIN')
  findAll() {
    return this.employeeService.getAllEmployees();
  }

  @Get('search')
  @Roles('ADMIN')
  search(@Query('q') q: string) {
    return this.employeeService.searchEmployees(q || '');
  }

  @Get('agency/:agencyId')
  @Roles('ADMIN')
  byAgency(@Param('agencyId') agencyId: string) {
    return this.employeeService.getEmployeesByAgency(+agencyId);
  }

  @Get(':id')
  findOne(@Param('id') id: string) {
    return this.employeeService.getEmployeeById(+id);
  }

  @Put(':id')
  @Roles('ADMIN')
  update(@Param('id') id: string, @Body() dto: UpdateEmployeeDto) {
    return this.employeeService.updateEmployee(+id, dto as any);
  }

  @Delete(':id')
  @Roles('ADMIN')
  deactivate(@Param('id') id: string) {
    return this.employeeService.deactivateEmployee(+id);
  }
}
