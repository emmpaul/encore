//! Encore's adapters for the port traits defined in `encore-core`.
//!
//! Adapters translate; they hold no decisions. See `docs/domains.md`.

pub mod playback;
pub mod session;
mod shared;

pub use playback::PlaybackAdapter;
pub use session::SessionAdapter;

/// The real adapters, sharing one Connection: what the session adapter signs in or
/// restores, the playback adapter uses. Both are `Send + Sync + 'static`.
pub fn adapters() -> (SessionAdapter, PlaybackAdapter) {
    let slot = shared::Slot::default();
    (
        SessionAdapter::production(slot.clone()),
        PlaybackAdapter::new(slot),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn both_adapters_share_one_connection_slot() {
        let (session, playback) = adapters();

        assert!(Arc::ptr_eq(session.slot(), playback.slot()));
    }
}
