import { Injectable, BadRequestException, NotFoundException } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import { Agency, AgencyLeavePolicy, Employee } from '../entities';

@Injectable()
export class AgencyService {
  constructor(
    @InjectRepository(Agency)
    private readonly agencyRepo: Repository<Agency>,
    @InjectRepository(AgencyLeavePolicy)
    private readonly policyRepo: Repository<AgencyLeavePolicy>,
    @InjectRepository(Employee)
    private readonly employeeRepo: Repository<Employee>,
  ) {}

  // ── Agency CRUD ──

  async createAgency(name: string, agencyNumber?: string) {
    const existing = await this.agencyRepo.findOne({ where: { name } });
    if (existing) {
      throw new BadRequestException(`Agency "${name}" already exists`);
    }
    const agency = this.agencyRepo.create({ name, agency_number: agencyNumber?.trim() || null });
    return this.agencyRepo.save(agency);
  }

  async getAllAgencies() {
    return this.agencyRepo.find({
      where: { active: true },
      relations: { leave_policies: true },
      order: { name: 'ASC' },
    });
  }

  async getAgencyById(id: number) {
    const agency = await this.agencyRepo.findOne({
      where: { id },
      relations: { leave_policies: true, employees: true },
    });
    if (!agency) throw new NotFoundException('Agency not found');
    return agency;
  }

  async updateAgency(id: number, data: Partial<Agency>) {
    const agency = await this.agencyRepo.findOne({ where: { id } });
    if (!agency) throw new NotFoundException('Agency not found');
    Object.assign(agency, data);
    return this.agencyRepo.save(agency);
  }

  async deleteAgency(id: number) {
    const agency = await this.agencyRepo.findOne({ where: { id, active: true } });
    if (!agency) throw new NotFoundException('Agency not found');

    const assignedEmployees = await this.employeeRepo.count({
      where: { agency_id: id, active: true },
    });
    if (assignedEmployees > 0) {
      throw new BadRequestException(
        `Cannot delete this agency while ${assignedEmployees} active employee${assignedEmployees === 1 ? ' is' : 's are'} assigned. Reassign or deactivate them first.`,
      );
    }

    // Keep agency, policy, attendance, and leave history for audit/reporting.
    agency.active = false;
    await this.agencyRepo.save(agency);
    return { message: 'Agency removed from active agencies', id: agency.id };
  }

  async searchAgencies(query: string) {
    return this.agencyRepo
      .createQueryBuilder('a')
      .where('a.active = :active', { active: true })
      .andWhere('LOWER(a.name) LIKE :q', { q: `%${query.toLowerCase()}%` })
      .orderBy('a.name', 'ASC')
      .getMany();
  }

  // ── Leave Policy CRUD ──

  async createLeavePolicy(data: {
    agency_id: number;
    leaves_per_month: number;
    paid_leave_deduction_days?: number;
    allow_negative_balance?: boolean;
    leave_year_start_month?: number;
    leave_year_end_month?: number;
    carry_forward?: boolean;
    max_carry_forward?: number;
  }) {
    const agency = await this.agencyRepo.findOne({ where: { id: data.agency_id } });
    if (!agency) throw new NotFoundException('Agency not found');

    // Deactivate existing active policies for this agency
    await this.policyRepo.update(
      { agency_id: data.agency_id, active: true },
      { active: false },
    );

    const policy = this.policyRepo.create({
      agency_id: data.agency_id,
      leaves_per_month: data.leaves_per_month,
      paid_leave_deduction_days: 1,
      allow_negative_balance: false,
      leave_year_start_month: data.leave_year_start_month ?? 1,
      leave_year_end_month: data.leave_year_end_month ?? 12,
      carry_forward: data.carry_forward ?? false,
      max_carry_forward: data.max_carry_forward ?? 0,
    });
    return this.policyRepo.save(policy);
  }

  async getActivePolicy(agencyId: number): Promise<AgencyLeavePolicy | null> {
    const policy = await this.policyRepo.findOne({
      where: { agency_id: agencyId, active: true },
    });
    return policy ? this.withFixedLeaveRules(policy) : null;
  }

  async updateLeavePolicy(id: number, data: Partial<AgencyLeavePolicy>) {
    const policy = await this.policyRepo.findOne({ where: { id } });
    if (!policy) throw new NotFoundException('Leave policy not found');
    Object.assign(policy, data);
    policy.paid_leave_deduction_days = 1;
    policy.allow_negative_balance = false;
    return this.policyRepo.save(policy);
  }

  async getAllPolicies() {
    const policies = await this.policyRepo.find({
      relations: { agency: true },
      order: { created_at: 'DESC', id: 'DESC' },
    });
    return policies.map((policy) => this.withFixedLeaveRules(policy));
  }

  private withFixedLeaveRules(policy: AgencyLeavePolicy): AgencyLeavePolicy {
    policy.paid_leave_deduction_days = 1;
    policy.allow_negative_balance = false;
    return policy;
  }
}
