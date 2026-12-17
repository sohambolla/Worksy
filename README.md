# Worksy

Attendance, leave and payroll-days tracking for agency staff: a native Linux desktop app for the admin, written in Rust on [Rune](https://github.com/anomalyco/rune).

- **App:** [`worksy-rs/`](worksy-rs/). Install, migrate data from the old Windows app, and do health checks with [`worksy-rs/packaging/INSTALL.md`](worksy-rs/packaging/INSTALL.md).
- **Changes:** [`worksy-rs/CHANGELOG.md`](worksy-rs/CHANGELOG.md).
- **Spec and design:** issue #1, [`docs/RUST_REWRITE_ROADMAP.md`](docs/RUST_REWRITE_ROADMAP.md).

The old Windows Electron app and the React Native mobile app are retired. Their code is on the [`legacy`](https://github.com/sohambolla/Worksy/tree/legacy) branch. The `backend/`, `web/`, `mobile/` and `shared/` folders here are kept only as the reference that `oracle/` captured the golden test cases from.
