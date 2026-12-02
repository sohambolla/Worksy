#!/usr/bin/env python3
"""Make a commit-safe copy of a Worksy desktop worksy.sqlite.

    python3 oracle/anonymize.py <source.sqlite> <out.sqlite>

The source is opened read-only and copied with VACUUM INTO; only the copy is
changed. Every column of every table must appear in COLUMNS below, so a schema
the script has not seen aborts instead of leaking a new column.
"""
import os
import re
import sqlite3
import sys
from urllib.request import pathname2url

# bcrypt (cost 10) of the password "fixture".
FIXTURE_HASH = "$2b$10$XokiU4FGei/g82Vs3Owg.eh.x.yD1Cli0iUbh9/x1UHreDH.jQhCO"

# Usernames written into *_by columns that are not real people.
KEEP_ACTORS = {"admin", "system"}

# Leave-ledger remarks the backend generates itself. Anything else is free text.
SYSTEM_REMARK = re.compile(
    r"^(Monthly accrual (under agency policy #\d+ for \d{4}-\d{2}|for \w+ \d{4})"
    r"|Agency policy #\d+ carry-forward reconciliation from \d{4}"
    r"|Paid Leave deduction of [\d.]+ day\(s\) under agency policy #(\d+|unknown) for attendance record \d+"
    r"|Paid Leave correction/refund for attendance record \d+"
    r"|Imported current balance snapshot of -?[\d.]+ days as of \d{4}-\d{2}-\d{2}; ledger reconciliation [+-]?[\d.]+ days"
    r"|Manual accrual|Leave taken|Manual adjustment)$"
)

SCRUB_TEXT = "CASE WHEN {c} IS NULL OR {c} = '' THEN {c} ELSE 'scrubbed' END"
ACTOR = "CASE WHEN {c} IS NULL THEN NULL ELSE actor({c}) END"

# table -> column -> None (keep) or SQL expression (replace). {c} = column name.
COLUMNS = {
    "users": {
        "id": None, "role": None, "employee_id": None, "must_change_password": None,
        "active": None, "created_at": None, "updated_at": None,
        "username": "CASE WHEN username = 'admin' THEN username ELSE 'user' || id END",
        "password_hash": f"'{FIXTURE_HASH}'",
    },
    "agencies": {
        "id": None, "agency_number": None, "active": None, "created_at": None, "updated_at": None,
        "name": "'Agency ' || id",
        "manager_email": "CASE WHEN {c} IS NULL THEN NULL ELSE 'manager' || id || '@example.invalid' END",
    },
    "agency_leave_policies": {
        c: None for c in (
            "id", "agency_id", "leaves_per_month", "paid_leave_deduction_days",
            "allow_negative_balance", "leave_year_start_month", "leave_year_end_month",
            "carry_forward", "max_carry_forward", "active", "created_at", "updated_at",
        )
    },
    "employees": {
        "id": None, "agency_id": None, "date_of_joining": None, "active": None,
        "created_at": None, "updated_at": None,
        "full_name": "'Employee ' || id",
        "email": "'employee' || id || '@example.invalid'",
        "phone": "'9' || printf('%09d', id)",
        "profile_photo": "NULL",
    },
    "attendance_records": {
        "id": None, "employee_id": None, "date": None, "status": None,
        "created_at": None, "updated_at": None,
        "marked_by": ACTOR, "remarks": SCRUB_TEXT,
    },
    "attendance_history": {
        "id": None, "attendance_record_id": None, "employee_id": None, "date": None,
        "status_before": None, "status_after": None, "action": None, "created_at": None,
        "changed_by": ACTOR, "remarks": SCRUB_TEXT,
    },
    "leave_transactions": {
        "id": None, "employee_id": None, "attendance_record_id": None, "type": None,
        "amount": None, "date": None, "year": None, "created_at": None,
        "created_by": ACTOR,
        "remarks": "CASE WHEN {c} IS NULL OR system_remark({c}) THEN {c} ELSE 'scrubbed' END",
    },
    "attendance_flags": {
        "id": None, "employee_id": None, "date": None, "status": None, "resolved_at": None,
        "created_at": None, "updated_at": None,
        "reason": SCRUB_TEXT, "resolution_note": SCRUB_TEXT, "resolved_by": ACTOR,
    },
    "attendance_report_approvals": {
        "id": None, "agency_id": None, "year": None, "month": None, "status": None,
        "expires_at": None, "approved_at": None, "created_at": None, "updated_at": None,
        "agency_name": "'Agency ' || agency_id",
        "manager_email": "'manager' || agency_id || '@example.invalid'",
        # Hash of a mailed approval token, and report/delivery JSON full of names
        # and addresses. Structure unknown, so replaced whole.
        "token_hash": "'scrubbed-' || id",
        "snapshot_json": "'{}'",
        "delivery_json": "CASE WHEN {c} IS NULL THEN NULL ELSE '{}' END",
    },
}


