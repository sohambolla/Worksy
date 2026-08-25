import { Injectable } from '@nestjs/common';
import { PassportStrategy } from '@nestjs/passport';
import { ExtractJwt, Strategy } from 'passport-jwt';
import { ConfigService } from '@nestjs/config';

@Injectable()
export class JwtStrategy extends PassportStrategy(Strategy) {
  constructor(private readonly configService: ConfigService) {
    super({
      jwtFromRequest: ExtractJwt.fromAuthHeaderAsBearerToken(),
      ignoreExpiration: false,
      secretOrKey: configService.get<string>(
        'JWT_SECRET',
        'worksy-jwt-secret-change-in-production-2026',
      ),
    });
  }

  validate(payload: { sub: string; employee_code: string; role: string }) {
    return {
      sub: payload.sub,
      employee_code: payload.employee_code,
      role: payload.role,
    };
  }
}
