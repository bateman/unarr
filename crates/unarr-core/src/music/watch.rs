//! Lidarr's `RootFolderWatchingService`: with "Watch Root Folders for
//! file changes" on (`WatchLibraryForChanges`), each root folder is
//! watched with all its subfolders. The changes are gathered until 30
//! seconds pass without another, then one `RescanFolders` of the root
//! folders they fell in is queued (`filter: known`, artists added as
//! found), as the original queues it. Changes Lidarr makes itself, while
//! it imports, renames, writes tags or moves an artist, are reported
//! before they are made and ignored.
//!
//! The original's `FileSystemWatcher` is inotify on Linux, one instance
//! per root folder and one watch per folder in it; so is this. A watch
//! that cannot be added is logged as the original logs it, and stops the
//! watching of that root folder, never anything else.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use crate::commands::{CommandBody, CommandPriority, CommandQueue, CommandTrigger};
use crate::db::Db;
use crate::sync::Recover;

/// `DEBOUNCE_TIMEOUT_SECONDS`.
pub const DEBOUNCE: Duration = Duration::from_secs(30);

/// The logger the original's lines carry.
const LOGGER: &str = "RootFolderWatchingService";

/// `CleanFilePathBasic`, on Linux.
pub fn clean_file_path_basic(path: &str) -> String {
    if path.trim_end_matches('/').is_empty() {
        return "/".into();
    }
    path.trim_end_matches('/')
        .trim_matches(|c| c == '\\' || c == ' ')
        .to_string()
}

/// `Path.GetExtension`: from the last dot of the last segment, empty
/// when there is none or the name ends with it.
fn extension(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => &name[i..],
        _ => "",
    }
}

/// `Path.GetDirectoryName` of a rooted path; `None` for the root.
fn directory_name(path: &str) -> Option<&str> {
    match path.rfind('/') {
        Some(0) if path.len() > 1 => Some("/"),
        Some(0) | None => None,
        Some(i) => Some(&path[..i]),
    }
}

/// `ShouldIgnoreChange`: partial and backup copies, files that are not
/// audio, paths that are neither (no extension and no folder there), and
/// whatever Lidarr reported changing itself, the folders above it
/// included.
pub fn should_ignore_change(clean_path: &str, ignored: &[String], is_dir: &dyn Fn(&str) -> bool) -> bool {
    let cleaned = clean_file_path_basic(clean_path);
    if clean_path.ends_with(".partial~") || clean_path.ends_with(".backup~") {
        return true;
    }
    let ext = extension(&cleaned);
    if ext.trim().is_empty() && !is_dir(&cleaned) {
        return true;
    }
    if !ext.trim().is_empty() && !crate::music::import::decide::is_audio_file(&cleaned) {
        return true;
    }
    // The original compares the strings, without the disk: a parent of a
    // path reported, or the folder of one, is ignored with it.
    let below = format!("{cleaned}/");
    ignored
        .iter()
        .any(|i| i == &cleaned || i.starts_with(&below) || directory_name(i) == Some(cleaned.as_str()))
}

/// `ScanPending`'s choice: the root folders of the changes not ignored,
/// each once, in the order first met.
pub fn folders_to_scan(
    changes: &[(String, String)],
    ignored: &[String],
    is_dir: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let mut folders: Vec<String> = Vec::new();
    for (path, root) in changes {
        let path = clean_file_path_basic(path);
        if should_ignore_change(&path, ignored, is_dir) {
            tracing::trace!(target: LOGGER, "Ignoring change to {path}");
        } else {
            tracing::trace!(target: LOGGER, "Actioning change to {path}");
            if !folders.contains(root) {
                folders.push(root.clone());
            }
        }
    }
    folders
}

/// `ReportFileSystemChangeBeginning`: what the import, the rename, the
/// tag writing and the artist moves call before they touch the library.
/// Held by them and by the watcher. The paths are kept only while at
/// least one root folder's watcher is alive (starting or watching): with
/// none, nothing would ever take them, so a reporter not tied to a
/// watcher, or whose watchers all ended (the setting off, a watch that
/// failed, a panic), keeps nothing.
#[derive(Clone, Default)]
pub struct ChangeReporter(Arc<ReporterInner>);

