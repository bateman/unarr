//! `TrackDistanceFixture`.

use super::{given_artist, nbuilder_local_track, nbuilder_parsed_track_info, nbuilder_track};
use crate::music::identification::calculator::track_distance;
use crate::music::identification::model::{LocalTrack, TrackInfo};
use crate::music::parser::clean_track_title;

/// `GivenTrack`: `Builder<Track>.CreateNew()` with the title and an artist
/// named `artist`.
fn given_track(title: &str) -> TrackInfo {
    let artist = given_artist("artist");
    TrackInfo {
        title: title.into(),
        ..nbuilder_track(1, &artist)
    }
}

/// `GivenLocalTrack`: the track's own tags.
fn given_local_track(track: &TrackInfo) -> LocalTrack {
    let info = crate::music::tags::ParsedTrackInfo {
        title: Some(track.title.clone()),
        clean_title: Some(clean_track_title(&track.title)),
        artist_title: Some(track.artist.name.clone()),
        track_numbers: vec![1],
        recording_mbid: Some(track.foreign_recording_id.clone()),
        ..nbuilder_parsed_track_info(1)
    };
    nbuilder_local_track(1, info)
}

#[test]
fn test_identical_tracks() {
    let track = given_track("one");
    let local = given_local_track(&track);

    assert_eq!(track_distance(&local, &track, 1, true).normalized_distance(), 0.0);
}

#[test]
fn test_feat_removed_from_localtrack() {
    let track = given_track("one");
    let mut local = given_local_track(&track);
    local.file_track_info.title = Some("one (feat. two)".into());

    assert_eq!(track_distance(&local, &track, 1, true).normalized_distance(), 0.0);
}

#[test]
fn test_different_title() {
    let track = given_track("one");
    let mut local = given_local_track(&track);
    local.file_track_info.clean_title = Some("foo".into());

    assert_ne!(track_distance(&local, &track, 1, true).normalized_distance(), 0.0);
}

#[test]
fn test_different_artist() {
    let track = given_track("one");
    let mut local = given_local_track(&track);
    local.file_track_info.artist_title = Some("foo".into());

    assert_ne!(track_distance(&local, &track, 1, true).normalized_distance(), 0.0);
}

#[test]
fn test_various_artists_tolerated() {
    let track = given_track("one");
    let mut local = given_local_track(&track);
    local.file_track_info.artist_title = Some("Various Artists".into());

    assert_eq!(track_distance(&local, &track, 1, true).normalized_distance(), 0.0);
}
