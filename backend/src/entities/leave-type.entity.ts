import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  UpdateDateColumn,
} from 'typeorm';

@Entity('leave_types')
export class LeaveType {
  @PrimaryGeneratedColumn('uuid')
  id!: string;

  @Column({ unique: true })
  code!: string; // 'PAID_LEAVE', 'COMP_OFF'

  @Column()
  name!: string;

  @Column({ nullable: true })
  description?: string;

  @Column({ type: 'float', default: 0 })
  default_annual_balance!: number;

  @Column({ default: false })
  allow_negative_balance!: boolean;

  @Column({ default: true })
  requires_approval!: boolean;

  @Column({ default: true })
  active!: boolean;

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;
}
