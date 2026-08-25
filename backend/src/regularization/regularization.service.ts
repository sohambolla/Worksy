import {
  Injectable,
  BadRequestException,
  NotFoundException,
} from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository, DataSource } from 'typeorm';
import {
  RegularizationRequest,
  RegularizationType,
  RegularizationRequestStatus,
  AttendanceRecord,
  AttendanceStatus,
  LeaveBalance,
  LeaveType,
} from '../entities';

@Injectable()
export class RegularizationService {
  constructor(
    @InjectRepository(RegularizationRequest)
    private readonly regRepo: Repository<RegularizationRequest>,
    @InjectRepository(AttendanceRecord)
    private readonly attendanceRepo: Repository<AttendanceRecord>,
    @InjectRepository(LeaveBalance)
    private readonly leaveBalanceRepo: Repository<LeaveBalance>,
    @InjectRepository(LeaveType)
    private readonly leaveTypeRepo: Repository<LeaveType>,
    private readonly dataSource: DataSource,
  ) {}

  /**
   * Submit a regularization request
   */
  async submitRequest(
    employeeId: string,
    dto: {
      date: string;
      type: RegularizationType;
      reason: string;
      expected_check_in?: string;
      expected_check_out?: string;
      leave_type_code?: string;
    },
  ) {
    // Check if already has a pending request for this date
    const existing = await this.regRepo.findOne({
      where: {
        employee_id: employeeId,
        date: dto.date,
        status: RegularizationRequestStatus.PENDING,
      },
    });
    if (existing) {
      throw new BadRequestException(
        'A pending regularization request already exists for this date',
      );
    }

    let leaveTypeId: string | undefined;
    if (
      dto.type === RegularizationType.LEAVE_REGULARIZATION ||
      dto.type === RegularizationType.COMP_OFF_REGULARIZATION
    ) {
      const code =
        dto.type === RegularizationType.COMP_OFF_REGULARIZATION
          ? 'COMP_OFF'
          : dto.leave_type_code || 'PAID_LEAVE';
      const leaveType = await this.leaveTypeRepo.findOne({
        where: { code, active: true },
      });
      if (!leaveType) {
        throw new NotFoundException('Leave type not found');
      }
      leaveTypeId = leaveType.id;

      // Check balance
      const year = new Date(dto.date).getFullYear();
      const balance = await this.leaveBalanceRepo.findOne({
        where: { employee_id: employeeId, leave_type_id: leaveType.id, year },
      });
      if (balance) {
        const available =
          Number(balance.total_balance) -
          Number(balance.used) -
          Number(balance.pending);
        if (available < 1 && !leaveType.allow_negative_balance) {
          throw new BadRequestException(
            `Insufficient ${leaveType.name} balance. Available: ${available}`,
          );
        }
      }
    }

    const request = this.regRepo.create({
      employee_id: employeeId,
      date: dto.date,
      type: dto.type,
      reason: dto.reason,
      expected_check_in: dto.expected_check_in
        ? new Date(dto.expected_check_in)
        : undefined,
      expected_check_out: dto.expected_check_out
        ? new Date(dto.expected_check_out)
        : undefined,
      leave_type_id: leaveTypeId,
      status: RegularizationRequestStatus.PENDING,
    });
    await this.regRepo.save(request);

    return {
      success: true,
      message: 'Regularization request submitted successfully',
      request: {
        id: request.id,
        date: request.date,
        type: request.type,
        status: request.status,
      },
    };
  }

  /**
   * Get regularization requests for an employee
   */
  async getRequests(employeeId: string) {
    const requests = await this.regRepo.find({
      where: { employee_id: employeeId },
      order: { created_at: 'DESC' },
    });
    return { success: true, data: requests };
  }

  /**
   * Approve/Reject a regularization request (for HR/Manager)
   */
  async updateStatus(
    requestId: string,
    approverId: string,
    status: RegularizationRequestStatus,
    comment?: string,
  ) {
    const request = await this.regRepo.findOne({ where: { id: requestId } });
    if (!request) {
      throw new NotFoundException('Regularization request not found');
    }

    if (request.status !== RegularizationRequestStatus.PENDING) {
      throw new BadRequestException('This request has already been processed');
    }

    return this.dataSource.transaction(async (manager) => {
      request.status = status;
      request.approved_by_id = approverId;
      request.approved_at = new Date();
      request.approval_comment = comment || null;
      await manager.save(request);

      if (status === RegularizationRequestStatus.APPROVED) {
        // Update attendance based on regularization type
        if (
          request.type === RegularizationType.ATTENDANCE_CORRECTION &&
          request.expected_check_out
        ) {
          // Correct attendance with expected times
          const record = await manager.findOne(AttendanceRecord, {
            where: { employee_id: request.employee_id, date: request.date },
          });
          if (record && request.expected_check_out) {
            record.check_out_at = request.expected_check_out;
            if (record.check_in_at) {
              const totalMinutes = Math.floor(
                (request.expected_check_out.getTime() -
                  new Date(record.check_in_at).getTime()) /
                  (1000 * 60),
              );
              record.total_minutes = totalMinutes;
              record.status =
                totalMinutes >= 420
                  ? AttendanceStatus.PRESENT
                  : totalMinutes >= 240
                    ? AttendanceStatus.HALF_DAY
                    : AttendanceStatus.HALF_DAY;
            }
            await manager.save(record);
          }
        } else if (
          request.type === RegularizationType.LEAVE_REGULARIZATION ||
          request.type === RegularizationType.COMP_OFF_REGULARIZATION
        ) {
          // Update attendance to leave status
          const leaveStatus =
            request.type === RegularizationType.COMP_OFF_REGULARIZATION
              ? AttendanceStatus.COMP_OFF
              : AttendanceStatus.PAID_LEAVE;

          let record = await manager.findOne(AttendanceRecord, {
            where: { employee_id: request.employee_id, date: request.date },
          });

          if (record) {
            record.status = leaveStatus;
            await manager.save(record);
          } else {
            record = manager.create(AttendanceRecord, {
              employee_id: request.employee_id,
              date: request.date,
              status: leaveStatus,
            });
            await manager.save(record);
          }

          // Deduct from leave balance
          if (request.leave_type_id) {
            const year = new Date(request.date).getFullYear();
            const balance = await manager.findOne(LeaveBalance, {
              where: {
                employee_id: request.employee_id,
                leave_type_id: request.leave_type_id,
                year,
              },
            });
            if (balance) {
              balance.used = Number(balance.used) + 1;
              await manager.save(balance);
            }
          }
        }
      }

      return {
        success: true,
        message: `Regularization request ${status.toLowerCase()}`,
      };
    });
  }
}
