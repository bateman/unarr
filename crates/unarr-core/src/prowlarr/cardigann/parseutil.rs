//! Prowlarr's number and string helpers, as the Cardigann engine calls
//! them: `ParseUtil` (sizes, counts, ids, query strings), `StringUtil`
//! (`MakeValidFileName`, the `validfilename` filter) and `CookieUtil`
//! (cookie headers to and from name/value pairs).
//!
//! Numbers are read as .NET reads them with `NumberStyles.Any` and the
//! invariant culture, after `NormalizeNumber` has cleaned them; an error
//! carries the text of the .NET exception the original would throw.

use fancy_regex::Regex;
use std::sync::LazyLock;

static IMDB_ID: LazyLock<Regex> = LazyLock::new(|| {
    // `^(?:tt)?(\d{1,8})$`, with .NET's `$` (end, or before a final newline).
    Regex::new(r"^(?:tt)?(\d{1,8})(?=\n?\z)").expect("valid pattern")
});
static MULTI_SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect("valid pattern"));
// Everything `char.IsDigit` (Unicode decimal digits), '.' and ',' do not keep.
static NOT_NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{Nd}.,]").expect("valid pattern"));
static COOKIE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"([^\(\)<>@,;:\\"/\[\]\?=\{\}\s]+)=([^,;\\"\s]+)"#).expect("valid pattern")
});

const COOKIE_FILTER_PROPS: [&str; 12] = [
    "COMMENT",
    "COMMENTURL",
    "DISCORD",
    "DOMAIN",
    "EXPIRES",
    "MAX-AGE",
    "PATH",
    "PORT",
    "SECURE",
    "VERSION",
    "HTTPONLY",
    "SAMESITE",
];
const COOKIE_INVALID_KEY_CHARS: [char; 20] = [
    '(', ')', '<', '>', '@', ',', ';', ':', '\\', '"', '/', '[', ']', '?', '=', '{', '}', ' ', '\t', '\n',
];
const COOKIE_INVALID_VALUE_CHARS: [char; 7] = ['"', ',', ';', '\\', ' ', '\t', '\n'];

/// `ParseUtil.NormalizeMultiSpaces`: trimmed, runs of white space as one space.
pub fn normalize_multi_spaces(s: &str) -> String {
    MULTI_SPACES.replace_all(s.trim(), " ").into_owned()
}

/// `ParseUtil.NormalizeNumber`: digits, dots and commas only, then the
/// separators rewritten (dots to commas for an integer without both
/// kinds, commas to dots and all but the last dot dropped otherwise).
fn normalize_number(s: &str, is_int: bool) -> String {
    // Nothing but digits and separators is left, so .NET's `Trim()` and
    // `Replace("-", "0")` change nothing.
    let val = NOT_NUMBER.replace_all(s, "").into_owned();
    if is_int {
        if val.contains(',') && val.contains('.') {
            return val;
        }
        return if val.is_empty() {
            "0".to_string()
        } else {
            val.replace('.', ",")
        };
    }
    let mut val = if val.is_empty() {
        "0".to_string()
    } else {
        val.replace(',', ".")
    };
    if val.matches('.').count() > 1 {
        let last = val.rfind('.').unwrap_or(0);
        val = format!("{}{}", val[..last].replace('.', ""), &val[last..]);
    }
    val
}

fn format_error(s: &str) -> String {
    format!("The input string '{s}' was not in a correct format.")
}

/// .NET's floating point parse of a normalized number: ASCII digits with
/// at most one dot, at least one digit.
fn parse_net_float<T: std::str::FromStr>(s: &str) -> Result<T, String> {
    let ok = s.chars().all(|c| c.is_ascii_digit() || c == '.')
        && s.chars().any(|c| c.is_ascii_digit())
        && s.matches('.').count() <= 1;
    if !ok {
        return Err(format_error(s));
    }
    s.parse::<T>().map_err(|_| format_error(s))
}

/// .NET's integer parse of a normalized number with `NumberStyles.Any`:
/// commas group digits before the dot, digits after the dot must be zeros.
fn parse_net_integer(s: &str, max: i64, type_name: &str) -> Result<i64, String> {
    let mut value: i64 = 0;
    let mut too_big = false;
    let mut digits = false;
    let mut decimal = false;
    let mut fraction = false;
    let mut consumed = 0;
    for c in s.chars() {
        if c.is_ascii_digit() {
            digits = true;
            if decimal {
                fraction |= c != '0';
            } else {
                let d = i64::from(c as u8 - b'0');
                match value.checked_mul(10).and_then(|v| v.checked_add(d)) {
                    Some(v) if v <= max => value = v,
                    _ => too_big = true,
                }
            }
        } else if c == '.' && !decimal {
            decimal = true;
        } else if c == ',' && digits && !decimal {
        } else {
            break;
        }
        consumed += 1;
    }
    if consumed != s.chars().count() || !digits {
        return Err(format_error(s));
    }
    if too_big || fraction {
        return Err(format!(
            "Value was either too large or too small for an {type_name}."
        ));
    }
    Ok(value)
}

