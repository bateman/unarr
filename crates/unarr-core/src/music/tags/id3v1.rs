//! TagLib's `Id3v1.Tag`: the 128 bytes at the end of a file.

use super::genres;
use super::TagFields;

pub const SIZE: usize = 128;

/// `StringHandler.Parse`: Latin-1, cut at the first NUL, trimmed.
fn field(data: &[u8]) -> String {
    let s: String = data.iter().map(|b| *b as char).collect();
    let s = match s.find('\0') {
        Some(i) => &s[..i],
        None => &s[..],
    };
    s.trim().to_string()
}

fn non_empty(s: String) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// `new Id3v1.Tag(data)`'s fields, from the 128 bytes beginning `TAG`.
pub fn parse(data: &[u8]) -> TagFields {
    let title = field(&data[3..33]);
    let artist = field(&data[33..63]);
    let album = field(&data[63..93]);
    let year = field(&data[93..97]);
    let track = if data[125] == 0 && data[126] != 0 {
        data[126] as u32
    } else {
        0
    };
    let genre = data[127];
    TagFields {
        title: non_empty(title),
        performers: if artist.is_empty() {
            Vec::new()
        } else {
            artist.split(';').map(str::to_string).collect()
        },
        album: non_empty(album),
        year: genres::parse_uint(&year).unwrap_or(0),
        track,
        genres: genres::index_to_audio(genre)
            .map(|g| vec![g.to_string()])
            .unwrap_or_default(),
        ..Default::default()
    }
}
