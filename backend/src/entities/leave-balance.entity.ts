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

@Entity('leave_balances')
export class LeaveBalance {
  @PrimaryGeneratedColumn('uuid')
  id!: string;

  @Column()
  employee_id!: string;

  @ManyToOne(() => Employee, (emp) => emp.leave_balances)
  @JoinColumn({ name: 'employee_id' })
  employee!: Employee;

  @Column()
  leave_type_id!: string;

  @ManyToOne(() => LeaveType)
  @JoinColumn({ name: 'leave_type_id' })
  leave_type!: LeaveType;

  @Column({ type: 'int', default: 2026 })
  year!: number;

  @Column({ type: 'float', default: 0 })
  total_balance!: number;

  @Column({ type: 'float', default: 0 })
  used!: number;

  @Column({ type: 'float', default: 0 })
  pending!: number;

  get available(): number {
    return Number(this.total_balance) - Number(this.used) - Number(this.pending);
  }

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;
}
