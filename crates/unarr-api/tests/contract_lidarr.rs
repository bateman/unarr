//! Contract tests of the Lidarr personality: replay the requests recorded
//! from the real Lidarr 3.1.6 (`tests/fixtures/lidarr/golden/`) against
//! Unarr on the imported fixture and compare status and JSON body, with the
//! comparison modes of the other replays (`tests/common`).
//!
//! Milestone 6a reads only: no command runtime runs for Lidarr, and what
//! the original's own runs leave (the commands of its start) is not
//! compared, and its health checks are not recorded.

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;
use unarr_api::{AppState, LogBuffer, RuntimeInfo, Settings};
use unarr_core::{Db, Personality};

mod common;
use common::*;

const API_KEY: &str = "0123456789abcdef0123456789abcdef";

/// Goldens recorded and not answered as the original yet, with the
/// milestone that brings them.
const PENDING: &[&str] = &[
    // The commands of the original's start: the command runtime comes
    // with the acquisition (6b).
    "command",
];

fn mode(name: &str) -> Mode {
    match name {
        // What the machine and the runtime are, and when the original started.
        "system-status" | "apikey-query-system-status" => Mode::Exact(&[
            "startTime",
            "mode",
            "startupPath",
            "appData",
            "osName",
            "osVersion",
            "runtimeVersion",
            "runtimeName",
            "isUserInteractive",
            "packageVersion",
            "packageAuthor",
            "packageUpdateMechanism",
            "databaseVersion",
            "isDocker",
            "isContainerized",
            "isDebug",
        ]),
        "session-initialize-json" => Mode::Exact(&["userHash", "analytics"]),
        "noauth-initialize-json" | "noauth-login" => Mode::Html,
        "feed-ics" => Mode::Calendar,
        // A refused query or a missing file: the trace id is the request's.
        "artist-mbid-bad" | "mediacover-404" => Mode::Exact(&["traceId"]),
        // The original's exception names its stack.
        n if n.ends_with("-404") || n.ends_with("-missing") => Mode::Exact(&["description"]),
        // The scheduled tasks' clocks are the recording's start.
        "system-task" | "system-task-1" => Mode::Shape,
        // Each program logs its own lines.
        "log" => Mode::ShapeWithout(&["exception", "exceptionType"]),
        "update" => Mode::InstalledUpdate,
        // Lidarr builds `contentsUrl` from a route that no longer exists
        // (`/api/v1//lidarr.txt`), as Radarr and Prowlarr do.
        "log-file" => Mode::Multiset(&["lastWriteTime", "contentsUrl", "id"]),
        // The disk's free space moves while the replay runs, and the
        // recording's `/music` exists only where it was recorded, as
        // Radarr's replay leaves `/movies`.
        n if n.starts_with("rootfolder") => Mode::Exact(&["freeSpace", "totalSpace", "accessible"]),
        _ => Mode::Exact(&[]),
    }
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/lidarr")
}

fn build_state(root: &Path) -> AppState {
    let dir = fixture_dir();
    let db = Db::open_in_memory_for(Personality::Lidarr).expect("in-memory db");
    unarr_import::lidarr::import(&dir.join("lidarr.db"), &db).expect("import fixture");
    db.call_blocking(|conn| unarr_core::music::defaults::ensure(conn))
        .expect("the start's defaults");
    let host = unarr_import::config_xml::read(&dir.join("config.xml"), Personality::Lidarr.default_port())
        .expect("config.xml");
    let settings = Settings::from_host_config(host, Personality::Lidarr);
    let app_data = root.join("appdata");
    let logs_dir = app_data.join("logs");
    std::fs::create_dir_all(&logs_dir).expect("app data");
    // The fixture logs at debug: the original writes both files.
    std::fs::write(logs_dir.join("lidarr.txt"), "").expect("log file");
    std::fs::write(logs_dir.join("lidarr.debug.txt"), "").expect("debug log file");
    let mut runtime = RuntimeInfo::detect(app_data.clone());
    runtime.media_cover_dir = app_data.join("MediaCover");
    let logs = LogBuffer::new();
    logs.push("info", "unarr", "contract test".into(), None);
    AppState::new(Personality::Lidarr, db, settings, runtime, logs)
}

