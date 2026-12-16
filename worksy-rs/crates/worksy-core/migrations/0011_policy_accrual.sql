-- Marks automatic monthly policy accruals (#122), so manual accruals dated on the 1st add to
-- rather than replace the monthly accrual.
ALTER TABLE "leave_transactions" ADD COLUMN "policy_accrual" boolean NOT NULL DEFAULT (0);
UPDATE "leave_transactions" SET "policy_accrual" = 1
WHERE "type" = 'ACCRUAL' AND "ledger_kind" = 'PL'
  AND ("created_by" = 'system' OR "remarks" LIKE 'Monthly accrual %');
