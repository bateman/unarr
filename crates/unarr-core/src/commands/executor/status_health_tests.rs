//! The status-driven health checks a command asks for run beside it, as
//! the original's `HandleAsync` runs them: the command ends without
//! waiting for them, so an equal command pushed meanwhile is queued anew
//! instead of being taken for one that still looks started (the manual
//! `ImportListSync` the Radarr import list goldens send).

use std::sync::Arc;

use chrono::Utc;

use super::Runtime;
use crate::commands::{CommandBody, CommandModel, CommandPriority, CommandStatus, CommandTrigger};
use crate::db::Db;
use crate::downloadclients::DownloadClientService;
use crate::downloads::Downloads;

async fn started() -> Arc<Runtime> {
    let db = Db::open_in_memory().unwrap();
    let http = crate::http::build(std::time::Duration::from_secs(10));
    let downloads = Arc::new(Downloads::new(
        db.clone(),
        DownloadClientService::with_client(db.clone(), http, crate::downloadclients::SONARR),
    ));
    let runtime = Runtime::new(db, downloads, Arc::new(Utc::now), Default::default())
        .await
        .unwrap();
    runtime.start();
    runtime
}

/// Command `id` once the queue has its end.
async fn ended(runtime: &Runtime, id: i64) -> CommandModel {
    loop {
        if let Some(c) = runtime.queue().find(id).filter(|c| c.ended_at.is_some()) {
            return c;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

// The lock is held across the awaits on purpose: it is what keeps the
// checks from finishing, on a worker thread of their own. The command is
// one no other test arms the panic switch for.
#[allow(clippy::await_holding_lock)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_command_ends_before_the_status_checks_it_asks_for() {
    let runtime = started().await;
    let held = runtime.health_statuses.lock().unwrap();
    let pushed = runtime
        .queue()
        .push(
            CommandBody::ClearBlocklist,
            CommandPriority::Normal,
            CommandTrigger::Unspecified,
            runtime.now(),
        )
        .await
        .unwrap();
    let done = tokio::time::timeout(std::time::Duration::from_secs(10), ended(&runtime, pushed.id))
        .await
        .expect("the command ends while its health checks are still running");
    assert_eq!(done.status, CommandStatus::Completed);
    let again = runtime
        .queue()
        .push(
            CommandBody::ClearBlocklist,
            CommandPriority::Normal,
            CommandTrigger::Manual,
            runtime.now(),
        )
        .await
        .unwrap();
    assert_ne!(again.id, pushed.id, "a new command, not the one that ended");
    assert_eq!(again.trigger, CommandTrigger::Manual);
    drop(held);
    tokio::time::timeout(std::time::Duration::from_secs(10), runtime.wait_idle())
        .await
        .expect("the checks end once let go");
    // `wait_idle` waited for them: their snapshot is taken.
    assert!(runtime.health_statuses.lock().unwrap().is_some());
}
