import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  UpdateDateColumn,
  ManyToOne,
  JoinColumn,
} from 'typeorm';
import { Agency } from './agency.entity';

@Entity('agency_leave_policies')
export class AgencyLeavePolicy {
  @PrimaryGeneratedColumn()
  id!: number;

  @Column()
  agency_id!: number;

  @ManyToOne(() => Agency, (a) => a.leave_policies)
  @JoinColumn({ name: 'agency_id' })
  agency!: Agency;

  @Column({ type: 'float' })
  leaves_per_month!: number;

  // Leave days charged for one full paid-leave attendance day.
  @Column({ type: 'float', default: 1 })
  paid_leave_deduction_days!: number;

  // Negative balances are blocked unless the agency explicitly allows them.
  @Column({ default: false })
  allow_negative_balance!: boolean;

  // Month number (1-12) when the leave year starts
  @Column({ default: 1 })
  leave_year_start_month!: number;

  // Month number (1-12) when the leave year ends
  @Column({ default: 12 })
  leave_year_end_month!: number;

  @Column({ default: false })
  carry_forward!: boolean;

  // Max days that can carry forward to next year
  @Column({ type: 'float', default: 0 })
  max_carry_forward!: number;

  @Column({ default: true })
  active!: boolean;

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;
}