def main(src, out):
    if os.path.exists(out):
        sys.exit(f"refusing to overwrite {out}")
    if os.path.abspath(src) == os.path.abspath(out):
        sys.exit("source and output must differ")

    ro = sqlite3.connect(f"file:{pathname2url(os.path.abspath(src))}?mode=ro", uri=True)
    ro.execute("VACUUM INTO ?", (out,))
    ro.close()

    db = sqlite3.connect(out)
    db.execute("PRAGMA secure_delete = ON")
    q = lambda sql, *a: db.execute(sql, a).fetchall()

    tables = [r[0] for r in q("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")]
    for t in tables:
        if t not in COLUMNS:
            fail(db, out, f"unknown table {t}: add it to COLUMNS")
        cols = {r[1] for r in q(f'PRAGMA table_info("{t}")')}
        if cols != set(COLUMNS[t]):
            fail(db, out, f"{t}: columns differ from COLUMNS: "
                          f"unknown {sorted(cols - set(COLUMNS[t]))}, missing {sorted(set(COLUMNS[t]) - cols)}")

    # Values to hunt for afterwards: anything personal that was in the source.
    secrets = set()
    for t, c in [("employees", "full_name"), ("employees", "email"), ("employees", "phone"),
                 ("users", "username"), ("agencies", "name"), ("agencies", "manager_email")]:
        if t in tables:
            secrets |= {v for (v,) in q(f'SELECT "{c}" FROM "{t}"') if isinstance(v, str)}
    secrets -= KEEP_ACTORS
    secrets = {s for s in secrets if len(s) >= 4}

    # Old username -> new username, for marked_by / changed_by / created_by / resolved_by.
    actors = {name: ("admin" if name == "admin" else f"user{uid}") for uid, name in q("SELECT id, username FROM users")}
    db.create_function("actor", 1, lambda v: v if v in KEEP_ACTORS else actors.get(v, "scrubbed"), deterministic=True)
    db.create_function("system_remark", 1, lambda v: bool(SYSTEM_REMARK.match(v)), deterministic=True)

    with db:
        # Usernames are UNIQUE: park them on a temporary value first so a real
        # "user7" cannot collide with the row that becomes "user7".
        db.execute("UPDATE users SET username = '__tmp__' || id WHERE username <> 'admin'")
        for t in tables:
            sets = [f'"{c}" = {expr.replace("{c}", f'"{c}"')}' for c, expr in COLUMNS[t].items() if expr]
            if sets:
                db.execute(f'UPDATE "{t}" SET {", ".join(sets)}')

    # Drop the freed pages that still hold the original bytes.
    db.execute("VACUUM")

    leaks = []
    if secrets:
        pat = re.compile("|".join(re.escape(s) for s in sorted(secrets, key=len, reverse=True)), re.I)
        for t in tables:
            for c, expr in COLUMNS[t].items():
                for (v,) in q(f'SELECT "{c}" FROM "{t}" WHERE typeof("{c}") = \'text\''):
                    if pat.search(v):
                        leaks.append(f"{t}.{c}: {v[:60]!r}")
    if leaks:
        fail(db, out, "personal values survived:\n  " + "\n  ".join(leaks[:20]))

    integrity = q("PRAGMA integrity_check")
    fk = q("PRAGMA foreign_key_check")
    print("integrity_check:", ", ".join(r[0] for r in integrity))
    print("foreign_key_check:", "ok" if not fk else fk)
    for t in tables:
        n = q('SELECT COUNT(*) FROM "%s"' % t)[0][0]
        print(f"  {t:30} {n:>8}")

    with open(out + ".schema.sql", "w") as f:
        for (sql,) in q("SELECT sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY type DESC, name"):
            f.write(sql + ";\n")
    db.close()
    if integrity != [("ok",)] or fk:
        sys.exit("integrity or foreign-key check failed")


def fail(db, out, msg):
    db.close()
    os.remove(out)
    sys.exit(msg)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    try:
        main(sys.argv[1], sys.argv[2])
    except Exception:
        # Never leave a half-scrubbed copy behind.
        if os.path.exists(sys.argv[2]):
            os.remove(sys.argv[2])
        raise