/// `ParseUtil.CoerceDouble`.
pub fn coerce_double(s: &str) -> Result<f64, String> {
    parse_net_float(&normalize_number(s, false))
}

/// `ParseUtil.CoerceFloat` (single precision, as the original).
pub fn coerce_float(s: &str) -> Result<f32, String> {
    parse_net_float(&normalize_number(s, false))
}

/// `ParseUtil.CoerceInt`.
pub fn coerce_int(s: &str) -> Result<i32, String> {
    parse_net_integer(&normalize_number(s, true), i64::from(i32::MAX), "Int32").map(|v| v as i32)
}

/// `ParseUtil.CoerceLong`.
pub fn coerce_long(s: &str) -> Result<i64, String> {
    parse_net_integer(&normalize_number(s, true), i64::MAX, "Int64")
}

/// `ParseUtil.TryCoerceDouble`.
pub fn try_coerce_double(s: &str) -> Option<f64> {
    coerce_double(s).ok()
}

/// `ParseUtil.TryCoerceFloat`.
pub fn try_coerce_float(s: &str) -> Option<f32> {
    coerce_float(s).ok()
}

/// `ParseUtil.TryCoerceInt`.
pub fn try_coerce_int(s: &str) -> Option<i32> {
    coerce_int(s).ok()
}

/// `ParseUtil.TryCoerceLong`.
pub fn try_coerce_long(s: &str) -> Option<i64> {
    coerce_long(s).ok()
}

/// `ParseUtil.GetLongFromString`: the first run of ASCII digits, 0 when
/// there is none, `None` for a blank string.
pub fn get_long_from_string(s: &str) -> Result<Option<i64>, String> {
    if s.trim().is_empty() {
        return Ok(None);
    }
    let digits: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    coerce_long(&digits).map(Some)
}

/// `ParseUtil.GetImdbId`: "tt0183790", "0183790" or "183790" give 183790.
/// Digits of other scripts, where the original throws, give `None`.
pub fn get_imdb_id(value: &str) -> Option<i32> {
    let caps = IMDB_ID.captures(value).ok()??;
    // .NET's `\d` takes any Unicode digit; `int.Parse` would then throw.
    caps.get(1)?.as_str().parse().ok()
}

/// `ParseUtil.GetFullImdbId`: "tt" and at least seven digits, `None` for 0.
pub fn get_full_imdb_id(value: &str) -> Option<String> {
    match get_imdb_id(value) {
        None | Some(0) => None,
        Some(id) => Some(format!("tt{id:07}")),
    }
}

/// `ParseUtil.GetArgumentFromQueryString`: the first value of `argument`
/// (names compared ignoring case) in the query of `url`. The original
/// throws when the url has no `?` or the argument is missing.
pub fn get_argument_from_query_string(url: &str, argument: &str) -> Result<String, String> {
    let Some((_, query)) = url.split_once('?') else {
        return Err("Index was outside the bounds of the array.".to_string());
    };
    let query = query.split_once('#').map_or(query, |(q, _)| q);
    let query = query.strip_prefix('?').unwrap_or(query);
    for segment in query.split('&') {
        let (name, value) = match segment.split_once('=') {
            Some((n, v)) => (n, v),
            None if segment.is_empty() => continue,
            None => (segment, ""),
        };
        if ordinal_ignore_case_eq(&query_decode(name), argument) {
            return Ok(query_decode(value));
        }
    }
    Err(format!(
        "The given key '{argument}' was not present in the dictionary."
    ))
}

/// `StringComparer.OrdinalIgnoreCase`: code points compared upper-cased.
fn ordinal_ignore_case_eq(a: &str, b: &str) -> bool {
    let up = |c: char| c.to_uppercase().next().unwrap_or(c);
    a.chars().count() == b.chars().count() && a.chars().zip(b.chars()).all(|(x, y)| up(x) == up(y))
}

/// What `QueryHelpers.ParseQuery` does to a name or a value: `+` is a
/// space, then `Uri.UnescapeDataString`.
fn query_decode(s: &str) -> String {
    unescape_data_string(&s.replace('+', " "))
}

