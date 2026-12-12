//! Issue #143: Sonarr's interactive search of a season, on the fixture's
//! library (38 series, 14 indexers enabled for interactive search), against
//! mock indexers that answer at once. Every request the search makes is
//! recorded, with when it was made, so the test sees how the indexers are
//! asked: the tiers, the pages, and what happens between them.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Path as UrlPath, RawQuery, State};
use axum::http::Request;
use serde_json::{json, Value};
use tower::ServiceExt;
use unarr_api::{AppState, LogBuffer, RuntimeInfo, Settings};
use unarr_core::model::{Provider, ProviderKind};
use unarr_core::{Db, Personality};

const API_KEY: &str = "0123456789abcdef0123456789abcdef";
/// "Doc (US)" in the fixture.
const SERIES_ID: i64 = 9;
const TVDB_ID: i64 = 433263;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/sonarr")
}

/// One request an indexer received.
#[derive(Debug, Clone)]
struct Hit {
    indexer: i64,
    query: String,
    at: Instant,
}

#[derive(Clone, Default)]
struct Recorder {
    hits: Arc<Mutex<Vec<Hit>>>,
}

const CAPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<caps>
  <server title="mock" />
  <limits default="100" max="100" />
  <searching>
    <search available="yes" supportedParams="q" />
    <tv-search available="yes" supportedParams="q,season,ep,tvdbid,imdbid,tvmazeid,tmdbid" />
    <movie-search available="no" supportedParams="q" />
  </searching>
  <categories>
    <category id="5000" name="TV">
      <subcat id="5030" name="TV/SD" />
      <subcat id="5040" name="TV/HD" />
    </category>
  </categories>
</caps>"#;

fn param<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// The releases an indexer has for a query: the id query finds nothing on
/// the usenet indexers (1-3), so they go on to the title tier; the torrent
/// indexers find 130 by id, over two pages.
fn releases_for(indexer: i64, query: &str) -> Vec<(String, i64)> {
    let by_id = param(query, "tvdbid").is_some();
    let title = param(query, "q").unwrap_or("");
    let count = match (by_id, indexer <= 3) {
        (true, true) => 0,
        (true, false) => 130,
        (false, _) => 40,
    };
    let resolutions = ["720p", "1080p", "2160p", "480p"];
    let sources = ["WEB-DL.DDP5.1.H.264", "WEBRip.x264", "BluRay.x265", "HDTV.x264", "AMZN.WEB-DL.DDP5.1.H.265"];
    (0..count)
        .map(|n| {
            let res = resolutions[n % resolutions.len()];
            let source = sources[(n / 4) % sources.len()];
            let group = format!("GRP{}", n % 7);
            let name = match n % 10 {
                // Season packs.
                0 | 5 => format!("Doc.US.S02.{res}.{source}-{group}"),
                // Another season, another series, an alias.
                1 => format!("Doc.US.S01E{:02}.{res}.{source}-{group}", 1 + n % 10),
                2 => format!("Doctor.Odyssey.S02E{:02}.{res}.{source}-{group}", 1 + n % 18),
                3 => format!("Doc.2025.S02E{:02}.{res}.{source}-{group}", 1 + n % 22),
                // Episodes of the season.
                _ => format!("Doc.US.S02E{:02}.{res}.{source}-{group}", 1 + n % 22),
            };
            let size = if n % 5 == 0 { 40_000_000_000 } else { 2_500_000_000 } + n as i64 * 1_000_000;
            (format!("{name}.{}", title.len() % 3), size)
        })
        .collect()
}

