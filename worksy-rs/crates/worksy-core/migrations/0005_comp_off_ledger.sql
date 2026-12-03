-- Comp-off ledger (#14): leave transactions belong to the paid-leave ledger (PL, every row the
-- old app wrote) or the comp-off ledger (COMP_OFF: manual credits and adjustments, and the
-- comp-off and HDCO days they cover).
ALTER TABLE "leave_transactions" ADD COLUMN "ledger_kind" varchar NOT NULL DEFAULT ('PL') CHECK ("ledger_kind" IN ('PL', 'COMP_OFF'));