/// `Uri.UnescapeDataString`: `%XX` escapes decoded as UTF-8; an escape
/// that is not part of valid UTF-8 is kept as written.
pub(crate) fn unescape_data_string(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' || hex_byte(bytes, i).is_none() {
            let ch = s[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        // A run of escapes, decoded together.
        let start = i;
        let mut run = Vec::new();
        while i < bytes.len() && bytes[i] == b'%' {
            match hex_byte(bytes, i) {
                Some(b) => run.push(b),
                None => break,
            }
            i += 3;
        }
        let mut pos = 0;
        while pos < run.len() {
            match std::str::from_utf8(&run[pos..]) {
                Ok(text) => {
                    out.push_str(text);
                    pos = run.len();
                }
                Err(e) => {
                    let good = e.valid_up_to();
                    out.push_str(std::str::from_utf8(&run[pos..pos + good]).unwrap_or_default());
                    pos += good;
                    let bad = e.error_len().unwrap_or(run.len() - pos);
                    let at = start + pos * 3;
                    out.push_str(&s[at..at + bad * 3]);
                    pos += bad;
                }
            }
        }
    }
    out
}

fn hex_byte(bytes: &[u8], i: usize) -> Option<u8> {
    let hi = (*bytes.get(i + 1)? as char).to_digit(16)?;
    let lo = (*bytes.get(i + 2)? as char).to_digit(16)?;
    Some((hi * 16 + lo) as u8)
}

/// `ParseUtil.GetBytes`: "1.5 GB", "700 MiB", "1,234.5 KB"... in bytes.
pub fn get_bytes(s: &str) -> Result<i64, String> {
    let unit: String = s.chars().filter(|c| c.is_alphabetic()).collect();
    let value = coerce_double(s)?;
    Ok(bytes_of(&unit, value))
}

fn bytes_of(unit: &str, value: f64) -> i64 {
    let unit = net_lower(&unit.replace('i', ""));
    // Each step multiplies a double, then the cast truncates (saturating
    // since .NET 9, as Rust's `as`).
    if unit.contains("kb") {
        (value * 1024.0) as i64
    } else if unit.contains("mb") {
        (value * 1024.0 * 1024.0) as i64
    } else if unit.contains("gb") {
        (value * 1024.0 * 1024.0 * 1024.0) as i64
    } else if unit.contains("tb") {
        (value * 1024.0 * 1024.0 * 1024.0 * 1024.0) as i64
    } else {
        value as i64
    }
}

/// .NET's invariant `ToLower`: one character for one, simple mappings.
pub(crate) fn net_lower(s: &str) -> String {
    s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}

/// `StringUtil.MakeValidFileName` with Linux's invalid file name
/// characters (`Path.GetInvalidFileNameChars()`: NUL and `/`). The
/// Cardigann `validfilename` filter calls it with `'_'` and `fancy: false`.
pub fn make_valid_file_name(text: &str, replacement: Option<char>, fancy: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    for c in text.chars() {
        if c != '\0' && c != '/' {
            out.push(c);
            continue;
        }
        changed = true;
        let mut repl = replacement.unwrap_or('\0');
        if fancy && c == '/' {
            // U+2044 fraction slash.
            repl = '\u{2044}';
        }
        if repl != '\0' {
            out.push(repl);
        }
    }
    if out.is_empty() {
        return "_".to_string();
    }
    if changed {
        out
    } else {
        text.to_string()
    }
}

/// `CookieUtil.CookieHeaderToDictionary`: the `name=value` pairs of a
/// cookie header, attributes (`path`, `expires`...) left out, a later
/// value replacing an earlier one in place. In insertion order, as a
/// .NET `Dictionary` enumerates.
pub fn cookie_header_to_dictionary(cookie_header: Option<&str>) -> Vec<(String, String)> {
    let mut cookies: Vec<(String, String)> = Vec::new();
    let Some(header) = cookie_header else {
        return cookies;
    };
    for caps in COOKIE.captures_iter(header).flatten() {
        let (Some(name), Some(value)) = (caps.get(1), caps.get(2)) else {
            continue;
        };
        let upper: String = name
            .as_str()
            .chars()
            .map(|c| c.to_uppercase().next().unwrap_or(c))
            .collect();
        if COOKIE_FILTER_PROPS.contains(&upper.as_str()) {
            continue;
        }
        match cookies.iter_mut().find(|(n, _)| n == name.as_str()) {
            Some(existing) => existing.1 = value.as_str().to_string(),
            None => cookies.push((name.as_str().to_string(), value.as_str().to_string())),
        }
    }
    cookies
}

