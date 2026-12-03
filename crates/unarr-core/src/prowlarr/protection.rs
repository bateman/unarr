//! Prowlarr's protected download links (`ProtectionService`,
//! `DownloadMappingService`): the indexer's URL is encrypted with the
//! `DownloadProtectionKey` of the `Config` table, so that a client never
//! sees the indexer's own link and its credentials.
//!
//! `Protect`: AES-CBC with PKCS#7 padding, the key the UTF-8 bytes of the
//! configured text (32 characters, so AES-256), a random IV written before
//! the cipher text, the whole Base64. The link then carries it
//! Base64url-encoded without padding (`WebEncoders.Base64UrlEncode`).

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use base64::Engine;

/// `ProtectionService.Protect`, with the IV given.
pub fn protect_with_iv(key: &str, text: &str, iv: [u8; 16]) -> Option<String> {
    let key = key.as_bytes();
    let sealed = match key.len() {
        16 => cbc::Encryptor::<aes::Aes128>::new_from_slices(key, &iv)
            .ok()?
            .encrypt_padded_vec_mut::<Pkcs7>(text.as_bytes()),
        24 => cbc::Encryptor::<aes::Aes192>::new_from_slices(key, &iv)
            .ok()?
            .encrypt_padded_vec_mut::<Pkcs7>(text.as_bytes()),
        32 => cbc::Encryptor::<aes::Aes256>::new_from_slices(key, &iv)
            .ok()?
            .encrypt_padded_vec_mut::<Pkcs7>(text.as_bytes()),
        _ => return None,
    };
    let mut whole = iv.to_vec();
    whole.extend_from_slice(&sealed);
    Some(base64::engine::general_purpose::STANDARD.encode(whole))
}

/// `ProtectionService.Protect`: a fresh random IV each time.
pub fn protect(key: &str, text: &str) -> Option<String> {
    let mut iv = [0u8; 16];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut iv).ok()?;
    protect_with_iv(key, text, iv)
}

/// `ProtectionService.UnProtect`: the text, or empty when it cannot be
/// read, as there.
pub fn unprotect(key: &str, value: &str) -> String {
    if value.trim().is_empty() {
        return value.to_string();
    }
    let value = value.replace(' ', "+");
    let Ok(full) = base64::engine::general_purpose::STANDARD.decode(value.as_bytes()) else {
        return String::new();
    };
    if full.len() < 16 {
        return String::new();
    }
    let (iv, cipher) = full.split_at(16);
    let key = key.as_bytes();
    let plain = match key.len() {
        16 => cbc::Decryptor::<aes::Aes128>::new_from_slices(key, iv)
            .ok()
            .and_then(|d| d.decrypt_padded_vec_mut::<Pkcs7>(cipher).ok()),
        24 => cbc::Decryptor::<aes::Aes192>::new_from_slices(key, iv)
            .ok()
            .and_then(|d| d.decrypt_padded_vec_mut::<Pkcs7>(cipher).ok()),
        32 => cbc::Decryptor::<aes::Aes256>::new_from_slices(key, iv)
            .ok()
            .and_then(|d| d.decrypt_padded_vec_mut::<Pkcs7>(cipher).ok()),
        _ => None,
    };
    plain
        .map(|p| String::from_utf8_lossy(&p).into_owned())
        .unwrap_or_default()
}

/// `DownloadMappingService.ConvertToProxyLink`: the link Prowlarr serves
/// for an indexer's URL, under the server's address and URL base.
pub fn proxy_link(
    key: &str,
    link: &str,
    server: &str,
    url_base: &str,
    api_key: &str,
    indexer_id: i64,
    file: &str,
) -> Option<String> {
    let mut base = url_base.to_string();
    if !base.is_empty() && !base.starts_with('/') {
        base.insert(0, '/');
    }
    let encrypted = protect(key, &uri_display(link))?;
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(encrypted.as_bytes());
    Some(format!(
        "{server}{base}/{indexer_id}/download?apikey={api_key}&link={encoded}&file={}",
        url_encode(file)
    ))
}

