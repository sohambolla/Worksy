import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  ManyToOne,
  JoinColumn,
} from 'typeorm';
import { AttendanceRecord } from './attendance-record.entity';

export enum LocationEventType {
  CHECK_IN = 'CHECK_IN',
  CHECK_OUT = 'CHECK_OUT',
}

@Entity('attendance_locations')
export class AttendanceLocation {
  @PrimaryGeneratedColumn('uuid')
  id!: string;

  @Column({ type: 'varchar' })
  attendance_id!: string;

  @ManyToOne(() => AttendanceRecord, (rec) => rec.locations)
  @JoinColumn({ name: 'attendance_id' })
  attendance_record!: AttendanceRecord;

  @Column({ type: 'varchar' })
  employee_id!: string;

  @Column({ type: 'varchar' })
  event_type!: LocationEventType;

  @Column({ type: 'float' })
  latitude!: number;

  @Column({ type: 'float' })
  longitude!: number;

  @Column({ type: 'float', nullable: true })
  accuracy!: number;

  @Column({ type: 'datetime', nullable: true })
  captured_at!: Date;

  @Column({ type: 'varchar', nullable: true })
  address?: string;

  @Column({ type: 'varchar', nullable: true })
  device_id?: string;

  @Column({ type: 'varchar', nullable: true })
  device_model?: string;

  @CreateDateColumn()
  created_at!: Date;
}
