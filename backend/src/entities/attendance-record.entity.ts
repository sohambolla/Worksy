import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  UpdateDateColumn,
  ManyToOne,
  JoinColumn,
  Unique,
} from 'typeorm';
import { Employee } from './employee.entity';

export enum AttendanceStatus {
  PRESENT = 'PRESENT',
  ON_SITE = 'ON_SITE',
  PAID_LEAVE = 'PAID_LEAVE',
  ABSENT = 'ABSENT',
  HALF_DAY = 'HALF_DAY',
  HOLIDAY = 'HOLIDAY',
}

@Entity('attendance_records')
@Unique(['employee_id', 'date'])
export class AttendanceRecord {
  @PrimaryGeneratedColumn()
  id!: number;

  @Column()
  employee_id!: number;

  @ManyToOne(() => Employee, (emp) => emp.attendance_records)
  @JoinColumn({ name: 'employee_id' })
  employee!: Employee;

  // Date as YYYY-MM-DD string
  @Column({ type: 'varchar' })
  date!: string;

  @Column({ type: 'varchar', default: AttendanceStatus.PRESENT })
  status!: AttendanceStatus;

  @Column({ type: 'varchar', nullable: true })
  marked_by!: string | null;

  @Column({ type: 'varchar', nullable: true })
  remarks!: string | null;

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;
}
