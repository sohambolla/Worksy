-- Employee agency history (#141): tracks which agency an employee belonged to on each
-- date so mid-month transfers split reports and keep historical policy reconciliation intact.
CREATE TABLE "employee_agency_history" (
    "id" integer PRIMARY KEY AUTOINCREMENT NOT NULL,
    "employee_id" integer NOT NULL,
    "agency_id" integer NOT NULL,
    "effective_from" varchar NOT NULL,
    "effective_to" varchar,
    "transfer_mode" varchar NOT NULL DEFAULT ('CARRY_OVER') CHECK ("transfer_mode" IN ('CARRY_OVER', 'START_AFRESH')),
    "created_at" datetime NOT NULL DEFAULT (datetime('now')),
    CONSTRAINT "FK_employee_agency_history_employee" FOREIGN KEY ("employee_id") REFERENCES "employees" ("id") ON DELETE NO ACTION ON UPDATE NO ACTION,
    CONSTRAINT "FK_employee_agency_history_agency" FOREIGN KEY ("agency_id") REFERENCES "agencies" ("id") ON DELETE NO ACTION ON UPDATE NO ACTION
);
CREATE INDEX "IDX_employee_agency_history_emp_from" ON "employee_agency_history" ("employee_id", "effective_from");
INSERT INTO "employee_agency_history" ("employee_id", "agency_id", "effective_from")
SELECT "id", "agency_id", "date_of_joining" FROM "employees";
