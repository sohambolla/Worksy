import { Injectable, UnauthorizedException, BadRequestException } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository, DataSource } from 'typeorm';
import * as bcrypt from 'bcrypt';
import { Employee, Organization, LeaveType, LeaveBalance, EmployeeRole } from '../entities';
import { RegisterDto } from './dto/auth.dto';

@Injectable()
export class AuthService {
  constructor(
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
    private readonly jwtService: JwtService,
    private readonly dataSource: DataSource,
  ) {}

  async register(dto: RegisterDto) {
    const existing = await this.employeeRepo.findOne({
      where: [{ employee_code: dto.employee_code }, { email: dto.email }],
    });

    if (existing) {
      throw new BadRequestException('An employee with this code or email already exists.');
    }

    const org = await this.dataSource.getRepository(Organization).findOne({ where: { active: true } });
    const passwordHash = await bcrypt.hash(dto.password, 10);

    return this.dataSource.transaction(async (manager) => {
      const emp = manager.create(Employee, {
        employee_code: dto.employee_code,
        first_name: dto.name,
        last_name: dto.surname || '',
        email: dto.email,
        phone: dto.phone,
        password_hash: passwordHash,
        department: dto.department || 'Operations',
        designation: dto.designation || 'Site Engineer',
        role: EmployeeRole.EMPLOYEE,
        organization_id: org?.id,
      });

      const savedEmp = await manager.save(emp);

      // Initialize leave balances
      const leaveTypes = await manager.find(LeaveType, { where: { active: true } });
      const currentYear = new Date().getFullYear();

      for (const lt of leaveTypes) {
        const bal = manager.create(LeaveBalance, {
          employee_id: savedEmp.id,
          leave_type_id: lt.id,
          year: currentYear,
          total_balance: lt.code === 'PAID_LEAVE' ? 12 : lt.code === 'COMP_OFF' ? 2 : 0,
          used: 0,
          pending: 0,
        });
        await manager.save(bal);
      }

      const payload = {
        sub: savedEmp.id,
        employee_code: savedEmp.employee_code,
        role: savedEmp.role,
      };

      const accessToken = this.jwtService.sign(payload);
      const refreshToken = this.jwtService.sign(payload, { expiresIn: '7d' as any });

      return {
        success: true,
        message: 'Account created successfully',
        access_token: accessToken,
        refresh_token: refreshToken,
        user: {
          id: savedEmp.id,
          employee_code: savedEmp.employee_code,
          name: savedEmp.last_name ? `${savedEmp.first_name} ${savedEmp.last_name}` : savedEmp.first_name,
          email: savedEmp.email,
          department: savedEmp.department,
          designation: savedEmp.designation,
          role: savedEmp.role,
          organization: org ? { id: org.id, name: org.name, timezone: org.timezone } : null,
        },
      };
    });
  }

  async login(employeeCode: string, password: string) {
    const cleanId = employeeCode.trim();
    const employee = await this.employeeRepo.findOne({
      where: [
        { employee_code: cleanId, active: true },
        { email: cleanId.toLowerCase(), active: true },
      ],
      relations: { organization: true },
    });

    if (!employee) {
      throw new UnauthorizedException('Invalid Employee ID / Email or Password');
    }

    const isPasswordValid = await bcrypt.compare(password, employee.password_hash);
    if (!isPasswordValid) {
      throw new UnauthorizedException('Invalid employee code or password');
    }

    const payload = {
      sub: employee.id,
      employee_code: employee.employee_code,
      role: employee.role,
    };

    const accessToken = this.jwtService.sign(payload);
    const refreshToken = this.jwtService.sign(payload, { expiresIn: '7d' as any });

    return {
      success: true,
      message: 'Login successful',
      access_token: accessToken,
      refresh_token: refreshToken,
      user: {
        id: employee.id,
        employee_code: employee.employee_code,
        name: `${employee.first_name} ${employee.last_name}`,
        email: employee.email,
        department: employee.department,
        designation: employee.designation,
        role: employee.role,
        profile_photo_url: employee.profile_photo_url,
        organization: employee.organization
          ? {
              id: employee.organization.id,
              name: employee.organization.name,
              timezone: employee.organization.timezone,
            }
          : null,
      },
    };
  }

  async refreshToken(token: string) {
    try {
      const decoded = this.jwtService.verify(token);
      const employee = await this.employeeRepo.findOne({
        where: { id: decoded.sub, active: true },
      });

      if (!employee) {
        throw new UnauthorizedException('Invalid refresh token');
      }

      const payload = {
        sub: employee.id,
        employee_code: employee.employee_code,
        role: employee.role,
      };

      return {
        success: true,
        access_token: this.jwtService.sign(payload),
        refresh_token: this.jwtService.sign(payload, { expiresIn: '7d' as any }),
      };
    } catch {
      throw new UnauthorizedException('Invalid or expired refresh token');
    }
  }

  async getProfile(employeeId: string) {
    const employee = await this.employeeRepo.findOne({
      where: { id: employeeId, active: true },
      relations: { organization: true },
    });

    if (!employee) {
      throw new UnauthorizedException('Employee not found');
    }

    return {
      id: employee.id,
      employee_code: employee.employee_code,
      name: `${employee.first_name} ${employee.last_name}`,
      first_name: employee.first_name,
      last_name: employee.last_name,
      email: employee.email,
      phone: employee.phone,
      department: employee.department,
      designation: employee.designation,
      date_of_birth: employee.date_of_birth,
      joining_date: employee.joining_date,
      role: employee.role,
      profile_photo_url: employee.profile_photo_url,
      organization: employee.organization
        ? {
            id: employee.organization.id,
            name: employee.organization.name,
            timezone: employee.organization.timezone,
            required_working_hours: employee.organization.required_working_hours,
            half_day_threshold_hours: employee.organization.half_day_threshold_hours,
            end_of_day_cutoff: employee.organization.end_of_day_cutoff,
          }
        : null,
    };
  }
}
