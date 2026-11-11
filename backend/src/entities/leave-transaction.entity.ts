import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  ManyToOne,
  JoinColumn,
} from 'typeorm';
import { Employee } from './employee.entity';

export enum LeaveTransactionType {
  ACCRUAL = 'ACCRUAL',
  DEDUCTION = 'DEDUCTION',
  ADJUSTMENT = 'ADJUSTMENT',
  CARRY_FORWARD = 'CARRY_FORWARD',
  OPENING_BALANCE = 'OPENING_BALANCE',
}

@Entity('leave_transactions')
export class LeaveTransaction {
  @PrimaryGeneratedColumn()
  id!: number;

  @Column()
  employee_id!: number;

  // Attendance source ID is intentionally not a foreign key so audit entries
  // survive if the attendance record is later deleted.
  @Column({ type: 'integer', nullable: true })
  attendance_record_id!: number | null;

  @ManyToOne(() => Employee, (emp) => emp.leave_transactions)
  @JoinColumn({ name: 'employee_id' })
  employee!: Employee;

  @Column({ type: 'varchar' })
  type!: LeaveTransactionType;

  // Positive for accrual/carry_forward, negative for deduction
  @Column({ type: 'float' })
  amount!: number;

  // The date this transaction applies to (e.g., the leave date for deductions)
  @Column({ type: 'varchar' })
  date!: string;

  // Year this transaction belongs to
  @Column()
  year!: number;

  @Column({ type: 'varchar', nullable: true })
  remarks!: string | null;

  @Column({ type: 'varchar', nullable: true })
  created_by!: string | null;

  @CreateDateColumn()
  created_at!: Date;
}
