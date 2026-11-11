"use strict";
var __createBinding = (this && this.__createBinding) || (Object.create ? (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    var desc = Object.getOwnPropertyDescriptor(m, k);
    if (!desc || ("get" in desc ? !m.__esModule : desc.writable || desc.configurable)) {
      desc = { enumerable: true, get: function() { return m[k]; } };
    }
    Object.defineProperty(o, k2, desc);
}) : (function(o, m, k, k2) {
    if (k2 === undefined) k2 = k;
    o[k2] = m[k];
}));
var __setModuleDefault = (this && this.__setModuleDefault) || (Object.create ? (function(o, v) {
    Object.defineProperty(o, "default", { enumerable: true, value: v });
}) : function(o, v) {
    o["default"] = v;
});
var __decorate = (this && this.__decorate) || function (decorators, target, key, desc) {
    var c = arguments.length, r = c < 3 ? target : desc === null ? desc = Object.getOwnPropertyDescriptor(target, key) : desc, d;
    if (typeof Reflect === "object" && typeof Reflect.decorate === "function") r = Reflect.decorate(decorators, target, key, desc);
    else for (var i = decorators.length - 1; i >= 0; i--) if (d = decorators[i]) r = (c < 3 ? d(r) : c > 3 ? d(target, key, r) : d(target, key)) || r;
    return c > 3 && r && Object.defineProperty(target, key, r), r;
};
var __importStar = (this && this.__importStar) || (function () {
    var ownKeys = function(o) {
        ownKeys = Object.getOwnPropertyNames || function (o) {
            var ar = [];
            for (var k in o) if (Object.prototype.hasOwnProperty.call(o, k)) ar[ar.length] = k;
            return ar;
        };
        return ownKeys(o);
    };
    return function (mod) {
        if (mod && mod.__esModule) return mod;
        var result = {};
        if (mod != null) for (var k = ownKeys(mod), i = 0; i < k.length; i++) if (k[i] !== "default") __createBinding(result, mod, k[i]);
        __setModuleDefault(result, mod);
        return result;
    };
})();
var __metadata = (this && this.__metadata) || function (k, v) {
    if (typeof Reflect === "object" && typeof Reflect.metadata === "function") return Reflect.metadata(k, v);
};
var __param = (this && this.__param) || function (paramIndex, decorator) {
    return function (target, key) { decorator(target, key, paramIndex); }
};
Object.defineProperty(exports, "__esModule", { value: true });
exports.SeedService = void 0;
const common_1 = require("@nestjs/common");
const config_1 = require("@nestjs/config");
const typeorm_1 = require("@nestjs/typeorm");
const typeorm_2 = require("typeorm");
const bcrypt = __importStar(require("bcrypt"));
const entities_1 = require("../entities");
let SeedService = class SeedService {
    config;
    userRepo;
    constructor(config, userRepo) {
        this.config = config;
        this.userRepo = userRepo;
    }
    async onModuleInit() {
        await this.seedAdmin();
    }
    async seedAdmin() {
        const existing = await this.userRepo.findOne({ where: { username: 'admin' } });
        const production = this.config.get('NODE_ENV') === 'production';
        const initialPassword = this.config.get('INITIAL_ADMIN_PASSWORD');
        const invalidInitialPassword = !initialPassword
            || initialPassword.length < 12
            || /replace-with|your-|placeholder|example\.(com|net|org)/i.test(initialPassword);
        if (existing) {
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
            role: entities_1.UserRole.ADMIN,
            employee_id: null,
            must_change_password: true,
            active: true,
        });
        await this.userRepo.save(admin);
        console.log('✅ Initial admin user created');
    }
};
exports.SeedService = SeedService;
exports.SeedService = SeedService = __decorate([
    (0, common_1.Injectable)(),
    __param(1, (0, typeorm_1.InjectRepository)(entities_1.User)),
    __metadata("design:paramtypes", [config_1.ConfigService,
        typeorm_2.Repository])
], SeedService);
//# sourceMappingURL=seed.service.js.map