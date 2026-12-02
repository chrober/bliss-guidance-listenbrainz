# bliss-guidance-listenbrainz

`bliss-guidance-listenbrainz` is a native provider for the [Bliss guidance SPI](https://github.com/chrober/bliss-playlist-guidance-spi). It supplies ListenBrainz **similar-artist** and **similar-recording** evidence to compatible Bliss-first hosts. The provider does not choose tracks or control playback: hosts retain responsibility for acoustic quality, eligibility, repeat rules and selection.

> **Development status:** The native provider, Lyrion plugin and host integrations are not yet published as a coordinated release. ListenBrainz acquisition and scoring are implemented and being tested with development builds; platform packaging and full host integration still require release verification.

## How it fits

The separately installed [Bliss Guidance: ListenBrainz Lyrion plugin](https://github.com/chrober/lms-guidance-listenbrainz) supplies trusted configuration and defaults. A compatible host starts the native process, passes the effective settings and anchors, and applies the returned signals to eligible candidates. The Lyrion plugin's first release is not yet available.

- Provider ID: `listenbrainz-guidance`.
- `listenbrainz_track`: recording similarity; supports the host's `bounded_influence` policy.
- `listenbrainz_artist`: artist similarity; supports `bounded_influence` and `target_share`.
- Both channels support global and edge guidance. The host chooses policy and combines influences; the provider supplies advisory evidence.

## Data flow

```mermaid
flowchart LR
    S["Provider settings and host overrides"] --> H["Compatible guidance host"]
    H -->|"prepare: anchors and trusted options"| P["Native ListenBrainz provider"]
    P <-->|"lookup during prepare"| L["ListenBrainz similarity API"]
    P <--> G[("Artist similarity graph: SQLite")]
    P <--> C[("Recording cache: JSON")]
    H -->|"score: context and eligible candidates"| P
    P -->|"bounded signals and diagnostics"| H
```

1. The host resolves settings and supplies anchor identities and trusted provider options to `prepare`.
2. The provider reads cached artist or recording relationships and fetches missing or stale data as appropriate. Direct ListenBrainz lookups use MusicBrainz artist or recording IDs; no ListenBrainz account or API key is required. Missing IDs or results produce no corresponding evidence.
3. The prepared relationships are frozen for the session. Newly fetched data can be persisted asynchronously; the response path does not wait for background database writes.
4. `score` evaluates the host's candidate batches using prepared evidence; it does not make network requests. The host uses returned signals in its own selection process.

Artist and recording MBIDs identify source relationships; they are not interchangeable with host track or candidate IDs. ListenBrainz lookups and candidate matching require the relevant artist or recording MBIDs; the direct ListenBrainz path does not fall back to matching names. Missing MBIDs leave the affected channel without evidence, but do not prevent the host from using Bliss or other guidance. Existing artist graph edges are directional: a reverse relationship is not assumed unless observed separately.

## Configuration and retrieval

Use `acquisition_mode: "listenbrainz"` for the ListenBrainz path. Trusted options include `store_path`, an optional recording cache path (`legacy_cache_path`), retrieval policy, artist-storage scope and limit, refresh targets, storage budget, request deadline and maximum concurrency. The SPI manifest and `version --json` expose the supported channels and policies; consult the [SPI contract](https://github.com/chrober/bliss-playlist-guidance-spi) for request and response shapes.

- `online_with_cache` uses cached data and revalidates stale data online.
- `offline_preferred` can fall back to stale artist data when online retrieval fails; it may still contact the service for missing or stale data.
- `offline_only` is a native retrieval option, not necessarily exposed by a host's user interface.
- `artist_result_limit` bounds the number of eligible artist edges retained per source. Zero means no application-imposed limit; the chosen ListenBrainz algorithm can itself return a bounded result set.
- `storage_scope` selects all returned artists or only artists in the local library. A retained-data budget and refresh targets also apply.

Online failures and missing evidence may yield partial or neutral guidance rather than a new candidate or an override of host constraints. Exact integration and fallback behavior must still be verified for each host workflow.

## Offline artist graph and maintenance

The SQLite graph stores artist identities, directed relationships, freshness information and library membership. Recording results use a separate short-lived JSON cache; they are not persisted in the artist graph. Storage accounting and physical SQLite file size are different measures.

The Lyrion plugin can invoke maintenance with a trusted request file:

```text
bliss-guidance-listenbrainz graph status  --request request.json
bliss-guidance-listenbrainz graph sync    --request request.json
bliss-guidance-listenbrainz graph compact --request request.json
bliss-guidance-listenbrainz graph delete  --request request.json
```

`sync` reads a library-artist snapshot, queries eligible roots, persists complete observations and reports progress. It respects configured refresh, scope and storage limits; successful results remain available if a run is interrupted. `compact` can reconcile current library membership, trim stored edges and compact the graph. `delete` requires confirmation in the request. The Lyrion plugin owns the settings and user-facing progress controls.

**Compatibility detail:** Some inherited internal wire identifiers still contain `lastfm`, including the root-snapshot kind `lastfm-library-artist-roots-v1` and progress event version `lastfm_graph_progress_v1`. These are current implementation identifiers, not requests to Last.fm. Other legacy artifact and `direct` code paths remain in the binary; they are not the supported ListenBrainz integration and should not be assumed to provide equivalent ListenBrainz behavior.

## Diagnostics

The trusted `diagnostic_level` option selects warning, info or debug events. Structured diagnostics can include lookup/cache outcomes, safe request details, result counts and scoring coverage; the host or Lyrion provider decides how to render them. The ListenBrainz request diagnostics describe the actual endpoint and algorithm rather than implying an unrelated Last.fm request limit.

## Build and inspect

```text
cargo test --locked --all-features
cargo build --locked --release
bliss-guidance-listenbrainz version --json
```

With no command-line arguments the executable speaks the versioned JSONL SPI over standard input and output. See the [SPI repository](https://github.com/chrober/bliss-playlist-guidance-spi) for the protocol; the Lyrion plugin supplies its own trusted runtime configuration.

The release workflow also builds a source snapshot from the exact Git commit and vendors locked Cargo dependencies. From an extracted snapshot, `cargo build --locked --offline` can be run in `source/` with the required toolchain and platform build tools. `SOURCE_MANIFEST.json` and the separate third-party notice archive record dependency material; they are not a legal review.

## License and credits

This project is licensed under [GPL-3.0-only](LICENSE). It uses the [ListenBrainz](https://listenbrainz.org/) service and MusicBrainz identifiers. The implementation is derived from the Last.fm guidance provider; some compatibility names are retained as noted above.
