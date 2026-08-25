import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  UpdateDateColumn,
  ManyToOne,
  OneToMany,
  JoinColumn,
} from 'typeorm';
import { Employee } from './employee.entity';
import { AttendanceLocation } from './attendance-location.entity';

export enum AttendanceStatus {
  PRESENT = 'PRESENT',
  HALF_DAY = 'HALF_DAY',
  ABSENT = 'ABSENT',
  MISSING_CHECKOUT = 'MISSING_CHECKOUT',
  PAID_LEAVE = 'PAID_LEAVE',
  COMP_OFF = 'COMP_OFF',
  HOLIDAY = 'HOLIDAY',
  WFH = 'WFH',
  WORKING = 'WORKING',
}

export enum AttendanceType {
  OFFICE = 'OFFICE',
  WORK_FROM_HOME = 'WORK_FROM_HOME',
  CLIENT_SITE = 'CLIENT_SITE',
  FIELD_WORK = 'FIELD_WORK',
  BUSINESS_TRAVEL = 'BUSINESS_TRAVEL',
  OTHER = 'OTHER',
}

export enum RegularizationStatus {
  NONE = 'NONE',
  PENDING = 'PENDING',
  APPROVED = 'APPROVED',
  REJECTED = 'REJECTED',
}

@Entity('attendance_records')
export class AttendanceRecord {
  @PrimaryGeneratedColumn('uuid')
  id!: string;

  @Column({ type: 'varchar' })
  employee_id!: string;

  @ManyToOne(() => Employee, (emp) => emp.attendance_records)
  @JoinColumn({ name: 'employee_id' })
  employee!: Employee;

  @Column({ type: 'varchar' })
  date!: string;

  @Column({
    type: 'varchar',
    default: AttendanceType.OFFICE,
  })
  attendance_type!: AttendanceType;

  @Column({ type: 'datetime', nullable: true })
  check_in_at?: Date | null;

  @Column({ type: 'datetime', nullable: true })
  check_out_at?: Date | null;

  @Column({ type: 'int', nullable: true })
  total_minutes?: number | null;

  @Column({
    type: 'varchar',
    default: AttendanceStatus.ABSENT,
  })
  status!: AttendanceStatus;

  @Column({ type: 'varchar', nullable: true })
  client_site_name?: string | null;

  @Column({
    type: 'varchar',
    default: RegularizationStatus.NONE,
  })
  regularization_status!: RegularizationStatus;

  @OneToMany(() => AttendanceLocation, (loc) => loc.attendance_record)
  locations!: AttendanceLocation[];

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;
}
