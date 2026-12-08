//! Lidarr's pending releases (`PendingReleaseService`): approved releases
//! a delay profile holds back, or that no client could take, kept with
//! what they were parsed as until they are grabbed or replaced.

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde_json::json;

use crate::downloads::pending::PendingReleaseReason;
use crate::indexers::rss::ReleaseInfo;
use crate::music::decision::{parse_date, MusicDecision, RemoteAlbum};

/// A stored pending release.
#[derive(Debug, Clone)]
pub struct PendingAlbum {
    pub id: i64,
    pub artist_id: i64,
    pub album_ids: Vec<i64>,
    pub release: ReleaseInfo,
    pub reason: PendingReleaseReason,
    pub added: DateTime<Utc>,
}

/// The release as the row keeps it; a shape this port does not know is
/// skipped.
fn read_release(text: &str) -> Option<ReleaseInfo> {
    serde_json::from_str(text).ok()
}

fn rows(conn: &Connection, filter: &str, args: impl rusqlite::Params) -> anyhow::Result<Vec<PendingAlbum>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id, artist_id, release, parsed_album_info, reason, added FROM pending_releases {filter} ORDER BY id"
    ))?;
    let found = stmt.query_map(args, |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, String>(5)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in found {
        let (id, artist_id, release, parsed, reason, added) = row?;
        let Some(mut release) = read_release(&release) else {
            tracing::warn!(id, "a pending release whose release cannot be read is skipped");
            continue;
        };
        let parsed: serde_json::Value = serde_json::from_str(&parsed).unwrap_or_default();
        let reason = PendingReleaseReason::from_i64(reason);
        release.pending_release_reason = Some(reason);
        out.push(PendingAlbum {
            id,
            artist_id,
            album_ids: parsed["albumIds"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_i64()).collect())
                .unwrap_or_default(),
            release,
            reason,
            added: parse_date(&added).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// The pending releases of an artist.
pub fn pending_of_artist(conn: &Connection, artist_id: i64) -> anyhow::Result<Vec<PendingAlbum>> {
    rows(conn, "WHERE artist_id = ?1", [artist_id])
}

/// `GetPending`: the releases an RSS sync decides on again.
pub fn get_pending(conn: &Connection) -> anyhow::Result<Vec<ReleaseInfo>> {
    Ok(rows(conn, "", [])?.into_iter().map(|p| p.release).collect())
}

/// `AddMany`: a release kept, replacing what is already kept for the
/// same albums and title.
pub fn add_many(
    conn: &Connection,
    now: DateTime<Utc>,
    items: &[(MusicDecision, PendingReleaseReason)],
) -> anyhow::Result<bool> {
    let mut changed = false;
    for (decision, reason) in items {
        let remote = &decision.remote;
        let Some(artist) = &remote.artist else {
            continue;
        };
        let album_ids = remote.album_ids();
        let existing = pending_of_artist(conn, artist.id)?;
        if let Some(same) = existing.iter().find(|p| {
            p.release.title.eq_ignore_ascii_case(&remote.release.title)
                && p.release.indexer_id == remote.release.indexer_id
                && p.album_ids == album_ids
        }) {
            if same.reason != *reason {
                conn.execute(
                    "UPDATE pending_releases SET reason = ?2 WHERE id = ?1",
                    rusqlite::params![same.id, reason.as_i64()],
                )?;
                changed = true;
            }
            continue;
        }
        let id = crate::store::sequence::next_id(conn, "pending_releases")?;
        conn.execute(
            "INSERT INTO pending_releases (id, artist_id, title, added, release, parsed_album_info, reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![
                id,
                artist.id,
                remote.release.title,
                crate::time::format_utc_precise(now),
                serde_json::to_string(&remote.release)?,
                json!({
                    "albumIds": album_ids,
                    "albumTitle": remote.parsed.as_ref().map(|p| p.album_title.clone()),
                    "artistName": remote.parsed.as_ref().map(|p| p.artist_name.clone()),
                })
                .to_string(),
                reason.as_i64(),
            ],
        )?;
        changed = true;
    }
    Ok(changed)
}

/// `Handle(AlbumGrabbedEvent)`: what was pending for the grabbed albums
/// goes.
pub fn remove_grabbed(conn: &Connection, remote: &RemoteAlbum) -> anyhow::Result<bool> {
    let Some(artist) = &remote.artist else {
        return Ok(false);
    };
    let ids = remote.album_ids();
    let mut changed = false;
    for p in pending_of_artist(conn, artist.id)? {
        if p.album_ids.iter().any(|id| ids.contains(id)) {
            conn.execute("DELETE FROM pending_releases WHERE id = ?1", [p.id])?;
            changed = true;
        }
    }
    Ok(changed)
}

/// `Handle(RssSyncCompleteEvent)`: what the sync rejected goes.
pub fn remove_rejected(conn: &Connection, rejected: &[MusicDecision]) -> anyhow::Result<bool> {
    let mut changed = false;
    for d in rejected {
        changed |= conn.execute(
            "DELETE FROM pending_releases WHERE title = ?1",
            [&d.remote.release.title],
        )? > 0;
    }
    Ok(changed)
}
