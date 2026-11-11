import { OnModuleInit } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { Repository } from 'typeorm';
import { User } from '../entities';
export declare class SeedService implements OnModuleInit {
    private readonly config;
    private readonly userRepo;
    constructor(config: ConfigService, userRepo: Repository<User>);
    onModuleInit(): Promise<void>;
    private seedAdmin;
}
