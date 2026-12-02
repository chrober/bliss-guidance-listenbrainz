// SPDX-License-Identifier: GPL-3.0-only

pub mod deferred_queue;
pub mod direct;
pub mod freshness;
pub mod lastfm_api;
pub mod legacy_cache;
pub mod library_membership;
pub mod maintenance;
pub mod progress;
pub mod root_snapshot;
pub mod storage_budget;
pub mod store;

/// Keep legacy protocol identifiers intact while identifying ListenBrainz
/// correctly in errors presented to a host.
pub fn provider_error(message: String, listenbrainz: bool) -> String {
    if listenbrainz {
        message.replacen("Last.fm", "ListenBrainz", 1)
    } else {
        message
    }
}
