use bliss_guidance_listenbrainz::lastfm_api::{
    parse_similar_artists, parse_similar_tracks, ArtistLimit, LastFmClient,
};
use serde_json::json;

#[test]
fn preparation_diagnostics_identify_listenbrainz_as_the_source() {
    use bliss_guidance_listenbrainz::direct::{DirectOptions, DirectPrepared};
    use std::time::{SystemTime, UNIX_EPOCH};
    let store = std::env::temp_dir().join(format!(
        "listenbrainz-source-{}-{}.sqlite",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let options = DirectOptions::from_prepare_options(&json!({"acquisition_mode":"listenbrainz", "store_path":store, "request_deadline_ms":3000, "max_concurrent_requests":1, "diagnostic_level":"info"})).unwrap();
    let (_, diagnostics) = DirectPrepared::prepare(&options, &[]).unwrap();
    let events = diagnostics.details.unwrap()["log_events_v1"]
        .as_array()
        .unwrap()
        .clone();
    let started = events
        .iter()
        .find(|event| event["event"] == "lastfm_prepare_started")
        .unwrap();
    assert_eq!(started["details"]["source"], "ListenBrainz");
}

#[test]
fn prepared_recording_evidence_scores_only_matching_recordings() {
    use bliss_guidance_listenbrainz::direct::{DirectOptions, DirectPrepared};
    use bliss_playlist_guidance_spi::{Anchor, Candidate, GuidanceScope, ScoreContext};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{SystemTime, UNIX_EPOCH};
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", server.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        let mut bytes = [0; 4096];
        let _ = stream.read(&mut bytes).unwrap();
        let body = r#"[{"recording_mbid":"related-recording","recording_name":"Related Song","artist_credit_name":"Related Artist","score":100}]"#;
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
    });
    let store = std::env::temp_dir().join(format!(
        "listenbrainz-track-test-{}-{}.sqlite",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let options = DirectOptions::from_prepare_options(&json!({"acquisition_mode":"listenbrainz", "api_endpoint":endpoint, "store_path":store, "request_deadline_ms":3000, "max_concurrent_requests":1})).unwrap();
    let make_candidate = |id: &str, recording_id: &str| Candidate {
        candidate_id: id.into(),
        lms_urlmd5: None,
        database_file: None,
        title: Some(id.into()),
        artist: Some("Artist".into()),
        album: None,
        recording_mbid: Some(recording_id.into()),
        artist_mbids: vec![],
    };
    let anchor = Anchor {
        anchor_id: "seed".into(),
        track: make_candidate("seed", "seed-recording"),
    };
    let (prepared, _) = DirectPrepared::prepare(&options, &[anchor]).unwrap();
    worker.join().unwrap();
    let context = ScoreContext {
        scope: GuidanceScope::Edge,
        left_anchor_id: Some("seed".into()),
        right_anchor_id: None,
        context_track_ids: vec![],
    };
    let signals = prepared.signals(
        &context,
        &[
            make_candidate("match", "related-recording"),
            make_candidate("other", "other-recording"),
        ],
    );
    assert_eq!(signals.len(), 1);
    assert_eq!(signals[0].0, "match");
    assert_eq!(signals[0].1, "listenbrainz_track");
}

#[test]
fn protocol_prepares_listenbrainz_without_artifacts_or_api_key() {
    use bliss_playlist_guidance_spi::{
        Anchor, Candidate, GuidanceRequest, GuidanceResponse, GuidanceScope, ScoreContext,
        SPI_VERSION,
    };
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::process::{Command, Stdio};
    use std::time::{SystemTime, UNIX_EPOCH};
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let endpoint = format!("http://{}", server.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            match server.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    let mut request = [0; 4096];
                    let _ = stream.read(&mut request).unwrap();
                    let body =
                        r#"[{"artist_mbid":"related-artist","name":"Related Artist","score":100}]"#;
                    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
                    return true;
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(10))
                }
                Err(_) => return false,
            }
        }
    });
    let store = std::env::temp_dir().join(format!(
        "listenbrainz-protocol-{}-{}.sqlite",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let anchor = Anchor {
        anchor_id: "seed".into(),
        track: Candidate {
            candidate_id: "seed".into(),
            lms_urlmd5: None,
            database_file: None,
            title: None,
            artist: Some("Seed Artist".into()),
            album: None,
            recording_mbid: None,
            artist_mbids: vec!["seed-artist".into()],
        },
    };
    let request = GuidanceRequest::Prepare {
        spi_version: SPI_VERSION,
        job_id: "fixture".into(),
        options: json!({"acquisition_mode":"listenbrainz", "api_endpoint":endpoint, "store_path":store, "request_deadline_ms":3000, "max_concurrent_requests":1, "diagnostic_level":"debug"}),
        artifacts: vec![],
        resources: vec![],
        anchors: vec![anchor],
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_bliss-guidance-listenbrainz"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        child.stdin.as_mut().unwrap(),
        "{}",
        serde_json::to_string(&request).unwrap()
    )
    .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let response: GuidanceResponse = serde_json::from_str(&line).unwrap();
    let score = GuidanceRequest::Score {
        spi_version: SPI_VERSION,
        request_id: "score".into(),
        context: ScoreContext {
            scope: GuidanceScope::Edge,
            left_anchor_id: Some("seed".into()),
            right_anchor_id: None,
            context_track_ids: vec![],
        },
        candidates: vec![Candidate {
            candidate_id: "match".into(),
            lms_urlmd5: None,
            database_file: None,
            title: None,
            artist: Some("Related Artist".into()),
            album: None,
            recording_mbid: None,
            artist_mbids: vec!["related-artist".into()],
        }],
    };
    writeln!(
        child.stdin.as_mut().unwrap(),
        "{}",
        serde_json::to_string(&score).unwrap()
    )
    .unwrap();
    line.clear();
    reader.read_line(&mut line).unwrap();
    let score_response: GuidanceResponse = serde_json::from_str(&line).unwrap();
    drop(child.stdin.take());
    let _ = child.wait();
    let contacted = worker.join().unwrap();
    assert!(
        matches!(response, GuidanceResponse::Prepared { .. }),
        "{response:?}"
    );
    assert!(contacted, "ListenBrainz endpoint was not contacted");
    match score_response {
        GuidanceResponse::Scores {
            signals,
            diagnostics,
            ..
        } => {
            assert_eq!(signals.len(), 1);
            assert_eq!(signals[0].channel, "listenbrainz_artist");
            assert_eq!(signals[0].candidate_id, "match");
            let details = diagnostics.details.unwrap();
            let events = details["log_events_v1"].as_array().unwrap();
            let scoring = events
                .iter()
                .find(|event| event["event"] == "lastfm_scoring_completed")
                .unwrap();
            assert_eq!(scoring["details"]["similar_artist_supported"], 1);
        }
        other => panic!("expected scores, got {other:?}"),
    }
}

#[test]
fn prepared_artist_evidence_scores_only_matching_candidates() {
    use bliss_guidance_listenbrainz::direct::{DirectOptions, DirectPrepared};
    use bliss_playlist_guidance_spi::{Anchor, Candidate, GuidanceScope, ScoreContext};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{SystemTime, UNIX_EPOCH};
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", server.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        let mut bytes = [0; 4096];
        let _ = stream.read(&mut bytes).unwrap();
        let body = r#"[{"artist_mbid":"related-artist","name":"Related Artist","score":7781}]"#;
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
    });
    let store = std::env::temp_dir().join(format!(
        "listenbrainz-test-{}-{}.sqlite",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let options = DirectOptions::from_prepare_options(&json!({"acquisition_mode":"listenbrainz", "api_endpoint":endpoint, "store_path":store, "request_deadline_ms":3000, "max_concurrent_requests":1})).unwrap();
    let make_candidate = |id: &str, artist_id: &str| Candidate {
        candidate_id: id.into(),
        lms_urlmd5: None,
        database_file: None,
        title: None,
        artist: Some(id.into()),
        album: None,
        recording_mbid: None,
        artist_mbids: vec![artist_id.into()],
    };
    let anchor = Anchor {
        anchor_id: "seed".into(),
        track: make_candidate("seed", "seed-artist"),
    };
    let (prepared, diagnostics) = DirectPrepared::prepare(&options, &[anchor]).unwrap();
    worker.join().unwrap();
    assert_eq!(diagnostics.request_count, 1);
    let context = ScoreContext {
        scope: GuidanceScope::Edge,
        left_anchor_id: Some("seed".into()),
        right_anchor_id: None,
        context_track_ids: vec![],
    };
    let mut same_name_different_mbid = make_candidate("other", "other-artist");
    same_name_different_mbid.artist = Some("Related Artist".into());
    let signals = prepared.signals(
        &context,
        &[
            make_candidate("match", "related-artist"),
            same_name_different_mbid,
        ],
    );
    assert_eq!(signals.len(), 1);
    assert_eq!(signals[0].0, "match");
    assert_eq!(signals[0].1, "listenbrainz_artist");
    assert!(signals[0].2 > 0.0 && signals[0].2 <= 1.0);
}

#[test]
fn listenbrainz_prepare_defaults_to_public_endpoint_without_credentials() {
    let options =
        bliss_guidance_listenbrainz::direct::DirectOptions::from_prepare_options(&json!({
            "acquisition_mode": "listenbrainz",
            "store_path": "test-graph.sqlite",
            "request_deadline_ms": 3000,
            "max_concurrent_requests": 1
        }))
        .expect("ListenBrainz preparation options");
    assert_eq!(options.api_endpoint, "https://labs.api.listenbrainz.org");
    assert_eq!(options.api_key_from_environment().unwrap(), "");
}

#[test]
fn artist_lookup_uses_listenbrainz_mbid_endpoint_without_key() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", server.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        let mut bytes = [0; 4096];
        let n = stream.read(&mut bytes).unwrap();
        let request = String::from_utf8_lossy(&bytes[..n]).into_owned();
        let body = r#"[{"artist_mbid":"10adbe5e-a2c0-4bf3-8249-2b4cbf6e6ca8","name":"Massive Attack","score":7781}]"#;
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        request
    });
    let client = LastFmClient::new(&endpoint, "", Duration::from_secs(3))
        .expect("anonymous ListenBrainz client");
    let response = client
        .similar_artists(
            "Portishead",
            Some("8f6bd1e4-fbe1-4f50-aa9b-94c450ec0f11"),
            ArtistLimit::TwentyFive,
            None,
        )
        .unwrap();
    let request = worker.join().unwrap();
    assert!(
        request.starts_with("GET /similar-artists/json?"),
        "{request}"
    );
    assert!(request.contains("artist_mbids=8f6bd1e4-fbe1-4f50-aa9b-94c450ec0f11"));
    assert!(request.contains("algorithm="));
    assert!(!request.contains("api_key="));
    assert_eq!(response.results[0].name, "Massive Attack");
}

