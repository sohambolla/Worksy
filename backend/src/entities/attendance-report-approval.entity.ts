import { Column, CreateDateColumn, Entity, PrimaryGeneratedColumn, UpdateDateColumn } from 'typeorm';

@Entity('attendance_report_approvals')
export class AttendanceReportApproval {
  @PrimaryGeneratedColumn()
  id!: number;

  @Column({ type: 'integer' })
  agency_id!: number;

  @Column({ type: 'varchar' })
  agency_name!: string;

  @Column({ type: 'varchar' })
  manager_email!: string;

  @Column({ type: 'integer' })
  year!: number;

  @Column({ type: 'integer' })
  month!: number;

  @Column({ type: 'text', unique: true })
  token_hash!: string;

  @Column({ type: 'text' })
  snapshot_json!: string;

  @Column({ type: 'text', default: 'PENDING' })
  status!: 'PENDING' | 'APPROVED' | 'EXPIRED';

  @Column({ type: 'text', nullable: true })
  delivery_json!: string | null;

  @Column({ type: 'varchar', nullable: true })
  expires_at!: string | null;

  @Column({ type: 'varchar', nullable: true })
  approved_at!: string | null;

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;
}
