import { MigrationInterface, QueryRunner } from 'typeorm';

export class InitialProductionSchema1793577600000 implements MigrationInterface {
  name = 'InitialProductionSchema1793577600000';

  async up(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query(`
      CREATE TABLE "users" (
        "id" SERIAL NOT NULL,
        "username" character varying NOT NULL,
        "password_hash" character varying NOT NULL,
        "role" character varying NOT NULL DEFAULT 'EMPLOYEE',
        "employee_id" integer,
        "must_change_password" boolean NOT NULL DEFAULT true,
        "active" boolean NOT NULL DEFAULT true,
        "created_at" timestamp NOT NULL DEFAULT now(),
        "updated_at" timestamp NOT NULL DEFAULT now(),
        CONSTRAINT "UQ_users_username" UNIQUE ("username"),
        CONSTRAINT "PK_users_id" PRIMARY KEY ("id")
      )
    `);

    await queryRunner.query(`
      CREATE TABLE "agencies" (
        "id" SERIAL NOT NULL,
        "name" character varying NOT NULL,
        "agency_number" character varying,
        "manager_email" character varying,
        "active" boolean NOT NULL DEFAULT true,
        "created_at" timestamp NOT NULL DEFAULT now(),
        "updated_at" timestamp NOT NULL DEFAULT now(),
        CONSTRAINT "UQ_agencies_name" UNIQUE ("name"),
        CONSTRAINT "PK_agencies_id" PRIMARY KEY ("id")
      )
    `);

    await queryRunner.query(`
      CREATE TABLE "agency_leave_policies" (
        "id" SERIAL NOT NULL,
        "agency_id" integer NOT NULL,
        "leaves_per_month" double precision NOT NULL,
        "paid_leave_deduction_days" double precision NOT NULL DEFAULT 1,
        "allow_negative_balance" boolean NOT NULL DEFAULT false,
        "leave_year_start_month" integer NOT NULL DEFAULT 1,
        "leave_year_end_month" integer NOT NULL DEFAULT 12,
        "carry_forward" boolean NOT NULL DEFAULT false,
        "max_carry_forward" double precision NOT NULL DEFAULT 0,
        "active" boolean NOT NULL DEFAULT true,
        "created_at" timestamp NOT NULL DEFAULT now(),
        "updated_at" timestamp NOT NULL DEFAULT now(),
        CONSTRAINT "PK_agency_leave_policies_id" PRIMARY KEY ("id"),
        CONSTRAINT "FK_agency_leave_policies_agency_id" FOREIGN KEY ("agency_id") REFERENCES "agencies"("id")
      )
    `);

    await queryRunner.query(`
      CREATE TABLE "employees" (
        "id" SERIAL NOT NULL,
        "full_name" character varying NOT NULL,
        "email" character varying NOT NULL,
        "phone" character varying NOT NULL,
        "agency_id" integer NOT NULL,
        "date_of_joining" character varying NOT NULL,
        "profile_photo" text,
        "active" boolean NOT NULL DEFAULT true,
        "created_at" timestamp NOT NULL DEFAULT now(),
        "updated_at" timestamp NOT NULL DEFAULT now(),
        CONSTRAINT "UQ_employees_email" UNIQUE ("email"),
        CONSTRAINT "PK_employees_id" PRIMARY KEY ("id"),
        CONSTRAINT "FK_employees_agency_id" FOREIGN KEY ("agency_id") REFERENCES "agencies"("id")
      )
    `);

    await queryRunner.query(`
      CREATE TABLE "attendance_records" (
        "id" SERIAL NOT NULL,
        "employee_id" integer NOT NULL,
        "date" character varying NOT NULL,
        "status" character varying NOT NULL DEFAULT 'PRESENT',
        "marked_by" character varying,
        "remarks" character varying,
        "created_at" timestamp NOT NULL DEFAULT now(),
        "updated_at" timestamp NOT NULL DEFAULT now(),
        CONSTRAINT "UQ_attendance_records_employee_date" UNIQUE ("employee_id", "date"),
        CONSTRAINT "PK_attendance_records_id" PRIMARY KEY ("id"),
        CONSTRAINT "FK_attendance_records_employee_id" FOREIGN KEY ("employee_id") REFERENCES "employees"("id")
      )
    `);

    await queryRunner.query(`
      CREATE TABLE "attendance_history" (
        "id" SERIAL NOT NULL,
        "attendance_record_id" integer,
        "employee_id" integer NOT NULL,
        "date" character varying NOT NULL,
        "status_before" character varying,
        "status_after" character varying,
        "action" character varying NOT NULL,
        "changed_by" character varying,
        "remarks" character varying,
        "created_at" timestamp NOT NULL DEFAULT now(),
        CONSTRAINT "PK_attendance_history_id" PRIMARY KEY ("id")
      )
    `);

    await queryRunner.query(`
      CREATE TABLE "leave_transactions" (
        "id" SERIAL NOT NULL,
        "employee_id" integer NOT NULL,
        "attendance_record_id" integer,
        "type" character varying NOT NULL,
        "amount" double precision NOT NULL,
        "date" character varying NOT NULL,
        "year" integer NOT NULL,
        "remarks" character varying,
        "created_by" character varying,
        "created_at" timestamp NOT NULL DEFAULT now(),
        CONSTRAINT "PK_leave_transactions_id" PRIMARY KEY ("id"),
        CONSTRAINT "FK_leave_transactions_employee_id" FOREIGN KEY ("employee_id") REFERENCES "employees"("id")
      )
    `);

    await queryRunner.query(`
      CREATE TABLE "attendance_flags" (
        "id" SERIAL NOT NULL,
        "employee_id" integer NOT NULL,
        "date" character varying NOT NULL,
        "reason" text NOT NULL,
        "status" character varying NOT NULL DEFAULT 'OPEN',
        "resolution_note" text,
        "resolved_by" character varying,
        "resolved_at" character varying,
        "created_at" timestamp NOT NULL DEFAULT now(),
        "updated_at" timestamp NOT NULL DEFAULT now(),
        CONSTRAINT "PK_attendance_flags_id" PRIMARY KEY ("id"),
        CONSTRAINT "FK_attendance_flags_employee_id" FOREIGN KEY ("employee_id") REFERENCES "employees"("id")
      )
    `);

    await queryRunner.query(`
      CREATE TABLE "attendance_report_approvals" (
        "id" SERIAL NOT NULL,
        "agency_id" integer NOT NULL,
        "agency_name" character varying NOT NULL,
        "manager_email" character varying NOT NULL,
        "year" integer NOT NULL,
        "month" integer NOT NULL,
        "token_hash" text NOT NULL,
        "snapshot_json" text NOT NULL,
        "status" text NOT NULL DEFAULT 'PENDING',
        "delivery_json" text,
        "expires_at" character varying,
        "approved_at" character varying,
        "created_at" timestamp NOT NULL DEFAULT now(),
        "updated_at" timestamp NOT NULL DEFAULT now(),
        CONSTRAINT "UQ_attendance_report_approvals_token_hash" UNIQUE ("token_hash"),
        CONSTRAINT "PK_attendance_report_approvals_id" PRIMARY KEY ("id")
      )
    `);
  }

  async down(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.query('DROP TABLE "attendance_report_approvals"');
    await queryRunner.query('DROP TABLE "attendance_flags"');
    await queryRunner.query('DROP TABLE "leave_transactions"');
    await queryRunner.query('DROP TABLE "attendance_history"');
    await queryRunner.query('DROP TABLE "attendance_records"');
    await queryRunner.query('DROP TABLE "employees"');
    await queryRunner.query('DROP TABLE "agency_leave_policies"');
    await queryRunner.query('DROP TABLE "agencies"');
    await queryRunner.query('DROP TABLE "users"');
  }
}