#[test]
fn recording_lookup_uses_listenbrainz_mbid_endpoint_without_key() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", server.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        let mut bytes = [0; 4096];
        let n = stream.read(&mut bytes).unwrap();
        let request = String::from_utf8_lossy(&bytes[..n]).into_owned();
        let body = r#"[{"recording_mbid":"526bd613-fddd-4bd6-9137-ab709ac74cab","recording_name":"Test recording","artist_credit_name":"Test artist","score":120}]"#;
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        request
    });
    let client = LastFmClient::new(&endpoint, "", Duration::from_secs(3)).unwrap();
    let response = client
        .similar_tracks(
            "Artist",
            "Track",
            Some("8a49dba0-253a-4535-b87f-78bb035336ce"),
            None,
        )
        .unwrap();
    let request = worker.join().unwrap();
    assert!(
        request.starts_with("GET /similar-recordings/json?"),
        "{request}"
    );
    assert!(request.contains("recording_mbids=8a49dba0-253a-4535-b87f-78bb035336ce"));
    assert!(!request.contains("api_key="));
    assert_eq!(response.results[0].title, "Test recording");
}

#[test]
fn native_provider_reports_listenbrainz_identity() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_bliss-guidance-listenbrainz"))
        .args(["version", "--json"])
        .output()
        .expect("run provider version command");
    assert!(output.status.success());
    let info: serde_json::Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    assert_eq!(info["provider_id"], "listenbrainz-guidance");
    assert_eq!(info["program"], "bliss-guidance-listenbrainz");
    assert!(info["channel_policies"]["listenbrainz_artist"].is_array());
    assert!(info["channel_policies"]["listenbrainz_track"].is_array());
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
