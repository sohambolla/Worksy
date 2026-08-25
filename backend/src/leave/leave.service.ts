import {
  Injectable,
  BadRequestException,
  NotFoundException,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository, DataSource } from 'typeorm';
import {
  LeaveType,
  LeaveBalance,
  LeaveRequest,
  LeaveRequestStatus,
  AttendanceRecord,
  AttendanceStatus,
} from '../entities';

@Injectable()
export class LeaveService {
  constructor(
    @InjectRepository(LeaveType)
    private readonly leaveTypeRepo: Repository<LeaveType>,
    @InjectRepository(LeaveBalance)
    private readonly leaveBalanceRepo: Repository<LeaveBalance>,
    @InjectRepository(LeaveRequest)
    private readonly leaveRequestRepo: Repository<LeaveRequest>,
    @InjectRepository(AttendanceRecord)
    private readonly attendanceRepo: Repository<AttendanceRecord>,
    private readonly dataSource: DataSource,
  ) {}

  /**
   * Get all leave balances for an employee
   */
  async getBalances(employeeId: string, year?: number) {
    const currentYear = year || new Date().getFullYear();

    const balances = await this.leaveBalanceRepo.find({
      where: { employee_id: employeeId, year: currentYear },
      relations: { leave_type: true },
    });

    return {
      success: true,
      year: currentYear,
      balances: balances.map((b) => ({
        id: b.id,
        leave_type: b.leave_type?.code,
        leave_type_name: b.leave_type?.name,
        total: Number(b.total_balance),
        used: Number(b.used),
        pending: Number(b.pending),
        available: Number(b.total_balance) - Number(b.used) - Number(b.pending),
      })),
    };
  }

  /**
   * Apply for leave
   */
  async applyLeave(
    employeeId: string,
    dto: {
      leave_type_code: string;
      start_date: string;
      end_date: string;
      reason: string;
    },
  ) {
    const leaveType = await this.leaveTypeRepo.findOne({
      where: { code: dto.leave_type_code, active: true },
    });
    if (!leaveType) {
      throw new NotFoundException('Leave type not found');
    }

    // Calculate number of days
    const start = new Date(dto.start_date);
    const end = new Date(dto.end_date);
    const days =
      Math.floor((end.getTime() - start.getTime()) / (1000 * 60 * 60 * 24)) + 1;

    if (days <= 0) {
      throw new BadRequestException('Invalid date range');
    }

    // Check leave balance
    const year = start.getFullYear();
    const balance = await this.leaveBalanceRepo.findOne({
      where: {
        employee_id: employeeId,
        leave_type_id: leaveType.id,
        year,
      },
    });

    if (!balance) {
      throw new BadRequestException('No leave balance found for this leave type');
    }

    const available =
      Number(balance.total_balance) -
      Number(balance.used) -
      Number(balance.pending);
    if (available < days && !leaveType.allow_negative_balance) {
      throw new BadRequestException(
        `Insufficient leave balance. Available: ${available}, Requested: ${days}`,
      );
    }

    // Create leave request using transaction
    return this.dataSource.transaction(async (manager) => {
      const request = manager.create(LeaveRequest, {
        employee_id: employeeId,
        leave_type_id: leaveType.id,
        start_date: dto.start_date,
        end_date: dto.end_date,
        days,
        reason: dto.reason,
        status: LeaveRequestStatus.PENDING,
      });
      await manager.save(request);

      // Increment pending count
      balance.pending = Number(balance.pending) + days;
      await manager.save(balance);

      return {
        success: true,
        message: `Leave request submitted. ${days} day(s) pending approval.`,
        request: {
          id: request.id,
          leave_type: leaveType.code,
          start_date: dto.start_date,
          end_date: dto.end_date,
          days,
          status: request.status,
        },
      };
    });
  }

  /**
   * Get leave requests for an employee
   */
  async getLeaveRequests(employeeId: string) {
    const requests = await this.leaveRequestRepo.find({
      where: { employee_id: employeeId },
      relations: { leave_type: true },
      order: { created_at: 'DESC' },
    });

    return {
      success: true,
      data: requests.map((r) => ({
        id: r.id,
        leave_type: r.leave_type?.code,
        leave_type_name: r.leave_type?.name,
        start_date: r.start_date,
        end_date: r.end_date,
        days: Number(r.days),
        reason: r.reason,
        status: r.status,
        created_at: r.created_at,
      })),
    };
  }

  /**
   * Approve/Reject a leave request (for HR/Manager)
   */
  async updateLeaveStatus(
    requestId: string,
    approverId: string,
    status: LeaveRequestStatus,
    comment?: string,
  ) {
    const request = await this.leaveRequestRepo.findOne({
      where: { id: requestId },
      relations: { leave_type: true },
    });

    if (!request) {
      throw new NotFoundException('Leave request not found');
    }

    if (request.status !== LeaveRequestStatus.PENDING) {
      throw new BadRequestException('This request has already been processed');
    }

    return this.dataSource.transaction(async (manager) => {
      request.status = status;
      request.approved_by_id = approverId;
      request.approved_at = new Date();
      request.approval_comment = comment || null;
      await manager.save(request);

      // Update balance
      const year = new Date(request.start_date).getFullYear();
      const balance = await this.leaveBalanceRepo.findOne({
        where: {
          employee_id: request.employee_id,
          leave_type_id: request.leave_type_id,
          year,
        },
      });

      if (balance) {
        balance.pending = Math.max(0, Number(balance.pending) - Number(request.days));
        if (status === LeaveRequestStatus.APPROVED) {
          balance.used = Number(balance.used) + Number(request.days);

          // Update attendance records to reflect leave status
          const start = new Date(request.start_date);
          const end = new Date(request.end_date);
          for (let d = new Date(start); d <= end; d.setDate(d.getDate() + 1)) {
            const dateStr = d.toISOString().split('T')[0];
            let attendanceRecord = await manager.findOne(AttendanceRecord, {
              where: { employee_id: request.employee_id, date: dateStr },
            });

            const leaveStatus =
              request.leave_type?.code === 'COMP_OFF'
                ? AttendanceStatus.COMP_OFF
                : AttendanceStatus.PAID_LEAVE;

            if (attendanceRecord) {
              attendanceRecord.status = leaveStatus;
              await manager.save(attendanceRecord);
            } else {
              attendanceRecord = manager.create(AttendanceRecord, {
                employee_id: request.employee_id,
                date: dateStr,
                status: leaveStatus,
              });
              await manager.save(attendanceRecord);
            }
          }
        }
        await manager.save(balance);
      }

      return {
        success: true,
        message: `Leave request ${status.toLowerCase()}`,
        request: {
          id: request.id,
          status: request.status,
        },
      };
    });
  }

  /**
   * Get all leave types
   */
  async getLeaveTypes() {
    const types = await this.leaveTypeRepo.find({ where: { active: true } });
    return { success: true, data: types };
  }
}
