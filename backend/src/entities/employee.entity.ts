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
import { Organization } from './organization.entity';
import { AttendanceRecord } from './attendance-record.entity';
import { LeaveBalance } from './leave-balance.entity';
import { LeaveRequest } from './leave-request.entity';

export enum EmployeeRole {
  EMPLOYEE = 'EMPLOYEE',
  MANAGER = 'MANAGER',
  HR = 'HR',
  ADMIN = 'ADMIN',
}

@Entity('employees')
export class Employee {
  @PrimaryGeneratedColumn('uuid')
  id!: string;

  @Column({ unique: true })
  employee_code!: string;

  @Column()
  first_name!: string;

  @Column()
  last_name!: string;

  @Column({ unique: true })
  email!: string;

  @Column({ nullable: true })
  phone?: string;

  @Column()
  password_hash!: string;

  @Column({ nullable: true })
  department?: string;

  @Column({ nullable: true })
  designation?: string;

  @Column({ nullable: true })
  date_of_birth?: string;

  @Column({ nullable: true })
  joining_date?: string;

  @Column({ type: 'varchar', default: EmployeeRole.EMPLOYEE })
  role!: EmployeeRole;

  @Column({ nullable: true })
  manager_id?: string;

  @Column({ nullable: true })
  profile_photo_url?: string;

  @Column({ default: true })
  active!: boolean;

  @Column({ nullable: true })
  organization_id?: string;

  @ManyToOne(() => Organization, (org) => org.employees)
  @JoinColumn({ name: 'organization_id' })
  organization?: Organization;

  @OneToMany(() => AttendanceRecord, (rec) => rec.employee)
  attendance_records!: AttendanceRecord[];

  @OneToMany(() => LeaveBalance, (bal) => bal.employee)
  leave_balances!: LeaveBalance[];

  @OneToMany(() => LeaveRequest, (req) => req.employee)
  leave_requests!: LeaveRequest[];

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;

  get full_name(): string {
    return `${this.first_name} ${this.last_name}`;
  }
}
