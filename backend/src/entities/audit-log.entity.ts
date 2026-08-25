import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
} from 'typeorm';

@Entity('audit_logs')
export class AuditLog {
  @PrimaryGeneratedColumn('uuid')
  id!: string;

  @Column()
  actor_id!: string;

  @Column()
  action!: string;

  @Column()
  entity_type!: string;

  @Column({ nullable: true })
  entity_id?: string;

  @Column({ type: 'simple-json', nullable: true })
  old_values?: Record<string, unknown>;

  @Column({ type: 'simple-json', nullable: true })
  new_values?: Record<string, unknown>;

  @Column({ nullable: true })
  reason?: string;

  @CreateDateColumn()
  created_at!: Date;
}
