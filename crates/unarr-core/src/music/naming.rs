//! Lidarr's `FileNameBuilder.BuildTrackFileName` with renaming on: the
//! standard or multi-disc track format, split on its folder separators,
//! each component's artist, album, medium, track, file, quality and media
//! info tokens replaced, the track title fitted to what is left of the
//! path. The token machinery is the shared one (`crate::naming`); the
//! tokens and the cleaning are Lidarr's.

use std::sync::OnceLock;

use fancy_regex::Regex;
use rusqlite::Connection;

use crate::music::store::{self, Artist, NamingConfig, TrackFile};
use crate::naming::{replace_tokens_by, truncate, Handlers, TokenMatch};

/// `LongPathSupport.MaxFilePathLength` on Linux.
pub const MAX_FILE_PATH_LENGTH: i64 = 4096;
/// `LongPathSupport.MaxFileNameLength` on Linux.
const MAX_FILE_NAME_LENGTH: i64 = 255;

macro_rules! regex {
    ($name:ident, $pattern:expr) => {
        fn $name() -> &'static Regex {
            static RE: OnceLock<Regex> = OnceLock::new();
            RE.get_or_init(|| Regex::new($pattern).expect(stringify!($name)))
        }
    };
}

regex!(track_re, r"(?i)(?<track>\{track(?::0+)?\})");
regex!(medium_re, r"(?i)(?<medium>\{medium(?::0+)?\})");
regex!(cleanup_re, r"([- ._])(\1)+");
regex!(trim_separators_re, r"[- ._]+$");
regex!(
    scenify_remove_re,
    r#"(?i)(?<=\s)(,|<|>|\/|\\|;|:|'|"|\||`|~|!|\?|@|$|%|^|\*|-|_|=){1}(?=\s)|('|:|\?|,)(?=(?:(?:s|m)\s)|\s|$)|(\(|\)|\[|\]|\{|\})"#
);
regex!(multi_part_re, r"(?i)(?:\(\d+\)|(Part|Pt\.?)\s?\d+)$");
regex!(title_prefix_re, r"(?i)^(The|An|A) (.*?)((?: *\([^)]+\))*)$");
regex!(
    reserved_device_re,
    r"(?i)^(?:aux|com[1-9]|con|lpt[1-9]|nul|prn)\."
);

const BAD_CHARACTERS: [&str; 8] = ["\\", "/", "<", ">", "?", "*", "|", "\""];
const GOOD_CHARACTERS: [&str; 8] = ["+", "+", "", "", "!", "-", "", ""];

/// `CleanFileName(name, namingConfig)`: Lidarr's colon replacement (0
/// delete, 1 dash, 2 space dash, 3 space dash space, 4 smart).
pub fn clean_file_name(name: &str, config: &NamingConfig) -> String {
    let mut result = name.to_string();
    if config.replace_illegal_characters {
        match config.colon_replacement_format {
            4 => {
                result = result.replace(": ", " - ");
                result = result.replace(':', "-");
            }
            other => {
                let replacement = match other {
                    1 => "-",
                    2 => " -",
                    3 => " - ",
                    _ => "",
                };
                result = result.replace(':', replacement);
            }
        }
    } else {
        result = result.replace(':', "");
    }
    for (bad, good) in BAD_CHARACTERS.iter().zip(GOOD_CHARACTERS) {
        result = result.replace(
            bad,
            if config.replace_illegal_characters {
                good
            } else {
                ""
            },
        );
    }
    result
        .trim_start_matches([' ', '.'])
        .trim_end_matches(' ')
        .to_string()
}

fn remove_diacritics(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    text.nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect()
}

/// `CleanTitle`.
pub fn clean_title(title: &str) -> String {
    let title = title.replace('&', "and").replace('/', " ");
    let title = scenify_remove_re().replace_all(&title, "").into_owned();
    remove_diacritics(&title)
}

