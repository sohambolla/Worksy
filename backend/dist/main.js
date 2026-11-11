"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
const core_1 = require("@nestjs/core");
const common_1 = require("@nestjs/common");
const config_1 = require("@nestjs/config");
const app_module_1 = require("./app.module");
async function bootstrap() {
    const app = await core_1.NestFactory.create(app_module_1.AppModule);
    const config = app.get(config_1.ConfigService);
    const production = config.get('NODE_ENV') === 'production';
    const allowedOrigins = (config.get('CORS_ORIGINS') || '')
        .split(',')
        .map((origin) => origin.trim())
        .filter(Boolean);
    if (production && (!allowedOrigins.length || allowedOrigins.includes('*'))) {
        throw new Error('Set CORS_ORIGINS to the production app origins; wildcard CORS is not allowed.');
    }
    if (production && allowedOrigins.some((origin) => {
        if (origin === 'null')
            return false;
        if (/replace-with|your-|placeholder|example\.(com|net|org)/i.test(origin))
            return true;
        try {
            const parsed = new URL(origin);
            return !['http:', 'https:'].includes(parsed.protocol) || parsed.origin !== origin;
        }
        catch {
            return true;
        }
    })) {
        throw new Error('CORS_ORIGINS must contain exact http(s) origins or `null` for an explicitly allowed file-based desktop client.');
    }
    app.setGlobalPrefix('api');
    const corsOrigin = (origin, callback) => {
        const allowed = !origin
            || (!production && allowedOrigins.length === 0)
            || allowedOrigins.includes(origin);
        callback(null, allowed);
    };
    app.enableCors({
        origin: corsOrigin,
        methods: ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'OPTIONS'],
        allowedHeaders: ['Content-Type', 'Authorization'],
    });
    app.useGlobalPipes(new common_1.ValidationPipe({
        whitelist: false,
        forbidNonWhitelisted: false,
        transform: true,
    }));
    const port = process.env.PORT || 5000;
    app.enableShutdownHooks();
    if (process.env.WORKSY_DESKTOP === 'true') {
        await app.listen(port, '127.0.0.1');
    }
    else {
        await app.listen(port);
    }
    if (typeof process.send === 'function') {
        process.on('message', (message) => {
            if (message === 'WORKSY_DESKTOP_SHUTDOWN') {
                void app.close().finally(() => process.exit(0));
            }
        });
    }
    console.log(`🚀 Worksy Attendance API running on http://127.0.0.1:${port}`);
    console.log(`📋 Health check: http://localhost:${port}/api/health`);
}
bootstrap();
//# sourceMappingURL=main.js.map