#[derive(Default)]
struct ReporterInner {
    /// The root folders' watchers alive.
    live: std::sync::atomic::AtomicUsize,
    /// `_tempIgnoredPaths`.
    paths: Mutex<HashMap<String, u32>>,
}

impl std::fmt::Debug for ChangeReporter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChangeReporter")
            .field("live", &self.0.live.load(Ordering::Relaxed))
            .finish()
    }
}

impl ChangeReporter {
    pub fn report<S: AsRef<str>>(&self, paths: &[S]) {
        // Under the lock, so that a path cannot land after the last
        // watcher cleared them.
        let mut kept = self.0.paths.lock().recover();
        if self.0.live.load(Ordering::SeqCst) == 0 {
            return;
        }
        for path in paths.iter().map(AsRef::as_ref).filter(|p| !p.trim().is_empty()) {
            tracing::trace!(target: LOGGER, "reporting start of change to {path}");
            *kept.entry(clean_file_path_basic(path)).or_insert(0) += 1;
        }
    }

    /// The paths reported since the last call, forgotten.
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.paths.lock().recover())
            .into_keys()
            .collect()
    }

    /// A root folder's watcher started.
    fn watcher_started(&self) {
        self.0.live.fetch_add(1, Ordering::SeqCst);
    }

    /// A root folder's watcher ended; with the last one, the paths go.
    fn watcher_ended(&self) {
        let mut kept = self.0.paths.lock().recover();
        if self.0.live.fetch_sub(1, Ordering::SeqCst) == 1 {
            kept.clear();
        }
    }
}

/// `Debouncer(ScanPending, 30 s, executeRestartsTimer: true)`: the action
/// runs once the delay has passed since the last `execute`. Waiting costs
/// nothing: the loop sleeps on a notification until something comes.
struct Debouncer {
    delay: Mutex<Duration>,
    deadline: Mutex<Option<tokio::time::Instant>>,
    wake: tokio::sync::Notify,
}

impl Debouncer {
    fn new(delay: Duration) -> Debouncer {
        Debouncer {
            delay: Mutex::new(delay),
            deadline: Mutex::new(None),
            wake: tokio::sync::Notify::new(),
        }
    }

    fn execute(&self) {
        let delay = *self.delay.lock().recover();
        *self.deadline.lock().recover() = Some(tokio::time::Instant::now() + delay);
        self.wake.notify_one();
    }

    /// Wait until the delay has passed since the last `execute`.
    async fn elapsed(&self) {
        loop {
            let deadline = *self.deadline.lock().recover();
            match deadline {
                None => self.wake.notified().await,
                Some(at) if at <= tokio::time::Instant::now() => {
                    *self.deadline.lock().recover() = None;
                    return;
                }
                Some(at) => {
                    tokio::select! {
                        _ = tokio::time::sleep_until(at) => {}
                        _ = self.wake.notified() => {}
                    }
                }
            }
        }
    }
}

/// A root folder's watcher: its task, and whether its watches are in
/// place.
struct Watch {
    id: u64,
    task: tokio::task::JoinHandle<()>,
    ready: bool,
}

/// Drops a watcher's entry when its task ends, however it ends.
struct Ended {
    service: Arc<RootFolderWatcher>,
    root: String,
    id: u64,
}

impl Drop for Ended {
    fn drop(&mut self) {
        {
            let mut watchers = self.service.watchers.lock().recover();
            if watchers.get(&self.root).is_some_and(|w| w.id == self.id) {
                watchers.remove(&self.root);
            }
        }
        self.service.reporter.watcher_ended();
    }
}

/// The service: the watches of the root folders, the changes gathered,
/// the scan queued.
pub struct RootFolderWatcher {
    db: Db,
    queue: Arc<CommandQueue>,
    clock: crate::commands::executor::Clock,
    reporter: ChangeReporter,
    /// `_watchForChanges`, as the last start or save read it.
    watch_for_changes: AtomicBool,
    /// `_fileSystemWatchers`: the task of each root folder watched.
    watchers: Mutex<HashMap<String, Watch>>,
    /// The number of the next watcher started.
    next_watch: std::sync::atomic::AtomicU64,
    /// `_changedPaths`: each path with the root folder it fell in.
    changed: Mutex<HashMap<String, String>>,
    /// Root folders whose events overflowed since the last scan: scanned
    /// whatever was reported meanwhile.
    overflowed: Mutex<Vec<String>>,
    debounce: Debouncer,
    /// How many scans the changes queued.
    scans: std::sync::atomic::AtomicUsize,
    me: Weak<RootFolderWatcher>,
}

