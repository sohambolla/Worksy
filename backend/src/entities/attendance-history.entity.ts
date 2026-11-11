import { Column, CreateDateColumn, Entity, PrimaryGeneratedColumn } from 'typeorm';

export enum AttendanceHistoryAction {
  MARKED = 'MARKED',
  UPDATED = 'UPDATED',
  DELETED = 'DELETED',
}

@Entity('attendance_history')
export class AttendanceHistory {
  @PrimaryGeneratedColumn()
  id!: number;

  @Column({ type: 'integer', nullable: true })
  attendance_record_id!: number | null;

  @Column()
  employee_id!: number;

  @Column({ type: 'varchar' })
  date!: string;

  @Column({ type: 'varchar', nullable: true })
  status_before!: string | null;

  @Column({ type: 'varchar', nullable: true })
  status_after!: string | null;

  @Column({ type: 'varchar' })
  action!: AttendanceHistoryAction;

  @Column({ type: 'varchar', nullable: true })
  changed_by!: string | null;

  @Column({ type: 'varchar', nullable: true })
  remarks!: string | null;

  @CreateDateColumn()
  created_at!: Date;
}
