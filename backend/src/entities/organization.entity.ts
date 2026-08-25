import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  UpdateDateColumn,
  OneToMany,
} from 'typeorm';
import { Employee } from './employee.entity';

@Entity('organizations')
export class Organization {
  @PrimaryGeneratedColumn('uuid')
  id!: string;

  @Column()
  name!: string;

  @Column({ default: 'Asia/Kolkata' })
  timezone!: string;

  @Column({ type: 'float', default: 7.0 })
  required_working_hours!: number;

  @Column({ type: 'float', default: 4.0 })
  half_day_threshold_hours!: number;

  @Column({ default: '17:10' })
  end_of_day_cutoff!: string;

  @Column({ default: true })
  sunday_holiday!: boolean;

  @Column({ default: true })
  second_saturday_holiday!: boolean;

  @Column({ default: true })
  fourth_saturday_holiday!: boolean;

  @Column({ default: true })
  active!: boolean;

  @CreateDateColumn()
  created_at!: Date;

  @UpdateDateColumn()
  updated_at!: Date;

  @OneToMany(() => Employee, (emp) => emp.organization)
  employees!: Employee[];
}
