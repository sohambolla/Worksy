import { Injectable, OnModuleInit } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import * as bcrypt from 'bcrypt';
import { User, UserRole } from '../entities';

@Injectable()
export class SeedService implements OnModuleInit {
  constructor(
    private readonly config: ConfigService,
    @InjectRepository(User)
    private readonly userRepo: Repository<User>,
  ) {}

  async onModuleInit() {
    await this.seedAdmin();
  }

  private async seedAdmin() {
    const existing = await this.userRepo.findOne({ where: { username: 'admin' } });
    const production = this.config.get<string>('NODE_ENV') === 'production';
    const initialPassword = this.config.get<string>('INITIAL_ADMIN_PASSWORD');
    const invalidInitialPassword = !initialPassword
      || initialPassword.length < 12
      || /replace-with|your-|placeholder|example\.(com|net|org)/i.test(initialPassword);

    if (existing) {
      // A database created in development may already contain the default
      // admin/admin account. Do not let that account silently enter production.
      if (production && await bcrypt.compare('admin', existing.password_hash)) {
        if (invalidInitialPassword) {
          throw new Error('Set INITIAL_ADMIN_PASSWORD to a private, non-placeholder value of at least 12 characters to replace the default production admin password.');
        }
        existing.password_hash = await bcrypt.hash(initialPassword, 10);
        existing.must_change_password = true;
        await this.userRepo.save(existing);
        console.log('✅ Default admin password replaced for production');
        return;
      }
      console.log('✅ Admin user already exists');
      return;
    }

    if (production && invalidInitialPassword) {
      throw new Error('Set INITIAL_ADMIN_PASSWORD to a private, non-placeholder value of at least 12 characters before first production startup.');
    }

    const passwordHash = await bcrypt.hash(initialPassword || 'admin', 10);
    const admin = this.userRepo.create({
      username: 'admin',
      password_hash: passwordHash,
      role: UserRole.ADMIN,
      employee_id: null,
      must_change_password: true,
      active: true,
    });
    await this.userRepo.save(admin);
    console.log('✅ Initial admin user created');
  }
}
