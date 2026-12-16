-- Exit date (#121): real last working day when an employee is deactivated, rather than
-- deriving it from updated_at. Already-inactive employees are backfilled once from updated_at.
ALTER TABLE "employees" ADD COLUMN "exit_date" varchar;
UPDATE "employees" SET "exit_date" = date("updated_at") WHERE "active" = 0;
