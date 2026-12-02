//! Contract tests of the Prowlarr personality: replay the requests recorded
//! from the real Prowlarr 3.1.0 (`tests/fixtures/prowlarr/golden/`) against
//! Unarr on the imported fixture and compare status and JSON body.
//!
//! The comparison modes are those of the Sonarr and Radarr replays
//! (`tests/common`). Milestone 5a is read-only: no runtime, no mock. The
//! indexer definitions are the pinned copy `make ui` leaves in
//! `crates/unarr-core/definitions/prowlarr`, which the recording's original
//! read from its `Definitions` folder.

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

/// Goldens recorded and not implemented yet, taken out of this list as the
/// work lands.
const PENDING: &[&str] = &[];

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
        "noauth-initialize-json" | "noauth-ui-root" | "noauth-login" => Mode::Html,
        // A refused query: the trace id is the request's.
        "history-successful-invalid"
        | "history-event-type-name"
        | "history-indexer-ids-invalid"
        | "history-since-event-undefined"
        | "history-indexer-limit-invalid" => Mode::Exact(&["traceId"]),
        // The original's exception names its stack.
        n if n.ends_with("-404") => Mode::Exact(&["description"]),
        // The scheduled tasks' clocks are the recording's start.
        "system-task" | "system-task-1" | "system-task-7" | "signalr-negotiate" => Mode::Shape,
        // Each program logs its own lines.
        "log" => Mode::ShapeWithout(&["exception", "exceptionType"]),
        "update" => Mode::InstalledUpdate,
        // Prowlarr builds `contentsUrl` from a route that no longer exists
        // (`/api/v1//prowlarr.txt`), as Radarr does.
        "log-file" => Mode::Multiset(&["lastWriteTime", "contentsUrl", "id"]),
        // The original lists the definitions in the order its folder reads
        // them (`DirectoryInfo.GetFiles`), which no other folder repeats.
        "indexer-schema" => Mode::Multiset(&[]),
        _ => Mode::Exact(&[]),
    }
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/prowlarr")
}

fn build_state(root: &Path) -> AppState {
    let dir = fixture_dir();
    let db = Db::open_in_memory_for(Personality::Prowlarr).expect("in-memory db");
    unarr_import::prowlarr::import(&dir.join("prowlarr.db"), &db).expect("import fixture");
    let host = unarr_import::config_xml::read(&dir.join("config.xml"), Personality::Prowlarr.default_port())
        .expect("config.xml");
    let settings = Settings::from_host_config(host, Personality::Prowlarr);
    let app_data = root.join("appdata");
    let logs_dir = app_data.join("logs");
    std::fs::create_dir_all(&logs_dir).expect("app data");
    std::fs::write(logs_dir.join("prowlarr.txt"), "").expect("log file");
    let runtime = RuntimeInfo::detect(app_data);
    let logs = LogBuffer::new();
    logs.push("info", "unarr", "contract test".into(), None);
    AppState::new(Personality::Prowlarr, db, settings, runtime, logs)
}

async fn send(app: &axum::Router, g: &Golden, session: &str) -> (StatusCode, Value) {
    let mut req = Request::builder().method(g.method.as_str()).uri(&g.path);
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
    // The recorder (urllib) follows redirects; do the same, once.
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
async fn prowlarr_golden_responses_match() {
    let root = std::env::temp_dir().join(format!("unarr-prowlarr-contract-{}", std::process::id()));
    let state = build_state(&root);
    let goldens = load_goldens(&fixture_dir().join("golden"));
    state.start_runtime().await.expect("the runtime");
    let app = unarr_api::router(state.clone());
    let session = login_cookie(&app).await;
    let mut failures = Vec::new();
    let mut checked = 0;
    // `UNARR_CONTRACT_ONLY=prefix,prefix` replays part of the list.
    let only: Vec<String> = std::env::var("UNARR_CONTRACT_ONLY")
        .map(|v| v.split(',').map(str::to_string).collect())
        .unwrap_or_default();
    for g in &goldens {
        if PENDING.contains(&g.name.as_str()) && std::env::var_os("UNARR_CONTRACT_ALL").is_none() {
            continue;
        }
        if !only.is_empty() && !only.iter().any(|p| g.name.starts_with(p.as_str())) {
            continue;
        }
        checked += 1;
        state.set_now(g.recorded_at);
        let (status, body) = send(&app, g, &session).await;
        // `UNARR_CONTRACT_DUMP=name,name` prints what Unarr answered.
        if std::env::var("UNARR_CONTRACT_DUMP")
            .map(|v| v.split(',').any(|n| n == g.name))
            .unwrap_or(false)
        {
            eprintln!(
                "--- {} answered {status}:\n{}",
                g.name,
                serde_json::to_string_pretty(&body).unwrap_or_default()
            );
        }
        if status.as_u16() != g.status {
            failures.push(format!(
                "{}: status {} expected, {} got",
                g.name, g.status, status
            ));
            continue;
        }
        let problems = compare(mode(&g.name), &g.body, &body);
        if !problems.is_empty() {
            failures.push(format!(
                "{} ({} {}):\n    {}",
                g.name,
                g.method,
                g.path,
                problems.join("\n    ")
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        failures.is_empty(),
        "{} of {checked} Prowlarr goldens differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
