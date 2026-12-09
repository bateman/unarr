//! Lidarr's `AudioTag.Write` and `AudioTagService.RemoveAllTags`, on
//! TagLib#'s writers (decision 5 of phase 6, B): the formats whose files
//! Unarr writes byte for byte as the original does, the padding set aside,
//! checked against the files the original wrote
//! (`tests/fixtures/lidarr/golden-retag/written`). The others are not
//! written: [`supports`] says which.
//!
//! FLAC: the Vorbis comment is TagLib's `XiphComment`, whose fields live in
//! a .NET `Dictionary`: a removed key frees its slot and the next new key
//! takes the slot freed last, which is what orders the fields the original
//! writes ([`Fields`]).

use std::io::Write as _;
use std::path::Path;

use chrono::{Datelike, NaiveDate};

use super::{corrupt, AudioTag, TagError, TagResult};

/// Whether Unarr writes the tags of a file of this name.
pub fn supports(path: &Path) -> bool {
    matches!(extension(path).as_str(), "flac" | "mp3")
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// `AudioTag.Write`, after `RemoveAllTags` when `scrub`: the library's
/// tags, and `image` (the album's cover) embedded when given.
pub fn write(path: &Path, tag: &AudioTag, image: Option<&Path>, scrub: bool) -> TagResult<()> {
    let picture = match image {
        Some(p) => Some(Picture::from_file(p)?),
        None => None,
    };
    match extension(path).as_str() {
        "flac" => write_flac(path, tag, picture, scrub),
        "mp3" => super::write_id3::write_mpeg(path, tag, picture, scrub),
        other => Err(TagError::Unsupported(format!("no tag writer for .{other}"))),
    }
}

/// `ToUpper(CultureInfo.InvariantCulture)`: one character for one.
fn invariant_upper(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut up = c.to_uppercase();
            match (up.next(), up.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

/// The fields of an `XiphComment`, as its `Dictionary<string, string[]>`
/// keeps them.
#[derive(Debug, Clone, Default)]
struct Fields {
    entries: Vec<Option<(String, Vec<String>)>>,
    /// The slots freed, the last freed on top.
    free: Vec<usize>,
}

impl Fields {
    fn find(&self, key: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| e.as_ref().is_some_and(|(k, _)| k == key))
    }

    fn put(&mut self, key: String, values: Vec<String>) {
        if let Some(i) = self.find(&key) {
            self.entries[i] = Some((key, values));
        } else if let Some(i) = self.free.pop() {
            self.entries[i] = Some((key, values));
        } else {
            self.entries.push(Some((key, values)));
        }
    }

    fn first(&self, key: &str) -> Option<&str> {
        self.find(key)
            .and_then(|i| self.entries[i].as_ref())
            .and_then(|(_, v)| v.first().map(String::as_str))
    }

    /// `RemoveField`.
    fn remove(&mut self, key: &str) {
        let key = invariant_upper(key);
        if let Some(i) = self.find(&key) {
            self.entries[i] = None;
            self.free.push(i);
        }
    }

    /// `SetField(key, params string[])`: the values that are not blank,
    /// or the field removed.
    fn set(&mut self, key: &str, values: &[&str]) {
        let key = invariant_upper(key);
        let kept: Vec<String> = values
            .iter()
            .filter(|v| !v.trim().is_empty())
            .map(|v| v.to_string())
            .collect();
        if kept.is_empty() {
            self.remove(&key);
        } else {
            self.put(key, kept);
        }
    }

    fn set_opt(&mut self, key: &str, value: Option<&str>) {
        self.set(key, value.as_slice());
    }

    /// `SetField(key, uint number, format)`: 0 removes.
    fn set_number(&mut self, key: &str, number: u32, width: usize) {
        if number == 0 {
            self.remove(key);
        } else {
            self.set(key, &[&format!("{number:0width$}")]);
        }
    }

    /// The `uint` the first value of `key`, or the part `index` of
    /// `fallback` split on `/`, reads as (`TrackCount`, `DiscCount`).
    fn count(&self, key: &str, fallback: &str) -> u32 {
        if let Some(n) = self.first(key).and_then(|t| t.parse::<u32>().ok()) {
            return n;
        }
        self.first(fallback)
            .and_then(|t| {
                let parts: Vec<&str> = t.split('/').collect();
                if parts.len() > 1 {
                    parts[1].parse::<u32>().ok()
                } else {
                    None
                }
            })
            .unwrap_or(0)
    }
}

/// `XiphComment`: the vendor and the fields.
#[derive(Debug, Clone, Default)]
struct XiphComment {
    vendor: String,
    fields: Fields,
}

impl XiphComment {
    /// `XiphComment.Parse`: a key seen again gets the value appended,
    /// blank or not; a new key goes through `SetField`.
    fn parse(data: &[u8]) -> XiphComment {
        let mut c = XiphComment::default();
        let le = |i: usize| -> Option<usize> {
            data.get(i..i + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        };
        let Some(vendor_len) = le(0) else { return c };
        c.vendor = data
            .get(4..4 + vendor_len)
            .map(|v| String::from_utf8_lossy(v).into_owned())
            .unwrap_or_default();
        let mut pos = 4 + vendor_len;
        let Some(count) = le(pos) else { return c };
        pos += 4;
        for _ in 0..count {
            let Some(len) = le(pos) else { break };
            pos += 4;
            let Some(entry) = data.get(pos..pos + len) else {
                break;
            };
            pos += len;
            let entry = String::from_utf8_lossy(entry);
            let Some(eq) = entry.find('=') else { continue };
            let key = invariant_upper(&entry[..eq]);
            let value = &entry[eq + 1..];
            match c.fields.find(&key) {
                Some(i) => {
                    if let Some((_, values)) = c.fields.entries[i].as_mut() {
                        values.push(value.to_string());
                    }
                }
                None => c.fields.set(&key, &[value]),
            }
        }
        c
    }

    /// `XiphComment.Render(false)`.
    fn render(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(self.vendor.len() as u32).to_le_bytes());
        out.extend_from_slice(self.vendor.as_bytes());
        let entries: Vec<(&String, &String)> = self
            .fields
            .entries
            .iter()
            .flatten()
            .flat_map(|(k, values)| values.iter().map(move |v| (k, v)))
            .collect();
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for (k, v) in entries {
            let len = k.len() + 1 + v.len();
            out.extend_from_slice(&(len as u32).to_le_bytes());
            out.extend_from_slice(k.as_bytes());
            out.push(b'=');
            out.extend_from_slice(v.as_bytes());
        }
        out
    }

    /// The generic `Tag` setters `AudioTag.Write` calls, as `XiphComment`
    /// implements them, then its Xiph branch.
    fn apply(&mut self, t: &AudioTag) {
        let f = &mut self.fields;
        f.set_opt("TITLE", t.title.as_deref());
        f.set("ARTIST", &strs(&t.performers));
        f.set("ALBUMARTIST", &strs(&t.album_artists));
        // `Track`: the total first, as the file has it.
        let count = f.count("TRACKTOTAL", "TRACKNUMBER");
        f.set_number("TRACKTOTAL", count, 1);
        f.set_number("TRACKNUMBER", t.track, 2);
        f.set_number("TRACKTOTAL", t.track_count, 1);
        f.set_opt("ALBUM", t.album.as_deref());
        let count = f.count("DISCTOTAL", "DISCNUMBER");
        f.set_number("DISCTOTAL", count, 1);
        f.set_number("DISCNUMBER", t.disc, 1);
        f.set_number("DISCTOTAL", t.disc_count, 1);
        f.set_opt("ORGANIZATION", t.publisher.as_deref());
        f.set("GENRE", &strs(&t.genres));
        f.set_opt("RELEASECOUNTRY", t.mb_release_country.as_deref());
        f.set_opt("MUSICBRAINZ_ALBUMSTATUS", t.mb_release_status.as_deref());
        f.set_opt("MUSICBRAINZ_ALBUMTYPE", t.mb_release_type.as_deref());
        f.set_opt("MUSICBRAINZ_ALBUMID", t.mb_release_id.as_deref());
        let ids = split_ids(t.mb_artist_id.as_deref());
        f.set("MUSICBRAINZ_ARTISTID", &ids);
        let ids = split_ids(t.mb_release_artist_id.as_deref());
        f.set("MUSICBRAINZ_ALBUMARTISTID", &ids);
        f.set_opt("MUSICBRAINZ_RELEASEGROUPID", t.mb_release_group_id.as_deref());
        f.set_opt("MUSICBRAINZ_TRACKID", t.mb_track_id.as_deref());

        // Lidarr's Xiph branch: `Publisher` and `Track` cleared, then
        // Picard's names.
        f.remove("ORGANIZATION");
        let count = f.count("TRACKTOTAL", "TRACKNUMBER");
        f.set_number("TRACKTOTAL", count, 1);
        f.remove("TRACKNUMBER");
        f.set_opt("DATE", day(t.date).as_deref());
        f.set_opt("ORIGINALDATE", day(t.original_release_date).as_deref());
        let year = t.original_release_date.map(|d| d.year().to_string());
        f.set_opt("ORIGINALYEAR", year.as_deref());
        f.set_number("TRACKTOTAL", t.track_count, 1);
        f.set_number("TOTALTRACKS", t.track_count, 1);
        f.set_number("TRACKNUMBER", t.track, 1);
        f.set_number("TOTALDISCS", t.disc_count, 1);
        f.set_opt("MEDIA", t.media.as_deref());
        f.set_opt("LABEL", t.publisher.as_deref());
        f.set_opt("MUSICBRAINZ_ALBUMCOMMENT", t.mb_album_comment.as_deref());
        f.set_opt("MUSICBRAINZ_RELEASETRACKID", t.mb_release_track_id.as_deref());
        f.set_opt("RELEASESTATUS", t.mb_release_status.as_deref());
        f.set_opt("RELEASETYPE", t.mb_release_type.as_deref());
    }
}

fn strs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

fn split_ids(v: Option<&str>) -> Vec<&str> {
    v.map(|s| s.split('/').collect()).unwrap_or_default()
}

fn day(d: Option<NaiveDate>) -> Option<String> {
    d.map(|d| d.format("%Y-%m-%d").to_string())
}

/// `TagLib.Picture` as `new Picture(path)` makes it, or as a FLAC
/// `PICTURE` block holds it.
#[derive(Debug, Clone)]
pub(super) struct Picture {
    pub(super) kind: u32,
    pub(super) mime: String,
    pub(super) description: String,
    width: u32,
    height: u32,
    depth: u32,
    colors: u32,
    pub(super) data: Vec<u8>,
}

impl Picture {
    /// `new Picture(path)`: the front cover, named by the file, its type
    /// by its extension.
    fn from_file(path: &Path) -> TagResult<Picture> {
        let data = std::fs::read(path)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let mime = mime_from_extension(&extension(path)).to_string();
        Ok(Picture {
            kind: if mime.starts_with("image/") { 3 } else { 0 },
            mime,
            description: name,
            width: 0,
            height: 0,
            depth: 0,
            colors: 0,
            data,
        })
    }

    /// `Flac.Picture(ByteVector)`.
    fn parse_flac(b: &[u8]) -> TagResult<Picture> {
        let mut pos = 0usize;
        let u32_at = |pos: &mut usize| -> TagResult<u32> {
            let v = b
                .get(*pos..*pos + 4)
                .map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
            *pos += 4;
            v.ok_or_else(|| TagError::Corrupt("Invalid picture block".into()))
        };
        let kind = u32_at(&mut pos)?;
        let mime_len = u32_at(&mut pos)? as usize;
        let mime: String = b
            .get(pos..pos + mime_len)
            .ok_or_else(|| TagError::Corrupt("Invalid picture block".into()))?
            .iter()
            .map(|&c| c as char)
            .collect();
        pos += mime_len;
        let desc_len = u32_at(&mut pos)? as usize;
        let description = b
            .get(pos..pos + desc_len)
            .map(|d| String::from_utf8_lossy(d).into_owned())
            .ok_or_else(|| TagError::Corrupt("Invalid picture block".into()))?;
        pos += desc_len;
        let width = u32_at(&mut pos)?;
        let height = u32_at(&mut pos)?;
        let depth = u32_at(&mut pos)?;
        let colors = u32_at(&mut pos)?;
        let len = u32_at(&mut pos)? as usize;
        let data = b
            .get(pos..pos + len)
            .ok_or_else(|| TagError::Corrupt("Invalid picture block".into()))?
            .to_vec();
        Ok(Picture {
            kind,
            mime,
            description,
            width,
            height,
            depth,
            colors,
            data,
        })
    }

    /// `Flac.Picture.Render`.
    fn render_flac(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32 + self.data.len());
        out.extend_from_slice(&self.kind.to_be_bytes());
        let mime: Vec<u8> = self
            .mime
            .chars()
            .map(|c| if (c as u32) < 256 { c as u8 } else { b'?' })
            .collect();
        out.extend_from_slice(&(mime.len() as u32).to_be_bytes());
        out.extend_from_slice(&mime);
        out.extend_from_slice(&(self.description.len() as u32).to_be_bytes());
        out.extend_from_slice(self.description.as_bytes());
        for v in [self.width, self.height, self.depth, self.colors] {
            out.extend_from_slice(&v.to_be_bytes());
        }
        out.extend_from_slice(&(self.data.len() as u32).to_be_bytes());
        out.extend_from_slice(&self.data);
        out
    }
}

/// `Picture.GetMimeFromExtension`, for the images a cover can be.
fn mime_from_extension(ext: &str) -> &'static str {
    match ext {
        "bmp" | "bm" => "image/bmp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "tif" | "tiff" => "image/tiff",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

/// One FLAC metadata block.
struct Block {
    kind: u8,
    data: Vec<u8>,
}

const BLOCK_HEADER: usize = 4;
const STREAM_INFO: u8 = 0;
const PADDING: u8 = 1;
const VORBIS_COMMENT: u8 = 4;
const PICTURE: u8 = 6;

/// `Flac.File.Save` after the setters: the stream header and the blocks
/// TagLib does not handle kept, then the comment, the pictures and the
/// padding left, or 4 KiB of it when the blocks outgrow their room.
fn write_flac(path: &Path, tag: &AudioTag, picture: Option<Picture>, scrub: bool) -> TagResult<()> {
    let file = std::fs::read(path)?;
    if file.starts_with(b"ID3") || file.starts_with(super::ape::IDENTIFIER) {
        return Err(TagError::Unsupported(
            "FLAC with a leading ID3v2 or APE tag".into(),
        ));
    }
    let Some(found) = file.windows(4).position(|w| w == b"fLaC") else {
        return corrupt("FLAC stream not found at starting position.");
    };
    let start = found + 4;
    let mut pos = start;
    let mut blocks = Vec::new();
    loop {
        let Some(h) = file.get(pos..pos + BLOCK_HEADER) else {
            return corrupt("Block header could not be read.");
        };
        let last = h[0] & 0x80 != 0;
        let kind = h[0] & 0x7f;
        let len = u32::from_be_bytes([0, h[1], h[2], h[3]]) as usize;
        let Some(data) = file.get(pos + BLOCK_HEADER..pos + BLOCK_HEADER + len) else {
            return corrupt("Block data could not be read.");
        };
        blocks.push(Block {
            kind,
            data: data.to_vec(),
        });
        pos += BLOCK_HEADER + len;
        if last {
            break;
        }
    }
    let end = pos;
    if has_end_tag(&file[end..]) {
        return Err(TagError::Unsupported(
            "FLAC with a trailing ID3v1 or APE tag".into(),
        ));
    }
    if blocks.first().map(|b| b.kind) != Some(STREAM_INFO) {
        return corrupt("FLAC stream does not begin with StreamInfo.");
    }

    // `Metadata`: the first comment, the pictures with data.
    let mut comment = None;
    let mut pictures = Vec::new();
    if !scrub {
        for b in &blocks {
            if b.data.is_empty() {
                continue;
            }
            match b.kind {
                VORBIS_COMMENT if comment.is_none() => comment = Some(XiphComment::parse(&b.data)),
                PICTURE => pictures.push(Picture::parse_flac(&b.data)?),
                _ => {}
            }
        }
    }
    let mut comment = comment.unwrap_or_default();
    comment.apply(tag);
    if let Some(p) = picture {
        pictures = vec![p];
    }

    let mut new_blocks = vec![Block {
        kind: STREAM_INFO,
        data: blocks[0].data.clone(),
    }];
    for b in &blocks {
        if !matches!(b.kind, STREAM_INFO | VORBIS_COMMENT | PICTURE | PADDING) {
            new_blocks.push(Block {
                kind: b.kind,
                data: b.data.clone(),
            });
        }
    }
    new_blocks.push(Block {
        kind: VORBIS_COMMENT,
        data: comment.render(),
    });
    for p in &pictures {
        new_blocks.push(Block {
            kind: PICTURE,
            data: p.render_flac(),
        });
    }
    let length: usize = new_blocks.iter().map(|b| BLOCK_HEADER + b.data.len()).sum();
    let room = (end - start) as i64 - BLOCK_HEADER as i64 - length as i64;
    let padding = if room < 0 { 4096 } else { room as usize };
    if padding != 0 {
        new_blocks.push(Block {
            kind: PADDING,
            data: vec![0; padding],
        });
    }
    let mut metadata = Vec::with_capacity(length + BLOCK_HEADER + padding);
    let count = new_blocks.len();
    for (i, b) in new_blocks.iter().enumerate() {
        let len = b.data.len() as u32;
        if len > 0xff_ffff {
            return Err(TagError::Unsupported("a FLAC block over 16 MiB".into()));
        }
        let flag = if i == count - 1 { 0x80 } else { 0 };
        metadata.push(b.kind | flag);
        metadata.extend_from_slice(&len.to_be_bytes()[1..]);
        metadata.extend_from_slice(&b.data);
    }
    replace_range(path, &file, start, end, &metadata, false)
}

/// Whether the bytes after the stream end with an ID3v1 or APE tag.
fn has_end_tag(tail: &[u8]) -> bool {
    let n = tail.len();
    (n >= 128 && &tail[n - 128..n - 125] == b"TAG")
        || (n >= 32 && &tail[n - 32..n - 24] == super::ape::IDENTIFIER)
}

/// The whole file rewritten, in place when only bytes change, else
/// through a file beside it renamed over it.
pub(super) fn replace_whole(path: &Path, new: &[u8]) -> TagResult<()> {
    let old_len = std::fs::metadata(path)?.len() as usize;
    if old_len == new.len() {
        let mut f = std::fs::OpenOptions::new().write(true).open(path)?;
        f.write_all(new)?;
        f.flush()?;
        return Ok(());
    }
    replace_range(path, new, 0, new.len(), new, true)
}

/// `File.Insert(data, start, replace)`: in place when the length holds,
/// else through a file beside it renamed over it.
fn replace_range(
    path: &Path,
    file: &[u8],
    start: usize,
    end: usize,
    data: &[u8],
    whole: bool,
) -> TagResult<()> {
    if !whole && data.len() == end - start {
        let mut f = std::fs::OpenOptions::new().write(true).open(path)?;
        use std::io::{Seek, SeekFrom};
        f.seek(SeekFrom::Start(start as u64))?;
        f.write_all(data)?;
        f.flush()?;
        return Ok(());
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.unarr-tags"));
    let written = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&temp)?;
        if whole {
            f.write_all(data)?;
        } else {
            f.write_all(&file[..start])?;
            f.write_all(data)?;
            f.write_all(&file[end..])?;
        }
        f.sync_all()?;
        if let Ok(meta) = std::fs::metadata(path) {
            let _ = std::fs::set_permissions(&temp, meta.permissions());
        }
        std::fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    Ok(written?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_key_frees_its_slot_for_the_next_new_one() {
        let mut f = Fields::default();
        for k in ["A", "B", "C", "D"] {
            f.set(k, &["1"]);
        }
        f.remove("B");
        f.remove("D");
        f.set("E", &["1"]);
        f.set("F", &["1"]);
        f.set("G", &["1"]);
        let keys: Vec<&str> = f.entries.iter().flatten().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["A", "F", "C", "E", "G"]);
        // Blank values remove, and a missing key removes nothing.
        f.set("A", &[" "]);
        f.remove("Z");
        f.set("H", &["1"]);
        let keys: Vec<&str> = f.entries.iter().flatten().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["H", "F", "C", "E", "G"]);
    }
}
