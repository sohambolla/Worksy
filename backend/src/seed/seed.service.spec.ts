import { SeedService } from './seed.service';
import * as bcrypt from 'bcrypt';

describe('SeedService production bootstrap', () => {
  it('requires an initial password before creating the first production admin', async () => {
    const config = {
      get: (key: string) => key === 'NODE_ENV' ? 'production' : undefined,
    };
    const userRepo = {
      findOne: jest.fn().mockResolvedValue(null),
      create: jest.fn((user) => user),
      save: jest.fn(),
    };
    const service = new SeedService(config as any, userRepo as any);

    await expect(service.onModuleInit()).rejects.toThrow(/INITIAL_ADMIN_PASSWORD/);
    expect(userRepo.save).not.toHaveBeenCalled();
  });

  it('rejects an existing default admin password in production without a replacement', async () => {
    const config = { get: jest.fn(() => 'production') };
    const userRepo = {
      findOne: jest.fn().mockResolvedValue({
        id: 1,
        username: 'admin',
        password_hash: await bcrypt.hash('admin', 4),
      }),
      create: jest.fn(),
      save: jest.fn(),
    };
    const service = new SeedService(config as any, userRepo as any);

    await expect(service.onModuleInit()).rejects.toThrow(/INITIAL_ADMIN_PASSWORD/);
    expect(userRepo.save).not.toHaveBeenCalled();
  });

  it('replaces an existing default admin password with the configured production password', async () => {
    const admin = {
      id: 1,
      username: 'admin',
      password_hash: await bcrypt.hash('admin', 4),
      must_change_password: false,
    };
    const config = {
      get: (key: string) => key === 'NODE_ENV' ? 'production' : key === 'INITIAL_ADMIN_PASSWORD' ? 'A-secure-initial-password' : undefined,
    };
    const userRepo = {
      findOne: jest.fn().mockResolvedValue(admin),
      create: jest.fn(),
      save: jest.fn(),
    };
    const service = new SeedService(config as any, userRepo as any);

    await service.onModuleInit();

    expect(admin.must_change_password).toBe(true);
    expect(await bcrypt.compare('A-secure-initial-password', admin.password_hash)).toBe(true);
    expect(userRepo.save).toHaveBeenCalledWith(admin);
  });
});
