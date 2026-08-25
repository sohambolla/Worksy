import { Injectable, OnModuleInit, Logger } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import * as bcrypt from 'bcrypt';
import {
  Organization,
  Employee,
  EmployeeRole,
  LeaveType,
  LeaveBalance,
  Announcement,
} from '../entities';

@Injectable()
export class SeedService implements OnModuleInit {
  private readonly logger = new Logger(SeedService.name);

  constructor(
    @InjectRepository(Organization)
    private readonly orgRepo: Repository<Organization>,
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
    @InjectRepository(LeaveType)
    private readonly leaveTypeRepo: Repository<LeaveType>,
    @InjectRepository(LeaveBalance)
    private readonly leaveBalanceRepo: Repository<LeaveBalance>,
    @InjectRepository(Announcement)
    private readonly announcementRepo: Repository<Announcement>,
  ) {}

  async onModuleInit() {
    await this.seed();
  }

  async seed() {
    // Check if already seeded
    const orgCount = await this.orgRepo.count();
    if (orgCount > 0) {
      this.logger.log('Database already seeded, skipping...');
      return;
    }

    this.logger.log('🌱 Seeding database...');

    // 1. Create organization
    const org = this.orgRepo.create({
      name: 'Worksy Technologies',
      timezone: 'Asia/Kolkata',
      required_working_hours: 7,
      half_day_threshold_hours: 4,
      end_of_day_cutoff: '17:10',
      sunday_holiday: true,
      second_saturday_holiday: true,
      fourth_saturday_holiday: true,
    });
    await this.orgRepo.save(org);
    this.logger.log('✅ Organization created');

    // 2. Create leave types
    const paidLeave = this.leaveTypeRepo.create({
      code: 'PAID_LEAVE',
      name: 'Paid Leave',
      description: 'Annual paid leave',
      default_annual_balance: 12,
      requires_approval: true,
    });
    await this.leaveTypeRepo.save(paidLeave);

    const compOff = this.leaveTypeRepo.create({
      code: 'COMP_OFF',
      name: 'Compensatory Off',
      description: 'Compensatory off for working on holidays',
      default_annual_balance: 0,
      requires_approval: true,
    });
    await this.leaveTypeRepo.save(compOff);
    this.logger.log('✅ Leave types created');

    // 3. Create demo employees
    const passwordHash = await bcrypt.hash('worksy123', 10);

    const employees = [
      {
        employee_code: 'EMP-8492',
        first_name: 'Alex',
        last_name: 'Rivera',
        email: 'alex.rivera@worksy.com',
        phone: '+91 9876543210',
        department: 'Field Operations',
        designation: 'Senior Site Technician',
        date_of_birth: '1995-03-15',
        joining_date: '2023-01-10',
        role: EmployeeRole.EMPLOYEE,
      },
      {
        employee_code: 'EMP-1001',
        first_name: 'Soham',
        last_name: 'Patil',
        email: 'soham.patil@worksy.com',
        phone: '+91 9876543211',
        department: 'Engineering',
        designation: 'Software Developer',
        date_of_birth: '1998-08-22',
        joining_date: '2024-06-15',
        role: EmployeeRole.EMPLOYEE,
      },
      {
        employee_code: 'HR-001',
        first_name: 'Priya',
        last_name: 'Sharma',
        email: 'priya.sharma@worksy.com',
        phone: '+91 9876543212',
        department: 'Human Resources',
        designation: 'HR Manager',
        date_of_birth: '1990-12-05',
        joining_date: '2022-03-01',
        role: EmployeeRole.HR,
      },
      {
        employee_code: 'ADMIN-001',
        first_name: 'Admin',
        last_name: 'User',
        email: 'admin@worksy.com',
        phone: '+91 9876543213',
        department: 'Administration',
        designation: 'System Administrator',
        date_of_birth: '1988-06-20',
        joining_date: '2021-01-01',
        role: EmployeeRole.ADMIN,
      },
    ];

    for (const empData of employees) {
      const emp = this.employeeRepo.create({
        ...empData,
        password_hash: passwordHash,
        organization_id: org.id,
      });
      const savedEmp = await this.employeeRepo.save(emp);

      // Create leave balances for current year
      const currentYear = new Date().getFullYear();

      const plBalance = this.leaveBalanceRepo.create({
        employee_id: savedEmp.id,
        leave_type_id: paidLeave.id,
        year: currentYear,
        total_balance: 12,
        used: 0,
        pending: 0,
      });
      await this.leaveBalanceRepo.save(plBalance);

      const coBalance = this.leaveBalanceRepo.create({
        employee_id: savedEmp.id,
        leave_type_id: compOff.id,
        year: currentYear,
        total_balance: 2,
        used: 0,
        pending: 0,
      });
      await this.leaveBalanceRepo.save(coBalance);
    }
    this.logger.log('✅ Employees created with leave balances');

    // 4. Create sample announcements
    const announcements = [
      {
        title: 'Independence Day Holiday',
        content:
          'The office will remain closed on 15th August 2026 on account of Independence Day. Enjoy the holiday!',
        is_important: true,
      },
      {
        title: 'New Attendance Policy Update',
        content:
          'Starting from this month, the required working hours are 7 hours per day. Half-day threshold is 4 hours. End-of-day cutoff for attendance evaluation is 5:10 PM.',
        is_important: true,
      },
      {
        title: 'Team Outing Planned',
        content:
          'A team outing is being planned for the last Saturday of August. More details to follow. Stay tuned!',
        is_important: false,
      },
    ];

    for (const ann of announcements) {
      const announcement = this.announcementRepo.create(ann);
      await this.announcementRepo.save(announcement);
    }
    this.logger.log('✅ Announcements created');

    this.logger.log('🎉 Database seeding complete!');
  }
}
