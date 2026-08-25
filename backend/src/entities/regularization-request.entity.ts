import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  UpdateDateColumn,
  ManyToOne,
  JoinColumn,
} from 'typeorm';
import { Employee } from './employee.entity';

export enum RegularizationType {
  ATTENDANCE_CORRECTION = 'ATTENDANCE_CORRECTION',
  LEAVE_REGULARIZATION = 'LEAVE_REGULARIZATION',
  COMP_OFF_REGULARIZATION = 'COMP_OFF_REGULARIZATION',
}

export enum RegularizationRequestStatus {
  PENDING = 'PENDING',
  APPROVED = 'APPROVED',
  REJECTED = 'REJECTED',
}

@Entity('regularization_requests')
export class RegularizationRequest {
  @PrimaryGeneratedColumn('uuid')
  id!: string;

  @Column({ type: 'varchar' })
  employee_id!: string;

  @ManyToOne(() => Employee)
  @JoinColumn({ name: 'employee_id' })
  employee!: Employee;

  @Column({ type: 'varchar' })
  date!: string;

  @Column({ type: 'varchar' })
  type!: RegularizationType;

  // For ATTENDANCE_CORRECTION
  @Column({ type: 'datetime', nullable: true })
  expected_check_in?: Date;

  @Column({ type: 'datetime', nullable: true })
  expected_check_out?: Date;

  // For LEAVE_REGULARIZATION
  @Column({ type: 'varchar', nullable: true })
  leave_type_id?: string;

  @Column({ type: 'varchar' })
  reason!: string;

  @Column({
    type: 'varchar',
    default: RegularizationRequestStatus.PENDING,
  })
  status!: RegularizationRequestStatus;

  @Column({ type: 'varchar', nullable: true })
  approved_by_id?: string;

  @Column({ type: 'datetime', nullable: true })
  approved_at?: Date;

  @Column({ type: 'varchar', nullable: true })
  approval_comment?: string | null;

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;
}
