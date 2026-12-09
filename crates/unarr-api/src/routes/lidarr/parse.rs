//! `GET /parse?title=`: what Lidarr makes of a release title
//! (`ParseController`), for Settings > Parse and the clients that ask.

use axum::extract::State;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use unarr_core::music::decision::StoreMusicLookup;
use unarr_core::music::parser::{parse_album_title, ParsedAlbumInfo, YearConfidence};
use unarr_core::music::store;

use super::release::quality_resource;
use super::resources::{self as res, AlbumContext};
use crate::error::ApiResult;
use crate::query::Params;
use crate::state::AppState;

/// `ParsedAlbumInfo` as the original serialises it, nulls left out.
fn parsed_resource(p: &ParsedAlbumInfo) -> Value {
    let mut m = Map::new();
    m.insert("releaseTitle".into(), json!(p.release_title));
    m.insert("albumTitle".into(), json!(p.album_title));
    m.insert("artistName".into(), json!(p.artist_name));
    // `GetArtistTitleInfo`: the name, no year taken out of it.
    m.insert(
        "artistTitleInfo".into(),
        json!({"title": p.artist_name, "year": 0}),
    );
    m.insert("quality".into(), quality_resource(&p.quality.quality));
    m.insert("releaseDate".into(), json!(p.release_date));
    if let Some(y) = p.release_year {
        m.insert("releaseYear".into(), json!(y));
    }
    m.insert(
        "yearConfidence".into(),
        json!(match p.year_confidence {
            YearConfidence::None => "none",
            YearConfidence::Low => "low",
            YearConfidence::Medium => "medium",
            YearConfidence::High => "high",
        }),
    );
    m.insert("discography".into(), json!(p.discography));
    m.insert("discographyStart".into(), json!(p.discography_start));
    m.insert("discographyEnd".into(), json!(p.discography_end));
    if let Some(g) = &p.release_group {
        m.insert("releaseGroup".into(), json!(g));
    }
    m.insert("releaseHash".into(), json!(p.release_hash));
    m.insert("releaseVersion".into(), json!(p.release_version));
    Value::Object(m)
}

/// `GET /parse?title=`: 204 without a title, the title alone when it does
/// not parse, else the parsed info with the artist and the albums it maps
/// to. Custom formats are not evaluated for Lidarr (none, score 0).
pub async fn parse(State(state): State<AppState>, uri: Uri) -> ApiResult<Response> {
    let p = Params::from_uri(&uri);
    let Some(title) = p
        .get("title")
        .map(str::to_string)
        .filter(|t| !t.trim().is_empty())
    else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let Some(parsed) = parse_album_title(&title) else {
        return Ok(Json(json!({"title": title, "customFormatScore": 0})).into_response());
    };
    let body = state
        .db()
        .call(move |conn| {
            let lookup = StoreMusicLookup::new(conn);
            let remote = unarr_core::music::downloads::tracked::map_by_title(&lookup, parsed.clone())?;
            let mut m = Map::new();
            m.insert("title".into(), json!(title));
            m.insert("parsedAlbumInfo".into(), parsed_resource(&parsed));
            if let Some(artist) = &remote.artist {
                m.insert("artist".into(), Value::Object(res::artist_plain(artist)));
            }
            let ids: Vec<i64> = remote.albums.iter().map(|a| a.album.id).collect();
            let releases = res::releases_by_album(store::releases_of_albums(conn, &ids)?);
            let empty = Vec::new();
            let albums: Vec<Value> = remote
                .albums
                .iter()
                .map(|a| {
                    res::album_resource(
                        &a.album,
                        &AlbumContext {
                            releases: releases.get(&a.album.id).unwrap_or(&empty),
                            artist: remote.artist.as_deref(),
                            statistics: None,
                            covers: None,
                        },
                    )
                })
                .collect();
            m.insert("albums".into(), Value::Array(albums));
            m.insert("customFormats".into(), json!([]));
            m.insert("customFormatScore".into(), json!(0));
            Ok(Value::Object(m))
        })
        .await?;
    Ok(Json(body).into_response())
}
