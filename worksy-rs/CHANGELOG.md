# Changelog

## 1.0.0 (2026-12-17)

The first release of the Rust rewrite. It replaces the Windows Electron app (and the mobile app) and opens existing Windows data without loss (`worksy migrate`).

### The app
- A native Linux (Wayland) desktop app for the admin, packaged for Arch Linux.
- Screens:
  - Dashboard
  - Attendance: the day view, copy previous day, and quick marking
  - Monthly grid, with a crosshair and frozen name columns
  - Employees: import, export, exit dates, reactivation and mid-month agency transfers
  - Agencies and their leave policies
  - Leave: balances, ledger, opening-balance import and carry-forward
  - Comp offs
  - Holidays: copy last year
  - Flags
  - Exports, with scopes
  - Profile
- Statuses: P, OS, H, HDPL, HDCO, PL, CO, WO, HO, A. Payable days = total days − loss of pay.
- Keyboard-first: vim-style keys, zoom from 50% to 300%, and a `?` key on each screen that lists its keys.
- Themes: the Catppuccin flavours and System. The only font is JetBrains Mono Nerd Font Propo, embedded.

### Data safety
- `worksy migrate`, `doctor`, `backup` and `restore`. Only one instance runs at a time.
- Database replacements are atomic.
- Backups are rotated per kind and never delete migrated or pre-replace backups.
- The data folder and files are owner-only (0700/0600).
- Exports and settings are written to a temp file, then renamed into place.

### Security
- Passwords are bcrypt-hashed and at least 8 characters for new ones.
- A failed login takes the same time whether or not the user exists, and repeated failures back off.
- A forced password change for the default `admin` password, including on migrated data.
- Excel imports are limited in file size and in rows and columns.

### Differences from the old app
- **Present** no longer includes paid leave.
- Paid leave beyond the balance is loss of pay.
- A plain half day counts 0.5 toward Present.
- Total Days leaves out days before joining, after the exit date, and in the future.
