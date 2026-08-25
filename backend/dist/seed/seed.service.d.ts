import { OnModuleInit } from '@nestjs/common';
import { Repository } from 'typeorm';
import { Organization, Employee, LeaveType, LeaveBalance, Announcement } from '../entities';
export declare class SeedService implements OnModuleInit {
    private readonly orgRepo;
    private readonly employeeRepo;
    private readonly leaveTypeRepo;
    private readonly leaveBalanceRepo;
    private readonly announcementRepo;
    private readonly logger;
    constructor(orgRepo: Repository<Organization>, employeeRepo: Repository<Employee>, leaveTypeRepo: Repository<LeaveType>, leaveBalanceRepo: Repository<LeaveBalance>, announcementRepo: Repository<Announcement>);
    onModuleInit(): Promise<void>;
    seed(): Promise<void>;
}
