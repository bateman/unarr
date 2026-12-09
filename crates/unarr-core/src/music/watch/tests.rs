use std::sync::Arc;
use std::time::Duration;

use super::*;

fn no_dirs(_: &str) -> bool {
    false
}

#[test]
fn paths_are_cleaned_as_the_original_cleans_them() {
    assert_eq!(clean_file_path_basic("/music/A/"), "/music/A");
    assert_eq!(clean_file_path_basic("/music/A ///"), "/music/A");
    assert_eq!(clean_file_path_basic("///"), "/");
    assert_eq!(clean_file_path_basic("/"), "/");
}

#[test]
fn an_extension_is_what_follows_the_last_dot_of_the_name() {
    assert_eq!(extension("/music/A/01.FLAC"), ".FLAC");
    assert_eq!(extension("/music/A.B/01"), "");
    assert_eq!(extension("/music/A/x."), "");
    // As .NET reads it: an artist named with a dot has an "extension".
    assert_eq!(extension("/music/Mr. Bungle"), ". Bungle");
    assert_eq!(directory_name("/music/A"), Some("/music"));
    assert_eq!(directory_name("/music"), Some("/"));
    assert_eq!(directory_name("/"), None);
}

#[test]
fn only_audio_files_and_folders_count() {
    let dirs = |p: &str| p == "/music/A/Album";
    for (path, ignored) in [
        ("/music/A/Album/01.flac", false),
        ("/music/A/Album/01.MP3", false),
        ("/music/A/Album/01.flac.partial~", true),
        ("/music/A/Album/01.flac.backup~", true),
        ("/music/A/Album/cover.jpg", true),
        ("/music/A/Album/lyrics.lrc", true),
        ("/music/A/Album", false),
        // Gone by the time the changes are read: no extension, no folder.
        ("/music/A/Gone", true),
        ("/music/Mr. Bungle", true),
    ] {
        assert_eq!(should_ignore_change(path, &[], &dirs), ignored, "{path}");
    }
}

#[test]
fn what_lidarr_reported_and_the_folders_above_it_are_ignored() {
    let dirs = |_: &str| true;
    let reported = vec![
        "/music/A/Album/01 - One.flac".to_string(),
        "/music/A/Album".to_string(),
    ];
    // The file itself, its folder, the folders above.
    assert!(should_ignore_change(
        "/music/A/Album/01 - One.flac",
        &reported,
        &dirs
    ));
    assert!(should_ignore_change("/music/A/Album", &reported, &dirs));
    assert!(should_ignore_change("/music/A", &reported, &dirs));
    assert!(should_ignore_change("/music", &reported, &dirs));
    // A sibling, or a file in a folder reported, is not.
    assert!(!should_ignore_change(
        "/music/A/Album/02 - Two.flac",
        &reported,
        &dirs
    ));
    assert!(!should_ignore_change("/music/B", &reported, &dirs));
    // A prefix that is not a parent is not.
    assert!(!should_ignore_change("/music/A/Al", &reported, &dirs));
}

#[test]
fn the_changes_map_to_their_root_folders_once_each() {
    let dirs = |p: &str| p.ends_with("Album");
    let changes = vec![
        ("/music/A/Album/01.flac".to_string(), "/music".to_string()),
        ("/music/A/Album/".to_string(), "/music".to_string()),
        ("/music/A/Album/cover.jpg".to_string(), "/other".to_string()),
        ("/classical/B/Album/01.flac".to_string(), "/classical".to_string()),
        ("/music/B/Album/02.mp3".to_string(), "/music".to_string()),
    ];
    assert_eq!(
        folders_to_scan(&changes, &[], &dirs),
        vec!["/music".to_string(), "/classical".to_string()]
    );
    // All of them Lidarr's own: nothing to scan.
    let reported: Vec<String> = vec![
        "/music/A/Album/01.flac".into(),
        "/classical/B/Album/01.flac".into(),
        "/music/B/Album/02.mp3".into(),
    ];
    assert!(folders_to_scan(&changes, &reported, &dirs).is_empty());
    assert!(folders_to_scan(&[], &[], &no_dirs).is_empty());
}

