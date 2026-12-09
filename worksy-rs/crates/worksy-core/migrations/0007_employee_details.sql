-- The payroll attendance export (#69): the employee's code (Emp ID), department, designation
-- and project code. All optional; existing rows stay NULL.
ALTER TABLE "employees" ADD COLUMN "employee_code" varchar;
ALTER TABLE "employees" ADD COLUMN "department" varchar;
ALTER TABLE "employees" ADD COLUMN "designation" varchar;
ALTER TABLE "employees" ADD COLUMN "project_code" varchar;
