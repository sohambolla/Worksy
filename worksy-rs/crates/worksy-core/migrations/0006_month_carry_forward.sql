-- Month carry-forward rules (#24). The yearly rule keeps "carry_forward" and "max_carry_forward".
-- Month carry defaults on and uncapped (0 = no cap), so existing policies roll every month as
-- before. "carry_rules_from" is the first day of the month the carry rules last changed:
-- lapse and carry entries before it are never recomputed. NULL (never changed) recomputes all.
ALTER TABLE "agency_leave_policies" ADD COLUMN "month_carry_forward" boolean NOT NULL DEFAULT (1);
ALTER TABLE "agency_leave_policies" ADD COLUMN "max_month_carry_forward" float NOT NULL DEFAULT (0);
ALTER TABLE "agency_leave_policies" ADD COLUMN "carry_rules_from" varchar;