#[test]
fn a_reporter_keeps_paths_only_while_a_watcher_is_alive() {
    let reporter = ChangeReporter::default();
    reporter.report(&["/music/A/01.flac"]);
    assert!(reporter.take().is_empty(), "no watcher: nothing kept");
    reporter.watcher_started();
    reporter.watcher_started();
    reporter.report(&["/music/A/01.flac/", "", "  ", "/music/A/01.flac"]);
    assert_eq!(reporter.take(), vec!["/music/A/01.flac".to_string()]);
    assert!(reporter.take().is_empty(), "taken once");
    reporter.report(&["/music/A"]);
    reporter.watcher_ended();
    assert_eq!(
        reporter.take(),
        vec!["/music/A".to_string()],
        "one watcher still alive"
    );
    reporter.report(&["/music/B"]);
    reporter.watcher_ended();
    assert!(reporter.take().is_empty(), "forgotten with the last watcher");
    reporter.report(&["/music/C"]);
    assert!(reporter.take().is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_debouncer_waits_for_quiet_and_runs_once() {
    let debounce = Arc::new(Debouncer::new(DEBOUNCE));
    let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    {
        let (debounce, runs) = (debounce.clone(), runs.clone());
        tokio::spawn(async move {
            loop {
                debounce.elapsed().await;
                runs.fetch_add(1, Ordering::SeqCst);
            }
        });
    }
    let step = |s: u64| tokio::time::sleep(Duration::from_secs(s));
    // Nothing asked: nothing runs.
    step(120).await;
    assert_eq!(runs.load(Ordering::SeqCst), 0);
    // Each change restarts the 30 seconds.
    debounce.execute();
    step(20).await;
    debounce.execute();
    step(20).await;
    debounce.execute();
    step(29).await;
    assert_eq!(
        runs.load(Ordering::SeqCst),
        0,
        "still within 30 s of the last change"
    );
    step(2).await;
    assert_eq!(runs.load(Ordering::SeqCst), 1);
    step(120).await;
    assert_eq!(runs.load(Ordering::SeqCst), 1, "once for the burst");
    debounce.execute();
    step(31).await;
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

/// A watcher over a fresh in-memory library with `root` as its root
/// folder, the setting as given.
#[cfg(target_os = "linux")]
async fn watcher_on(root: &std::path::Path, on: bool) -> (Arc<RootFolderWatcher>, Arc<CommandQueue>) {
    let db = Db::open_in_memory_for(crate::Personality::Lidarr).unwrap();
    let (path, value) = (
        root.to_string_lossy().into_owned(),
        if on { "True" } else { "False" },
    );
    db.call(move |conn| {
        conn.execute("INSERT INTO root_folders (id, path) VALUES (1, ?1)", [&path])?;
        crate::store::config::set_config(conn, "watchlibraryforchanges", value)
    })
    .await
    .unwrap();
    let queue = Arc::new(
        CommandQueue::open_for(db.clone(), crate::Personality::Lidarr)
            .await
            .unwrap(),
    );
    let watcher = RootFolderWatcher::new(db, queue.clone(), Arc::new(chrono::Utc::now));
    watcher.set_debounce(Duration::from_millis(300));
    (watcher, queue)
}

#[cfg(target_os = "linux")]
fn rescans(queue: &CommandQueue) -> Vec<CommandBody> {
    queue
        .all()
        .into_iter()
        .map(|c| c.body)
        .filter(|b| matches!(b, CommandBody::RescanFolders { .. }))
        .collect()
}

#[cfg(target_os = "linux")]
async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("timed out waiting for {what}");
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_dropped_in_an_album_folder_queues_one_scan_of_its_root_folder() {
    let tmp = std::env::temp_dir().join(format!("unarr-watch-{}-drop", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let album = tmp.join("Artist/Album");
    std::fs::create_dir_all(&album).unwrap();
    let (watcher, queue) = watcher_on(&tmp, true).await;
    watcher.application_started().await;
    let root = tmp.to_string_lossy().into_owned();
    until("the watches", || watcher.watching() == vec![root.clone()]).await;

    // A burst: a new folder, files written in it and next to it, and a
    // cover that does not count.
    let new_album = tmp.join("Artist/Other Album");
    std::fs::create_dir_all(&new_album).unwrap();
    std::fs::write(album.join("01 - One.flac"), b"fLaC").unwrap();
    std::fs::write(new_album.join("01 - Two.mp3"), b"ID3").unwrap();
    std::fs::write(album.join("cover.jpg"), b"jpg").unwrap();
    until("the scan", || !rescans(&queue).is_empty()).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let queued = rescans(&queue);
    assert_eq!(queued.len(), 1, "{queued:?}");
    assert_eq!(watcher.scans_queued(), 1);
    match &queued[0] {
        CommandBody::RescanFolders {
            folders,
            filter,
            add_new_artists,
            artist_ids,
        } => {
            assert_eq!(folders.as_deref(), Some(&[root.clone()][..]));
            assert_eq!(filter, "known");
            assert!(*add_new_artists);
            assert!(artist_ids.is_none());
        }
        other => panic!("{other:?}"),
    }

    // What Lidarr reported changing is ignored.
    let reporter = watcher.reporter();
    let file = album.join("02 - Three.flac");
    reporter.report(&[file.to_string_lossy().as_ref()]);
    std::fs::write(&file, b"fLaC").unwrap();
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(watcher.scans_queued(), 1, "Lidarr's own change queued a scan");

    // Turned off: the watches go, and nothing more is queued.
    let db = watcher.db.clone();
    db.call(|conn| crate::store::config::set_config(conn, "watchlibraryforchanges", "False"))
        .await
        .unwrap();
    watcher.config_saved().await;
    assert!(watcher.watching().is_empty());
    std::fs::write(album.join("03 - Four.flac"), b"fLaC").unwrap();
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(watcher.scans_queued(), 1);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn watching_follows_the_setting_and_the_root_folders() {
    let tmp = std::env::temp_dir().join(format!("unarr-watch-{}-setting", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("A")).unwrap();
    let other = tmp.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let (watcher, _queue) = watcher_on(&tmp.join("A"), false).await;
    watcher.application_started().await;
    // Off: a root folder added is not watched.
    watcher.root_folder_created(&other.to_string_lossy());
    assert!(watcher.watching().is_empty());
    assert!(watcher.watchers.lock().recover().is_empty());
    // On: the root folders in the library are.
    let db = watcher.db.clone();
    db.call(|conn| crate::store::config::set_config(conn, "watchlibraryforchanges", "True"))
        .await
        .unwrap();
    watcher.config_saved().await;
    let a = tmp.join("A").to_string_lossy().into_owned();
    until("the watches", || watcher.watching() == vec![a.clone()]).await;
    // A root folder added, then removed.
    let o = other.to_string_lossy().into_owned();
    watcher.root_folder_created(&o);
    until("the second root folder", || watcher.watching().contains(&o)).await;
    watcher.root_folder_deleted(&o);
    assert_eq!(watcher.watching(), vec![a.clone()]);
    // A save that leaves the setting as it was changes nothing.
    watcher.config_saved().await;
    assert_eq!(watcher.watching(), vec![a]);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_root_folder_that_cannot_be_watched_is_logged_and_left() {
    let tmp = std::env::temp_dir().join(format!("unarr-watch-{}-missing", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let (watcher, _queue) = watcher_on(&tmp, true).await;
    watcher.application_started().await;
    until("the failed watcher to end", || {
        watcher.watchers.lock().recover().is_empty()
    })
    .await;
    assert!(watcher.watching().is_empty());
    // The setting is on but nothing watches: what Lidarr reports is not
    // kept, since no scan would ever take it.
    watcher.reporter().report(&["/music/A/01.flac"]);
    assert!(watcher.reporter.take().is_empty());
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn folders_made_moved_and_filled_after_the_start_are_watched() {
    let tmp = std::env::temp_dir().join(format!("unarr-watch-{}-tree", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("A")).unwrap();
    let (watcher, _queue) = watcher_on(&tmp, true).await;
    watcher.application_started().await;
    let root = tmp.to_string_lossy().into_owned();
    until("the watches", || watcher.watching() == vec![root.clone()]).await;
    // Each step waits for its scan, so that the watches the step before
    // added are in place.
    std::fs::create_dir_all(tmp.join("A/New/CD1")).unwrap();
    until("a new folder and its disc folder", || watcher.scans_queued() == 1).await;
    std::fs::write(tmp.join("A/New/CD1/x.flac"), b"fLaC").unwrap();
    until("a file in the new disc folder", || watcher.scans_queued() == 2).await;
    std::fs::rename(tmp.join("A/New"), tmp.join("A/Renamed")).unwrap();
    until("the folder renamed", || watcher.scans_queued() == 3).await;
    std::fs::write(tmp.join("A/Renamed/CD1/y.flac"), b"fLaC").unwrap();
    until("a file in the renamed folder", || watcher.scans_queued() == 4).await;
    let _ = std::fs::remove_dir_all(&tmp);
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_overflow_scans_its_root_folder_whatever_was_reported() {
    let tmp = std::env::temp_dir().join(format!("unarr-watch-{}-overflow", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("A")).unwrap();
    let (watcher, queue) = watcher_on(&tmp, true).await;
    watcher.application_started().await;
    let root = tmp.to_string_lossy().into_owned();
    until("the watches", || watcher.watching() == vec![root.clone()]).await;
    // Lidarr reported a change under the root folder in the same window,
    // which hides the root folder's own entry from the ignore rules.
    watcher
        .reporter()
        .report(&[tmp.join("A/01.flac").to_string_lossy().as_ref()]);
    watcher.overflowed(&root);
    until("the scan", || watcher.scans_queued() == 1).await;
    match &rescans(&queue)[..] {
        [CommandBody::RescanFolders { folders, .. }] => {
            assert_eq!(folders.as_deref(), Some(&[root][..]))
        }
        other => panic!("{other:?}"),
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_watch_table_is_worded_as_dotnet_words_it() {
    let (message, exception) = linux::describe(
        &std::io::Error::from_raw_os_error(libc::ENOSPC),
        std::path::Path::new("/music/A"),
    );
    assert!(
        message.starts_with("The configured user limit (")
            && message.ends_with(
                ") on the number of inotify watches has been reached, or the operating system failed to allocate a required resource."
            ),
        "{message}"
    );
    assert_eq!(exception, "System.IO.IOException");
}
