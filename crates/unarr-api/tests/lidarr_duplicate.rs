//! A byte-identical copy of a mapped file, put next to it and scanned,
//! does not take the track from the original, so that deleting the copy
//! leaves the track with its file. Lidarr 3.1.6.5079 lets the copy take
//! the track and loses it once the copy is gone (`docs/phase-6-lidarr.md`,
//! "A copy of a mapped file").

use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use unarr_api::{AppState, LogBuffer, RuntimeInfo, Settings};
use unarr_core::{Db, Personality};

const API_KEY: &str = "0123456789abcdef0123456789abcdef";
const ARTIST: i64 = 27;
const ALBUM: i64 = 1344;
/// Track 1 of the album's monitored release, "The Fallen".
const TRACK: i64 = 229235;
/// The release's four tracks and their clips.
const TRACKS: [(i64, &str); 4] = [
    (
        229235,
        "Franz Ferdinand - Remixes - 01 - The Fallen (Ruined by Justice).mp3",
    ),
    (
        229236,
        "Franz Ferdinand - Remixes - 02 - I’m Your Villain (Remixed by Lindstrom).mp3",
    ),
    (
        229237,
        "Franz Ferdinand - Remixes - 03 - Do You Want To (Erol Alkan’s Glam Racket).mp3",
    ),
    (
        229238,
        "Franz Ferdinand - Remixes - 04 - Outsiders (Remixed by Isolée).mp3",
    ),
];
const RELEASE: i64 = 13520;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

fn build_state(root: &Path) -> AppState {
    let dir = fixture_dir().join("lidarr");
    let db = Db::open_in_memory_for(Personality::Lidarr).expect("in-memory db");
    unarr_import::lidarr::import(&dir.join("lidarr.db"), &db).expect("import fixture");
    db.call_blocking(|conn| unarr_core::music::defaults::ensure(conn))
        .expect("the start's defaults");
    let host = unarr_import::config_xml::read(&dir.join("config.xml"), Personality::Lidarr.default_port())
        .expect("config.xml");
    let settings = Settings::from_host_config(host, Personality::Lidarr);
    let app_data = root.join("appdata");
    std::fs::create_dir_all(app_data.join("logs")).expect("app data");
    let mut runtime = RuntimeInfo::detect(app_data.clone());
    runtime.media_cover_dir = app_data.join("MediaCover");
    AppState::new(Personality::Lidarr, db, settings, runtime, LogBuffer::new())
}

async fn call(app: &axum::Router, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header("X-Api-Key", API_KEY)
        .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((
            [127, 0, 0, 1],
            40000,
        ))));
    let body = match body {
        Some(json) => {
            req = req.header("content-type", "application/json");
            Body::from(json.to_string())
        }
        None => Body::empty(),
    };
    let response = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn track_file_of(state: &AppState) -> Option<String> {
    state
        .db()
        .call(|conn| {
            Ok(conn
                .query_row(
                    "SELECT f.path FROM tracks t JOIN track_files f ON f.id = t.track_file_id WHERE t.id = ?1",
                    [TRACK],
                    |r| r.get::<_, String>(0),
                )
                .ok())
        })
        .await
        .unwrap()
}

async fn settle(state: &AppState) {
    let runtime = state.commands().unwrap();
    tokio::time::timeout(Duration::from_secs(60), runtime.wait_idle())
        .await
        .expect("commands finish within a minute");
    tokio::time::timeout(Duration::from_secs(60), runtime.flush_events())
        .await
        .expect("the hub relay catches up");
}

