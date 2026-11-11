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

export enum FlagStatus {
  OPEN = 'OPEN',
  UNDER_REVIEW = 'UNDER_REVIEW',
  RESOLVED = 'RESOLVED',
}

@Entity('attendance_flags')
export class AttendanceFlag {
  @PrimaryGeneratedColumn()
  id!: number;

  @Column()
  employee_id!: number;

  @ManyToOne(() => Employee, (emp) => emp.attendance_flags)
  @JoinColumn({ name: 'employee_id' })
  employee!: Employee;

  // Date being flagged (YYYY-MM-DD)
  @Column({ type: 'varchar' })
  date!: string;

  @Column({ type: 'text' })
  reason!: string;

  @Column({ type: 'varchar', default: FlagStatus.OPEN })
  status!: FlagStatus;

  @Column({ nullable: true, type: 'text' })
  resolution_note!: string | null;

  @Column({ type: 'varchar', nullable: true })
  resolved_by!: string | null;

  @Column({
    type: 'varchar',
    nullable: true,
    transformer: {
      to: (value: Date | null) => value?.toISOString() ?? null,
      from: (value: string | null) => value ? new Date(value) : null,
    },
  })
  resolved_at!: Date | null;

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;
}