/// `CookieUtil.CookieDictionaryToHeader`: `name=value` pairs joined with
/// `"; "`; a name or a value with a forbidden character is an error.
pub fn cookie_dictionary_to_header(cookies: &[(String, String)]) -> Result<String, String> {
    for (key, value) in cookies {
        if key.contains(&COOKIE_INVALID_KEY_CHARS[..]) || value.contains(&COOKIE_INVALID_VALUE_CHARS[..]) {
            return Err(format!("The cookie '{key}={value}' is malformed."));
        }
    }
    Ok(cookies
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    // ParseUtilFixture.should_parse_size
    #[test]
    fn parses_sizes() {
        for (input, size) in [
            ("1023.4 KB", 1047961_i64),
            ("1023.4 MB", 1073112678),
            ("1,023.4 MB", 1073112678),
            ("1.023,4 MB", 1073112678),
            ("1 023,4 MB", 1073112678),
            ("1.023.4 MB", 1073112678),
            ("1023.4 GB", 1098867382681),
            ("1023.4 TB", 1125240199865958),
        ] {
            assert_eq!(get_bytes(input), Ok(size), "{input}");
        }
    }

    #[test]
    fn parses_other_sizes() {
        assert_eq!(get_bytes("1.5 GB"), Ok(1610612736));
        assert_eq!(get_bytes("700 MiB"), Ok(734003200));
        assert_eq!(get_bytes("1,234.5 KB"), Ok(1264128));
        assert_eq!(get_bytes("512 B"), Ok(512));
        assert_eq!(get_bytes("1 KIB"), Ok(1));
        assert_eq!(get_bytes("GB"), Ok(0));
    }

    // ParseUtilFixture.should_normalize_multiple_spaces
    #[test]
    fn normalizes_multiple_spaces() {
        assert_eq!(normalize_multi_spaces(" some  string "), "some string");
    }

    // ParseUtilFixture.should_parse_int_from_string
    #[test]
    fn parses_ints() {
        for (input, value) in [
            ("1", 1),
            ("11", 11),
            ("1000 grabs", 1000),
            ("2.222", 2222),
            ("2,222", 2222),
            ("2 222", 2222),
            ("2,22", 222),
        ] {
            assert_eq!(coerce_int(input), Ok(value), "{input}");
        }
    }

    #[test]
    fn int_errors_match_dotnet() {
        assert_eq!(coerce_int("1,234.0"), Ok(1234));
        assert_eq!(
            coerce_int("99999999999").unwrap_err(),
            "Value was either too large or too small for an Int32."
        );
        assert_eq!(
            coerce_int("1,234.5").unwrap_err(),
            "Value was either too large or too small for an Int32."
        );
        assert_eq!(
            coerce_int("1.234,5").unwrap_err(),
            "The input string '1.234,5' was not in a correct format."
        );
        assert_eq!(
            coerce_long("99999999999999999999").unwrap_err(),
            "Value was either too large or too small for an Int64."
        );
        assert_eq!(coerce_int(""), Ok(0));
        assert_eq!(try_coerce_int("x"), Some(0));
        assert_eq!(
            coerce_float(".").unwrap_err(),
            "The input string '.' was not in a correct format."
        );
    }

    // ParseUtilFixture.should_parse_double_from_string
    #[test]
    fn parses_doubles() {
        for (input, value) in [
            ("1.0", 1.0),
            ("1.1", 1.1),
            ("1000 grabs", 1000.0),
            ("2.222", 2.222),
            ("2,222", 2.222),
            ("2.222,22", 2222.22),
            ("2,222.22", 2222.22),
            ("2 222", 2222.0),
            ("2,22", 2.22),
        ] {
            assert_eq!(coerce_double(input), Ok(value), "{input}");
        }
    }

    // ParseUtilFixture.should_parse_long_from_string
    #[test]
    fn parses_longs_from_strings() {
        assert_eq!(get_long_from_string(""), Ok(None));
        assert_eq!(get_long_from_string("1"), Ok(Some(1)));
        assert_eq!(get_long_from_string("1000 grabs"), Ok(Some(1000)));
        assert_eq!(get_long_from_string("asdf123asdf"), Ok(Some(123)));
        assert_eq!(get_long_from_string("asdf123asdf456asdf"), Ok(Some(123)));
        assert_eq!(get_long_from_string("none"), Ok(Some(0)));
    }

    // ParseUtilFixture.should_parse_full_imdb_id_from_string
    #[test]
    fn parses_full_imdb_ids() {
        for (input, expected) in [
            ("tt0183790", Some("tt0183790")),
            ("0183790", Some("tt0183790")),
            ("183790", Some("tt0183790")),
            ("tt10001870", Some("tt10001870")),
            ("10001870", Some("tt10001870")),
            ("tt", None),
            ("tt0", None),
            ("abc", None),
            ("abc0", None),
            ("0", None),
            ("", None),
        ] {
            assert_eq!(get_full_imdb_id(input).as_deref(), expected, "{input}");
        }
        assert_eq!(get_imdb_id("tt0183790\n"), Some(183790));
    }

    #[test]
    fn reads_query_string_arguments() {
        let url = "magnet:?xt=urn:btih:ABC&dn=A+b%20c%C3%A9%ZZ%FF&XT=second#frag";
        assert_eq!(
            get_argument_from_query_string(url, "xt").as_deref(),
            Ok("urn:btih:ABC")
        );
        assert_eq!(
            get_argument_from_query_string(url, "Dn").as_deref(),
            Ok("A b c\u{e9}%ZZ%FF")
        );
        assert!(get_argument_from_query_string(url, "tr").is_err());
        assert!(get_argument_from_query_string("no-query", "a").is_err());
        assert_eq!(
            get_argument_from_query_string("http://x/?a&b=1", "a").as_deref(),
            Ok("")
        );
    }

    #[test]
    fn makes_valid_file_names() {
        assert_eq!(make_valid_file_name("a/b\0c", Some('_'), false), "a_b_c");
        assert_eq!(make_valid_file_name("a/b", Some('_'), true), "a\u{2044}b");
        assert_eq!(make_valid_file_name("a:b\"c", Some('_'), false), "a:b\"c");
        assert_eq!(make_valid_file_name("/", None, false), "_");
        assert_eq!(make_valid_file_name("", Some('_'), false), "_");
    }

    // CookieUtilFixture
    #[test]
    fn cookie_header_to_dictionary_good() {
        let header = "__cfduid=d6237f041586694295; __cf_bm=TlOng/xyqckk-TMen38z+0RFYA7YA=";
        assert_eq!(
            cookie_header_to_dictionary(Some(header)),
            vec![
                ("__cfduid".to_string(), "d6237f041586694295".to_string()),
                (
                    "__cf_bm".to_string(),
                    "TlOng/xyqckk-TMen38z+0RFYA7YA=".to_string()
                ),
            ]
        );
    }

    #[test]
    fn cookie_header_to_dictionary_duplicate_keys() {
        let header = "__cfduid=d6237f041586694295; __cf_bm=TlOng/xyqckk-TMen38z+0RFYA7YA= __cf_bm=test";
        assert_eq!(
            cookie_header_to_dictionary(Some(header)),
            vec![
                ("__cfduid".to_string(), "d6237f041586694295".to_string()),
                ("__cf_bm".to_string(), "test".to_string()),
            ]
        );
    }

    #[test]
    fn cookie_header_to_dictionary_malformed() {
        let header = "__cfduidd6237f041586694295; __cf_;bm TlOng; good_cookie=value";
        assert_eq!(
            cookie_header_to_dictionary(Some(header)),
            vec![("good_cookie".to_string(), "value".to_string())]
        );
        assert!(cookie_header_to_dictionary(None).is_empty());
        assert_eq!(
            cookie_header_to_dictionary(Some("a=1; Path=/; expires=Mon; HttpOnly")),
            vec![("a".to_string(), "1".to_string())]
        );
    }

    #[test]
    fn cookie_dictionary_to_header_cases() {
        let good = vec![
            ("__cfduid".to_string(), "d6237f041586694295".to_string()),
            (
                "__cf_bm".to_string(),
                "TlOng/xyqckk-TMen38z+0RFYA7YA=".to_string(),
            ),
        ];
        assert_eq!(
            cookie_dictionary_to_header(&good).as_deref(),
            Ok("__cfduid=d6237f041586694295; __cf_bm=TlOng/xyqckk-TMen38z+0RFYA7YA=")
        );
        let bad_key = vec![("__cf_=bm".to_string(), "34234234".to_string())];
        assert_eq!(
            cookie_dictionary_to_header(&bad_key).unwrap_err(),
            "The cookie '__cf_=bm=34234234' is malformed."
        );
        let bad_value = vec![("__cf_bm".to_string(), "34234 234".to_string())];
        assert_eq!(
            cookie_dictionary_to_header(&bad_value).unwrap_err(),
            "The cookie '__cf_bm=34234 234' is malformed."
        );
        assert_eq!(cookie_dictionary_to_header(&[]).as_deref(), Ok(""));
    }
}
