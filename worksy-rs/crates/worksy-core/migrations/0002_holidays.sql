-- Holidays (#10). Weekly offs are computed, not stored. Only STANDARD holidays are non-working.
CREATE TABLE "holidays" ("id" integer PRIMARY KEY AUTOINCREMENT NOT NULL, "date" varchar NOT NULL UNIQUE, "name" varchar NOT NULL, "kind" varchar NOT NULL CHECK ("kind" IN ('STANDARD', 'OPTIONAL')));
-- The 2026 list from web/src/utils/calendarHolidays.ts.
INSERT INTO "holidays" ("date", "name", "kind") VALUES
  ('2026-01-01', 'New Year''s Day', 'STANDARD'),
  ('2026-01-14', 'Makar Sankranti', 'OPTIONAL'),
  ('2026-01-15', 'Pongal', 'OPTIONAL'),
  ('2026-01-26', 'Republic Day', 'STANDARD'),
  ('2026-02-19', 'Chhatrapati Shivaji Maharaj Jayanti', 'OPTIONAL'),
  ('2026-03-03', 'Holi', 'STANDARD'),
  ('2026-03-19', 'Gudi Padwa', 'OPTIONAL'),
  ('2026-03-21', 'Ramzan / Eid-ul-Fitr', 'OPTIONAL'),
  ('2026-03-26', 'Rama Navami', 'OPTIONAL'),
  ('2026-03-31', 'Mahavir Jayanti', 'OPTIONAL'),
  ('2026-04-03', 'Good Friday', 'OPTIONAL'),
  ('2026-04-14', 'Dr. Ambedkar Jayanti', 'OPTIONAL'),
  ('2026-05-01', 'Maharashtra Day', 'STANDARD'),
  ('2026-05-27', 'Eid-ul-Adha', 'OPTIONAL'),
  ('2026-08-15', 'Independence Day', 'STANDARD'),
  ('2026-08-26', 'Onam / Milad-un-Nabi', 'OPTIONAL'),
  ('2026-08-28', 'Raksha Bandhan', 'OPTIONAL'),
  ('2026-09-04', 'Janmashtami', 'OPTIONAL'),
  ('2026-09-14', 'Ganesh Chaturthi', 'STANDARD'),
  ('2026-10-02', 'Gandhi Jayanti', 'STANDARD'),
  ('2026-10-20', 'Dussehra', 'STANDARD'),
  ('2026-11-09', 'Govardhan Puja', 'OPTIONAL'),
  ('2026-11-10', 'Diwali', 'OPTIONAL'),
  ('2026-11-24', 'Guru Nanak Jayanti', 'OPTIONAL'),
  ('2026-12-25', 'Christmas', 'OPTIONAL');
