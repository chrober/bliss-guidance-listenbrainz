use bliss_guidance_lastfm::lastfm_api::{parse_similar_artists, parse_similar_tracks};
use serde_json::json;

#[test]
fn native_provider_reports_listenbrainz_identity() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_bliss-guidance-lastfm"))
        .args(["version", "--json"])
        .output()
        .expect("run provider version command");
    assert!(output.status.success());
    let info: serde_json::Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    assert_eq!(info["provider_id"], "listenbrainz-guidance");
}

#[test]
fn listenbrainz_artist_results_preserve_mbid_and_score() {
    let response = json!([
        {"artist_mbid": "10adbe5e-a2c0-4bf3-8249-2b4cbf6e6ca8", "name": "Massive Attack", "score": 7781, "reference_mbid": "8f6bd1e4-fbe1-4f50-aa9b-94c450ec0f11"}
    ]);
    let artists = parse_similar_artists(&response).expect("ListenBrainz response should parse");
    assert_eq!(artists.len(), 1);
    assert_eq!(artists[0].name, "Massive Attack");
    assert_eq!(
        artists[0].mbid.as_deref(),
        Some("10adbe5e-a2c0-4bf3-8249-2b4cbf6e6ca8")
    );
    assert_eq!(artists[0].score, Some(7781.0));
}

#[test]
fn listenbrainz_recording_results_preserve_mbid_and_score() {
    let response = json!([
        {"recording_mbid": "526bd613-fddd-4bd6-9137-ab709ac74cab", "recording_name": "Test recording", "artist_credit_name": "Test artist", "artist_credit_mbids": ["10adbe5e-a2c0-4bf3-8249-2b4cbf6e6ca8"], "score": 120}
    ]);
    let tracks = parse_similar_tracks(&response).expect("ListenBrainz response should parse");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].title, "Test recording");
    assert_eq!(tracks[0].artist, "Test artist");
    assert_eq!(
        tracks[0].recording_mbid.as_deref(),
        Some("526bd613-fddd-4bd6-9137-ab709ac74cab")
    );
    assert_eq!(tracks[0].score, Some(120.0));
}
