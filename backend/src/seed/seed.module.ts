import { Module } from '@nestjs/common';
import { TypeOrmModule } from '@nestjs/typeorm';
import { SeedService } from './seed.service';
import {
  Organization,
  Employee,
  LeaveType,
  LeaveBalance,
  Announcement,
} from '../entities';

@Module({
  imports: [
    TypeOrmModule.forFeature([
      Organization,
      Employee,
      LeaveType,
      LeaveBalance,
      Announcement,
    ]),
  ],
  providers: [SeedService],
  exports: [SeedService],
})
export class SeedModule {}
