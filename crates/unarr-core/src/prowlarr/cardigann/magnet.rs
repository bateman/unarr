//! Prowlarr's `MagnetLinkBuilder`: a public magnet link from an info hash
//! (MonoTorrent 3.0.2's `MagnetLink.ToV1String`), and the info hash of a
//! magnet link.

use super::parseutil;

/// The trackers Prowlarr puts in every magnet link it builds, in order.
pub const TRACKERS: [&str; 20] = [
    "http://tracker.opentrackr.org:1337/announce",
    "udp://tracker.auctor.tv:6969/announce",
    "udp://opentracker.i2p.rocks:6969/announce",
    "https://opentracker.i2p.rocks:443/announce",
    "udp://open.demonii.com:1337/announce",
    "udp://tracker.openbittorrent.com:6969/announce",
    "http://tracker.openbittorrent.com:80/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://tracker.moeking.me:6969/announce",
    "udp://explodie.org:6969/announce",
    "udp://exodus.desync.com:6969/announce",
    "udp://uploads.gamecoast.net:6969/announce",
    "udp://tracker1.bt.moack.co.kr:80/announce",
    "udp://tracker.tiny-vps.com:6969/announce",
    "udp://tracker.theoks.net:6969/announce",
    "udp://tracker.skyts.net:6969/announce",
    "udp://tracker-udp.gbitt.info:80/announce",
    "udp://open.tracker.ink:6969/announce",
    "udp://movies.zsw.ca:6969/announce",
];

/// `MagnetLinkBuilder.BuildPublicMagnetLink`: `magnet:?xt=urn:btih:` with
/// the hash in upper case hex, `&dn=` the title (when not empty) and one
/// `&tr=` per tracker. A hash that is not 40 or 64 hex digits is an error,
/// as `InfoHash.FromHex` throws.
pub fn build_public_magnet_link(info_hash: &str, release_title: &str) -> Result<String, String> {
    let hash = info_hash_from_hex(info_hash)?;
    let mut link = String::from("magnet:?xt=urn:btih:");
    for b in hash {
        link.push_str(&format!("{b:02X}"));
    }
    if !release_title.is_empty() {
        link.push_str("&dn=");
        link.push_str(&url_encode_query(release_title));
    }
    for tracker in TRACKERS {
        link.push_str("&tr=");
        link.push_str(&url_encode_query(tracker));
    }
    Ok(link)
}

/// `MagnetLinkBuilder.GetInfoHashFromMagnet`: what follows the last `:` of
/// the `xt` argument, `None` when the link has no query or no `xt`.
pub fn get_info_hash_from_magnet(magnet: &str) -> Option<String> {
    let xt = parseutil::get_argument_from_query_string(magnet, "xt").ok()?;
    Some(xt.rsplit(':').next().unwrap_or_default().to_string())
}

/// `InfoHash.FromHex`: two characters per byte, each pair read by
/// `byte.Parse` with `NumberStyles.HexNumber` (white space around allowed).
fn info_hash_from_hex(hex: &str) -> Result<Vec<u8>, String> {
    let chars: Vec<char> = hex.chars().collect();
    if chars.len() != 40 && chars.len() != 64 {
        return Err(
            "V1 InfoHashes must be 40 characters long, V2 infohashes must be 64 characters long. \
                    (Parameter 'infoHash')"
                .to_string(),
        );
    }
    chars
        .chunks(2)
        .map(|pair| {
            let text: String = pair.iter().collect();
            let trimmed = text.trim_matches(|c: char| c == ' ' || ('\t'..='\r').contains(&c));
            if trimmed.is_empty() || !trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("The input string '{text}' was not in a correct format."));
            }
            u8::from_str_radix(trimmed, 16)
                .map_err(|_| format!("The input string '{text}' was not in a correct format."))
        })
        .collect()
}

/// MonoTorrent's `UrlEncodeQueryUTF8`: .NET's `HttpUtility.UrlEncode` of
/// the UTF-8 bytes (letters, digits and `-_.!*()` kept, lower case `%xx`
/// otherwise), with the space as `%20` rather than `+`.
fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!*()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02x}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_public_magnet_links() {
        let link = build_public_magnet_link(
            "d8bde635f573acb390c7d7e7efc1556965fdc802",
            "A b'c!~*()\u{e9}/+&=?#[]",
        )
        .expect("valid hash");
        // As Prowlarr 3.1.0 printed it.
        let expected = "magnet:?xt=urn:btih:D8BDE635F573ACB390C7D7E7EFC1556965FDC802\
            &dn=A%20b%27c!%7e*()%c3%a9%2f%2b%26%3d%3f%23%5b%5d\
            &tr=http%3a%2f%2ftracker.opentrackr.org%3a1337%2fannounce\
            &tr=udp%3a%2f%2ftracker.auctor.tv%3a6969%2fannounce\
            &tr=udp%3a%2f%2fopentracker.i2p.rocks%3a6969%2fannounce\
            &tr=https%3a%2f%2fopentracker.i2p.rocks%3a443%2fannounce\
            &tr=udp%3a%2f%2fopen.demonii.com%3a1337%2fannounce\
            &tr=udp%3a%2f%2ftracker.openbittorrent.com%3a6969%2fannounce\
            &tr=http%3a%2f%2ftracker.openbittorrent.com%3a80%2fannounce\
            &tr=udp%3a%2f%2fopen.stealth.si%3a80%2fannounce\
            &tr=udp%3a%2f%2ftracker.torrent.eu.org%3a451%2fannounce\
            &tr=udp%3a%2f%2ftracker.moeking.me%3a6969%2fannounce\
            &tr=udp%3a%2f%2fexplodie.org%3a6969%2fannounce\
            &tr=udp%3a%2f%2fexodus.desync.com%3a6969%2fannounce\
            &tr=udp%3a%2f%2fuploads.gamecoast.net%3a6969%2fannounce\
            &tr=udp%3a%2f%2ftracker1.bt.moack.co.kr%3a80%2fannounce\
            &tr=udp%3a%2f%2ftracker.tiny-vps.com%3a6969%2fannounce\
            &tr=udp%3a%2f%2ftracker.theoks.net%3a6969%2fannounce\
            &tr=udp%3a%2f%2ftracker.skyts.net%3a6969%2fannounce\
            &tr=udp%3a%2f%2ftracker-udp.gbitt.info%3a80%2fannounce\
            &tr=udp%3a%2f%2fopen.tracker.ink%3a6969%2fannounce\
            &tr=udp%3a%2f%2fmovies.zsw.ca%3a6969%2fannounce";
        assert_eq!(link, expected);
    }

    #[test]
    fn rejects_bad_hashes() {
        assert!(build_public_magnet_link("abc", "x").is_err());
        assert!(build_public_magnet_link(&"zz".repeat(20), "x").is_err());
        let spaced = build_public_magnet_link(&" a".repeat(20), "").expect("white space is allowed");
        assert!(spaced.starts_with("magnet:?xt=urn:btih:0A0A0A0A0A0A0A0A0A0A0A0A0A0A0A0A0A0A0A0A&tr="));
    }

    #[test]
    fn reads_info_hashes() {
        assert_eq!(
            get_info_hash_from_magnet("magnet:?xt=urn:btih:ABCDEF&dn=x").as_deref(),
            Some("ABCDEF")
        );
        assert_eq!(get_info_hash_from_magnet("magnet:?dn=x"), None);
        assert_eq!(get_info_hash_from_magnet("http://x/file.torrent"), None);
    }
}
