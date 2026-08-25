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
import { LeaveType } from './leave-type.entity';

export enum LeaveRequestStatus {
  PENDING = 'PENDING',
  APPROVED = 'APPROVED',
  REJECTED = 'REJECTED',
  CANCELLED = 'CANCELLED',
}

@Entity('leave_requests')
export class LeaveRequest {
  @PrimaryGeneratedColumn('uuid')
  id!: string;

  @Column({ type: 'varchar' })
  employee_id!: string;

  @ManyToOne(() => Employee, (emp) => emp.leave_requests)
  @JoinColumn({ name: 'employee_id' })
  employee!: Employee;

  @Column({ type: 'varchar' })
  leave_type_id!: string;

  @ManyToOne(() => LeaveType)
  @JoinColumn({ name: 'leave_type_id' })
  leave_type!: LeaveType;

  @Column({ type: 'varchar' })
  start_date!: string;

  @Column({ type: 'varchar' })
  end_date!: string;

  @Column({ type: 'float', default: 1 })
  days!: number;

  @Column({ type: 'varchar', nullable: true })
  reason?: string;

  @Column({
    type: 'varchar',
    default: LeaveRequestStatus.PENDING,
  })
  status!: LeaveRequestStatus;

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