/// `Uri.ToString()`, which the original protects: the escaped characters
/// shown as they are (a space, a letter, UTF-8), those that mean something
/// in a URL (`:/?#[]@!$&'()*+,;=%`) and the controls kept escaped, and so
/// are bytes that are not UTF-8 (`%E9` alone).
pub fn uri_display(link: &str) -> String {
    let bytes = link.as_bytes();
    let escaped = |i: usize| -> Option<u8> {
        (bytes.get(i) == Some(&b'%'))
            .then(|| bytes.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok())
            .filter(|v| !(b":/?#[]@!$&'()*+,;=%".contains(v) || *v < 0x20 || *v == 0x7f))
    };
    let mut out = String::with_capacity(link.len());
    let mut i = 0;
    while i < bytes.len() {
        // A run of escapes that may be shown, decoded together.
        let start = i;
        let mut run = Vec::new();
        while let Some(v) = escaped(i) {
            run.push(v);
            i += 3;
        }
        if run.is_empty() {
            let ch = link[i..].chars().next().expect("a char");
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let mut at = start;
        for chunk in run.utf8_chunks() {
            out.push_str(chunk.valid());
            at += chunk.valid().len() * 3;
            let invalid = chunk.invalid().len();
            out.push_str(&link[at..at + invalid * 3]);
            at += invalid * 3;
        }
    }
    out
}

/// `DownloadMappingService.ConvertToNormalLink`: the indexer's URL back,
/// empty when the link cannot be read.
pub fn normal_link(key: &str, link: &str) -> Option<String> {
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(link.trim_end_matches('=').as_bytes())
        .ok()?;
    let text = String::from_utf8(decoded).ok()?;
    Some(unprotect(key, &text))
}

/// `WebUtility.UrlEncode`: letters, digits and `-_.!*()` kept, a space as
/// `+`, every other byte as `%XX` in upper case.
pub fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'*' | b'(' | b')' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "f94597e223cd40ab8f8ab5a9665eb541";

    /// The link of the request list, made by `scripts/prowlarr-link.py`
    /// (openssl) with the IV 00..0f, which the original read.
    #[test]
    fn reads_a_link_the_original_reads() {
        let link = "QUFFQ0F3UUZCZ2NJQ1FvTERBME9EMG9jZXg5eTRRaC9qOXRVNjNwaTcwL0JwYWc1bDlRV3pFUGRYbnZUc0ZhdUlodUwxQkhjRzM3LzRiSjZuNTF0NzkyUDhjR0kyUGdXRTlrOHQvRnVYdHZwZERSelN0ZGxaOW9EYVNIeWNyQkk";
        assert_eq!(
            normal_link(KEY, link).as_deref(),
            Some("http://127.0.0.1:18989/newznab/download/a1f3c2d4e5b6a7c8d9e0f1a2b3c4d5e6.nzb")
        );
    }

    #[test]
    fn protects_as_the_original() {
        let iv: [u8; 16] = std::array::from_fn(|i| i as u8);
        let sealed = protect_with_iv(
            KEY,
            "http://127.0.0.1:18989/newznab/download/a1f3c2d4e5b6a7c8d9e0f1a2b3c4d5e6.nzb",
            iv,
        )
        .unwrap();
        let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sealed.as_bytes());
        assert!(encoded.starts_with("QUFFQ0F3UUZCZ2NJQ1FvTERBME9EMG9jZXg5eTRR"));
        assert_eq!(unprotect(KEY, "not base64 at all"), "");
    }

    #[test]
    fn encodes_a_file_name_as_webutility() {
        assert_eq!(
            url_encode("The Pitt S01E01 [1080p]"),
            "The+Pitt+S01E01+%5B1080p%5D"
        );
    }

    #[test]
    fn shows_a_link_as_uri_tostring() {
        // Unreserved escapes shown, UTF-8 decoded, reserved ones kept.
        assert_eq!(
            uri_display("magnet:?dn=The%20Pitt%2ES01%E2%9C%93&tr=udp%3A%2F%2Fx%3A1%2Fa%26b%23c%25"),
            "magnet:?dn=The Pitt.S01✓&tr=udp%3A%2F%2Fx%3A1%2Fa%26b%23c%25"
        );
        // Controls stay escaped, a lone `%` or a bad pair is text.
        assert_eq!(uri_display("a%0Ab%7Fc%zz%4"), "a%0Ab%7Fc%zz%4");
        // A byte that is not UTF-8 stays escaped; the rest of the run is shown.
        assert_eq!(uri_display("caf%E9%20au%20lait%C3%A9"), "caf%E9 au laité");
        assert_eq!(uri_display("x%41%E9%42"), "xA%E9B");
    }
}
