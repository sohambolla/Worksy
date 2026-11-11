import { getJwtSecret } from './jwt-secret';

describe('getJwtSecret', () => {
  const configFor = (values: Record<string, string | undefined>) => ({
    get: (key: string) => values[key],
  });

  it('keeps the development fallback outside production', () => {
    expect(getJwtSecret(configFor({ NODE_ENV: 'test' }) as any)).toBe('worksy-jwt-secret-2026');
  });

  it('requires a private secret of at least 32 characters in production', () => {
    expect(() => getJwtSecret(configFor({ NODE_ENV: 'production' }) as any)).toThrow(/JWT_SECRET/);
    expect(() => getJwtSecret(configFor({ NODE_ENV: 'production', JWT_SECRET: 'too-short' }) as any)).toThrow(/32 characters/);
    expect(() => getJwtSecret(configFor({
      NODE_ENV: 'production',
      JWT_SECRET: 'replace-with-a-private-random-secret-of-at-least-32-characters',
    }) as any)).toThrow(/non-placeholder/);
  });

  it('accepts a configured production secret with sufficient length', () => {
    const secret = 'a-private-production-secret-with-more-than-32-characters';
    expect(getJwtSecret(configFor({ NODE_ENV: 'production', JWT_SECRET: secret }) as any)).toBe(secret);
  });
});
