//! Worksy domain rules and storage. No UI.

/// The app version, shared by every Worksy crate.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
