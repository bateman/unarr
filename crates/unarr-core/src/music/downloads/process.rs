//! Lidarr's `ProcessDownloadDecisions`: approved releases grabbed best
//! first, one per album; releases held back by a delay, or whose client
//! could not be reached, kept pending.

use chrono::{DateTime, Utc};

use super::pending;
use super::MusicDownloads;
use crate::downloadclients::ClientError;
use crate::downloads::pending::PendingReleaseReason;
use crate::downloads::{GrabError, ProcessedResult};
use crate::model::Protocol;
use crate::music::decision::{self, MusicCatalog, MusicDecision};

/// `ProcessedDecisions`.
#[derive(Debug, Default)]
pub struct ProcessedAlbums {
    pub grabbed: Vec<MusicDecision>,
    pub pending: Vec<MusicDecision>,
    pub rejected: Vec<MusicDecision>,
}

/// `IsQualifiedReport`.
fn qualified(d: &MusicDecision) -> bool {
    (d.approved() || d.temporarily_rejected()) && d.remote.artist.is_some() && !d.remote.albums.is_empty()
}

/// `IsAlbumProcessed`.
fn album_processed(done: &[MusicDecision], d: &MusicDecision) -> bool {
    let ids = d.remote.album_ids();
    done.iter()
        .flat_map(|r| r.remote.album_ids())
        .any(|id| ids.contains(&id))
}

/// `ProcessDecisions`.
pub async fn process_decisions(
    downloads: &MusicDownloads,
    decisions: Vec<MusicDecision>,
    now: DateTime<Utc>,
) -> anyhow::Result<ProcessedAlbums> {
    let qualified_reports: Vec<MusicDecision> = decisions.iter().filter(|d| qualified(d)).cloned().collect();
    let prioritized = downloads
        .db()
        .call(move |conn| {
            let catalog = MusicCatalog::load(conn, now)?;
            Ok(decision::prioritize(&catalog, qualified_reports))
        })
        .await?;
    let mut processed = ProcessedAlbums {
        rejected: decisions.iter().filter(|d| d.rejected()).cloned().collect(),
        ..Default::default()
    };
    let mut to_add: Vec<(MusicDecision, PendingReleaseReason)> = Vec::new();
    let (mut usenet_failed, mut torrent_failed) = (false, false);
    for report in prioritized {
        let protocol = report.remote.release.protocol;
        if album_processed(&processed.grabbed, &report) {
            continue;
        }
        if report.temporarily_rejected() {
            prepare_pending(&mut to_add, &mut processed, report, PendingReleaseReason::Delay);
            continue;
        }
        if (protocol == Protocol::Usenet && usenet_failed)
            || (protocol == Protocol::Torrent && torrent_failed)
        {
            prepare_pending(
                &mut to_add,
                &mut processed,
                report,
                PendingReleaseReason::DownloadClientUnavailable,
            );
            continue;
        }
        match process_internal(downloads, &report, None, now).await? {
            ProcessedResult::Grabbed => processed.grabbed.push(report),
            ProcessedResult::Pending => {
                prepare_pending(&mut to_add, &mut processed, report, PendingReleaseReason::Delay)
            }
            ProcessedResult::Rejected => processed.rejected.push(report),
            ProcessedResult::Failed => {
                match protocol {
                    Protocol::Usenet => usenet_failed = true,
                    Protocol::Torrent => torrent_failed = true,
                    Protocol::Unknown => {}
                }
                prepare_pending(
                    &mut to_add,
                    &mut processed,
                    report,
                    PendingReleaseReason::DownloadClientUnavailable,
                );
            }
            ProcessedResult::Skipped => {}
        }
    }
    if !to_add.is_empty() {
        downloads
            .db()
            .call(move |conn| {
                let tx = conn.transaction()?;
                pending::add_many(&tx, now, &to_add)?;
                tx.commit()?;
                Ok(())
            })
            .await?;
    }
    Ok(processed)
}

/// `ProcessDecision`: one decision, to the client asked for.
pub async fn process_decision(
    downloads: &MusicDownloads,
    decision: &MusicDecision,
    download_client_id: Option<i64>,
    now: DateTime<Utc>,
) -> anyhow::Result<ProcessedResult> {
    if !qualified(decision) {
        return Ok(ProcessedResult::Rejected);
    }
    if decision.temporarily_rejected() {
        let items = vec![(decision.clone(), PendingReleaseReason::Delay)];
        downloads
            .db()
            .call(move |conn| pending::add_many(conn, now, &items))
            .await?;
        return Ok(ProcessedResult::Pending);
    }
    let result = process_internal(downloads, decision, download_client_id, now).await?;
    if result == ProcessedResult::Failed {
        let items = vec![(decision.clone(), PendingReleaseReason::DownloadClientUnavailable)];
        downloads
            .db()
            .call(move |conn| pending::add_many(conn, now, &items))
            .await?;
    }
    Ok(result)
}

fn prepare_pending(
    to_add: &mut Vec<(MusicDecision, PendingReleaseReason)>,
    processed: &mut ProcessedAlbums,
    report: MusicDecision,
    reason: PendingReleaseReason,
) {
    let reason =
        if album_processed(&processed.grabbed, &report) || album_processed(&processed.pending, &report) {
            PendingReleaseReason::Fallback
        } else {
            reason
        };
    to_add.push((report.clone(), reason));
    processed.pending.push(report);
}

/// `ProcessDecisionInternal`.
async fn process_internal(
    downloads: &MusicDownloads,
    decision: &MusicDecision,
    download_client_id: Option<i64>,
    now: DateTime<Utc>,
) -> anyhow::Result<ProcessedResult> {
    let remote = &decision.remote;
    match downloads.download_report(remote, download_client_id, now).await {
        Ok(_) => Ok(ProcessedResult::Grabbed),
        Err(GrabError::ReleaseUnavailable(_)) => Ok(ProcessedResult::Rejected),
        Err(GrabError::NoClient(m)) if download_client_id.is_some() => {
            tracing::warn!(title = remote.release.title, error = %m, "couldn't add release to download queue");
            Ok(ProcessedResult::Skipped)
        }
        Err(GrabError::NoClient(_)) => Ok(ProcessedResult::Failed),
        Err(GrabError::Client(ClientError::Unavailable(_) | ClientError::Authentication(_))) => {
            Ok(ProcessedResult::Failed)
        }
        Err(e) => {
            tracing::warn!(title = remote.release.title, error = %e.exception(), "couldn't add release to download queue");
            Ok(ProcessedResult::Skipped)
        }
    }
}