/// `TitleThe`.
pub fn title_the(title: &str) -> String {
    title_prefix_re().replace(title, "$2, $1$3").into_owned()
}

/// `CleanTitleThe`.
pub fn clean_title_the(title: &str) -> String {
    if let Ok(Some(c)) = title_prefix_re().captures(title) {
        return format!(
            "{}, {}{}",
            clean_title(&c[2]).trim(),
            &c[1],
            clean_title(c.get(3).map_or("", |m| m.as_str()))
        );
    }
    clean_title(title)
}

/// `TitleFirstCharacter`.
fn title_first_character(title: &str) -> String {
    let chars: Vec<char> = title.chars().collect();
    for c in chars.iter().take(2) {
        if c.is_alphanumeric() {
            let upper: String = c.to_uppercase().collect();
            return remove_diacritics(&upper)
                .chars()
                .next()
                .map(String::from)
                .unwrap_or_default();
        }
    }
    "_".into()
}

fn replace_number_token(token: &str, value: i64) -> String {
    let inner = token.trim_matches(['{', '}']);
    match inner.split_once(':') {
        Some((_, zeros)) => format!("{value:0width$}", width = zeros.len()),
        None => value.to_string(),
    }
}

/// The tracks of a file, with their release's media.
struct NamingTrack {
    title: String,
    absolute_track_number: i64,
    medium_number: i64,
    album_release_id: i64,
    artist_name: Option<String>,
    artist_foreign_id: Option<String>,
}

fn track_titles(tracks: &[NamingTrack]) -> Vec<String> {
    let trim = |t: &str| t.trim_end_matches([' ', '.', '?']).to_string();
    if tracks.len() == 1 {
        return vec![trim(&tracks[0].title)];
    }
    let mut titles: Vec<String> = Vec::new();
    for t in tracks {
        let cleaned = multi_part_re().replace(&trim(&t.title), "").trim().to_string();
        if !titles.contains(&cleaned) {
            titles.push(cleaned);
        }
    }
    if titles.iter().all(|t| t.trim().is_empty()) {
        titles.clear();
        for t in tracks {
            let plain = trim(&t.title);
            if !titles.contains(&plain) {
                titles.push(plain);
            }
        }
    }
    titles
}

fn track_title(titles: &[String], separator: &str, max_length: i64, formatter: Option<&str>) -> String {
    let mut max_length = max_length;
    let formatter_length = formatter.and_then(|f| f.trim().parse::<i64>().ok()).unwrap_or(0);
    if formatter_length > 0 {
        max_length = max_length.min(formatter_length);
    }
    let separator = format!(" {} ", separator.trim());
    let joined = titles.join(&separator);
    if joined.len() as i64 <= max_length {
        return joined;
    }
    let first = titles.first().cloned().unwrap_or_default();
    if titles.len() >= 2 {
        let last = titles.last().cloned().unwrap_or_default();
        if first.len() as i64 + last.len() as i64 + 3 <= max_length {
            return format!("{}{{ellipsis}}{last}", first.trim_end_matches([' ', '.']));
        }
    }
    if titles.len() > 1 && first.len() as i64 + 3 <= max_length {
        return format!("{}{{ellipsis}}", first.trim_end_matches([' ', '.']));
    }
    if titles.len() == 1 && first.len() as i64 <= max_length {
        return first;
    }
    let keep: String = first.chars().take((max_length - 3).max(0) as usize).collect();
    format!("{}{{ellipsis}}", keep.trim_end_matches([' ', '.']))
}