impl RootFolderWatcher {
    pub fn new(db: Db, queue: Arc<CommandQueue>, clock: crate::commands::executor::Clock) -> Arc<Self> {
        Arc::new_cyclic(|me| RootFolderWatcher {
            db,
            queue,
            clock,
            reporter: ChangeReporter::default(),
            watch_for_changes: AtomicBool::new(false),
            watchers: Mutex::new(HashMap::new()),
            next_watch: std::sync::atomic::AtomicU64::new(1),
            changed: Mutex::new(HashMap::new()),
            overflowed: Mutex::new(Vec::new()),
            debounce: Debouncer::new(DEBOUNCE),
            scans: std::sync::atomic::AtomicUsize::new(0),
            me: me.clone(),
        })
    }

    pub fn reporter(&self) -> ChangeReporter {
        self.reporter.clone()
    }

    /// The debounce's delay; tests shorten it.
    pub fn set_debounce(&self, delay: Duration) {
        *self.debounce.delay.lock().recover() = delay;
    }

    /// How many scans the changes queued since the start.
    pub fn scans_queued(&self) -> usize {
        self.scans.load(Ordering::SeqCst)
    }

    /// The root folders whose watches are in place.
    pub fn watching(&self) -> Vec<String> {
        let mut ready: Vec<String> = self
            .watchers
            .lock()
            .recover()
            .iter()
            .filter(|(_, w)| w.ready)
            .map(|(root, _)| root.clone())
            .collect();
        ready.sort();
        ready
    }

    async fn setting(&self) -> bool {
        self.db
            .call(|conn| {
                Ok(crate::store::config::config(conn, "WatchLibraryForChanges")?
                    .is_none_or(|v| v.eq_ignore_ascii_case("true")))
            })
            .await
            .unwrap_or(false)
    }

    async fn root_folders(&self) -> Vec<String> {
        self.db
            .call(|conn| {
                Ok(crate::store::catalog::list_root_folders(conn)?
                    .into_iter()
                    .map(|r| r.path)
                    .collect::<Vec<_>>())
            })
            .await
            .unwrap_or_default()
    }

    /// `Handle(ApplicationStartedEvent)`; also starts the debouncer's loop.
    pub async fn application_started(&self) {
        if let Some(me) = self.me.upgrade() {
            crate::panics::supervised("root folder watching", move || {
                let me = me.clone();
                async move {
                    loop {
                        me.debounce.elapsed().await;
                        me.scan_pending().await;
                    }
                }
            });
        }
        let on = self.setting().await;
        self.set_watch(on);
        if on {
            for root in self.root_folders().await {
                self.start_watching(&root);
            }
        }
    }

    fn set_watch(&self, on: bool) {
        self.watch_for_changes.store(on, Ordering::SeqCst);
    }

    /// `Handle(ConfigSavedEvent)`: started or stopped when the setting
    /// changed.
    pub async fn config_saved(&self) {
        let old = self.watch_for_changes.load(Ordering::SeqCst);
        let on = self.setting().await;
        if on == old {
            return;
        }
        self.set_watch(on);
        for root in self.root_folders().await {
            if on {
                self.start_watching(&root);
            } else {
                self.stop_watching(&root);
            }
        }
    }

    /// `Handle(ModelEvent<RootFolder>)`, `Created`.
    pub fn root_folder_created(&self, path: &str) {
        if self.watch_for_changes.load(Ordering::SeqCst) {
            self.start_watching(path);
        }
    }

    /// `Handle(ModelEvent<RootFolder>)`, `Deleted`.
    pub fn root_folder_deleted(&self, path: &str) {
        self.stop_watching(path);
    }