fn feed(indexer: i64, query: &str) -> String {
    let all = releases_for(indexer, query);
    let offset: usize = param(query, "offset").and_then(|o| o.parse().ok()).unwrap_or(0);
    let limit: usize = param(query, "limit").and_then(|o| o.parse().ok()).unwrap_or(100);
    let torrent = indexer > 3;
    let mut items = String::new();
    for (n, (title, size)) in all.iter().enumerate().skip(offset).take(limit) {
        let guid = format!("{indexer}-{}-{n}", query.len());
        let (mime, extra) = if torrent {
            (
                "application/x-bittorrent",
                format!(
                    r#"<torznab:attr name="seeders" value="{}" /><torznab:attr name="peers" value="{}" />"#,
                    5 + n,
                    10 + n
                ),
            )
        } else {
            ("application/x-nzb", String::new())
        };
        let ns = if torrent { "torznab" } else { "newznab" };
        items.push_str(&format!(
            r#"<item><title>{title}</title><guid>{guid}</guid><pubDate>Mon, 07 Dec 2026 1{h}:00:00 +0000</pubDate><size>{size}</size><enclosure url="http://127.0.0.1:9/get/{guid}" length="{size}" type="{mime}" /><{ns}:attr name="category" value="5040" /><{ns}:attr name="tvdbid" value="{TVDB_ID}" />{extra}</item>"#,
            h = n % 10,
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><rss version="2.0" xmlns:newznab="http://www.newznab.com/DTD/2010/feeds/attributes/" xmlns:torznab="http://torznab.com/schemas/2015/feed"><channel>{items}</channel></rss>"#
    )
}

async fn answer(
    State(recorder): State<Recorder>,
    UrlPath(indexer): UrlPath<i64>,
    RawQuery(query): RawQuery,
) -> ([(&'static str, &'static str); 1], String) {
    let query = query.unwrap_or_default();
    let body = if param(&query, "t") == Some("caps") {
        CAPS.to_string()
    } else {
        recorder.hits.lock().unwrap().push(Hit {
            indexer,
            query: query.clone(),
            at: Instant::now(),
        });
        feed(indexer, &query)
    };
    ([("content-type", "application/rss+xml")], body)
}

async fn mock_indexers(recorder: Recorder) -> SocketAddr {
    let app = axum::Router::new()
        .route("/{indexer}/api", axum::routing::get(answer))
        .with_state(recorder);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    address
}

/// The fixture's library, its indexers pointed at the mock.
async fn sonarr(address: SocketAddr) -> AppState {
    let dir = fixture_dir();
    let db = Db::open_in_memory_for(Personality::Sonarr).unwrap();
    unarr_import::sonarr::import(&dir.join("sonarr.db"), &db).expect("import fixture");
    db.call(move |conn| {
        for p in unarr_core::store::providers::list_providers(conn, ProviderKind::Indexer)? {
            let mut settings = p.settings.clone();
            settings["baseUrl"] = json!(format!("http://{address}/{}", p.id));
            settings["apiPath"] = json!("/api");
            settings["apiKey"] = json!(API_KEY);
            let moved = Provider { settings, ..p.clone() };
            unarr_core::store::providers::delete_provider(conn, ProviderKind::Indexer, p.id)?;
            unarr_core::store::providers::insert_provider(conn, &moved)?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let host = unarr_import::config_xml::read(&dir.join("config.xml"), Personality::Sonarr.default_port())
        .expect("config.xml");
    AppState::new(
        Personality::Sonarr,
        db,
        Settings::from_host_config(host, Personality::Sonarr),
        RuntimeInfo::detect(dir),
        LogBuffer::new(),
    )
}

async fn get(state: &AppState, uri: &str) -> Value {
    let response = unarr_api::router(state.clone())
        .oneshot(
            Request::get(uri)
                .header("X-Api-Key", API_KEY)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(response.status().is_success(), "{uri}: {}", response.status());
    let bytes = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn season_search_timeline() {
    let recorder = Recorder::default();
    let address = mock_indexers(recorder.clone()).await;
    let state = sonarr(address).await;

    for (label, uri) in [
        (
            "season",
            format!("/api/v3/release?seriesId={SERIES_ID}&seasonNumber=2"),
        ),
        ("season again", format!("/api/v3/release?seriesId={SERIES_ID}&seasonNumber=2")),
    ] {
        recorder.hits.lock().unwrap().clear();
        let started = Instant::now();
        let releases = get(&state, &uri).await;
        let took = started.elapsed();
        let hits = recorder.hits.lock().unwrap().clone();
        let last = hits.iter().map(|h| h.at).max().unwrap_or(started);
        eprintln!(
            "{label}: {} releases in {took:?}; {} requests, the last {:?} after the start",
            releases.as_array().map(Vec::len).unwrap_or(0),
            hits.len(),
            last - started
        );
        for h in &hits {
            eprintln!("  {:>8.3?} indexer {:>2} {}", h.at - started, h.indexer, h.query);
        }
        let _ = Duration::ZERO;
    }
}