async fn send(app: &axum::Router, g: &Golden, session: &str) -> (StatusCode, Value) {
    let mut req = Request::builder().method(g.method.as_str()).uri(&g.path);
    if !g.name.starts_with("noauth") && !g.name.starts_with("session") {
        req = req
            .header("host", "127.0.0.1:8686")
            .header("user-agent", "Python-urllib/3.13")
            .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((
                [127, 0, 0, 1],
                40000,
            ))));
    }
    if g.name.starts_with("session") {
        req = req.header("cookie", session);
    } else if !g.name.starts_with("noauth") && !g.path.contains("apikey=") {
        req = req.header("X-Api-Key", API_KEY);
    }
    let body = match &g.request_body {
        Some(json) => {
            req = req.header("content-type", "application/json");
            Body::from(json.clone())
        }
        None => Body::empty(),
    };
    let mut response = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    // The recorder (urllib) follows redirects within the application.
    if response.status().is_redirection() {
        if let Some(location) = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
        {
            response = app
                .clone()
                .oneshot(Request::builder().uri(&location).body(Body::empty()).unwrap())
                .await
                .unwrap();
        }
    }
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
    };
    (status, body)
}

#[tokio::test]
async fn lidarr_golden_responses_match() {
    let dir = fixture_dir();
    if !dir.join("lidarr.db").is_file() {
        panic!("no Lidarr fixture at {}", dir.display());
    }
    let root = std::env::temp_dir().join(format!("unarr-lidarr-contract-{}", std::process::id()));
    let state = build_state(&root);
    let goldens = load_goldens(&dir.join("golden"));
    let app = unarr_api::router(state.clone());
    let session = login_cookie(&app).await;
    let mut ids = std::collections::HashMap::new();
    let mut failures = Vec::new();
    let mut checked = 0;
    let only: Vec<String> = std::env::var("UNARR_CONTRACT_ONLY")
        .map(|v| v.split(',').map(str::to_string).collect())
        .unwrap_or_default();
    for g in &goldens {
        if g.method == "sleep" || g.to_mock {
            continue;
        }
        // Every answer names its ids, for the requests after it.
        let id = g
            .body
            .get("id")
            .or_else(|| g.body.get(0).and_then(|first| first.get("id")));
        if let Some(id) = id.and_then(Value::as_i64) {
            ids.insert(g.name.clone(), id);
        }
        if PENDING.contains(&g.name.as_str()) && std::env::var_os("UNARR_CONTRACT_ALL").is_none() {
            continue;
        }
        if !only.is_empty() && !only.iter().any(|p| g.name.starts_with(p.as_str())) {
            continue;
        }
        checked += 1;
        state.set_now(g.recorded_at);
        let mut sent = g.clone();
        sent.path = substitute_ids(&g.path, &ids);
        let (status, body) = send(&app, &sent, &session).await;
        if status.as_u16() != g.status {
            failures.push(format!(
                "{} ({}): status {} expected, {status} got",
                g.name, sent.path, g.status
            ));
            continue;
        }
        let problems = compare(mode(&g.name), &g.body, &body);
        if !problems.is_empty() {
            failures.push(format!(
                "{} ({}):\n    {}",
                g.name,
                sent.path,
                problems.join("\n    ")
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        !only.is_empty() || checked > 100,
        "only {checked} goldens replayed"
    );
    assert!(
        failures.is_empty(),
        "{} of {checked} Lidarr goldens differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// `trackfile` by ids answers as the original's `BasicRepository.Get`:
/// no ids (`unmapped=false` alone) give an empty list, and a missing id
/// the error `album?albumIds=` gives (golden `album-ids-missing`).
#[tokio::test]
async fn trackfile_by_ids_answers_as_the_originals_get() {
    let root = std::env::temp_dir().join(format!("unarr-lidarr-trackfile-{}", std::process::id()));
    let app = unarr_api::router(build_state(&root));
    let golden = |name: &str, path: String| Golden {
        name: name.into(),
        method: "GET".into(),
        to_mock: false,
        path,
        request_body: None,
        status: 200,
        body: Value::Null,
        recorded_at: None,
    };
    let (status, body) = send(
        &app,
        &golden(
            "trackfile-unmapped-false",
            "/api/v1/trackfile?unmapped=false".into(),
        ),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, serde_json::json!([]));

    let (_, files) = send(
        &app,
        &golden("trackfile-by-artist", "/api/v1/trackfile?artistId=27".into()),
        "",
    )
    .await;
    let first = files[0]["id"].as_i64().expect("a file of artist 27");
    let (status, body) = send(
        &app,
        &golden("trackfile-ids", format!("/api/v1/trackfile?trackFileIds={first}")),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().map(Vec::len), Some(1));
    let (status, body) = send(
        &app,
        &golden(
            "trackfile-ids-missing",
            format!("/api/v1/trackfile?trackFileIds={first}&trackFileIds=9999999"),
        ),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["message"], "Expected query to return 2 rows but returned 1");
    let _ = std::fs::remove_dir_all(&root);
}
