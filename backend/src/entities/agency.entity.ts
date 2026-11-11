import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  UpdateDateColumn,
  OneToMany,
} from 'typeorm';
import { Employee } from './employee.entity';
import { AgencyLeavePolicy } from './agency-leave-policy.entity';

@Entity('agencies')
export class Agency {
  @PrimaryGeneratedColumn()
  id!: number;

  @Column({ unique: true })
  name!: string;

  @Column({ type: 'varchar', nullable: true })
  agency_number!: string | null;

  @Column({ type: 'varchar', nullable: true })
  manager_email!: string | null;

  @Column({ default: true })
  active!: boolean;

  @OneToMany(() => Employee, (emp) => emp.agency)
  employees!: Employee[];

  @OneToMany(() => AgencyLeavePolicy, (p) => p.agency)
  leave_policies!: AgencyLeavePolicy[];

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;
}
