import { Injectable, NotFoundException, BadRequestException } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import { AttendanceFlag, FlagStatus } from '../entities';

@Injectable()
export class FlagService {
  constructor(
    @InjectRepository(AttendanceFlag)
    private readonly flagRepo: Repository<AttendanceFlag>,
  ) {}

  async createFlag(employeeId: number, date: string, reason: string) {
    // Check for existing unresolved flag on same date
    const existing = await this.flagRepo.findOne({
      where: {
        employee_id: employeeId,
        date,
      },
    });

    if (existing && existing.status !== FlagStatus.RESOLVED) {
      throw new BadRequestException('You already have an active flag for this date');
    }

    const flag = this.flagRepo.create({
      employee_id: employeeId,
      date,
      reason,
      status: FlagStatus.OPEN,
    });
    return this.flagRepo.save(flag);
  }

  async getAllFlags(status?: string) {
    const query = this.flagRepo
      .createQueryBuilder('f')
      .leftJoinAndSelect('f.employee', 'e')
      .leftJoinAndSelect('e.agency', 'a')
      .orderBy('f.created_at', 'DESC');

    if (status) {
      query.where('f.status = :status', { status });
    }

    return query.getMany();
  }

  async getEmployeeFlags(employeeId: number) {
    return this.flagRepo.find({
      where: { employee_id: employeeId },
      order: { created_at: 'DESC' },
    });
  }

  async updateFlagStatus(
    flagId: number,
    status: FlagStatus,
    resolutionNote?: string,
    resolvedBy?: string,
  ) {
    const flag = await this.flagRepo.findOne({ where: { id: flagId } });
    if (!flag) throw new NotFoundException('Flag not found');

    flag.status = status;
    if (resolutionNote) flag.resolution_note = resolutionNote;
    if (resolvedBy) flag.resolved_by = resolvedBy;
    if (status === FlagStatus.RESOLVED) {
      flag.resolved_at = new Date();
    }

    return this.flagRepo.save(flag);
  }

  async getFlagCounts() {
    const open = await this.flagRepo.count({ where: { status: FlagStatus.OPEN } });
    const underReview = await this.flagRepo.count({ where: { status: FlagStatus.UNDER_REVIEW } });
    const resolved = await this.flagRepo.count({ where: { status: FlagStatus.RESOLVED } });
    return { open, under_review: underReview, resolved, total: open + underReview + resolved };
  }
}
