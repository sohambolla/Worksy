import { Injectable } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import { Employee, Announcement, ClientSite, Holiday } from '../entities';

@Injectable()
export class EmployeeService {
  constructor(
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
    @InjectRepository(Announcement)
    private readonly announcementRepo: Repository<Announcement>,
    @InjectRepository(ClientSite)
    private readonly siteRepo: Repository<ClientSite>,
    @InjectRepository(Holiday)
    private readonly holidayRepo: Repository<Holiday>,
  ) {}

  async getAllEmployees() {
    const employees = await this.employeeRepo.find({
      where: { active: true },
      select: {
        id: true,
        employee_code: true,
        first_name: true,
        last_name: true,
        email: true,
        phone: true,
        department: true,
        designation: true,
        date_of_birth: true,
        joining_date: true,
        role: true,
        profile_photo_url: true,
      },
    });
    return { success: true, data: employees };
  }

  async getBirthdays() {
    const employees = await this.employeeRepo.find({
      where: { active: true },
      select: {
        id: true,
        first_name: true,
        last_name: true,
        department: true,
        date_of_birth: true,
        profile_photo_url: true,
      },
    });

    const today = new Date();
    const currentMonth = today.getMonth() + 1;
    const currentDay = today.getDate();

    const todayBirthdays: any[] = [];
    const upcomingBirthdays: any[] = [];

    employees.forEach((emp) => {
      if (!emp.date_of_birth) return;
      const dob = new Date(emp.date_of_birth);
      const dobMonth = dob.getMonth() + 1;
      const dobDay = dob.getDate();

      const item = {
        id: emp.id,
        name: `${emp.first_name} ${emp.last_name}`,
        department: emp.department,
        profile_photo_url: emp.profile_photo_url,
        date_of_birth: emp.date_of_birth,
        birthdayFormatted: dob.toLocaleDateString('en-US', { month: 'short', day: 'numeric' }),
      };

      if (dobMonth === currentMonth && dobDay === currentDay) {
        todayBirthdays.push(item);
      } else if (
        (dobMonth === currentMonth && dobDay > currentDay) ||
        dobMonth === (currentMonth % 12) + 1
      ) {
        upcomingBirthdays.push(item);
      }
    });

    return {
      success: true,
      today: todayBirthdays,
      upcoming: upcomingBirthdays,
    };
  }

  async getAnnouncements() {
    const announcements = await this.announcementRepo.find({
      where: { active: true },
      order: { created_at: 'DESC' },
    });
    return { success: true, data: announcements };
  }

  async getSites() {
    const sites = await this.siteRepo.find({
      where: { active: true },
    });
    return { success: true, data: sites };
  }

  async getHolidays(month?: string) {
    const holidays = await this.holidayRepo.find({
      where: { active: true },
      order: { date: 'ASC' },
    });
    return { success: true, data: holidays };
  }
}
