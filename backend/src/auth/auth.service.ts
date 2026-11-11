import { Injectable, UnauthorizedException, BadRequestException } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import * as bcrypt from 'bcrypt';
import { Employee, User, UserRole } from '../entities';

@Injectable()
export class AuthService {
  constructor(
    @InjectRepository(User)
    private readonly userRepo: Repository<User>,
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
    private readonly jwtService: JwtService,
  ) {}

  async login(username: string, password: string) {
    const user = await this.userRepo.findOne({
      where: { username: username.toLowerCase(), active: true },
    });

    if (!user) {
      throw new UnauthorizedException('Invalid username or password');
    }

    const isValid = await bcrypt.compare(password, user.password_hash);
    if (!isValid) {
      throw new UnauthorizedException('Invalid username or password');
    }

    const employee = await this.getEmployeeProfile(user.employee_id);

    const payload = {
      sub: user.id,
      username: user.username,
      role: user.role,
      employee_id: user.employee_id,
    };

    return {
      success: true,
      access_token: this.jwtService.sign(payload),
      must_change_password: user.must_change_password,
      user: {
        id: user.id,
        username: user.username,
        role: user.role,
        employee_id: user.employee_id,
        employee: employee || undefined,
      },
    };
  }

  async changePassword(userId: number, currentPassword: string, newPassword: string) {
    const user = await this.userRepo.findOne({ where: { id: userId } });

    if (!user) {
      throw new BadRequestException('User not found');
    }

    const isValid = await bcrypt.compare(currentPassword, user.password_hash);
    if (!isValid) {
      throw new BadRequestException('Current password is incorrect');
    }

    user.password_hash = await bcrypt.hash(newPassword, 10);
    user.must_change_password = false;
    await this.userRepo.save(user);

    return { success: true, message: 'Password changed successfully' };
  }

  async getProfile(userId: number) {
    const user = await this.userRepo.findOne({ where: { id: userId } });

    if (!user) {
      throw new UnauthorizedException('User not found');
    }

    const employee = await this.getEmployeeProfile(user.employee_id);

    return {
      id: user.id,
      username: user.username,
      role: user.role,
      employee_id: user.employee_id,
      must_change_password: user.must_change_password,
      employee: employee || undefined,
    };
  }

  private async getEmployeeProfile(employeeId: number | null) {
    if (!employeeId) return null;
    return this.employeeRepo.findOne({
      where: { id: employeeId },
      relations: { agency: true },
    });
  }
}