    /// `StartWatchingPath`.
    fn start_watching(&self, path: &str) {
        if path.trim().is_empty() {
            return;
        }
        let Some(me) = self.me.upgrade() else { return };
        let mut watchers = self.watchers.lock().recover();
        if watchers.contains_key(path) {
            return;
        }
        let id = self.next_watch.fetch_add(1, Ordering::SeqCst);
        let root = path.to_string();
        // The task removes its own entry however it ends (a panic or an
        // abort included, even before it first ran: the guard is moved in,
        // and dropped with the future); it takes the lock after this
        // insert, and leaves a later watcher of the same folder alone.
        self.reporter.watcher_started();
        let ended = Ended {
            service: me.clone(),
            root: root.clone(),
            id,
        };
        let task = crate::panics::spawn_logged("root folder watcher", async move {
            let _ended = ended;
            me.clone().watch(root, id).await;
        });
        watchers.insert(
            path.to_string(),
            Watch {
                id,
                task,
                ready: false,
            },
        );
    }

    /// `StopWatchingPath` / `DisposeWatcher`.
    fn stop_watching(&self, path: &str) {
        let watch = self.watchers.lock().recover().remove(path);
        if let Some(watch) = watch {
            tracing::info!(target: LOGGER, "Stopping directory watching for path {path}");
            watch.task.abort();
        }
    }

    /// The watches of `root` in place.
    fn mark_ready(&self, root: &str, id: u64) {
        if let Some(w) = self.watchers.lock().recover().get_mut(root) {
            if w.id == id {
                w.ready = true;
            }
        }
    }

    /// `Watcher_Changed`.
    fn changed(&self, path: String, root: &str) {
        self.changed
            .lock()
            .recover()
            .entry(path)
            .or_insert_with(|| root.to_string());
        self.debounce.execute();
    }

    /// `Watcher_Error` with an `InternalBufferOverflowException`. Unlike
    /// the original, whose root folder entry the paths Lidarr reported
    /// meanwhile can hide, the root folder is scanned whatever was
    /// reported: the changes lost are not known.
    fn overflowed(&self, root: &str) {
        tracing::warn!(
            target: LOGGER,
            error = format!("Too many changes at once in directory:{root}."),
            exception_type = "System.IO.InternalBufferOverflowException",
            "The file system watcher experienced an internal buffer overflow for: {root}"
        );
        {
            let mut overflowed = self.overflowed.lock().recover();
            if !overflowed.iter().any(|r| r == root) {
                overflowed.push(root.to_string());
            }
        }
        self.debounce.execute();
    }

    /// `ScanPending`.
    async fn scan_pending(&self) {
        let changes: Vec<(String, String)> = std::mem::take(&mut *self.changed.lock().recover())
            .into_iter()
            .collect();
        let ignored = self.reporter.take();
        let is_dir = |p: &str| std::path::Path::new(p).is_dir();
        let mut folders = folders_to_scan(&changes, &ignored, &is_dir);
        for root in std::mem::take(&mut *self.overflowed.lock().recover()) {
            if !folders.contains(&root) {
                folders.push(root);
            }
        }
        if folders.is_empty() {
            return;
        }
        self.scans.fetch_add(1, Ordering::SeqCst);
        let body = CommandBody::RescanFolders {
            folders: Some(folders),
            filter: "known".into(),
            add_new_artists: true,
            artist_ids: None,
        };
        if let Err(e) = self
            .queue
            .push(
                body,
                CommandPriority::Normal,
                CommandTrigger::Unspecified,
                (self.clock)(),
            )
            .await
        {
            tracing::error!(target: LOGGER, error = %e, "Unable to queue the scan of the changed root folders");
        }
    }

    #[cfg(target_os = "linux")]
    async fn watch(self: Arc<Self>, root: String, id: u64) {
        linux::watch(self, root, id).await;
    }

    #[cfg(not(target_os = "linux"))]
    async fn watch(self: Arc<Self>, root: String, _id: u64) {
        tracing::error!(target: LOGGER, "Error watching path: {root}: not supported on this system");
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask, Watches};
    use tokio::io::unix::AsyncFd;
    use tokio::io::Interest;

    use super::{RootFolderWatcher, LOGGER};