async fn rescan(app: &axum::Router, state: &AppState, music: &str) {
    let (status, answer) = call(
        app,
        "POST",
        "/api/v1/command",
        Some(json!({"name": "RescanFolders", "folders": [music], "filter": "known"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    settle(state).await;
}

async fn unmapped_rows(state: &AppState) -> Vec<String> {
    state
        .db()
        .call(|conn| {
            let mut stmt = conn.prepare(
                "SELECT f.path FROM track_files f
                  WHERE NOT EXISTS (SELECT 1 FROM tracks t WHERE t.track_file_id = f.id) ORDER BY f.path",
            )?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        })
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_copy_of_a_mapped_file_does_not_take_its_track() {
    let root = std::env::temp_dir().join(format!("unarr-lidarr-dup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let music = root.join("music");
    let downloads = root.join("downloads/remixes");
    std::fs::create_dir_all(music.join("Franz Ferdinand")).unwrap();
    std::fs::create_dir_all(&downloads).unwrap();
    let mock = unarr_mock::Mock::start_with(
        unarr_mock::fixtures_dir(),
        0,
        unarr_mock::MockDirs {
            downloads: Some(root.join("downloads")),
            tv: None,
            movies: None,
            music: Some(music.clone()),
        },
    )
    .await
    .expect("a mock on a free port");
    let state = build_state(&root);
    state.set_metadata_upstreams(unarr_core::metadata::Upstreams::mock(&mock.url()));
    let music_text = music.to_string_lossy().into_owned();
    state
        .db()
        .call(move |conn| {
            for table in ["root_folders", "artists"] {
                conn.execute(
                    &format!("UPDATE {table} SET path = ?1 || substr(path, 7) WHERE path LIKE '/music%'"),
                    [&music_text],
                )?;
            }
            conn.execute_batch("UPDATE tracks SET track_file_id = 0; DELETE FROM track_files;")?;
            // The clips last 6 s: within the 10 s grace of the tracks'
            // lengths, the copy and the original tie for the track.
            conn.execute(
                "UPDATE tracks SET duration = 6000 WHERE album_release_id = ?1",
                [RELEASE],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    state.start_runtime().await.expect("the runtime");
    let runtime = state.commands().unwrap().clone();
    if let Some(watching) = runtime.root_folder_watching() {
        // The scans below are queued by hand.
        watching.set_debounce(Duration::from_secs(86_400));
    }
    let app = unarr_api::router(state.clone());
    let music_text = music.to_string_lossy().into_owned();

    // The whole release mapped, so that a file left over has no track.
    let mut files = Vec::new();
    for (track, name) in TRACKS {
        let source = downloads.join(name);
        std::fs::copy(fixture_dir().join("music/tagged").join(name), &source).unwrap();
        files.push(json!({
            "path": source.to_string_lossy(),
            "artistId": ARTIST,
            "albumId": ALBUM,
            "albumReleaseId": RELEASE,
            "trackIds": [track],
            "quality": {"quality": {"id": 22, "name": "MP3-128"}, "revision": {"version": 1, "real": 0, "isRepack": false}},
            "indexerFlags": 0,
            "disableReleaseSwitching": false
        }));
    }
    let (status, answer) = call(
        &app,
        "POST",
        "/api/v1/command",
        Some(json!({
            "name": "ManualImport",
            "importMode": "copy",
            "replaceExistingFiles": false,
            "files": files
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    settle(&state).await;
    assert!(unmapped_rows(&state).await.is_empty());
    let original = track_file_of(&state).await.expect("the import");

    // A byte-identical copy next to it, then a scan of the root folder.
    let copy = Path::new(&original).with_file_name("01 - The Fallen (copy).mp3");
    std::fs::copy(&original, &copy).unwrap();
    rescan(&app, &state, &music_text).await;
    assert_eq!(track_file_of(&state).await.as_deref(), Some(original.as_str()));
    assert_eq!(
        unmapped_rows(&state).await,
        vec![copy.to_string_lossy().into_owned()]
    );

    // The copy deleted, then a scan: the track keeps the original.
    std::fs::remove_file(&copy).unwrap();
    rescan(&app, &state, &music_text).await;
    assert_eq!(track_file_of(&state).await.as_deref(), Some(original.as_str()));
    assert!(unmapped_rows(&state).await.is_empty());

    // The other way round: the original deleted, the copy kept. The scan
    // that drops the original's row reads the copy again, and it takes
    // the track.
    let copy = Path::new(&original).with_file_name("01 - The Fallen (copy).mp3");
    std::fs::copy(&original, &copy).unwrap();
    rescan(&app, &state, &music_text).await;
    assert_eq!(track_file_of(&state).await.as_deref(), Some(original.as_str()));
    std::fs::remove_file(&original).unwrap();
    rescan(&app, &state, &music_text).await;
    assert_eq!(
        track_file_of(&state).await.as_deref(),
        Some(copy.to_string_lossy().as_ref())
    );
    assert!(unmapped_rows(&state).await.is_empty());
    std::fs::rename(&copy, &original).unwrap();
    rescan(&app, &state, &music_text).await;
    assert_eq!(track_file_of(&state).await.as_deref(), Some(original.as_str()));

    // A better file of the same track put next to it is not a copy: it
    // takes the track, as in Lidarr.
    let flac = Path::new(&original).with_file_name("01 - The Fallen.flac");
    std::fs::copy(fixture_dir().join("music/formats/01.flac"), &flac).unwrap();
    rescan(&app, &state, &music_text).await;
    assert_eq!(
        track_file_of(&state).await.as_deref(),
        Some(flac.to_string_lossy().as_ref())
    );
    std::fs::remove_file(&flac).unwrap();
    rescan(&app, &state, &music_text).await;

    // A rename from outside is not a copy: the old path is gone, and the
    // file under its new name takes the track.
    let renamed = Path::new(&original).with_file_name("01 - The Fallen.mp3");
    std::fs::rename(&original, &renamed).unwrap();
    rescan(&app, &state, &music_text).await;
    assert_eq!(
        track_file_of(&state).await.as_deref(),
        Some(renamed.to_string_lossy().as_ref())
    );
    assert!(unmapped_rows(&state).await.is_empty());
    let _ = std::fs::remove_dir_all(&root);
}
