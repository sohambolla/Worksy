-- Loss of pay (#12): how much of the record's day is unpaid. Reconciliation sets it for paid
-- leave and HDPL past the balance; absent is 1 and a plain half day 0.5. Old paid leave was
-- always covered (the old app refused it otherwise), so it starts at 0.
ALTER TABLE "attendance_records" ADD COLUMN "loss_of_pay" float NOT NULL DEFAULT (0);
UPDATE "attendance_records" SET "loss_of_pay" = CASE "status" WHEN 'ABSENT' THEN 1 WHEN 'HALF_DAY' THEN 0.5 ELSE 0 END;