    /// What .NET's watcher asks of inotify for `DirectoryName | FileName |
    /// LastWrite`.
    fn mask() -> WatchMask {
        WatchMask::CREATE
            | WatchMask::DELETE
            | WatchMask::MODIFY
            | WatchMask::ATTRIB
            | WatchMask::MOVED_FROM
            | WatchMask::MOVED_TO
            | WatchMask::ONLYDIR
            | WatchMask::DONT_FOLLOW
            | WatchMask::EXCL_UNLINK
    }

    /// `InternalBufferSize = 65536`.
    const BUFFER: usize = 65536;

    /// How .NET words a watch that cannot be added.
    pub(super) fn describe(error: &std::io::Error, path: &Path) -> (String, &'static str) {
        match error.raw_os_error() {
            Some(libc::ENOSPC) => {
                let limit = std::fs::read_to_string("/proc/sys/fs/inotify/max_user_watches")
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                let message = if limit.is_empty() {
                    "The configured user limit on the number of inotify watches has been reached, or the operating system failed to allocate a required resource.".to_string()
                } else {
                    format!("The configured user limit ({limit}) on the number of inotify watches has been reached, or the operating system failed to allocate a required resource.")
                };
                (message, "System.IO.IOException")
            }
            Some(libc::EMFILE) => {
                let limit = std::fs::read_to_string("/proc/sys/fs/inotify/max_user_instances")
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                (
                    format!("The configured user limit ({limit}) on the number of inotify instances has been reached, or the per-process limit on the number of open file descriptors has been reached."),
                    "System.IO.IOException",
                )
            }
            Some(libc::EACCES) | Some(libc::EPERM) => (
                format!("Access to the path '{}' is denied.", path.display()),
                "System.UnauthorizedAccessException",
            ),
            Some(libc::ENOENT) | Some(libc::ENOTDIR) => (
                format!("Could not find a part of the path '{}'.", path.display()),
                "System.IO.DirectoryNotFoundException",
            ),
            _ => (error.to_string(), "System.IO.IOException"),
        }
    }

    /// The watches of one root folder, by descriptor.
    struct Tree {
        watches: Watches,
        paths: HashMap<i32, (WatchDescriptor, PathBuf)>,
    }

    impl Tree {
        /// A folder and every folder under it, symbolic links not followed.
        /// The first error that is not a folder gone meanwhile ends it.
        fn add(&mut self, dir: &Path, is_root: bool) -> Result<(), (std::io::Error, PathBuf)> {
            let mut pending = vec![dir.to_path_buf()];
            let mut first = is_root;
            while let Some(dir) = pending.pop() {
                match self.watches.add(&dir, mask()) {
                    Ok(wd) => {
                        self.paths.insert(wd.get_watch_descriptor_id(), (wd, dir.clone()));
                    }
                    // .NET skips a subfolder removed or replaced meanwhile.
                    Err(e)
                        if !first && matches!(e.raw_os_error(), Some(libc::ENOENT) | Some(libc::ENOTDIR)) =>
                    {
                        continue;
                    }
                    Err(e) => return Err((e, dir)),
                }
                first = false;
                if let Ok(entries) = std::fs::read_dir(&dir) {
                    for entry in entries.flatten() {
                        if entry.file_type().is_ok_and(|t| t.is_dir()) {
                            pending.push(entry.path());
                        }
                    }
                }
            }
            Ok(())
        }

        /// A folder moved away: its watches and those under it removed.
        /// One moved within the tree is added again under its new path.
        fn remove_under(&mut self, dir: &Path) {
            let gone: Vec<i32> = self
                .paths
                .iter()
                .filter(|(_, (_, p))| p.starts_with(dir))
                .map(|(wd, _)| *wd)
                .collect();
            for wd in gone {
                if let Some((wd, _)) = self.paths.remove(&wd) {
                    let _ = self.watches.remove(wd);
                }
            }
        }
    }

    /// The setup: the instance, then every folder's watch.
    fn open(root: &Path) -> Result<(Inotify, Tree), (std::io::Error, PathBuf, bool)> {
        let inotify = Inotify::init().map_err(|e| (e, root.to_path_buf(), true))?;
        let mut tree = Tree {
            watches: inotify.watches(),
            paths: HashMap::new(),
        };
        tree.add(root, true).map_err(|(e, path)| {
            let at_root = path == root;
            (e, path, at_root)
        })?;
        Ok((inotify, tree))
    }

