//! The date of a track file set to its album's release date, as the media
//! management settings ask (`UpdateTrackFileService`): when a file is
//! moved into the library (import, rename) and after an artist's scan.

use std::path::Path;

use chrono::{DateTime, Utc};

use crate::db::Db;
use crate::mediafiles::transfer;
use crate::store::config::{FileDateType, MediaManagementConfig};

/// The release date of a track file's album, as stored.
fn release_date(db: &Db, album_id: i64) -> Option<DateTime<Utc>> {
    db.call_blocking(move |conn| {
        use rusqlite::OptionalExtension;
        Ok(conn
            .query_row("SELECT release_date FROM albums WHERE id = ?1", [album_id], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()?
            .flatten())
    })
    .ok()
    .flatten()
    .as_deref()
    .and_then(crate::music::decision::parse_date)
}

/// `ChangeFileDate`: true when the date was changed. Only
/// `albumReleaseDate` changes anything; an album with no release date
/// leaves the file as it is; the date does not go before 1970; a file
/// already at that instant is left alone (`DateTime.Equals`).
pub fn change_file_date(db: &Db, config: &MediaManagementConfig, path: &str, album_id: i64) -> bool {
    if config.file_date != FileDateType::AlbumReleaseDate {
        return false;
    }
    let Some(date) = release_date(db, album_id) else {
        tracing::debug!("Could not create valid date to change file [{path}]");
        return false;
    };
    let date = date.max(DateTime::<Utc>::UNIX_EPOCH);
    let Some(written) = transfer::last_write_time(Path::new(path)) else {
        return false;
    };
    if written == date {
        return false;
    }
    if let Err(e) = transfer::try_set_last_write_time(Path::new(path), date) {
        tracing::warn!(error = %e, "Unable to set date of file [{path}]");
        return false;
    }
    tracing::debug!("Date of file [{path}] changed from '{written}' to '{date}'");
    true
}

/// `Handle(ArtistScannedEvent)`: every file of the artist.
pub fn handle_scanned(db: &Db, config: &MediaManagementConfig, artist_id: i64) {
    if config.file_date == FileDateType::None {
        return;
    }
    let files = db.call_blocking(move |conn| {
        let mut stmt = conn.prepare(
            "SELECT f.path, f.album_id, m.name FROM track_files f
               JOIN albums b ON b.id = f.album_id
               JOIN artists r ON r.artist_metadata_id = b.artist_metadata_id
               LEFT JOIN artist_metadata m ON m.id = r.artist_metadata_id
              WHERE r.id = ?1 ORDER BY f.id",
        )?;
        let rows = stmt.query_map([artist_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    });
    let Ok(files) = files else { return };
    let total = files.len();
    let name = files.first().and_then(|f| f.2.clone()).unwrap_or_default();
    let changed = files
        .iter()
        .filter(|(path, album_id, _)| change_file_date(db, config, path, *album_id))
        .count();
    if changed > 0 {
        tracing::debug!("Changed file date for {changed} files of {total} in {name}");
    }
}
