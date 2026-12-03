-- Attendance type (#11): where the day was worked. NULL for records made by the old app.
ALTER TABLE "attendance_records" ADD COLUMN "attendance_type" varchar CHECK ("attendance_type" IN ('OFFICE', 'WORK_FROM_HOME', 'CLIENT_SITE', 'FIELD_WORK', 'BUSINESS_TRAVEL', 'OTHER'));
