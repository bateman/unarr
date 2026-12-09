//! Lidarr's `DistanceCalculator`: how far a file is from a track, and a
//! group of files from a release.

use chrono::Datelike;

use super::distance::Distance;
use super::model::{most_common, LocalTrack, ReleaseInfo, TrackInfo, TrackMapping};
use crate::music::countries;
use crate::music::tags::total_seconds;

/// `VariousArtistIds`.
pub const VARIOUS_ARTIST_IDS: &[&str] = &["89ad4ac3-39f7-470e-963a-56509c546377"];
const VARIOUS_ARTIST_NAMES: &[&str] = &["various artists", "various", "va", "unknown"];
/// `PreferredCountries`, by name.
const PREFERRED_COUNTRIES: &[&str] = &["United States", "United Kingdom", "Europe", "[Worldwide]"];

/// `GetTotalTrackNumber`.
pub fn total_track_number(track: &TrackInfo, all: &[TrackInfo]) -> i32 {
    track.absolute_track_number
        + all
            .iter()
            .filter(|t| t.medium_number < track.medium_number)
            .count() as i32
}

fn track_index_incorrect(local: &LocalTrack, track: &TrackInfo, total: i32) -> bool {
    let first = local.file_track_info.track_numbers[0];
    first != track.absolute_track_number && first != total
}

/// `TrackDistance`.
pub fn track_distance(local: &LocalTrack, track: &TrackInfo, total: i32, include_artist: bool) -> Distance {
    let mut dist = Distance::new();
    let info = &local.file_track_info;
    let local_length = total_seconds(info.duration);
    // Milliseconds to whole seconds, an integer division.
    let mb_length = (track.duration / 1000) as f64;
    let diff = (local_length - mb_length).abs() - 10.0;
    if mb_length > 0.0 {
        dist.add_ratio("track_length", diff, 30.0);
    }
    dist.add_string(
        "track_title",
        Some(info.clean_title.as_deref().unwrap_or("")),
        Some(&track.title),
    );
    if include_artist {
        if let Some(artist) = info.artist_title.as_deref().filter(|a| !a.trim().is_empty()) {
            if !VARIOUS_ARTIST_NAMES
                .iter()
                .any(|v| v.eq_ignore_ascii_case(artist))
            {
                dist.add_string("track_artist", Some(artist), Some(&track.artist.name));
            }
        }
    }
    if info.track_numbers.first().copied().unwrap_or(0) > 0 && track.absolute_track_number > 0 {
        dist.add_bool("track_index", track_index_incorrect(local, track, total));
    }
    if let Some(recording) = info.recording_mbid.as_deref().filter(|r| !r.trim().is_empty()) {
        dist.add_bool(
            "recording_id",
            recording != track.foreign_recording_id
                && !track.old_foreign_recording_ids.iter().any(|o| o == recording),
        );
    }
    if let Some(results) = &local.acoust_id_results {
        dist.add_bool("recording_id", !results.contains(&track.foreign_recording_id));
    }
    dist
}

/// `AlbumReleaseDistance`.
pub fn album_release_distance(
    local_tracks: &[LocalTrack],
    release: &ReleaseInfo,
    mapping: &TrackMapping,
) -> Distance {
    let mut dist = Distance::new();
    let infos = || local_tracks.iter().map(|t| &t.file_track_info);
    if !VARIOUS_ARTIST_IDS.contains(&release.album.artist.foreign_artist_id.as_str()) {
        let artist = most_common(infos().map(|i| i.artist_title.clone())).flatten();
        dist.add_string(
            "artist",
            Some(artist.as_deref().unwrap_or("")),
            Some(&release.album.artist.name),
        );
    }
    let title = most_common(infos().map(|i| i.album_title.clone())).flatten();
    dist.add_string(
        "album",
        Some(title.as_deref().unwrap_or("")),
        Some(&release.album.title),
    );

    let mut disc_count = most_common(infos().map(|i| i.disc_count)).unwrap_or(0);
    if disc_count == 0 {
        disc_count = infos().map(|i| i.disc_number).max().unwrap_or(0);
    }
    if disc_count > 0 {
        dist.add_number("media_count", disc_count as i64, release.media.len() as i64);
    }
    if release.media.iter().any(|m| m.format == "Unknown") {
        dist.add("media_format", 1.0);
    }

    let local_year = most_common(infos().map(|i| i.year)).unwrap_or(0) as i64;
    if local_year > 0 && (release.album.release_date.is_some() || release.release_date.is_some()) {
        let album_year = release.album.release_date.map(|d| d.year() as i64).unwrap_or(0);
        let release_year = release.release_date.map(|d| d.year() as i64).unwrap_or(0);
        if local_year == album_year || local_year == release_year {
            dist.add("year", 0.0);
        } else {
            let remote = if album_year > 0 { album_year } else { release_year };
            let diff = (local_year - remote).abs();
            let diff_max = (chrono::Local::now().year() as i64 - remote).abs();
            dist.add_ratio("year", diff as f64, diff_max as f64);
        }
    }

    let country = most_common(infos().map(|i| i.country.map(|c| c.two_letter_code))).flatten();
    if !release.country.is_empty() {
        match country.and_then(countries::find) {
            Some(c) => dist.add_equality("country", &c.name.to_string(), &release.country),
            None => {
                let preferred: Vec<String> = PREFERRED_COUNTRIES.iter().map(|s| s.to_string()).collect();
                dist.add_priority_any("country", &release.country, &preferred);
            }
        }
    } else {
        dist.add("country", 1.0);
    }

    let label = most_common(infos().map(|i| i.label.clone())).flatten();
    if let Some(label) = label.filter(|l| !l.trim().is_empty()) {
        dist.add_equality("label", &label, &release.label);
    }
    let disambiguation = most_common(infos().map(|i| i.disambiguation.clone())).flatten();
    if let Some(d) = disambiguation.filter(|d| !d.trim().is_empty()) {
        dist.add_string("album_disambiguation", Some(&d), Some(&release.disambiguation));
    }
    let mb_album_id = most_common(infos().map(|i| i.release_mbid.clone())).flatten();
    if let Some(id) = mb_album_id.filter(|i| !i.trim().is_empty()) {
        dist.add_bool(
            "album_id",
            id != release.foreign_release_id && !release.old_foreign_release_ids.contains(&id),
        );
    }

    for (_, _, d) in &mapping.mapping {
        dist.add("tracks", d.normalized_distance());
    }
    for _ in mapping.mb_extra.iter().take(local_tracks.len()) {
        dist.add("missing_tracks", 1.0);
    }
    for _ in mapping.local_extra.iter().take(local_tracks.len()) {
        dist.add("unmatched_tracks", 1.0);
    }
    dist
}