    fn report_error(root: &str, error: &std::io::Error, path: &Path, at_root: bool) {
        let (message, exception) = describe(error, path);
        if at_root {
            // `StartWatchingPath`'s catch.
            tracing::error!(target: LOGGER, error = message, exception_type = exception, "Error watching path: {root}");
        } else {
            // `Watcher_Error`, then `DisposeWatcher`.
            tracing::error!(target: LOGGER, error = message, exception_type = exception, "Error in Directory watcher for: {root}");
            tracing::info!(target: LOGGER, "Stopping directory watching for path {root}");
        }
    }

    pub(super) async fn watch(service: Arc<RootFolderWatcher>, root: String, id: u64) {
        let path = PathBuf::from(&root);
        // Adding a watch per folder reads the whole tree: off the runtime's
        // threads.
        let opened = tokio::task::spawn_blocking(move || open(&path)).await;
        let (inotify, mut tree) = match opened {
            Ok(Ok(opened)) => opened,
            Ok(Err((e, path, at_root))) => {
                report_error(&root, &e, &path, at_root);
                return;
            }
            Err(_) => return,
        };
        tracing::info!(target: LOGGER, "Watching directory {root}");
        tracing::debug!(target: LOGGER, "{} folders watched under {root}", tree.paths.len());
        service.mark_ready(&root, id);
        // SAFETY: the descriptor is the instance's, owned by the `AsyncFd`
        // and closed only when it is dropped, after it is deregistered.
        let registered = unsafe { AsyncFd::register_with_interest(inotify, Interest::READABLE) };
        let mut fd = match registered {
            Ok(fd) => fd,
            Err(e) => {
                let (_, e) = e.into_parts();
                report_error(&root, &e, Path::new(&root), true);
                return;
            }
        };
        let mut buffer = vec![0u8; BUFFER];
        loop {
            let mut guard = match fd.readable_mut().await {
                Ok(guard) => guard,
                Err(e) => {
                    report_error(&root, &e, Path::new(&root), false);
                    return;
                }
            };
            let read = guard.try_io(|inner| inner.get_mut().read_events(&mut buffer));
            let events = match read {
                Err(_would_block) => continue,
                Ok(Err(e)) => {
                    report_error(&root, &e, Path::new(&root), false);
                    return;
                }
                Ok(Ok(events)) => events,
            };
            let mut new_dirs = Vec::new();
            let mut overflowed = false;
            for event in events {
                if event.mask.contains(EventMask::Q_OVERFLOW) {
                    service.overflowed(&root);
                    overflowed = true;
                    continue;
                }
                let wd = event.wd.get_watch_descriptor_id();
                if event.mask.contains(EventMask::IGNORED) {
                    tree.paths.remove(&wd);
                    continue;
                }
                let Some((_, dir)) = tree.paths.get(&wd) else {
                    continue;
                };
                let full = match &event.name {
                    Some(name) => dir.join(name),
                    None => dir.clone(),
                };
                if event.mask.contains(EventMask::ISDIR) {
                    if event.mask.intersects(EventMask::CREATE | EventMask::MOVED_TO) {
                        new_dirs.push(full.clone());
                    } else if event.mask.contains(EventMask::MOVED_FROM) {
                        tree.remove_under(&full);
                    }
                }
                service.changed(full.to_string_lossy().into_owned(), &root);
            }
            if new_dirs.is_empty() && !overflowed {
                continue;
            }
            // New folders get their watches off the runtime's threads: a
            // folder moved in can be a whole artist. After an overflow the
            // whole tree is walked again, for the folders whose creation
            // was lost (a folder already watched keeps its descriptor).
            if overflowed {
                new_dirs = vec![PathBuf::from(&root)];
            }
            let added = tokio::task::spawn_blocking(move || {
                let mut failed = None;
                for dir in new_dirs {
                    if let Err(e) = tree.add(&dir, false) {
                        failed = Some(e);
                        break;
                    }
                }
                (tree, failed)
            })
            .await;
            match added {
                Ok((back, None)) => tree = back,
                Ok((_, Some((e, path)))) => {
                    report_error(&root, &e, &path, false);
                    return;
                }
                Err(_) => return,
            }
        }
    }
}

#[cfg(test)]
mod tests;
