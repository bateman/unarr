//! Lidarr's root folder watching end to end: a library under a temporary
//! root folder, the watcher on (the fixture's setting), an import by
//! Unarr that queues no scan, then files changed from outside, each
//! followed by one scan of the root folder with its hub messages and no
//! history, as the original's `RescanFolders` (`filter: known`) does.

use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use unarr_api::{AppState, LogBuffer, RuntimeInfo, Settings};
use unarr_core::commands::CommandBody;
use unarr_core::{Db, Personality};

const API_KEY: &str = "0123456789abcdef0123456789abcdef";
const ARTIST: i64 = 27;
const ALBUM: i64 = 1344;
/// Track 1 of the album's monitored release, "The Fallen".
const TRACK: i64 = 229235;
const RELEASE: i64 = 13520;
const DEBOUNCE: Duration = Duration::from_millis(700);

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

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}

/// The hub's messages since the last call, as `name action id=…`, a
/// command by its name once it ended.
fn heard(hub: &mut tokio::sync::broadcast::Receiver<Value>) -> Vec<String> {
    let mut keys = Vec::new();
    while let Ok(m) = hub.try_recv() {
        let name = m["name"].as_str().unwrap_or("");
        let resource = &m["body"]["resource"];
        let action = m["body"]["action"].as_str().unwrap_or("");
        match name {
            "command" if resource["status"] == "completed" => keys.push(format!(
                "command {} completed",
                resource["name"].as_str().unwrap_or("")
            )),
            "command" => {}
            _ => keys.push(format!("{name} {action} id={}", resource["id"])),
        }
    }
    keys
}

async fn history_total(app: &axum::Router) -> i64 {
    let (status, page) = call(app, "GET", "/api/v1/history?page=1&pageSize=50", None).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page["totalRecords"].as_i64().expect("totalRecords")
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

/// The scans the runtime ran, with what they asked.
fn rescans(state: &AppState) -> Vec<CommandBody> {
    state
        .commands()
        .unwrap()
        .queue()
        .all()
        .into_iter()
        .map(|c| c.body)
        .filter(|b| matches!(b, CommandBody::RescanFolders { .. }))
        .collect()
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_from_outside_scans_the_root_folder_once_and_unarrs_own_import_none() {
    let root = std::env::temp_dir().join(format!("unarr-lidarr-watch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let music = root.join("music");
    let downloads = root.join("downloads/remixes");
    let artist = music.join("Franz Ferdinand");
    std::fs::create_dir_all(&artist).unwrap();
    std::fs::create_dir_all(&downloads).unwrap();
    // A file the library does not know, so that the root folder is never
    // empty: the original's scan of an empty folder stops there ("Scan
    // folder … is empty.") and drops no row.
    std::fs::create_dir_all(music.join("Other")).unwrap();
    std::fs::write(music.join("Other/placeholder.mp3"), b"not audio").unwrap();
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
            // A library of no file: a scan of the root folder then has
            // only this test's to read.
            conn.execute_batch("UPDATE tracks SET track_file_id = 0; DELETE FROM track_files;")?;
            Ok(())
        })
        .await
        .unwrap();
    state.start_runtime().await.expect("the runtime");
    let runtime = state.commands().unwrap().clone();
    let watching = runtime.root_folder_watching().expect("Lidarr's watcher").clone();
    watching.set_debounce(DEBOUNCE);
    let music_text = music.to_string_lossy().into_owned();
    until("the root folder's watches", || {
        watching.watching() == vec![music_text.clone()]
    })
    .await;
    let app = unarr_api::router(state.clone());
    let mut hub = state.hub().subscribe();

    // Unarr's own import into the library: no scan follows.
    let source = downloads.join("01 - The Fallen.flac");
    std::fs::copy(fixture_dir().join("music/formats/01.flac"), &source).unwrap();
    let (status, answer) = call(
        &app,
        "POST",
        "/api/v1/command",
        Some(json!({
            "name": "ManualImport",
            "importMode": "copy",
            "replaceExistingFiles": false,
            "files": [{
                "path": source.to_string_lossy(),
                "artistId": ARTIST,
                "albumId": ALBUM,
                "albumReleaseId": RELEASE,
                "trackIds": [TRACK],
                "quality": {"quality": {"id": 6, "name": "FLAC"}, "revision": {"version": 1, "real": 0, "isRepack": false}},
                "indexerFlags": 0,
                "disableReleaseSwitching": false
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    settle(&state).await;
    let imported = track_file_of(&state).await.expect("the import");
    assert!(
        imported.starts_with(&format!("{}/", artist.display())),
        "{imported}"
    );
    tokio::time::sleep(DEBOUNCE * 4).await;
    settle(&state).await;
    assert_eq!(watching.scans_queued(), 0, "Unarr's own import queued a scan");
    assert!(rescans(&state).is_empty());
    let history = history_total(&app).await;
    let _ = heard(&mut hub);

    // From outside: the file removed. One scan of the root folder, its
    // row dropped, no history.
    std::fs::remove_file(&imported).unwrap();
    until("the scan", || watching.scans_queued() == 1).await;
    settle(&state).await;
    tokio::time::sleep(DEBOUNCE * 2).await;
    settle(&state).await;
    assert_eq!(watching.scans_queued(), 1, "one scan for the change");
    let scans = rescans(&state);
    assert_eq!(scans.len(), 1, "{scans:?}");
    match &scans[0] {
        CommandBody::RescanFolders {
            folders,
            filter,
            add_new_artists,
            artist_ids,
        } => {
            assert_eq!(folders.as_deref(), Some(&[music_text.clone()][..]));
            assert_eq!(filter, "known");
            assert!(*add_new_artists);
            assert!(artist_ids.is_none());
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(track_file_of(&state).await, None);
    assert_eq!(history_total(&app).await, history, "a scan writes no history");
    let keys = heard(&mut hub);
    let ended = keys
        .iter()
        .filter(|k| *k == "command RescanFolders completed")
        .count();
    assert_eq!(ended, 1, "{keys:?}");
    for want in [
        "trackfile deleted".to_string(),
        format!("album updated id={ALBUM}"),
        format!("artist updated id={ARTIST}"),
    ] {
        assert!(
            keys.iter().any(|k| k.starts_with(&want)),
            "{want} not in {keys:?}"
        );
    }

    // From outside: a file added under the artist's folder. One more
    // scan, the file taken in where it is, no history.
    let album = artist.join("Remixes");
    std::fs::create_dir_all(&album).unwrap();
    let added = album.join("01 - The Fallen.flac");
    std::fs::copy(fixture_dir().join("music/formats/01.flac"), &added).unwrap();
    until("the second scan", || watching.scans_queued() == 2).await;
    settle(&state).await;
    tokio::time::sleep(DEBOUNCE * 2).await;
    settle(&state).await;
    assert_eq!(watching.scans_queued(), 2);
    assert_eq!(
        track_file_of(&state).await.as_deref(),
        Some(added.to_string_lossy().as_ref())
    );
    assert_eq!(history_total(&app).await, history, "a scan writes no history");
    let keys = heard(&mut hub);
    let ended = keys
        .iter()
        .filter(|k| *k == "command RescanFolders completed")
        .count();
    assert_eq!(ended, 1, "{keys:?}");
    for want in [
        // `TrackFileAddedEvent` is broadcast as `updated` by the original.
        "trackfile updated".to_string(),
        format!("track updated id={TRACK}"),
        format!("album updated id={ALBUM}"),
        format!("artist updated id={ARTIST}"),
    ] {
        assert!(
            keys.iter().any(|k| k.starts_with(&want)),
            "{want} not in {keys:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}
