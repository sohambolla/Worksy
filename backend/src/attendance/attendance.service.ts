import {
  Injectable,
  BadRequestException,
  NotFoundException,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import { IsEnum, IsNumber, IsOptional, IsString } from 'class-validator';
import {
  AttendanceRecord,
  AttendanceStatus,
  AttendanceType,
  AttendanceLocation,
  LocationEventType,
  Employee,
  Organization,
} from '../entities';
import { EventsGateway } from '../events/events.gateway';

export class CheckInDto {
  @IsEnum(AttendanceType)
  attendance_type!: AttendanceType;

  @IsOptional()
  @IsString()
  client_site_name?: string;

  @IsNumber()
  latitude!: number;

  @IsNumber()
  longitude!: number;

  @IsNumber()
  accuracy!: number;

  @IsOptional()
  @IsString()
  device_id?: string;

  @IsOptional()
  @IsString()
  device_model?: string;
}

export class CheckOutDto {
  @IsNumber()
  latitude!: number;

  @IsNumber()
  longitude!: number;

  @IsNumber()
  accuracy!: number;

  @IsOptional()
  @IsString()
  device_id?: string;

  @IsOptional()
  @IsString()
  device_model?: string;
}

@Injectable()
export class AttendanceService {
  constructor(
    @InjectRepository(AttendanceRecord)
    private readonly attendanceRepo: Repository<AttendanceRecord>,
    @InjectRepository(AttendanceLocation)
    private readonly locationRepo: Repository<AttendanceLocation>,
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
    @InjectRepository(Organization)
    private readonly orgRepo: Repository<Organization>,
    private readonly eventsGateway: EventsGateway,
  ) {}

  /**
   * Get organization settings for attendance calculation
   */
  async getOrgSettings(employeeId: string): Promise<Organization> {
    const employee = await this.employeeRepo.findOne({
      where: { id: employeeId },
      relations: { organization: true },
    });
    if (employee?.organization) {
      return employee.organization;
    }
    // Fallback to first org or defaults
    const org = await this.orgRepo.findOne({ where: { active: true } });
    return (
      org ||
      ({
        required_working_hours: 7,
        half_day_threshold_hours: 4,
        end_of_day_cutoff: '17:10',
        timezone: 'Asia/Kolkata',
        sunday_holiday: true,
        second_saturday_holiday: true,
        fourth_saturday_holiday: true,
      } as Organization)
    );
  }

  /**
   * CHECK IN — creates attendance record with server timestamp
   */
  async checkIn(employeeId: string, dto: CheckInDto) {
    // Get today's date in org timezone
    const today = this.getTodayDate();

    // Check for existing attendance record for today
    const existing = await this.attendanceRepo.findOne({
      where: { employee_id: employeeId, date: today },
    });

    if (existing && existing.check_in_at) {
      throw new BadRequestException(
        'You have already checked in today. Please check out first.',
      );
    }

    // Validate client_site_name requirement
    if (
      (dto.attendance_type === AttendanceType.CLIENT_SITE ||
        dto.attendance_type === AttendanceType.FIELD_WORK) &&
      !dto.client_site_name
    ) {
      throw new BadRequestException(
        'Client/Site name is required for Client Site or Field Work attendance.',
      );
    }

    const serverTimestamp = new Date();

    // Create or update attendance record
    let record: AttendanceRecord;
    if (existing) {
      existing.check_in_at = serverTimestamp;
      existing.attendance_type = dto.attendance_type;
      existing.client_site_name = dto.client_site_name || null;
      existing.status = AttendanceStatus.WORKING;
      record = await this.attendanceRepo.save(existing);
    } else {
      record = this.attendanceRepo.create({
        employee_id: employeeId,
        date: today,
        attendance_type: dto.attendance_type,
        check_in_at: serverTimestamp,
        client_site_name: dto.client_site_name || null,
        status: AttendanceStatus.WORKING,
      });
      record = await this.attendanceRepo.save(record);
    }

    // Save check-in location
    const location = this.locationRepo.create({
      attendance_id: record.id,
      employee_id: employeeId,
      event_type: LocationEventType.CHECK_IN,
      latitude: dto.latitude,
      longitude: dto.longitude,
      accuracy: dto.accuracy,
      captured_at: serverTimestamp,
      device_id: dto.device_id,
      device_model: dto.device_model,
    });
    await this.locationRepo.save(location);

    const fullRecord = await this.getAttendanceWithLocations(record.id);
    this.eventsGateway.notifyAttendanceUpdate(employeeId, {
      type: 'CHECK_IN',
      record: fullRecord,
    });

    return {
      success: true,
      message: `Checked in successfully at ${serverTimestamp.toLocaleTimeString('en-IN', { timeZone: 'Asia/Kolkata', hour: '2-digit', minute: '2-digit' })}`,
      record: fullRecord,
    };
  }

  /**
   * CHECK OUT — records checkout and calculates working hours
   */
  async checkOut(employeeId: string, dto: CheckOutDto) {
    const today = this.getTodayDate();

    const record = await this.attendanceRepo.findOne({
      where: { employee_id: employeeId, date: today },
    });

    if (!record || !record.check_in_at) {
      throw new BadRequestException(
        'No check-in found for today. Please check in first.',
      );
    }

    if (record.check_out_at) {
      throw new BadRequestException('You have already checked out today.');
    }

    const serverTimestamp = new Date();
    const org = await this.getOrgSettings(employeeId);

    // Calculate total working minutes
    const checkInTime = new Date(record.check_in_at).getTime();
    const checkOutTime = serverTimestamp.getTime();
    const totalMinutes = Math.floor((checkOutTime - checkInTime) / (1000 * 60));

    // Determine attendance status based on working hours
    const status = this.calculateAttendanceStatus(totalMinutes, org);

    // Update record
    record.check_out_at = serverTimestamp;
    record.total_minutes = totalMinutes;
    record.status = status;
    await this.attendanceRepo.save(record);

    // Save check-out location
    const location = this.locationRepo.create({
      attendance_id: record.id,
      employee_id: employeeId,
      event_type: LocationEventType.CHECK_OUT,
      latitude: dto.latitude,
      longitude: dto.longitude,
      accuracy: dto.accuracy,
      captured_at: serverTimestamp,
      device_id: dto.device_id,
      device_model: dto.device_model,
    });
    await this.locationRepo.save(location);

    const hours = Math.floor(totalMinutes / 60);
    const mins = totalMinutes % 60;

    const fullRecord = await this.getAttendanceWithLocations(record.id);
    this.eventsGateway.notifyAttendanceUpdate(employeeId, {
      type: 'CHECK_OUT',
      record: fullRecord,
    });

    return {
      success: true,
      message: `Checked out. Working duration: ${hours}h ${mins}m. Status: ${status}`,
      record: fullRecord,
    };
  }

  /**
   * Calculate attendance status based on total minutes worked
   */
  calculateAttendanceStatus(
    totalMinutes: number,
    org: Organization,
  ): AttendanceStatus {
    const requiredMinutes = Number(org.required_working_hours) * 60;
    const halfDayMinutes = Number(org.half_day_threshold_hours) * 60;

    if (totalMinutes >= requiredMinutes) {
      return AttendanceStatus.PRESENT;
    } else if (totalMinutes >= halfDayMinutes) {
      return AttendanceStatus.HALF_DAY;
    } else {
      return AttendanceStatus.HALF_DAY; // Even below threshold, mark as half day if checked in & out
    }
  }

  /**
   * Get today's attendance for an employee
   */
  async getTodayAttendance(employeeId: string) {
    const today = this.getTodayDate();
    const record = await this.attendanceRepo.findOne({
      where: { employee_id: employeeId, date: today },
      relations: { locations: true },
    });

    if (!record) {
      return { success: true, record: null, status: 'NOT_CHECKED_IN' };
    }

    // If currently working, calculate live duration
    if (record.check_in_at && !record.check_out_at) {
      const now = new Date();
      const checkInTime = new Date(record.check_in_at).getTime();
      const liveMinutes = Math.floor((now.getTime() - checkInTime) / (1000 * 60));
      return {
        success: true,
        record,
        status: 'WORKING',
        live_minutes: liveMinutes,
      };
    }

    return { success: true, record, status: record.status };
  }

  /**
   * Get attendance record for a specific date
   */
  async getAttendanceByDate(employeeId: string, date: string) {
    const record = await this.attendanceRepo.findOne({
      where: { employee_id: employeeId, date },
      relations: { locations: true },
    });

    if (!record) {
      throw new NotFoundException(`No attendance record found for ${date}`);
    }

    return { success: true, record };
  }

  /**
   * Get attendance history with pagination
   */
  async getHistory(employeeId: string, page = 1, limit = 20) {
    const [records, total] = await this.attendanceRepo.findAndCount({
      where: { employee_id: employeeId },
      relations: { locations: true },
      order: { date: 'DESC' },
      skip: (page - 1) * limit,
      take: limit,
    });

    return {
      success: true,
      data: records,
      total,
      page,
      pages: Math.ceil(total / limit),
    };
  }

  /**
   * Helper: Get today's date as YYYY-MM-DD string in IST
   */
  private getTodayDate(): string {
    const now = new Date();
    // Convert to IST (UTC+5:30)
    const istOffset = 5.5 * 60 * 60 * 1000;
    const istDate = new Date(now.getTime() + istOffset);
    return istDate.toISOString().split('T')[0];
  }

  /**
   * Helper: Get attendance record with locations
   */
  private async getAttendanceWithLocations(id: string) {
    return this.attendanceRepo.findOne({
      where: { id },
      relations: { locations: true },
    });
  }

  /**
   * End-of-day evaluation: Mark employees with missing attendance
   * Called by scheduler at 5:10 PM IST
   */
  async evaluateEndOfDay() {
    const today = this.getTodayDate();

    // Get all active employees
    const employees = await this.employeeRepo.find({ where: { active: true } });
    const org = await this.orgRepo.findOne({ where: { active: true } });
    if (!org) return;

    for (const employee of employees) {
      const record = await this.attendanceRepo.findOne({
        where: { employee_id: employee.id, date: today },
      });

      if (!record) {
        // Mark as ABSENT
        const absentRecord = this.attendanceRepo.create({
          employee_id: employee.id,
          date: today,
          status: AttendanceStatus.ABSENT,
        });
        await this.attendanceRepo.save(absentRecord);
      } else if (record.check_in_at && !record.check_out_at) {
        // Check-in exists but no check-out
        record.status = AttendanceStatus.MISSING_CHECKOUT;
        await this.attendanceRepo.save(record);
      }
    }
  }
}
