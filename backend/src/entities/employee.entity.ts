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
import { Agency } from './agency.entity';
import { AttendanceRecord } from './attendance-record.entity';
import { LeaveTransaction } from './leave-transaction.entity';
import { AttendanceFlag } from './attendance-flag.entity';

@Entity('employees')
export class Employee {
  @PrimaryGeneratedColumn()
  id!: number;

  @Column()
  full_name!: string;

  @Column({ unique: true })
  email!: string;

  @Column()
  phone!: string;

  @Column()
  agency_id!: number;

  @ManyToOne(() => Agency, (a) => a.employees)
  @JoinColumn({ name: 'agency_id' })
  agency!: Agency;

  @Column({ type: 'varchar' })
  date_of_joining!: string;

  @Column({ type: 'text', nullable: true })
  profile_photo!: string | null;

  @Column({ default: true })
  active!: boolean;

  @OneToMany(() => AttendanceRecord, (r) => r.employee)
  attendance_records!: AttendanceRecord[];

  @OneToMany(() => LeaveTransaction, (t) => t.employee)
  leave_transactions!: LeaveTransaction[];

  @OneToMany(() => AttendanceFlag, (f) => f.employee)
  attendance_flags!: AttendanceFlag[];

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;
}
