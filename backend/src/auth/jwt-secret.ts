import { ConfigService } from '@nestjs/config';

const DEVELOPMENT_JWT_SECRET = 'worksy-jwt-secret-2026';

export const getJwtSecret = (config: ConfigService): string => {
  const configuredSecret = config.get<string>('JWT_SECRET')?.trim();
  const production = config.get<string>('NODE_ENV') === 'production';
  const isPlaceholder = configuredSecret && /replace-with|your-|placeholder|example\.(com|net|org)/i.test(configuredSecret);
  if (configuredSecret && (!production || (configuredSecret.length >= 32 && !isPlaceholder))) return configuredSecret;

  if (production) {
    throw new Error('JWT_SECRET must be a private, non-placeholder value of at least 32 characters in production.');
  }

  return DEVELOPMENT_JWT_SECRET;
};