/// `BuildTrackFileName` with renaming on.
pub fn track_file_name(
    conn: &Connection,
    naming: &NamingConfig,
    artist: &Artist,
    file: &TrackFile,
    extension: &str,
    max_path: i64,
) -> anyhow::Result<String> {
    if naming.standard_track_format.trim().is_empty() || naming.multi_disc_track_format.trim().is_empty() {
        anyhow::bail!("Standard and Multi track formats cannot be empty");
    }
    let album = store::get_album(conn, file.album_id)?;
    let mut tracks: Vec<NamingTrack> = {
        let mut stmt = conn.prepare_cached(
            "SELECT t.title, t.absolute_track_number, t.medium_number, t.album_release_id, m.name, m.foreign_artist_id
               FROM tracks t LEFT JOIN artist_metadata m ON m.id = t.artist_metadata_id
              WHERE t.track_file_id = ?1 ORDER BY t.id",
        )?;
        let rows = stmt.query_map([file.id], |r| {
            Ok(NamingTrack {
                title: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                absolute_track_number: r.get(1)?,
                medium_number: r.get(2)?,
                album_release_id: r.get(3)?,
                artist_name: r.get(4)?,
                artist_foreign_id: r.get(5)?,
            })
        })?;
        rows.collect::<Result<_, _>>()?
    };
    if tracks.is_empty() {
        return Ok(format!(
            "{}{extension}",
            super::import::rename::original_title(file)
        ));
    }
    tracks.sort_by_key(|t| (t.album_release_id, t.absolute_track_number));
    let release = store::get_release(conn, tracks[0].album_release_id)?;
    let media: Vec<serde_json::Value> = release
        .as_ref()
        .and_then(|r| r.media.as_array().cloned())
        .unwrap_or_default();
    let pattern = if media.len() > 1 {
        &naming.multi_disc_track_format
    } else {
        &naming.standard_track_format
    };
    let medium = media
        .iter()
        .find(|m| m["number"].as_i64() == Some(tracks[0].medium_number));
    let quality_id = crate::music::decision::quality_of(&file.quality);
    let quality_title = crate::store::catalog::list_quality_definitions(conn)?
        .into_iter()
        .find(|d| d.quality_id == quality_id.quality_id)
        .map(|d| d.title)
        .unwrap_or_else(|| {
            crate::music::quality::by_id(quality_id.quality_id)
                .name
                .to_string()
        });
    let quality_proper = if quality_id.version > 1 {
        if quality_id.is_repack {
            "Repack"
        } else {
            "Proper"
        }
    } else {
        ""
    };
    let clean = |t: &str| clean_file_name(t, naming);
    let mut components: Vec<String> = Vec::new();
    let parts: Vec<&str> = pattern.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    for (i, part) in parts.iter().enumerate() {
        let mut component = track_re()
            .replace_all(part, |c: &fancy_regex::Captures<str>| {
                replace_number_token(&c["track"], tracks[0].absolute_track_number)
            })
            .into_owned();
        component = medium_re()
            .replace_all(&component, |c: &fancy_regex::Captures<str>| {
                replace_number_token(&c["medium"], tracks[0].medium_number)
            })
            .into_owned();
        let mut h = Handlers::new();
        let name = artist.metadata.name.clone();
        let n = name.clone();
        h.set("{Artist Name}", move |m: &TokenMatch| {
            Some(truncate(&n, m.custom_format.as_deref()))
        });
        let n = name.clone();
        h.set("{Artist CleanName}", move |m: &TokenMatch| {
            Some(truncate(&clean_title(&n), m.custom_format.as_deref()))
        });
        let n = name.clone();
        h.set("{Artist NameThe}", move |m: &TokenMatch| {
            Some(truncate(&title_the(&n), m.custom_format.as_deref()))
        });
        let n = name.clone();
        h.set("{Artist CleanNameThe}", move |m: &TokenMatch| {
            Some(truncate(&clean_title_the(&n), m.custom_format.as_deref()))
        });
        h.value(
            "{Artist Genre}",
            artist
                .metadata
                .genres
                .get(0)
                .and_then(|g| g.as_str())
                .unwrap_or("")
                .to_string(),
        );
        h.value(
            "{Artist NameFirstCharacter}",
            title_first_character(&title_the(&name)),
        );
        h.value("{Artist MbId}", artist.metadata.foreign_artist_id.clone());
        if let Some(d) = &artist.metadata.disambiguation {
            h.value("{Artist Disambiguation}", d.clone());
        }
        if let Some(album) = &album {
            let t = album.title.clone();
            h.set("{Album Title}", move |m: &TokenMatch| {
                Some(truncate(&t, m.custom_format.as_deref()))
            });
            let t = album.title.clone();
            h.set("{Album CleanTitle}", move |m: &TokenMatch| {
                Some(truncate(&clean_title(&t), m.custom_format.as_deref()))
            });
            let t = album.title.clone();
            h.set("{Album TitleThe}", move |m: &TokenMatch| {
                Some(truncate(&title_the(&t), m.custom_format.as_deref()))
            });
            let t = album.title.clone();
            h.set("{Album CleanTitleThe}", move |m: &TokenMatch| {
                Some(truncate(&clean_title_the(&t), m.custom_format.as_deref()))
            });
            h.value("{Album Type}", album.album_type.clone());
            h.value(
                "{Album Genre}",
                album
                    .genres
                    .get(0)
                    .and_then(|g| g.as_str())
                    .unwrap_or("")
                    .to_string(),
            );
            h.value("{Album MbId}", album.foreign_album_id.clone());
            if let Some(d) = &album.disambiguation {
                h.value("{Album Disambiguation}", d.clone());
            }
            h.value(
                "{Release Year}",
                super::import::library::date_of(album.release_date.as_deref())
                    .map(|d| chrono::Datelike::year(&d).to_string())
                    .unwrap_or_else(|| "Unknown".into()),
            );
        }
        if let Some(m) = medium {
            h.value("{Medium Name}", m["name"].as_str().unwrap_or("").to_string());
            h.value("{Medium Format}", m["format"].as_str().unwrap_or("").to_string());
        }
        let track_artist = tracks[0]
            .artist_name
            .clone()
            .map(|n| (n, tracks[0].artist_foreign_id.clone().unwrap_or_default()))
            .unwrap_or_else(|| (name.clone(), artist.metadata.foreign_artist_id.clone()));
        let n = track_artist.0.clone();
        h.set("{Track ArtistName}", move |m: &TokenMatch| {
            Some(truncate(&n, m.custom_format.as_deref()))
        });
        let n = track_artist.0.clone();
        h.set("{Track ArtistCleanName}", move |m: &TokenMatch| {
            Some(truncate(&clean_title(&n), m.custom_format.as_deref()))
        });
        let n = track_artist.0.clone();
        h.set("{Track ArtistNameThe}", move |m: &TokenMatch| {
            Some(truncate(&title_the(&n), m.custom_format.as_deref()))
        });
        let n = track_artist.0.clone();
        h.set("{Track ArtistCleanNameThe}", move |m: &TokenMatch| {
            Some(truncate(&clean_title_the(&n), m.custom_format.as_deref()))
        });
        h.value("{Track ArtistMbId}", track_artist.1.clone());
        h.set("{Track Title}", |_: &TokenMatch| None);
        h.set("{Track CleanTitle}", |_: &TokenMatch| None);
        let original = super::import::rename::original_title(file);
        h.value("{Original Title}", original);
        h.value(
            "{Original Filename}",
            crate::mediafiles::file_stem(&file.path).to_string(),
        );
        let group = file.release_group.clone().filter(|g| !g.trim().is_empty());
        h.set("{Release Group}", move |m: &TokenMatch| {
            Some(match &group {
                Some(g) => truncate(g, m.custom_format.as_deref()),
                None => m.default_value("Lidarr"),
            })
        });
        h.value("{Quality Full}", quality_title.clone());
        h.value("{Quality Title}", quality_title.clone());
        h.value("{Quality Proper}", quality_proper.to_string());
        if file.media_info.is_object() {
            let mi = &file.media_info;
            h.value(
                "{MediaInfo AudioCodec}",
                crate::music::quality::format_audio_codec(mi["audioFormat"].as_str().unwrap_or(""))
                    .to_string(),
            );
            let channels = mi["audioChannels"].as_i64().unwrap_or(0);
            h.value(
                "{MediaInfo AudioChannels}",
                if channels > 0 {
                    format!("{channels}.0")
                } else {
                    String::new()
                },
            );
            h.value(
                "{MediaInfo AudioBitRate}",
                format!("{} kbps", mi["audioBitrate"].as_i64().unwrap_or(0)),
            );
            let bits = mi["audioBits"].as_i64().unwrap_or(0);
            h.value(
                "{MediaInfo AudioBitsPerSample}",
                if bits == 0 {
                    String::new()
                } else {
                    format!("{bits}bit")
                },
            );
            let rate = mi["audioSampleRate"].as_i64().unwrap_or(0);
            let tenths = (rate * 10 + 500) / 1000;
            h.value(
                "{MediaInfo AudioSampleRate}",
                if tenths % 10 == 0 {
                    format!("{}kHz", tenths / 10)
                } else {
                    format!("{}.{}kHz", tenths / 10, tenths % 10)
                },
            );
        }
        h.value("{Custom Formats}", String::new());
        h.value("{Custom Format}", String::new());
        let mut segment = replace_tokens_by(&component, &h, &clean, true).trim().to_string();
        let mut max_segment = MAX_FILE_NAME_LENGTH.min(max_path);
        if i == parts.len() - 1 {
            max_segment -= extension.len() as i64;
        }
        // `GetLengthWithoutTrackTitle`.
        let without_title = {
            let mut e = Handlers::new();
            e.value("{Track Title}", String::new());
            e.value("{Track CleanTitle}", String::new());
            e.value("{ellipsis}", "...".into());
            replace_tokens_by(&segment, &e, &clean, false).len() as i64
        };
        let max_title = max_segment - without_title;
        let titles = track_titles(&tracks);
        let t = titles.clone();
        h.set("{Track Title}", move |m: &TokenMatch| {
            Some(track_title(&t, "+", max_title, m.custom_format.as_deref()))
        });
        let cleaned: Vec<String> = titles.iter().map(|t| clean_title(t)).collect();
        h.set("{Track CleanTitle}", move |m: &TokenMatch| {
            Some(track_title(
                &cleaned,
                "and",
                max_title,
                m.custom_format.as_deref(),
            ))
        });
        segment = replace_tokens_by(&segment, &h, &clean, false).trim().to_string();
        segment = cleanup_re()
            .replace_all(&segment, |c: &fancy_regex::Captures<str>| {
                c[0].chars().next().map(String::from).unwrap_or_default()
            })
            .into_owned();
        segment = trim_separators_re().replace_all(&segment, "").into_owned();
        segment = segment.replace("{ellipsis}", "...");
        segment = reserved_device_re()
            .replace_all(&segment, |c: &fancy_regex::Captures<str>| c[0].replace('.', "_"))
            .into_owned();
        if !segment.trim().is_empty() {
            components.push(segment);
        }
    }
    Ok(format!("{}{extension}", components.join("/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_cleaned_as_lidarr_cleans_them() {
        assert_eq!(clean_title("Rock & Roll: Part 1"), "Rock and Roll Part 1");
        assert_eq!(title_the("The Glove"), "Glove, The");
        assert_eq!(clean_title_the("The Glove (Live)"), "Glove, The Live");
        assert_eq!(replace_number_token("{track:00}", 3), "03");
        assert_eq!(replace_number_token("{medium}", 2), "2");
    }

    #[test]
    fn a_long_title_is_cut_with_an_ellipsis() {
        let titles = vec!["A very long title indeed".to_string()];
        assert_eq!(track_title(&titles, "+", 10, None), "A very{ellipsis}");
    }
}
