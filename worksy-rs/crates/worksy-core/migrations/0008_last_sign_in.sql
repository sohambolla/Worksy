-- The profile page's last sign-in (#64): set on every successful login. Existing rows stay NULL.
ALTER TABLE "users" ADD COLUMN "last_login_at" datetime;
