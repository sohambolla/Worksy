# Oracle: fixture DB

`anonymize.py` turns a real Windows `worksy.sqlite` into `fixture.sqlite`, a copy
that is safe to commit and that the Rust tests load. Python 3 stdlib only.

```bash
python3 oracle/anonymize.py <source.sqlite> <out.sqlite>
```

- Opens the source read-only and copies it with `VACUUM INTO`. The source is never written.
- Scrubs: employee names, emails, phones and photos; usernames (except `admin`);
  agency names and manager emails; free-text remarks, flag reasons and resolution notes;
  report-approval agency names, emails, token hashes and snapshot/delivery JSON.
  The `*_by` columns are remapped to the new usernames (`admin` and `system` kept).
- Keeps: all IDs and foreign keys, dates and timestamps, statuses, types/enums,
  agency numbers, leave-policy numbers, ledger amounts, and the leave-ledger remarks the
  backend generates itself (`Monthly accrual under agency policy #1 for 2026-08`, ...).
- Every password hash becomes bcrypt of `fixture`. Log in as `admin` / `fixture`, or
  `user<id>` / `fixture`.
- Replacements: agency `Agency <id>`, employee `Employee <id>`,
  `employee<id>@example.invalid`, phone `9` + id padded to 10 digits, free text `scrubbed`.
- Aborts (and deletes the output) if a table or column is not in its allow-list, or if any
  original name, email, phone or username still appears in a text column afterwards.
- Ends with `VACUUM` so the original bytes are not left in free pages, then runs
  `PRAGMA integrity_check` and `PRAGMA foreign_key_check`, prints row counts per table and
  writes the schema to `<out>.schema.sql`.

## HUMAN STEPS

Do this once, on the machine with the real data.

1. **Close Worksy on Windows** (quit it from the tray too). sql.js keeps the DB in memory
   and rewrites the whole file on save, so a copy taken while it runs can be stale or partial.
2. Copy the folder `%APPDATA%\Worksy` (paste `%APPDATA%` into Explorer's address bar).
   You need `worksy.sqlite` from it. Move the copy to Linux.
3. Put the raw file at `oracle/raw/worksy.sqlite`. `oracle/raw/` is git-ignored, so the
   raw DB cannot be committed by accident. Never commit the raw DB.
4. Run:

   ```bash
   python3 oracle/anonymize.py oracle/raw/worksy.sqlite oracle/fixture.sqlite
   ```

   It must print `integrity_check: ok`, `foreign_key_check: ok` and row counts for all 9
   tables. Compare the counts with what the old app shows.
5. Check by eye that it looks scrubbed:

   ```bash
   sqlite3 oracle/fixture.sqlite "SELECT * FROM employees LIMIT 5; SELECT * FROM agencies; SELECT username FROM users;"
   sqlite3 oracle/fixture.sqlite "SELECT DISTINCT remarks FROM leave_transactions;"
   grep -a -c -i '<a real employee surname>' oracle/fixture.sqlite   # must print 0
   ```

   Names should read `Employee <id>` / `Agency <id>`, emails `@example.invalid`, remarks
   only `scrubbed` or system text. If you see anything real, stop and do not commit.
6. Commit the output and its schema dump, nothing else:

   ```bash
   git add oracle/fixture.sqlite oracle/fixture.sqlite.schema.sql
   git commit -m "oracle: add anonymized fixture DB and baseline schema"
   ```

   `git status` must not list anything under `oracle/raw/`. Committing the fixture
   closes #3.

## TypeORM sqlite storage formats

Observed in a DB written by the NestJS backend in sql.js mode (`synchronize: true`).
The Rust types must round-trip these exactly.

| What | Declared type | Stored as | Example |
|---|---|---|---|
| `created_at`, `updated_at` | `datetime` | TEXT, UTC, `YYYY-MM-DD HH:MM:SS`, no `T`, no ms, no zone (default `datetime('now')`) | `2026-12-02 04:34:39` |
| `attendance_flags.resolved_at` | `varchar` | TEXT, JS `toISOString()`: UTC with `T`, ms and `Z` | `2026-12-02T04:34:39.327Z` |
| `date`, `date_of_joining` | `varchar` | TEXT `YYYY-MM-DD` | `2026-11-10` |
| `expires_at`, `approved_at` (report approvals) | `varchar` | TEXT, written by app code (table empty in test, format unconfirmed) | |
| booleans (`active`, `carry_forward`, `must_change_password`, ...) | `boolean` | INTEGER `0` / `1` | `1` |
| enums (`status`, `type`, `role`, `action`) | `varchar` | TEXT, upper-case enum value | `PAID_LEAVE` |
| `amount`, `leaves_per_month`, `paid_leave_deduction_days`, `max_carry_forward` | `float` | REAL, also whole numbers | `-1.0`, `1.5`, `5.0` |
| `year`, `month`, `leave_year_*_month`, FK ids | `integer` | INTEGER | `2026` |
| `snapshot_json`, `delivery_json` | `text` | TEXT JSON | |

Other notes:

- Primary keys are `integer PRIMARY KEY AUTOINCREMENT`, so `sqlite_sequence` exists and is
  part of the schema dump.
- Unique constraints and FKs carry TypeORM-generated names (`UQ_<hash>`, `FK_<hash>`).
  `leave_transactions.attendance_record_id` and `attendance_history.attendance_record_id`
  are deliberately not foreign keys.
- The test DB had no FK violations, but years of real use may have left some. The
  anonymizer reports them and exits non-zero; it does not fix them. If that happens, keep
  the output, note the violations in #3 and decide there.
