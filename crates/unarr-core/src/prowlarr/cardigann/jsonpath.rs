//! JSON as Newtonsoft.Json 13 reads it for Prowlarr's Cardigann engine:
//! `JToken.Parse`, `SelectToken` (Newtonsoft's own JSONPath dialect),
//! `Value<string>()`, `ToString()` and `ToString(Formatting.None)`.
//!
//! The tree is our own [`Json`] type rather than `serde_json::Value`: the
//! workspace builds serde_json without `preserve_order`, and Newtonsoft keeps
//! the order of properties (it shows in `ToString()`, `*` and `..`). It also
//! keeps apart what serde_json would merge: integers and big integers,
//! doubles, and strings that Newtonsoft turns into dates.
//!
//! The machine's local time zone is taken to be UTC (as in the containers
//! Prowlarr runs in), and the current culture to be the invariant one.

use std::cmp::Ordering;
use std::collections::HashMap;

use chrono::{Duration, NaiveDate, NaiveDateTime, Timelike};

/// A parsed JSON token, as `JToken.Parse` builds it.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    /// A number without `.` or exponent that fits in an `Int64`.
    Integer(i64),
    /// A larger integer (`BigInteger`), kept as canonical decimal digits.
    BigInteger(String),
    /// A number with `.` or exponent (or NaN, Infinity), read as a double.
    Float(f64),
    String(String),
    /// A string that looked like an ISO 8601 or `/Date(..)/` date.
    Date(JsonDate),
    Array(Vec<Json>),
    /// Properties in document order; a repeated name replaces the value in
    /// place, as Newtonsoft's default `DuplicatePropertyNameHandling.Replace`.
    Object(Vec<(String, Json)>),
}

/// A .NET `DateTime`: wall-clock value (100 ns precision) and its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsonDate {
    pub value: NaiveDateTime,
    pub kind: DateKind,
}

/// `DateTimeKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateKind {
    Unspecified,
    Utc,
    /// Local time; here always UTC, so the offset written is `+00:00`.
    Local,
}

/// `JTokenType` for the kinds of token Unarr builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenType {
    Object,
    Array,
    Integer,
    Float,
    String,
    Boolean,
    Null,
    Date,
}

impl Json {
    /// `JToken.Type`.
    pub fn token_type(&self) -> TokenType {
        match self {
            Json::Null => TokenType::Null,
            Json::Bool(_) => TokenType::Boolean,
            Json::Integer(_) | Json::BigInteger(_) => TokenType::Integer,
            Json::Float(_) => TokenType::Float,
            Json::String(_) => TokenType::String,
            Json::Date(_) => TokenType::Date,
            Json::Array(_) => TokenType::Array,
            Json::Object(_) => TokenType::Object,
        }
    }

    pub fn is_array(&self) -> bool {
        matches!(self, Json::Array(_))
    }

    pub fn is_object(&self) -> bool {
        matches!(self, Json::Object(_))
    }

    /// A `JValue` (anything but an object or an array).
    pub fn is_value(&self) -> bool {
        !matches!(self, Json::Array(_) | Json::Object(_))
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    /// The elements of an array.
    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    /// The properties of an object, in order.
    pub fn as_object(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Object(props) => Some(props),
            _ => None,
        }
    }

    /// `JObject[name]`: ordinal, case-sensitive lookup.
    pub fn get(&self, name: &str) -> Option<&Json> {
        self.as_object()?.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    /// .NET type name, for error messages.
    fn clr_name(&self) -> &'static str {
        match self {
            Json::Array(_) => "Newtonsoft.Json.Linq.JArray",
            Json::Object(_) => "Newtonsoft.Json.Linq.JObject",
            _ => "Newtonsoft.Json.Linq.JValue",
        }
    }
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// `JsonReader.MaxDepth` default since Newtonsoft 13.
const MAX_DEPTH: usize = 64;

/// Longest integer Newtonsoft reads as a `BigInteger`.
const MAX_BIG_INTEGER_LENGTH: usize = 380;

/// `JToken.Parse(text)` with default settings: comments, single quotes,
/// unquoted property names, trailing commas, NaN and Infinity are accepted;
/// strings that look like dates become [`Json::Date`]; anything after the
/// token other than whitespace and comments is an error.
pub fn parse(text: &str) -> Result<Json, String> {
    let mut reader = Reader {
        s: text,
        pos: 0,
        depth: 0,
    };
    reader.skip_ws()?;
    if reader.pos >= text.len() {
        return Err("Error reading JToken from JsonReader.".into());
    }
    let value = reader.value()?;
    reader.skip_ws()?;
    if let Some(c) = reader.peek() {
        return Err(reader.err(&format!(
            "Additional text encountered after finished reading JSON content: {c}."
        )));
    }
    Ok(value)
}

struct Reader<'a> {
    s: &'a str,
    pos: usize,
    depth: usize,
}

impl Reader<'_> {
    fn err(&self, msg: &str) -> String {
        format!("{msg} Position {}.", self.pos)
    }

    fn peek(&self) -> Option<char> {
        self.s[self.pos..].chars().next()
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.s.as_bytes().get(at).copied()
    }

    /// Whitespace (`char.IsWhiteSpace`, plus NUL as the reader eats it) and comments.
    fn skip_ws(&mut self) -> Result<(), String> {
        while let Some(c) = self.peek() {
            if c == '/' {
                self.comment()?;
            } else if c.is_whitespace() || c == '\0' {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        Ok(())
    }

    fn comment(&mut self) -> Result<(), String> {
        let rest = &self.s[self.pos..];
        if let Some(body) = rest.strip_prefix("/*") {
            match body.find("*/") {
                Some(end) => self.pos += 2 + end + 2,
                None => {
                    self.pos = self.s.len();
                    return Err(self.err("Unexpected end while parsing comment."));
                }
            }
        } else if rest.starts_with("//") {
            let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
            self.pos += end;
        } else {
            return Err(self.err("Error parsing comment. Expected: *, got /."));
        }
        Ok(())
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.err(&format!(
                "The reader's MaxDepth of {MAX_DEPTH} has been exceeded."
            )));
        }
        Ok(())
    }

    fn value(&mut self) -> Result<Json, String> {
        self.skip_ws()?;
        let Some(c) = self.peek() else {
            return Err(self.err("Unexpected end when reading JSON."));
        };
        match c {
            '"' | '\'' => {
                let text = self.string(c)?;
                Ok(match try_parse_date(&text)? {
                    Some(date) => Json::Date(date),
                    None => Json::String(text),
                })
            }
            '{' => self.object(),
            '[' => self.array(),
            't' => self.literal("true", Json::Bool(true)),
            'f' => self.literal("false", Json::Bool(false)),
            'n' => self.literal("null", Json::Null),
            'N' => self.literal("NaN", Json::Float(f64::NAN)),
            'I' => self.literal("Infinity", Json::Float(f64::INFINITY)),
            '-' if self.byte(self.pos + 1) == Some(b'I') => {
                self.literal("-Infinity", Json::Float(f64::NEG_INFINITY))
            }
            c if c.is_numeric() || c == '-' || c == '.' => self.number(),
            c => Err(self.err(&format!(
                "Unexpected character encountered while parsing value: {c}."
            ))),
        }
    }

    /// A keyword, which must be followed by a separator.
    fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if !self.s[self.pos..].starts_with(word) {
            return Err(self.err(&format!("Error parsing {word} value.")));
        }
        self.pos += word.len();
        if !self.at_separator() {
            return Err(self.err(&format!("Error parsing {word} value.")));
        }
        Ok(value)
    }

    fn at_separator(&self) -> bool {
        match self.peek() {
            None => true,
            Some(c) => c.is_whitespace() || matches!(c, ',' | ']' | '}' | ')' | '/' | '\0'),
        }
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        while let Some(b) = self.byte(self.pos) {
            if b.is_ascii_hexdigit() || matches!(b, b'x' | b'X' | b'.' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if !self.at_separator() {
            let c = self.peek().unwrap_or(' ');
            return Err(self.err(&format!(
                "Unexpected character encountered while parsing number: {c}."
            )));
        }
        let text = &self.s[start..self.pos];
        read_number(text).ok_or_else(|| self.err(&format!("Input string '{text}' is not a valid number.")))
    }

    /// A quoted string, with JSON escapes; bad surrogates become U+FFFD.
    fn string(&mut self, quote: char) -> Result<String, String> {
        self.pos += 1;
        let mut out = String::new();
        let mut pending_high: Option<u16> = None;
        loop {
            let rest = &self.s[self.pos..];
            let Some(at) = rest.find([quote, '\\']) else {
                self.pos = self.s.len();
                return Err(self.err(&format!("Unterminated string. Expected delimiter: {quote}.")));
            };
            if at > 0 {
                flush_high(&mut out, &mut pending_high);
                out.push_str(&rest[..at]);
            }
            self.pos += at;
            if self.byte(self.pos) == Some(quote as u8) {
                flush_high(&mut out, &mut pending_high);
                self.pos += 1;
                return Ok(out);
            }
            let Some(escape) = self.byte(self.pos + 1) else {
                self.pos = self.s.len();
                return Err(self.err(&format!("Unterminated string. Expected delimiter: {quote}.")));
            };
            self.pos += 2;
            let unit = match escape {
                b'b' => 0x08,
                b't' => 0x09,
                b'n' => 0x0a,
                b'f' => 0x0c,
                b'r' => 0x0d,
                b'\\' | b'"' | b'\'' | b'/' => u16::from(escape),
                b'u' => {
                    let hex = self.s.get(self.pos..self.pos + 4).unwrap_or("");
                    let unit = u16::from_str_radix(hex, 16)
                        .ok()
                        .filter(|_| hex.len() == 4 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
                        .ok_or_else(|| self.err("Invalid Unicode escape sequence."))?;
                    self.pos += 4;
                    unit
                }
                other => {
                    let c = char::from(other);
                    return Err(self.err(&format!("Bad JSON escape sequence: \\{c}.")));
                }
            };
            push_unit(&mut out, &mut pending_high, unit);
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.pos += 1;
        self.enter()?;
        let mut props: Vec<(String, Json)> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        loop {
            self.skip_ws()?;
            let name = match self.peek() {
                None => return Err(self.err("Unexpected end when reading JSON.")),
                Some('}') => {
                    self.pos += 1;
                    break;
                }
                Some(q @ ('"' | '\'')) => self.string(q)?,
                Some(c) if is_identifier_char(c) => self.unquoted_name()?,
                Some(c) => return Err(self.err(&format!("Invalid property identifier character: {c}."))),
            };
            self.skip_ws()?;
            if self.peek() != Some(':') {
                let c = self.peek().map(String::from).unwrap_or_default();
                return Err(self.err(&format!(
                    "Invalid character after parsing property name. Expected ':' but got: {c}."
                )));
            }
            self.pos += 1;
            let value = self.value()?;
            match index.get(&name) {
                Some(&i) => props[i].1 = value,
                None => {
                    index.insert(name.clone(), props.len());
                    props.push((name, value));
                }
            }
            self.skip_ws()?;
            match self.peek() {
                Some(',') => self.pos += 1,
                Some('}') => {
                    self.pos += 1;
                    break;
                }
                Some(c) => {
                    return Err(self.err(&format!(
                        "After parsing a value an unexpected character was encountered: {c}."
                    )))
                }
                None => return Err(self.err("Unexpected end when reading JSON.")),
            }
        }
        self.depth -= 1;
        Ok(Json::Object(props))
    }

    fn unquoted_name(&mut self) -> Result<String, String> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if is_identifier_char(c) {
                self.pos += c.len_utf8();
            } else if c.is_whitespace() || c == ':' {
                break;
            } else {
                return Err(self.err(&format!("Invalid JavaScript property identifier character: {c}.")));
            }
        }
        Ok(self.s[start..self.pos].to_string())
    }

    fn array(&mut self) -> Result<Json, String> {
        self.pos += 1;
        self.enter()?;
        let mut items = Vec::new();
        loop {
            self.skip_ws()?;
            match self.peek() {
                None => return Err(self.err("Unexpected end when reading JSON.")),
                Some(']') => {
                    self.pos += 1;
                    break;
                }
                // Newtonsoft reads `[1,,2]` as an `undefined` in between; Unarr does not.
                Some(',') => return Err(self.err("Unexpected character encountered while parsing value: ,.")),
                Some(_) => {}
            }
            items.push(self.value()?);
            self.skip_ws()?;
            match self.peek() {
                Some(',') => self.pos += 1,
                Some(']') => {
                    self.pos += 1;
                    break;
                }
                Some(c) => {
                    return Err(self.err(&format!(
                        "After parsing a value an unexpected character was encountered: {c}."
                    )))
                }
                None => return Err(self.err("Unexpected end when reading JSON.")),
            }
        }
        self.depth -= 1;
        Ok(Json::Array(items))
    }
}

/// `ValidIdentifierChar`: letter, digit, `_` or `$`.
fn is_identifier_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn flush_high(out: &mut String, pending: &mut Option<u16>) {
    if pending.take().is_some() {
        out.push('\u{fffd}');
    }
}

/// Appends one UTF-16 unit from a `\u` escape, pairing surrogates.
fn push_unit(out: &mut String, pending: &mut Option<u16>, unit: u16) {
    match unit {
        0xd800..=0xdbff => {
            flush_high(out, pending);
            *pending = Some(unit);
        }
        0xdc00..=0xdfff => match pending.take() {
            Some(high) => {
                let code = 0x10000 + ((u32::from(high) - 0xd800) << 10) + (u32::from(unit) - 0xdc00);
                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
            }
            None => out.push('\u{fffd}'),
        },
        _ => {
            flush_high(out, pending);
            out.push(char::from_u32(u32::from(unit)).unwrap_or('\u{fffd}'));
        }
    }
}

/// `ParseReadNumber` for `ReadType.Read` and `FloatParseHandling.Double`.
fn read_number(text: &str) -> Option<Json> {
    let bytes = text.as_bytes();
    let first = *bytes.first()?;
    if bytes.len() == 1 && first.is_ascii_digit() {
        return Some(Json::Integer(i64::from(first - b'0')));
    }
    if first == b'0' && !matches!(bytes[1], b'.' | b'e' | b'E') {
        // Hexadecimal or octal, as `Convert.ToInt64(text, 16 or 8)`.
        let (digits, radix) = match text.get(..2) {
            Some("0x") | Some("0X") => (&text[2..], 16),
            _ => (text, 8),
        };
        if digits.is_empty() || !digits.bytes().all(|b| (b as char).is_digit(radix)) {
            return None;
        }
        return u64::from_str_radix(digits, radix)
            .ok()
            .map(|v| Json::Integer(v as i64));
    }
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    if !unsigned.is_empty() && unsigned.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(v) = text.parse::<i64>() {
            return Some(Json::Integer(v));
        }
        if text.len() > MAX_BIG_INTEGER_LENGTH {
            return None;
        }
        return Some(Json::BigInteger(canonical_integer(text)));
    }
    if !text
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        return None;
    }
    text.parse::<f64>().ok().map(Json::Float)
}

/// Decimal digits without leading zeros, `-` only when not zero.
fn canonical_integer(text: &str) -> String {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let digits = digits.trim_start_matches('0');
    match (digits.is_empty(), negative) {
        (true, _) => "0".to_string(),
        (false, true) => format!("-{digits}"),
        (false, false) => digits.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Dates (DateTimeUtils.TryParseDateTime with DateTimeZoneHandling.RoundtripKind)
// ---------------------------------------------------------------------------

const TICKS_PER_SECOND: i64 = 10_000_000;
/// `DateTime.MaxValue.Ticks`.
const MAX_TICKS: i64 = 3_155_378_975_999_999_999;
/// Ticks at 1970-01-01.
const EPOCH_TICKS: i64 = 621_355_968_000_000_000;

fn min_date() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .unwrap_or_default()
}

fn ticks_to_date(ticks: i64) -> Option<NaiveDateTime> {
    if !(0..=MAX_TICKS).contains(&ticks) {
        return None;
    }
    let seconds = ticks.div_euclid(TICKS_PER_SECOND);
    let nanos = ticks.rem_euclid(TICKS_PER_SECOND) * 100;
    min_date().checked_add_signed(Duration::seconds(seconds) + Duration::nanoseconds(nanos))
}

fn date_to_ticks(date: NaiveDateTime) -> i64 {
    let span = date - min_date();
    span.num_seconds() * TICKS_PER_SECOND + i64::from(date.nanosecond() % 1_000_000_000) / 100
}

/// A date string as Newtonsoft's reader recognises it, or `None` for a plain
/// string. An out-of-range date throws in .NET; that is an error here too.
fn try_parse_date(s: &str) -> Result<Option<JsonDate>, String> {
    let b = s.as_bytes();
    if b.first() == Some(&b'/') {
        if b.len() >= 9 && s.starts_with("/Date(") && s.ends_with(")/") {
            return parse_microsoft_date(s);
        }
        return Ok(None);
    }
    if (19..=40).contains(&b.len()) && b[0].is_ascii_digit() && b[10] == b'T' {
        return parse_iso_date(b);
    }
    Ok(None)
}

/// `/Date(milliseconds[+-HHmm])/`.
fn parse_microsoft_date(s: &str) -> Result<Option<JsonDate>, String> {
    let b = s.as_bytes();
    let inner = 7..b.len() - 1;
    let find = |c: u8| inner.clone().find(|&i| b[i] == c);
    let (end, kind) = match find(b'+').or_else(|| find(b'-')) {
        Some(at) => {
            // TryReadOffset only checks that the offset digits parse.
            let hours_ok = s.get(at + 1..at + 3).and_then(parse_dotnet_int).is_some();
            let minutes_ok = b.len() - at <= 5 || s.get(at + 3..at + 5).and_then(parse_dotnet_int).is_some();
            if !hours_ok || !minutes_ok {
                return Ok(None);
            }
            (at, DateKind::Local)
        }
        None => (b.len() - 2, DateKind::Utc),
    };
    let Some(millis) = s.get(6..end).and_then(parse_dotnet_int) else {
        return Ok(None);
    };
    let value = millis
        .checked_mul(10_000)
        .and_then(|t| t.checked_add(EPOCH_TICKS))
        .and_then(ticks_to_date)
        .ok_or("Ticks must be between DateTime.MinValue.Ticks and DateTime.MaxValue.Ticks.")?;
    Ok(Some(JsonDate { value, kind }))
}

/// `ConvertUtils.Int64TryParse`: an optional `-` and digits only.
fn parse_dotnet_int(s: &str) -> Option<i64> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Zone {
    Unspecified,
    Utc,
    WestOfUtc,
    EastOfUtc,
}

/// A port of Newtonsoft's `DateTimeParser`, quirks included (a fraction
/// longer than 7 digits leaves the rest to be read as a zone).
struct IsoParser<'a> {
    t: &'a [u8],
    end: usize,
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    fraction: i64,
    zone_hour: i64,
    zone_minute: i64,
    zone: Zone,
}

impl IsoParser<'_> {
    fn digit(&self, at: usize) -> Option<u32> {
        let d = self.t.get(at)?;
        d.is_ascii_digit().then(|| u32::from(d - b'0'))
    }

    fn two(&self, at: usize) -> Option<u32> {
        if at + 1 < self.end {
            Some(self.digit(at)? * 10 + self.digit(at + 1)?)
        } else {
            None
        }
    }

    fn four(&self, at: usize) -> Option<u32> {
        if at + 3 < self.end {
            Some(self.two(at)? * 100 + self.two(at + 2)?)
        } else {
            None
        }
    }

    fn char_at(&self, at: usize, c: u8) -> bool {
        at < self.end && self.t[at] == c
    }

    fn parse(&mut self) -> bool {
        self.parse_date() && self.char_at(10, b'T') && self.parse_time_and_zone(11)
    }

    fn parse_date(&mut self) -> bool {
        let Some(year) = self.four(0).filter(|&y| y >= 1) else {
            return false;
        };
        self.year = year as i32;
        if !self.char_at(4, b'-') {
            return false;
        }
        let Some(month) = self.two(5).filter(|m| (1..=12).contains(m)) else {
            return false;
        };
        self.month = month;
        if !self.char_at(7, b'-') {
            return false;
        }
        let Some(day) = self.two(8) else {
            return false;
        };
        self.day = day;
        day >= 1 && NaiveDate::from_ymd_opt(self.year, month, day).is_some()
    }

    fn parse_time_and_zone(&mut self, start: usize) -> bool {
        let mut start = start;
        self.parse_time(&mut start) && self.parse_zone(start)
    }

    fn parse_time(&mut self, start: &mut usize) -> bool {
        let s = *start;
        let ok = (|| {
            self.hour = self.two(s).filter(|&h| h <= 24)?;
            self.char_at(s + 2, b':').then_some(())?;
            self.minute = self.two(s + 3).filter(|&m| m < 60)?;
            self.char_at(s + 5, b':').then_some(())?;
            self.second = self.two(s + 6).filter(|&v| v < 60)?;
            (self.hour != 24 || (self.minute == 0 && self.second == 0)).then_some(())
        })();
        if ok.is_none() {
            return false;
        }
        *start = s + 8;
        if self.char_at(*start, b'.') {
            self.fraction = 0;
            let mut digits = 0;
            loop {
                *start += 1;
                if !(*start < self.end && digits < 7) {
                    break;
                }
                let Some(d) = self.digit(*start) else {
                    break;
                };
                self.fraction = self.fraction * 10 + i64::from(d);
                digits += 1;
            }
            if digits < 7 {
                if digits == 0 {
                    return false;
                }
                self.fraction *= 10_i64.pow(7 - digits);
            }
            if self.hour == 24 && self.fraction != 0 {
                return false;
            }
        }
        true
    }

    fn parse_zone(&mut self, start: usize) -> bool {
        let mut start = start;
        if start < self.end {
            let ch = self.t[start];
            if ch == b'Z' || ch == b'z' {
                self.zone = Zone::Utc;
                start += 1;
            } else {
                if start + 2 < self.end {
                    if let Some(h) = self.two(start + 1) {
                        self.zone_hour = i64::from(h);
                        match ch {
                            b'-' => {
                                self.zone = Zone::WestOfUtc;
                                start += 3;
                            }
                            b'+' => {
                                self.zone = Zone::EastOfUtc;
                                start += 3;
                            }
                            _ => {}
                        }
                    }
                }
                if start < self.end {
                    if self.char_at(start, b':') {
                        start += 1;
                    }
                    if start + 1 < self.end {
                        if let Some(m) = self.two(start) {
                            self.zone_minute = i64::from(m);
                            start += 2;
                        }
                    }
                }
            }
        }
        start == self.end
    }
}

fn parse_iso_date(b: &[u8]) -> Result<Option<JsonDate>, String> {
    let mut p = IsoParser {
        t: b,
        end: b.len(),
        year: 0,
        month: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        fraction: 0,
        zone_hour: 0,
        zone_minute: 0,
        zone: Zone::Unspecified,
    };
    if !p.parse() {
        return Ok(None);
    }
    let out_of_range =
        || "The added or subtracted value results in an un-representable DateTime.".to_string();
    // CreateDateTime: hour 24 is midnight of the next day.
    let base = NaiveDate::from_ymd_opt(p.year, p.month, p.day)
        .and_then(|d| d.and_hms_opt(p.hour % 24, p.minute, p.second))
        .ok_or_else(out_of_range)?;
    let mut ticks = date_to_ticks(base) + p.fraction;
    if p.hour == 24 {
        ticks += 86_400 * TICKS_PER_SECOND;
    }
    if ticks > MAX_TICKS {
        return Err(out_of_range());
    }
    let offset = (p.zone_hour * 3600 + p.zone_minute * 60) * TICKS_PER_SECOND;
    let (ticks, kind) = match p.zone {
        Zone::Unspecified => (ticks, DateKind::Unspecified),
        Zone::Utc => (ticks, DateKind::Utc),
        // Converted to UTC, then to local time, which is UTC here.
        Zone::WestOfUtc => ((ticks + offset).min(MAX_TICKS), DateKind::Local),
        Zone::EastOfUtc => ((ticks - offset).max(0), DateKind::Local),
    };
    let value = ticks_to_date(ticks).ok_or_else(out_of_range)?;
    Ok(Some(JsonDate { value, kind }))
}

impl JsonDate {
    /// `DateTime.ToString(CultureInfo.InvariantCulture)`: `MM/dd/yyyy HH:mm:ss`.
    pub fn to_invariant_string(&self) -> String {
        self.value.format("%m/%d/%Y %H:%M:%S").to_string()
    }

    /// The ISO form `JsonTextWriter` writes, with `RoundtripKind`.
    pub fn to_iso_string(&self) -> String {
        let mut out = self.value.format("%Y-%m-%dT%H:%M:%S").to_string();
        let mut fraction = i64::from(self.value.nanosecond() % 1_000_000_000) / 100;
        if fraction != 0 {
            let mut digits = 7;
            while fraction % 10 == 0 {
                digits -= 1;
                fraction /= 10;
            }
            out.push_str(&format!(".{fraction:0digits$}"));
        }
        match self.kind {
            DateKind::Unspecified => {}
            DateKind::Utc => out.push('Z'),
            DateKind::Local => out.push_str("+00:00"),
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Conversions
// ---------------------------------------------------------------------------

/// `JToken.Value<string>()`: `None` for a null value; an error for an
/// object or an array, as .NET's `InvalidCastException`.
pub fn value_string(token: &Json) -> Result<Option<String>, String> {
    match token {
        Json::Null => Ok(None),
        Json::Array(_) | Json::Object(_) => Err(cast_error(token)),
        _ => Ok(Some(scalar_text(token))),
    }
}

/// `Value<JObject>()`: the object itself, `None` for a null value, an error otherwise.
pub fn value_object(token: &Json) -> Result<Option<&Json>, String> {
    match token {
        Json::Object(_) => Ok(Some(token)),
        Json::Null => Ok(None),
        Json::Array(_) => Err(cast_error(token)),
        _ => Err(invalid_cast(token, "Newtonsoft.Json.Linq.JObject")),
    }
}

/// `Value<JArray>()`: the array itself, `None` for a null value, an error otherwise.
pub fn value_array(token: &Json) -> Result<Option<&Json>, String> {
    match token {
        Json::Array(_) => Ok(Some(token)),
        Json::Null => Ok(None),
        Json::Object(_) => Err(cast_error(token)),
        _ => Err(invalid_cast(token, "Newtonsoft.Json.Linq.JArray")),
    }
}

/// `token.Values<JObject>()`: each child cast to an object (`None` for a
/// null element). Newtonsoft throws lazily, when the enumeration reaches a
/// bad child; here the whole call fails. An object's children are its
/// properties, which never cast; a value has no children to access.
pub fn values_objects(token: &Json) -> Result<Vec<Option<&Json>>, String> {
    match token {
        Json::Array(items) => items.iter().map(value_object).collect(),
        Json::Object(props) if props.is_empty() => Ok(Vec::new()),
        Json::Object(_) => {
            Err("Cannot cast Newtonsoft.Json.Linq.JProperty to Newtonsoft.Json.Linq.JToken.".to_string())
        }
        _ => Err(format!("Cannot access child value on {}.", token.clr_name())),
    }
}

fn cast_error(token: &Json) -> String {
    format!("Cannot cast {} to Newtonsoft.Json.Linq.JToken.", token.clr_name())
}

fn invalid_cast(token: &Json, target: &str) -> String {
    let source = match token {
        Json::Bool(_) => "System.Boolean",
        Json::Integer(_) => "System.Int64",
        Json::BigInteger(_) => "System.Numerics.BigInteger",
        Json::Float(_) => "System.Double",
        Json::Date(_) => "System.DateTime",
        _ => "System.String",
    };
    format!("Invalid cast from '{source}' to '{target}'.")
}

/// The text of a scalar, as `Convert.ToString(value, InvariantCulture)`.
fn scalar_text(token: &Json) -> String {
    match token {
        Json::Null => String::new(),
        Json::Bool(true) => "True".into(),
        Json::Bool(false) => "False".into(),
        Json::Integer(v) => v.to_string(),
        Json::BigInteger(v) => v.clone(),
        Json::Float(v) => format_double(*v),
        Json::String(v) => v.clone(),
        Json::Date(d) => d.to_invariant_string(),
        Json::Array(_) | Json::Object(_) => to_string_indented(token),
    }
}

/// `JToken.ToString()`. An object or an array is indented JSON (two
/// spaces); a value is `JValue.ToString()`: its raw text, `""` for null,
/// `True`/`False`, and a date as `MM/dd/yyyy HH:mm:ss`.
pub fn to_string_indented(token: &Json) -> String {
    match token {
        Json::Array(_) | Json::Object(_) => {
            let mut out = String::new();
            write_json(&mut out, token, true, 0);
            out
        }
        _ => scalar_text(token),
    }
}

/// `JToken.ToString(Formatting.None)`: compact JSON, values included.
pub fn to_string_compact(token: &Json) -> String {
    let mut out = String::new();
    write_json(&mut out, token, false, 0);
    out
}

/// `string.Join(separator, token.Select(j => j.ToString()))`: an array's
/// elements; an object's properties (`"name": value`); nothing for a value.
pub fn join_array(token: &Json, separator: &str) -> String {
    match token {
        Json::Array(items) => items
            .iter()
            .map(to_string_indented)
            .collect::<Vec<_>>()
            .join(separator),
        Json::Object(props) => props
            .iter()
            .map(|(name, value)| {
                let mut out = String::new();
                write_property(&mut out, name, value, true, 0);
                out
            })
            .collect::<Vec<_>>()
            .join(separator),
        _ => String::new(),
    }
}

fn indent(out: &mut String, level: usize) {
    out.push('\n');
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn write_property(out: &mut String, name: &str, value: &Json, indented: bool, level: usize) {
    write_escaped(out, name);
    out.push(':');
    if indented {
        out.push(' ');
    }
    write_json(out, value, indented, level);
}

/// `JsonTextWriter` with the default settings.
fn write_json(out: &mut String, token: &Json, indented: bool, level: usize) {
    match token {
        Json::Null => out.push_str("null"),
        Json::Bool(v) => out.push_str(if *v { "true" } else { "false" }),
        Json::Integer(v) => out.push_str(&v.to_string()),
        Json::BigInteger(v) => out.push_str(v),
        Json::Float(v) => out.push_str(&json_double(*v)),
        Json::String(v) => write_escaped(out, v),
        Json::Date(d) => write_escaped(out, &d.to_iso_string()),
        Json::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if indented {
                    indent(out, level + 1);
                }
                write_json(out, item, indented, level + 1);
            }
            if indented && !items.is_empty() {
                indent(out, level);
            }
            out.push(']');
        }
        Json::Object(props) => {
            out.push('{');
            for (i, (name, value)) in props.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if indented {
                    indent(out, level + 1);
                }
                write_property(out, name, value, indented, level + 1);
            }
            if indented && !props.is_empty() {
                indent(out, level);
            }
            out.push('}');
        }
    }
}

/// A double-quoted string with `StringEscapeHandling.Default`.
fn write_escaped(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{c}' => out.push_str("\\f"),
            '\u{8}' => out.push_str("\\b"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\u{85}' | '\u{2028}' | '\u{2029}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `JsonConvert.ToString(double)`: round-trip text with `.0` when it has no
/// point or exponent; NaN and the infinities quoted (`FloatFormatHandling.String`).
fn json_double(v: f64) -> String {
    if !v.is_finite() {
        return format!("\"{}\"", format_double(v));
    }
    let text = format_double(v);
    if text.contains(['.', 'E']) {
        text
    } else {
        format!("{text}.0")
    }
}

/// `double.ToString(CultureInfo.InvariantCulture)` on .NET Core 3.0 and
/// later: the shortest round-trip digits, in scientific notation when the
/// exponent is below -5 or reaches max(15, digit count).
pub fn format_double(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let sign = if v.is_sign_negative() { "-" } else { "" };
    if v == 0.0 {
        return format!("{sign}0");
    }
    let sci = format!("{:e}", v.abs());
    let (mantissa, exponent) = sci.split_once('e').unwrap_or((&sci, "0"));
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let count = digits.len() as i32;
    let scale = exponent + 1;
    let mut out = String::from(sign);
    if scale > count.max(15) || scale < -3 {
        out.push_str(&digits[..1]);
        if count > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        let e = scale - 1;
        out.push_str(&format!("E{}{:02}", if e < 0 { '-' } else { '+' }, e.abs()));
    } else if scale <= 0 {
        out.push_str("0.");
        out.push_str(&"0".repeat((-scale) as usize));
        out.push_str(&digits);
    } else if scale >= count {
        out.push_str(&digits);
        out.push_str(&"0".repeat((scale - count) as usize));
    } else {
        out.push_str(&digits[..scale as usize]);
        out.push('.');
        out.push_str(&digits[scale as usize..]);
    }
    out
}

// ---------------------------------------------------------------------------
// JSONPath (Newtonsoft's JPath)
// ---------------------------------------------------------------------------

/// A compiled Newtonsoft JSONPath.
#[derive(Debug, Clone)]
pub struct JsonPath {
    filters: Vec<PathFilter>,
}

#[derive(Debug, Clone)]
enum PathFilter {
    Root,
    /// `.name`, `['name']`; `None` is `.*`.
    Field(Option<String>),
    FieldMultiple(Vec<String>),
    /// `..name`; `None` is `..*`.
    Scan(Option<String>),
    ScanMultiple(Vec<String>),
    /// `[n]`; `None` is `[*]`.
    Index(Option<i32>),
    MultipleIndex(Vec<i32>),
    Slice {
        start: Option<i32>,
        end: Option<i32>,
        step: Option<i32>,
    },
    Query(Box<QueryExpr>),
    QueryScan(Box<QueryExpr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Equals,
    NotEquals,
    Exists,
    LessThan,
    LessThanOrEquals,
    GreaterThan,
    GreaterThanOrEquals,
    And,
    Or,
    RegexEquals,
    StrictEquals,
    StrictNotEquals,
}

#[derive(Debug, Clone)]
enum QueryExpr {
    Composite(Op, Vec<QueryExpr>),
    Boolean(Op, Operand, Option<Operand>),
}

#[derive(Debug, Clone)]
enum Operand {
    Path(Vec<PathFilter>),
    Value(Json),
}

const OUT_OF_BOUNDS: &str = "Index was outside the bounds of the array.";

struct PathParser {
    e: Vec<char>,
    i: usize,
}

impl JsonPath {
    /// Parses a path as `new JPath(path)`; errors carry Newtonsoft's messages.
    pub fn parse(path: &str) -> Result<JsonPath, String> {
        let mut p = PathParser {
            e: path.chars().collect(),
            i: 0,
        };
        let filters = p.parse_main()?;
        Ok(JsonPath { filters })
    }
}

impl PathParser {
    fn len(&self) -> usize {
        self.e.len()
    }

    fn at(&self, i: usize) -> Result<char, String> {
        self.e.get(i).copied().ok_or_else(|| OUT_OF_BOUNDS.to_string())
    }

    fn cur(&self) -> Result<char, String> {
        self.at(self.i)
    }

    fn text(&self, start: usize, end: usize) -> String {
        self.e[start..end].iter().collect()
    }

    fn eat_whitespace(&mut self) {
        while self.i < self.len() && self.e[self.i] == ' ' {
            self.i += 1;
        }
    }

    fn ensure_length(&self, message: &str) -> Result<(), String> {
        if self.i >= self.len() {
            Err(message.to_string())
        } else {
            Ok(())
        }
    }

    fn parse_main(&mut self) -> Result<Vec<PathFilter>, String> {
        let mut filters = Vec::new();
        let mut part_start = self.i;
        self.eat_whitespace();
        if self.i == self.len() {
            return Ok(filters);
        }
        if self.e[self.i] == '$' {
            if self.len() == 1 {
                return Ok(filters);
            }
            let c = self.at(self.i + 1)?;
            if c == '.' || c == '[' {
                self.i += 1;
                part_start = self.i;
            }
        }
        if !self.parse_path(&mut filters, part_start, false)? {
            let last = self.i;
            self.eat_whitespace();
            if self.i < self.len() {
                return Err(format!(
                    "Unexpected character while parsing path: {}",
                    self.e[last]
                ));
            }
        }
        Ok(filters)
    }

    fn member(&self, start: usize, end: usize) -> Option<String> {
        let m = self.text(start, end);
        (m != "*").then_some(m)
    }

    fn parse_path(
        &mut self,
        filters: &mut Vec<PathFilter>,
        start: usize,
        query: bool,
    ) -> Result<bool, String> {
        let mut part_start = start;
        let mut scan = false;
        let mut following_indexer = false;
        let mut following_dot = false;
        let mut ended = false;
        while self.i < self.len() && !ended {
            let c = self.e[self.i];
            match c {
                '[' | '(' => {
                    if self.i > part_start {
                        filters.push(path_filter(self.member(part_start, self.i), scan));
                        scan = false;
                    }
                    filters.push(self.parse_indexer(c, scan)?);
                    scan = false;
                    self.i += 1;
                    part_start = self.i;
                    following_indexer = true;
                    following_dot = false;
                }
                ']' | ')' | ' ' => ended = true,
                '.' => {
                    if self.i > part_start {
                        filters.push(path_filter(self.member(part_start, self.i), scan));
                        scan = false;
                    }
                    if self.i + 1 < self.len() && self.e[self.i + 1] == '.' {
                        scan = true;
                        self.i += 1;
                    }
                    self.i += 1;
                    part_start = self.i;
                    following_indexer = false;
                    following_dot = true;
                }
                _ => {
                    if query && matches!(c, '=' | '<' | '!' | '>' | '|' | '&') {
                        ended = true;
                    } else {
                        if following_indexer {
                            return Err(format!("Unexpected character following indexer: {c}"));
                        }
                        self.i += 1;
                    }
                }
            }
        }
        let at_end = self.i == self.len();
        if self.i > part_start {
            let m = self.text(part_start, self.i);
            let m = m.trim_end();
            filters.push(path_filter((m != "*").then(|| m.to_string()), scan));
        } else if following_dot && (at_end || query) {
            return Err("Unexpected end while parsing path.".into());
        }
        Ok(at_end)
    }

    fn parse_indexer(&mut self, open: char, scan: bool) -> Result<PathFilter, String> {
        self.i += 1;
        let close = if open == '[' { ']' } else { ')' };
        self.ensure_length("Path ended with open indexer.")?;
        self.eat_whitespace();
        match self.cur()? {
            '\'' => self.parse_quoted_field(close, scan),
            '?' => self.parse_query(close, scan),
            _ => self.parse_array_indexer(close),
        }
    }

    fn parse_array_indexer(&mut self, close: char) -> Result<PathFilter, String> {
        let mut start = self.i;
        let mut end: Option<usize> = None;
        let mut indexes: Option<Vec<i32>> = None;
        let mut colons = 0;
        let mut slice = [None, None, None];
        while self.i < self.len() {
            let c = self.e[self.i];
            if c == ' ' {
                end = Some(self.i);
                self.eat_whitespace();
                continue;
            }
            let length = end.unwrap_or(self.i) - start;
            if c == close {
                if let Some(mut list) = indexes {
                    if length == 0 {
                        return Err("Array index expected.".into());
                    }
                    list.push(to_int32(&self.text(start, start + length))?);
                    return Ok(PathFilter::MultipleIndex(list));
                } else if colons > 0 {
                    if length > 0 {
                        let index = to_int32(&self.text(start, start + length))?;
                        slice[if colons == 1 { 1 } else { 2 }] = Some(index);
                    }
                    return Ok(PathFilter::Slice {
                        start: slice[0],
                        end: slice[1],
                        step: slice[2],
                    });
                } else {
                    if length == 0 {
                        return Err("Array index expected.".into());
                    }
                    let index = to_int32(&self.text(start, start + length))?;
                    return Ok(PathFilter::Index(Some(index)));
                }
            } else if c == ',' {
                if length == 0 {
                    return Err("Array index expected.".into());
                }
                let index = to_int32(&self.text(start, start + length))?;
                indexes.get_or_insert_with(Vec::new).push(index);
                self.i += 1;
                self.eat_whitespace();
                start = self.i;
                end = None;
            } else if c == '*' {
                self.i += 1;
                self.ensure_length("Path ended with open indexer.")?;
                self.eat_whitespace();
                if self.cur()? != close {
                    return Err(format!("Unexpected character while parsing path indexer: {c}"));
                }
                return Ok(PathFilter::Index(None));
            } else if c == ':' {
                if length > 0 {
                    let index = to_int32(&self.text(start, start + length))?;
                    slice[colons.min(2)] = Some(index);
                }
                colons += 1;
                self.i += 1;
                self.eat_whitespace();
                start = self.i;
                end = None;
            } else if !c.is_numeric() && c != '-' {
                return Err(format!("Unexpected character while parsing path indexer: {c}"));
            } else {
                if end.is_some() {
                    return Err(format!("Unexpected character while parsing path indexer: {c}"));
                }
                self.i += 1;
            }
        }
        Err("Path ended with open indexer.".into())
    }

    fn parse_query(&mut self, close: char, scan: bool) -> Result<PathFilter, String> {
        self.i += 1;
        self.ensure_length("Path ended with open indexer.")?;
        let c = self.cur()?;
        if c != '(' {
            return Err(format!("Unexpected character while parsing path indexer: {c}"));
        }
        self.i += 1;
        let expr = self.parse_expression()?;
        self.i += 1;
        self.ensure_length("Path ended with open indexer.")?;
        self.eat_whitespace();
        let c = self.cur()?;
        if c != close {
            return Err(format!("Unexpected character while parsing path indexer: {c}"));
        }
        Ok(if scan {
            PathFilter::QueryScan(Box::new(expr))
        } else {
            PathFilter::Query(Box::new(expr))
        })
    }

    fn try_parse_expression(&mut self) -> Result<Option<Vec<PathFilter>>, String> {
        let mut path = match self.cur()? {
            '$' => vec![PathFilter::Root],
            '@' => Vec::new(),
            _ => return Ok(None),
        };
        self.i += 1;
        let start = self.i;
        if self.parse_path(&mut path, start, true)? {
            return Err("Path ended with open query.".into());
        }
        Ok(Some(path))
    }

    fn unexpected_query_char(&self) -> String {
        match self.e.get(self.i) {
            Some(c) => format!("Unexpected character while parsing path query: {c}"),
            None => OUT_OF_BOUNDS.to_string(),
        }
    }

    fn parse_side(&mut self) -> Result<Operand, String> {
        self.eat_whitespace();
        if let Some(path) = self.try_parse_expression()? {
            self.eat_whitespace();
            self.ensure_length("Path ended with open query.")?;
            return Ok(Operand::Path(path));
        }
        if let Some(value) = self.try_parse_value()? {
            self.eat_whitespace();
            self.ensure_length("Path ended with open query.")?;
            return Ok(Operand::Value(value));
        }
        Err(self.unexpected_query_char())
    }

    fn parse_expression(&mut self) -> Result<QueryExpr, String> {
        // Composite nodes in an arena, as C# links them by reference.
        let mut nodes: Vec<(Op, Vec<Child>)> = Vec::new();
        let mut root: Option<usize> = None;
        let mut parent: Option<usize> = None;
        while self.i < self.len() {
            let left = self.parse_side()?;
            let (op, right) = if matches!(self.cur()?, ')' | '|' | '&') {
                (Op::Exists, None)
            } else {
                let op = self.parse_operator()?;
                (op, Some(self.parse_side()?))
            };
            let boolean = QueryExpr::Boolean(op, left, right);
            if self.cur()? == ')' {
                return Ok(match (parent, root) {
                    (Some(p), Some(r)) => {
                        nodes[p].1.push(Child::Expr(boolean));
                        build_composite(&mut nodes, r)
                    }
                    _ => boolean,
                });
            }
            for (c, word, op) in [('&', "&&", Op::And), ('|', "||", Op::Or)] {
                if self.cur()? != c {
                    continue;
                }
                if !self.matches(word) {
                    return Err(self.unexpected_query_char());
                }
                if parent.map(|p| nodes[p].0) != Some(op) {
                    let node = nodes.len();
                    nodes.push((op, Vec::new()));
                    if let Some(p) = parent {
                        nodes[p].1.push(Child::Node(node));
                    }
                    parent = Some(node);
                    root.get_or_insert(node);
                }
                if let Some(p) = parent {
                    nodes[p].1.push(Child::Expr(boolean.clone()));
                }
            }
        }
        Err("Path ended with open query.".into())
    }

    fn try_parse_value(&mut self) -> Result<Option<Json>, String> {
        let c = self.cur()?;
        if c == '\'' {
            return Ok(Some(Json::String(self.read_quoted_string()?)));
        }
        if c.is_numeric() || c == '-' {
            let mut text = String::from(c);
            self.i += 1;
            while self.i < self.len() {
                let c = self.e[self.i];
                if c == ' ' || c == ')' {
                    if text.contains(['.', 'E', 'e']) {
                        return Ok(text.replace(',', "").parse::<f64>().ok().map(Json::Float));
                    }
                    return Ok(text.parse::<i64>().ok().map(Json::Integer));
                }
                text.push(c);
                self.i += 1;
            }
            return Ok(None);
        }
        let literal = match c {
            't' => Some(("true", Json::Bool(true))),
            'f' => Some(("false", Json::Bool(false))),
            'n' => Some(("null", Json::Null)),
            '/' => return Ok(Some(Json::String(self.read_regex_string()?))),
            _ => None,
        };
        if let Some((word, value)) = literal {
            if self.matches(word) {
                return Ok(Some(value));
            }
        }
        Ok(None)
    }

    fn read_quoted_string(&mut self) -> Result<String, String> {
        let mut out = String::new();
        self.i += 1;
        while self.i < self.len() {
            let c = self.e[self.i];
            if c == '\\' && self.i + 1 < self.len() {
                self.i += 1;
                let c = self.e[self.i];
                out.push(match c {
                    'b' => '\u{8}',
                    't' => '\t',
                    'n' => '\n',
                    'f' => '\u{c}',
                    'r' => '\r',
                    '\\' | '"' | '\'' | '/' => c,
                    _ => return Err(format!("Unknown escape character: \\{c}")),
                });
                self.i += 1;
            } else if c == '\'' {
                self.i += 1;
                return Ok(out);
            } else {
                self.i += 1;
                out.push(c);
            }
        }
        Err("Path ended with an open string.".into())
    }

    fn read_regex_string(&mut self) -> Result<String, String> {
        let start = self.i;
        self.i += 1;
        while self.i < self.len() {
            let c = self.e[self.i];
            if c == '\\' && self.i + 1 < self.len() {
                self.i += 2;
            } else if c == '/' {
                self.i += 1;
                while self.i < self.len() && self.e[self.i].is_alphabetic() {
                    self.i += 1;
                }
                return Ok(self.text(start, self.i));
            } else {
                self.i += 1;
            }
        }
        Err("Path ended with an open regex.".into())
    }

    fn matches(&mut self, s: &str) -> bool {
        let mut at = self.i;
        for c in s.chars() {
            if at < self.len() && self.e[at] == c {
                at += 1;
            } else {
                return false;
            }
        }
        self.i = at;
        true
    }

    fn parse_operator(&mut self) -> Result<Op, String> {
        if self.i + 1 >= self.len() {
            return Err("Path ended with open query.".into());
        }
        let table = [
            ("===", Op::StrictEquals),
            ("==", Op::Equals),
            ("=~", Op::RegexEquals),
            ("!==", Op::StrictNotEquals),
            ("!=", Op::NotEquals),
            ("<>", Op::NotEquals),
            ("<=", Op::LessThanOrEquals),
            ("<", Op::LessThan),
            (">=", Op::GreaterThanOrEquals),
            (">", Op::GreaterThan),
        ];
        for (word, op) in table {
            if self.matches(word) {
                return Ok(op);
            }
        }
        Err("Could not read query operator.".into())
    }

    fn parse_quoted_field(&mut self, close: char, scan: bool) -> Result<PathFilter, String> {
        let mut fields: Option<Vec<String>> = None;
        while self.i < self.len() {
            let field = self.read_quoted_string()?;
            self.eat_whitespace();
            self.ensure_length("Path ended with open indexer.")?;
            let c = self.cur()?;
            if c == close {
                return Ok(match fields {
                    Some(mut list) => {
                        list.push(field);
                        if scan {
                            PathFilter::ScanMultiple(list)
                        } else {
                            PathFilter::FieldMultiple(list)
                        }
                    }
                    None => path_filter(Some(field), scan),
                });
            } else if c == ',' {
                self.i += 1;
                self.eat_whitespace();
                fields.get_or_insert_with(Vec::new).push(field);
            } else {
                return Err(format!("Unexpected character while parsing path indexer: {c}"));
            }
        }
        Err("Path ended with open indexer.".into())
    }
}

enum Child {
    Expr(QueryExpr),
    Node(usize),
}

fn build_composite(nodes: &mut Vec<(Op, Vec<Child>)>, index: usize) -> QueryExpr {
    let children = std::mem::take(&mut nodes[index].1);
    let op = nodes[index].0;
    let exprs = children
        .into_iter()
        .map(|child| match child {
            Child::Expr(e) => e,
            Child::Node(n) => build_composite(nodes, n),
        })
        .collect();
    QueryExpr::Composite(op, exprs)
}

fn path_filter(member: Option<String>, scan: bool) -> PathFilter {
    if scan {
        PathFilter::Scan(member)
    } else {
        PathFilter::Field(member)
    }
}

/// `Convert.ToInt32(text, InvariantCulture)`.
fn to_int32(text: &str) -> Result<i32, String> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err("The input string was not in a correct format.".into());
    }
    text.parse()
        .map_err(|_| "Value was either too large or too small for an Int32.".to_string())
}

// ---------------------------------------------------------------------------
// Evaluation
// ---------------------------------------------------------------------------

/// A token during evaluation: a `JToken`, or a `JProperty` (an object's
/// child, which filters and scans walk through).
#[derive(Clone, Copy)]
enum Node<'a> {
    Tok(&'a Json),
    Prop(&'a str, &'a Json),
}

impl<'a> Node<'a> {
    /// `JToken.Children()`.
    fn children(self) -> Vec<Node<'a>> {
        match self {
            Node::Tok(Json::Object(props)) => props.iter().map(|(k, v)| Node::Prop(k, v)).collect(),
            Node::Tok(Json::Array(items)) => items.iter().map(Node::Tok).collect(),
            Node::Prop(_, v) => vec![Node::Tok(v)],
            Node::Tok(_) => Vec::new(),
        }
    }

    fn is_container(self) -> bool {
        matches!(self, Node::Prop(..) | Node::Tok(Json::Object(_) | Json::Array(_)))
    }

    /// The descendants in document order (pre-order), without the node itself.
    fn descendants(self, out: &mut Vec<Node<'a>>) {
        for child in self.children() {
            out.push(child);
            child.descendants(out);
        }
    }

    /// A `JValue`.
    fn value(self) -> Option<&'a Json> {
        match self {
            Node::Tok(t) if t.is_value() => Some(t),
            _ => None,
        }
    }
}

impl JsonPath {
    /// `token.SelectToken(path)`: `None` when nothing matches, an error
    /// when more than one token does.
    pub fn select_token<'a>(&self, token: &'a Json) -> Result<Option<&'a Json>, String> {
        let found = evaluate(&self.filters, token, Node::Tok(token))?;
        match found.as_slice() {
            [] => Ok(None),
            [one] => to_token(*one).map(Some),
            _ => Err("Path returned multiple tokens.".into()),
        }
    }

    /// `token.SelectTokens(path)`.
    pub fn select_tokens<'a>(&self, token: &'a Json) -> Result<Vec<&'a Json>, String> {
        evaluate(&self.filters, token, Node::Tok(token))?
            .into_iter()
            .map(to_token)
            .collect()
    }
}

/// A `JProperty` result happens only with filters such as `[?(@)]` on an
/// object; the engine could only fail a cast on it, and so does Unarr.
fn to_token(node: Node<'_>) -> Result<&Json, String> {
    match node {
        Node::Tok(t) => Ok(t),
        Node::Prop(..) => {
            Err("Cannot cast Newtonsoft.Json.Linq.JProperty to Newtonsoft.Json.Linq.JToken.".into())
        }
    }
}

/// `token.SelectToken(path)` with a path parsed on the spot.
pub fn select_token<'a>(token: &'a Json, path: &str) -> Result<Option<&'a Json>, String> {
    JsonPath::parse(path)?.select_token(token)
}

/// `token.SelectTokens(path)` with a path parsed on the spot.
pub fn select_tokens<'a>(token: &'a Json, path: &str) -> Result<Vec<&'a Json>, String> {
    JsonPath::parse(path)?.select_tokens(token)
}

fn evaluate<'a>(filters: &[PathFilter], root: &'a Json, start: Node<'a>) -> Result<Vec<Node<'a>>, String> {
    let mut current = vec![start];
    for filter in filters {
        current = execute(filter, root, current)?;
    }
    Ok(current)
}

fn execute<'a>(filter: &PathFilter, root: &'a Json, current: Vec<Node<'a>>) -> Result<Vec<Node<'a>>, String> {
    let mut out = Vec::new();
    match filter {
        PathFilter::Root => out.push(Node::Tok(root)),
        PathFilter::Field(name) => {
            for t in current {
                if let Node::Tok(Json::Object(props)) = t {
                    match name {
                        Some(name) => out.extend(t_get(props, name).map(Node::Tok)),
                        None => out.extend(props.iter().map(|(_, v)| Node::Tok(v))),
                    }
                }
            }
        }
        PathFilter::FieldMultiple(names) => {
            for t in current {
                if let Node::Tok(Json::Object(props)) = t {
                    out.extend(names.iter().filter_map(|n| t_get(props, n)).map(Node::Tok));
                }
            }
        }
        PathFilter::Scan(name) => {
            for c in current {
                if name.is_none() {
                    out.push(c);
                }
                let mut all = Vec::new();
                c.descendants(&mut all);
                for d in all {
                    match d {
                        Node::Prop(k, v) => {
                            if name.as_deref() == Some(k) {
                                out.push(Node::Tok(v));
                            }
                        }
                        Node::Tok(_) => {
                            if name.is_none() {
                                out.push(d);
                            }
                        }
                    }
                }
            }
        }
        PathFilter::ScanMultiple(names) => {
            for c in current {
                let mut all = Vec::new();
                c.descendants(&mut all);
                for d in all {
                    if let Node::Prop(k, v) = d {
                        out.extend(names.iter().filter(|n| *n == k).map(|_| Node::Tok(v)));
                    }
                }
            }
        }
        PathFilter::Index(Some(index)) => {
            for t in current {
                out.extend(token_index(t, *index)?);
            }
        }
        PathFilter::Index(None) => {
            for t in current {
                if let Node::Tok(Json::Array(items)) = t {
                    out.extend(items.iter().map(Node::Tok));
                }
            }
        }
        PathFilter::MultipleIndex(indexes) => {
            for t in current {
                for index in indexes {
                    out.extend(token_index(t, *index)?);
                }
            }
        }
        PathFilter::Slice { start, end, step } => {
            if *step == Some(0) {
                return Err("Step cannot be zero.".into());
            }
            for t in current {
                if let Node::Tok(Json::Array(items)) = t {
                    out.extend(slice(items, *start, *end, *step).into_iter().map(Node::Tok));
                }
            }
        }
        PathFilter::Query(expr) => {
            for t in current {
                for v in t.children() {
                    if is_match(expr, root, v)? {
                        out.push(v);
                    }
                }
            }
        }
        PathFilter::QueryScan(expr) => {
            for t in current {
                let mut all = vec![t];
                if t.is_container() {
                    t.descendants(&mut all);
                }
                for d in all {
                    if is_match(expr, root, d)? {
                        out.push(d);
                    }
                }
            }
        }
    }
    Ok(out)
}

fn t_get<'a>(props: &'a [(String, Json)], name: &str) -> Option<&'a Json> {
    props.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

/// `GetTokenIndex`: past the end is no match; a negative index on an array
/// throws, as `JArray[-1]` does.
fn token_index(t: Node<'_>, index: i32) -> Result<Option<Node<'_>>, String> {
    match t {
        Node::Tok(Json::Array(items)) => {
            if index >= 0 && index as usize >= items.len() {
                return Ok(None);
            }
            if index < 0 {
                return Err(
                    "Index was out of range. Must be non-negative and less than the size of the \
                            collection. (Parameter 'index')"
                        .into(),
                );
            }
            Ok(Some(Node::Tok(&items[index as usize])))
        }
        _ => Ok(None),
    }
}

fn slice(items: &[Json], start: Option<i32>, end: Option<i32>, step: Option<i32>) -> Vec<&Json> {
    let count = items.len() as i64;
    let step = i64::from(step.unwrap_or(1));
    let positive = step > 0;
    let mut first = start
        .map(i64::from)
        .unwrap_or(if positive { 0 } else { count - 1 });
    let mut stop = end.map(i64::from).unwrap_or(if positive { count } else { -1 });
    if start.is_some_and(|s| s < 0) {
        first += count;
    }
    if end.is_some_and(|e| e < 0) {
        stop += count;
    }
    first = first.max(if positive { 0 } else { i64::from(i32::MIN) });
    first = first.min(if positive { count } else { count - 1 });
    stop = stop.max(-1).min(count);
    let valid = |i: i64| if positive { i < stop } else { i > stop };
    let mut out = Vec::new();
    let mut i = first;
    while valid(i) {
        out.push(&items[i as usize]);
        i += step;
    }
    out
}

fn is_match<'x>(expr: &'x QueryExpr, root: &'x Json, t: Node<'x>) -> Result<bool, String> {
    match expr {
        QueryExpr::Composite(Op::And, exprs) => {
            for e in exprs {
                if !is_match(e, root, t)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        QueryExpr::Composite(_, exprs) => {
            for e in exprs {
                if is_match(e, root, t)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        QueryExpr::Boolean(op, left, right) => {
            let lefts = operand_result(root, t, Some(left))?;
            if *op == Op::Exists {
                return Ok(!lefts.is_empty());
            }
            if lefts.is_empty() {
                return Ok(false);
            }
            let rights = operand_result(root, t, right.as_ref())?;
            for l in &lefts {
                for r in &rights {
                    if match_tokens(*op, *l, *r)? {
                        return Ok(true);
                    }
                }
            }
            Ok(false)
        }
    }
}

fn operand_result<'x>(
    root: &'x Json,
    t: Node<'x>,
    operand: Option<&'x Operand>,
) -> Result<Vec<Node<'x>>, String> {
    match operand {
        Some(Operand::Value(v)) => Ok(vec![Node::Tok(v)]),
        Some(Operand::Path(filters)) => evaluate(filters, root, t),
        None => Ok(Vec::new()),
    }
}

fn match_tokens(op: Op, left: Node<'_>, right: Node<'_>) -> Result<bool, String> {
    let (Some(l), Some(r)) = (left.value(), right.value()) else {
        return Ok(matches!(op, Op::Exists | Op::NotEquals));
    };
    Ok(match op {
        Op::RegexEquals => regex_equals(l, r)?,
        Op::Equals => equals_with_coercion(l, r)?,
        Op::StrictEquals => equals_strict(l, r)?,
        Op::NotEquals => !equals_with_coercion(l, r)?,
        Op::StrictNotEquals => !equals_strict(l, r)?,
        Op::GreaterThan => compare_values(l, r)? > 0,
        Op::GreaterThanOrEquals => compare_values(l, r)? >= 0,
        Op::LessThan => compare_values(l, r)? < 0,
        Op::LessThanOrEquals => compare_values(l, r)? <= 0,
        Op::Exists => true,
        Op::And | Op::Or => false,
    })
}

fn regex_equals(input: &Json, pattern: &Json) -> Result<bool, String> {
    let (Json::String(input), Json::String(pattern)) = (input, pattern) else {
        return Ok(false);
    };
    let slash = pattern.rfind('/').unwrap_or(0);
    let body = pattern.get(1..slash).unwrap_or("");
    let flags: String = pattern[slash + 1..]
        .chars()
        .filter(|c| matches!(c, 'i' | 'm' | 's'))
        .collect();
    let full = if flags.is_empty() {
        body.to_string()
    } else {
        format!("(?{flags}){body}")
    };
    let regex = fancy_regex::Regex::new(&full).map_err(|e| e.to_string())?;
    regex.is_match(input).map_err(|e| e.to_string())
}

fn same_or_cross_number(a: &Json, b: &Json) -> bool {
    matches!(
        (a.token_type(), b.token_type()),
        (TokenType::Integer, TokenType::Float) | (TokenType::Float, TokenType::Integer)
    )
}

/// `EqualsWithStringCoercion`.
fn equals_with_coercion(value: &Json, query: &Json) -> Result<bool, String> {
    if value.token_type() == query.token_type() && compare(value.token_type(), value, query)? == 0 {
        return Ok(true);
    }
    if same_or_cross_number(value, query) {
        return Ok(compare(value.token_type(), value, query)? == 0);
    }
    match (value, query) {
        (Json::Date(d), Json::String(q)) => Ok(d.to_iso_string() == *q),
        _ => Ok(false),
    }
}

/// `EqualsWithStrictMatch`.
fn equals_strict(value: &Json, query: &Json) -> Result<bool, String> {
    if same_or_cross_number(value, query) {
        return Ok(compare(value.token_type(), value, query)? == 0);
    }
    if value.token_type() != query.token_type() {
        return Ok(false);
    }
    Ok(compare(value.token_type(), value, query)? == 0)
}

/// `JValue.CompareTo`: a string compares as the other side's type.
fn compare_values(left: &Json, right: &Json) -> Result<i32, String> {
    let ty = if left.token_type() == TokenType::String && right.token_type() != TokenType::String {
        right.token_type()
    } else {
        left.token_type()
    };
    compare(ty, left, right)
}

fn ordering(o: Ordering) -> i32 {
    match o {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

const FORMAT_ERROR: &str = "The input string was not in a correct format.";

/// `JValue.Compare(valueType, a, b)` with .NET's `Convert` coercions.
fn compare(ty: TokenType, a: &Json, b: &Json) -> Result<i32, String> {
    match (a, b) {
        (Json::Null, Json::Null) => return Ok(0),
        (_, Json::Null) => return Ok(1),
        (Json::Null, _) => return Ok(-1),
        _ => {}
    }
    match ty {
        TokenType::Integer | TokenType::Float => {
            if matches!(a, Json::BigInteger(_)) || matches!(b, Json::BigInteger(_)) {
                return compare_big(a, b);
            }
            if ty == TokenType::Integer && !matches!(a, Json::Float(_)) && !matches!(b, Json::Float(_)) {
                return Ok(ordering(to_i64(a)?.cmp(&to_i64(b)?)));
            }
            Ok(compare_float(to_f64(a)?, to_f64(b)?))
        }
        TokenType::String => {
            let (x, y) = (scalar_text(a), scalar_text(b));
            Ok(ordering(x.encode_utf16().cmp(y.encode_utf16())))
        }
        TokenType::Boolean => Ok(ordering(to_bool(a)?.cmp(&to_bool(b)?))),
        TokenType::Date => {
            let Json::Date(x) = a else {
                return Err("Specified cast is not valid.".into());
            };
            let y = match b {
                Json::Date(y) => y.value,
                Json::String(s) => parse_date_text(s)?,
                other => return Err(invalid_cast(other, "System.DateTime")),
            };
            Ok(ordering(x.value.cmp(&y)))
        }
        _ => Err(format!("Unexpected value type: {ty:?}")),
    }
}

fn to_i64(v: &Json) -> Result<i64, String> {
    match v {
        Json::Integer(i) => Ok(*i),
        Json::Bool(b) => Ok(i64::from(*b)),
        Json::Float(f) => {
            // Convert.ToInt64(double) rounds to even.
            let r = f.round_ties_even();
            if r.is_finite() && r >= i64::MIN as f64 && r < i64::MAX as f64 {
                Ok(r as i64)
            } else {
                Err("Value was either too large or too small for an Int64.".into())
            }
        }
        Json::String(s) => {
            let t = s.trim();
            let digits = t.strip_prefix(['-', '+']).unwrap_or(t);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(FORMAT_ERROR.into());
            }
            t.parse()
                .map_err(|_| "Value was either too large or too small for an Int64.".to_string())
        }
        other => Err(invalid_cast(other, "System.Int64")),
    }
}

fn to_f64(v: &Json) -> Result<f64, String> {
    match v {
        Json::Integer(i) => Ok(*i as f64),
        Json::BigInteger(s) => s.parse().map_err(|_| FORMAT_ERROR.to_string()),
        Json::Float(f) => Ok(*f),
        Json::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Json::String(s) => parse_dotnet_double(s).ok_or_else(|| FORMAT_ERROR.to_string()),
        other => Err(invalid_cast(other, "System.Double")),
    }
}

/// `double.Parse(s, NumberStyles.Float | AllowThousands, Invariant)`, roughly.
fn parse_dotnet_double(s: &str) -> Option<f64> {
    let t = s.trim();
    match t {
        "NaN" => return Some(f64::NAN),
        "Infinity" | "+Infinity" => return Some(f64::INFINITY),
        "-Infinity" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    let cleaned = t.replace(',', "");
    if cleaned.is_empty()
        || !cleaned
            .bytes()
            .all(|b| b.is_ascii_digit() || b".eE+-".contains(&b))
    {
        return None;
    }
    cleaned.parse().ok()
}

fn to_bool(v: &Json) -> Result<bool, String> {
    match v {
        Json::Bool(b) => Ok(*b),
        Json::Integer(i) => Ok(*i != 0),
        Json::BigInteger(_) => Ok(true),
        Json::Float(f) => Ok(*f != 0.0),
        Json::String(s) => match s.trim() {
            t if t.eq_ignore_ascii_case("true") => Ok(true),
            t if t.eq_ignore_ascii_case("false") => Ok(false),
            _ => Err("String was not recognized as a valid Boolean.".into()),
        },
        other => Err(invalid_cast(other, "System.Boolean")),
    }
}

/// `Convert.ToDateTime(string)` for the forms Unarr itself produces.
fn parse_date_text(s: &str) -> Result<NaiveDateTime, String> {
    if let Ok(Some(d)) = try_parse_date(s.trim()) {
        return Ok(d.value);
    }
    for format in ["%m/%d/%Y %H:%M:%S", "%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(d) = NaiveDateTime::parse_from_str(s.trim(), format) {
            return Ok(d);
        }
    }
    if let Ok(d) = NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d") {
        return Ok(d.and_hms_opt(0, 0, 0).unwrap_or_default());
    }
    Err(format!("String '{s}' was not recognized as a valid DateTime."))
}

/// `CompareFloat`: equal within `MathUtils.ApproxEquals`.
fn compare_float(a: f64, b: f64) -> i32 {
    if a == b {
        return 0;
    }
    let tolerance = (a.abs() + b.abs() + 10.0) * 2.220_446_049_250_313e-16;
    let difference = a - b;
    if -tolerance < difference && tolerance > difference {
        return 0;
    }
    // double.CompareTo: NaN sorts first.
    match (a.is_nan(), b.is_nan()) {
        (true, true) => 0,
        (true, false) => -1,
        (false, true) => 1,
        _ => ordering(a.partial_cmp(&b).unwrap_or(Ordering::Equal)),
    }
}

/// `CompareBigInteger`, exact between integers, through doubles otherwise.
fn compare_big(a: &Json, b: &Json) -> Result<i32, String> {
    let integer_text = |v: &Json| -> Result<Option<String>, String> {
        match v {
            Json::BigInteger(s) => Ok(Some(s.clone())),
            Json::Integer(i) => Ok(Some(i.to_string())),
            Json::String(s) => {
                let t = s.trim();
                let digits = t.strip_prefix('-').unwrap_or(t);
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(FORMAT_ERROR.into());
                }
                Ok(Some(canonical_integer(t)))
            }
            Json::Float(_) => Ok(None),
            other => Err(invalid_cast(other, "System.Numerics.BigInteger")),
        }
    };
    match (integer_text(a)?, integer_text(b)?) {
        (Some(x), Some(y)) => Ok(compare_integer_text(&x, &y)),
        _ => Ok(compare_float(to_f64(a)?, to_f64(b)?)),
    }
}

fn compare_integer_text(x: &str, y: &str) -> i32 {
    let (xn, xd) = x.strip_prefix('-').map_or((false, x), |d| (true, d));
    let (yn, yd) = y.strip_prefix('-').map_or((false, y), |d| (true, d));
    let magnitude = xd.len().cmp(&yd.len()).then_with(|| xd.cmp(yd));
    ordering(match (xn, yn) {
        (false, false) => magnitude,
        (true, true) => magnitude.reverse(),
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(text: &str) -> Json {
        parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    fn sel<'a>(json: &'a Json, path: &str) -> Option<&'a Json> {
        select_token(json, path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    fn sel_str(json: &Json, path: &str) -> Option<String> {
        sel(json, path).map(to_string_compact)
    }

    fn all(json: &Json, path: &str) -> Vec<String> {
        select_tokens(json, path)
            .unwrap_or_else(|e| panic!("{path}: {e}"))
            .into_iter()
            .map(to_string_compact)
            .collect()
    }

    // --- Reading -----------------------------------------------------------

    #[test]
    fn parses_numbers_as_newtonsoft() {
        assert_eq!(p("5"), Json::Integer(5));
        assert_eq!(p("-12"), Json::Integer(-12));
        assert_eq!(p("1.0"), Json::Float(1.0));
        assert_eq!(p("1e5"), Json::Float(100000.0));
        assert_eq!(p("9223372036854775807"), Json::Integer(i64::MAX));
        assert_eq!(
            p("9223372036854775808"),
            Json::BigInteger("9223372036854775808".into())
        );
        assert_eq!(
            p("-99999999999999999999"),
            Json::BigInteger("-99999999999999999999".into())
        );
        assert_eq!(p("0x1F"), Json::Integer(31));
        assert_eq!(p("017"), Json::Integer(15));
        assert_eq!(p("0.5"), Json::Float(0.5));
        assert!(matches!(p("NaN"), Json::Float(f) if f.is_nan()));
        assert_eq!(p("-Infinity"), Json::Float(f64::NEG_INFINITY));
        assert!(parse("1.2.3").is_err());
        assert!(parse("089").is_err());
        assert!(parse("12a").is_err());
        assert!(parse(&"1".repeat(381)).is_err());
    }

    #[test]
    fn parses_lenient_json() {
        let json = p("// head\n{ 'a': 1, b: 'x', /* c */ \"c\": [1, 2,], }");
        assert_eq!(to_string_compact(&json), r#"{"a":1,"b":"x","c":[1,2]}"#);
        assert!(parse("{\"a\":1} x").is_err());
        assert!(parse("{\"a\":1} // trailing").is_ok());
        assert!(parse("").is_err());
        assert!(parse("   ").is_err());
        assert!(parse("[1,,2]").is_err());
        assert!(parse("{\"a\" 1}").is_err());
        assert!(parse("[1 2]").is_err());
        assert!(parse("truex").is_err());
        assert!(parse("\"abc").is_err());
    }

    #[test]
    fn duplicate_property_replaces_in_place() {
        let json = p(r#"{"a":1,"b":2,"a":3}"#);
        assert_eq!(to_string_compact(&json), r#"{"a":3,"b":2}"#);
    }

    #[test]
    fn max_depth_is_64() {
        let ok = format!("{}{}", "[".repeat(64), "]".repeat(64));
        assert!(parse(&ok).is_ok());
        let deep = format!("{}{}", "[".repeat(65), "]".repeat(65));
        assert!(parse(&deep).unwrap_err().contains("MaxDepth of 64"));
    }

    #[test]
    fn string_escapes_and_surrogates() {
        assert_eq!(
            p(r#""a\"b\\c\/d\n\u00e9""#),
            Json::String("a\"b\\c/d\n\u{e9}".into())
        );
        assert_eq!(p(r#""\ud83d\ude00""#), Json::String("\u{1f600}".into()));
        assert_eq!(p(r#""\ud83dx""#), Json::String("\u{fffd}x".into()));
        assert_eq!(p(r#""\ude00""#), Json::String("\u{fffd}".into()));
        assert_eq!(p(r#""\ud83dA""#), Json::String("\u{fffd}A".into()));
        assert!(parse(r#""\q""#).is_err());
        assert_eq!(p("'it\"s'"), Json::String("it\"s".into()));
    }

    #[test]
    fn iso_strings_become_dates() {
        let d = p(r#""2023-04-05T06:07:08Z""#);
        assert_eq!(d.token_type(), TokenType::Date);
        assert_eq!(value_string(&d).unwrap().as_deref(), Some("04/05/2023 06:07:08"));
        assert_eq!(to_string_compact(&d), r#""2023-04-05T06:07:08Z""#);
        assert_eq!(to_string_indented(&d), "04/05/2023 06:07:08");

        let local = p(r#""2023-04-05T06:07:08.1230000+02:00""#);
        assert_eq!(
            value_string(&local).unwrap().as_deref(),
            Some("04/05/2023 04:07:08")
        );
        assert_eq!(to_string_compact(&local), r#""2023-04-05T04:07:08.123+00:00""#);

        let west = p(r#""2023-04-05T23:00:00-0230""#);
        assert_eq!(
            value_string(&west).unwrap().as_deref(),
            Some("04/06/2023 01:30:00")
        );

        let plain = p(r#""2023-04-05T06:07:08""#);
        assert_eq!(
            plain,
            Json::Date(JsonDate {
                value: plain_date(2023, 4, 5, 6, 7, 8),
                kind: DateKind::Unspecified
            })
        );
        assert_eq!(to_string_compact(&plain), r#""2023-04-05T06:07:08""#);

        // Hour 24 is the next midnight.
        let h24 = p(r#""2023-12-31T24:00:00""#);
        assert_eq!(
            value_string(&h24).unwrap().as_deref(),
            Some("01/01/2024 00:00:00")
        );

        // Nine fraction digits: the last two read as a zone minute.
        assert_eq!(
            p(r#""2023-04-05T06:07:08.123456789""#).token_type(),
            TokenType::Date
        );
        assert_eq!(
            p(r#""2023-04-05T06:07:08.12345678""#).token_type(),
            TokenType::String
        );

        for s in [
            r#""2023-04-05 06:07:08""#,
            r#""2023-02-30T06:07:08""#,
            r#""2023-04-05T06:07""#,
            r#""2023-04-05T06:07:08.""#,
            r#""2023-04-05T25:00:00""#,
            r#""2023-04-05T06:07:08Zx""#,
            r#""2023-04-05""#,
            r#""tt0123456 at T something""#,
        ] {
            assert_eq!(p(s).token_type(), TokenType::String, "{s}");
        }
        // Property names never become dates.
        let obj = p(r#"{"2023-04-05T06:07:08Z": 1}"#);
        assert!(obj.get("2023-04-05T06:07:08Z").is_some());
    }

    #[test]
    fn microsoft_dates() {
        let d = p(r#""/Date(1680674828000)/""#);
        assert_eq!(value_string(&d).unwrap().as_deref(), Some("04/05/2023 06:07:08"));
        assert_eq!(to_string_compact(&d), r#""2023-04-05T06:07:08Z""#);
        let local = p(r#""/Date(1680674828000+0200)/""#);
        assert_eq!(to_string_compact(&local), r#""2023-04-05T06:07:08+00:00""#);
        assert_eq!(p(r#""/Date(abc)/""#).token_type(), TokenType::String);
    }

    fn plain_date(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_opt(h, mi, s)
            .unwrap()
    }

    // --- Conversions -------------------------------------------------------

    #[test]
    fn value_string_matches_dotnet() {
        let cases = [
            ("\"abc\"", Some("abc")),
            ("12", Some("12")),
            ("-0", Some("0")),
            ("1.5", Some("1.5")),
            ("1.0", Some("1")),
            ("-0.0", Some("-0")),
            ("1e21", Some("1E+21")),
            ("1e15", Some("1E+15")),
            ("1e14", Some("100000000000000")),
            ("1234567890123456.0", Some("1234567890123456")),
            ("12345678901234567.0", Some("12345678901234568")),
            ("123456789012345678.0", Some("1.2345678901234568E+17")),
            ("0.0001", Some("0.0001")),
            ("0.00001", Some("1E-05")),
            ("1.5e-7", Some("1.5E-07")),
            ("0.1", Some("0.1")),
            ("123.456", Some("123.456")),
            ("true", Some("True")),
            ("false", Some("False")),
            ("null", None),
            (
                "123456789012345678901234567890",
                Some("123456789012345678901234567890"),
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(value_string(&p(text)).unwrap().as_deref(), expected, "{text}");
        }
        assert!(value_string(&p("{}")).unwrap_err().contains("JObject"));
        assert!(value_string(&p("[]")).unwrap_err().contains("JArray"));
    }

    #[test]
    fn to_string_indented_matches_newtonsoft() {
        let json = p(r#"{"a":1,"b":[1,"x",null,{"c":true}],"d":{},"e":[],"f":1.0,"g":"q\"\u0001\u2028"}"#);
        let expected = "{\n  \"a\": 1,\n  \"b\": [\n    1,\n    \"x\",\n    null,\n    {\n      \"c\": true\n    }\n  ],\n  \"d\": {},\n  \"e\": [],\n  \"f\": 1.0,\n  \"g\": \"q\\\"\\u0001\\u2028\"\n}";
        assert_eq!(to_string_indented(&json), expected);
        assert_eq!(
            to_string_compact(&json),
            r#"{"a":1,"b":[1,"x",null,{"c":true}],"d":{},"e":[],"f":1.0,"g":"q\"\u0001\u2028"}"#
        );
        assert_eq!(to_string_indented(&p("\"raw\"")), "raw");
        assert_eq!(to_string_indented(&p("null")), "");
        assert_eq!(to_string_compact(&p("null")), "null");
        assert_eq!(to_string_compact(&p("\"raw\"")), "\"raw\"");
        assert_eq!(to_string_compact(&p("1e21")), "1E+21");
        assert_eq!(to_string_compact(&p("[NaN]")), "[\"NaN\"]");
        assert_eq!(to_string_compact(&p("{'it\\'s':'<&>'}")), "{\"it's\":\"<&>\"}");
    }

    #[test]
    fn join_array_uses_to_string() {
        let json = p(r#"[1,"a",null,true,1.5,{"x":1},[2]]"#);
        assert_eq!(join_array(&json, ","), "1,a,,True,1.5,{\n  \"x\": 1\n},[\n  2\n]");
        let obj = p(r#"{"a":1,"b":{"c":"d"}}"#);
        assert_eq!(join_array(&obj, "|"), "\"a\": 1|\"b\": {\n  \"c\": \"d\"\n}");
        assert_eq!(join_array(&p("5"), ","), "");
    }

    #[test]
    fn casts() {
        let json = p(r#"[{"a":1},null,{"b":2}]"#);
        let rows = values_objects(&json).unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows[1].is_none());
        assert!(values_objects(&p("[1]")).unwrap_err().contains("Invalid cast"));
        assert!(values_objects(&p("[[1]]")).is_err());
        assert!(values_objects(&p(r#"{"a":{}}"#))
            .unwrap_err()
            .contains("JProperty"));
        assert!(values_objects(&p("1")).is_err());
        assert!(value_object(&p("{}")).unwrap().is_some());
        assert!(value_object(&p("null")).unwrap().is_none());
        assert!(value_object(&p("[]")).is_err());
        assert!(value_array(&p("[]")).unwrap().is_some());
        assert!(value_array(&p("{}")).is_err());
        assert!(value_array(&p("\"x\"")).is_err());
    }

    // --- JSONPath parsing (ported from Newtonsoft's JPathParseTests) -------

    fn filters(path: &str) -> Vec<PathFilter> {
        JsonPath::parse(path)
            .unwrap_or_else(|e| panic!("{path}: {e}"))
            .filters
    }

    fn parse_err(path: &str) -> String {
        JsonPath::parse(path)
            .err()
            .unwrap_or_else(|| panic!("{path} parsed"))
    }

    #[test]
    fn parses_paths() {
        assert!(filters("$").is_empty());
        assert!(filters("").is_empty());
        assert!(matches!(filters("$.Blah")[..], [PathFilter::Field(Some(ref n))] if n == "Blah"));
        assert!(matches!(filters("$Blah")[..], [PathFilter::Field(Some(ref n))] if n == "$Blah"));
        assert!(matches!(filters("$.*")[..], [PathFilter::Field(None)]));
        assert!(matches!(filters("[*]")[..], [PathFilter::Index(None)]));
        assert!(matches!(filters("$..Blah")[..], [PathFilter::Scan(Some(ref n))] if n == "Blah"));
        assert!(matches!(filters("$..*")[..], [PathFilter::Scan(None)]));
        assert!(matches!(filters("['Blah']")[..], [PathFilter::Field(Some(ref n))] if n == "Blah"));
        assert!(matches!(filters("[ 'Blah' ]")[..], [PathFilter::Field(Some(ref n))] if n == "Blah"));
        assert!(matches!(filters("['bl\\'ah']")[..], [PathFilter::Field(Some(ref n))] if n == "bl'ah"));
        assert!(matches!(filters("['a','b']")[..], [PathFilter::FieldMultiple(ref v)] if v.len() == 2));
        assert!(matches!(filters("..['a','b']")[..], [PathFilter::ScanMultiple(ref v)] if v.len() == 2));
        assert!(matches!(filters("[1, 2,3]")[..], [PathFilter::MultipleIndex(ref v)] if *v == [1, 2, 3]));
        assert!(matches!(filters("[-1]")[..], [PathFilter::Index(Some(-1))]));
        assert!(matches!(
            filters("Blah[ 1 ]")[..],
            [PathFilter::Field(_), PathFilter::Index(Some(1))]
        ));
        assert!(matches!(
            filters("Blah(1)")[..],
            [PathFilter::Field(_), PathFilter::Index(Some(1))]
        ));
        assert!(matches!(
            filters("[1:3:2]")[..],
            [PathFilter::Slice {
                start: Some(1),
                end: Some(3),
                step: Some(2)
            }]
        ));
        assert!(matches!(
            filters("[:3]")[..],
            [PathFilter::Slice {
                start: None,
                end: Some(3),
                step: None
            }]
        ));
        assert!(matches!(
            filters("[-2:]")[..],
            [PathFilter::Slice {
                start: Some(-2),
                end: None,
                step: None
            }]
        ));
        assert!(matches!(
            filters("[::-1]")[..],
            [PathFilter::Slice {
                start: None,
                end: None,
                step: Some(-1)
            }]
        ));
        assert!(
            matches!(filters("a.b ")[..], [PathFilter::Field(_), PathFilter::Field(Some(ref n))] if n == "b")
        );
        assert!(matches!(
            filters("files[0].name")[..],
            [
                PathFilter::Field(_),
                PathFilter::Index(Some(0)),
                PathFilter::Field(_)
            ]
        ));
        assert!(matches!(filters("[?(@.name)]")[..], [PathFilter::Query(_)]));
        assert!(matches!(filters("..[?(@.name)]")[..], [PathFilter::QueryScan(_)]));
    }

    #[test]
    fn path_errors() {
        assert_eq!(parse_err("Blah["), "Path ended with open indexer.");
        assert_eq!(parse_err("[1"), "Path ended with open indexer.");
        assert_eq!(parse_err("Blah."), "Unexpected end while parsing path.");
        assert_eq!(parse_err("[1]x"), "Unexpected character following indexer: x");
        assert_eq!(parse_err("[]"), "Array index expected.");
        assert_eq!(parse_err("[1,]"), "Array index expected.");
        assert_eq!(
            parse_err("[\"name\"]"),
            "Unexpected character while parsing path indexer: \""
        );
        assert_eq!(
            parse_err("[1 2]"),
            "Unexpected character while parsing path indexer: 2"
        );
        assert_eq!(
            parse_err("[*x]"),
            "Unexpected character while parsing path indexer: *"
        );
        assert_eq!(parse_err("a b"), "Unexpected character while parsing path:  ");
        assert_eq!(parse_err("a]"), "Unexpected character while parsing path: ]");
        assert_eq!(
            parse_err("['a'x]"),
            "Unexpected character while parsing path indexer: x"
        );
        assert_eq!(parse_err("['a"), "Path ended with an open string.");
        assert_eq!(parse_err("[?(@.a == 'x')"), "Path ended with open indexer.");
        assert_eq!(parse_err("[?(@.a ="), "Path ended with open query.");
        assert_eq!(parse_err("[?(@.a ~ 1)]"), "Could not read query operator.");
        assert_eq!(
            parse_err("[?(@.a == x)]"),
            "Unexpected character while parsing path query: x"
        );
        assert_eq!(
            parse_err("[?(@.a & @.b)]"),
            "Unexpected character while parsing path query: &"
        );
        assert_eq!(
            parse_err("[?@.a]"),
            "Unexpected character while parsing path indexer: @"
        );
        assert_eq!(
            parse_err("[99999999999]"),
            "Value was either too large or too small for an Int32."
        );
    }

    // --- Selection (ported from Newtonsoft's JPathExecuteTests) ------------

    #[test]
    fn select_basic() {
        let json =
            p(r#"{"data":{"torrents":[{"name":"a","files":[{"name":"f1"}]},{"name":"b"}]},"$x":1,"":2}"#);
        assert_eq!(sel_str(&json, "data.torrents[0].name").as_deref(), Some("\"a\""));
        assert_eq!(
            sel_str(&json, "$.data.torrents[1].name").as_deref(),
            Some("\"b\"")
        );
        assert_eq!(
            sel_str(&json, "data['torrents'][0]['files'][0].name").as_deref(),
            Some("\"f1\"")
        );
        assert_eq!(sel_str(&json, "$x").as_deref(), Some("1"));
        assert_eq!(sel_str(&json, "['']").as_deref(), Some("2"));
        assert_eq!(sel(&json, "$").map(|t| t.is_object()), Some(true));
        assert_eq!(sel(&json, ""), Some(&json));
        assert_eq!(sel(&json, "data.missing"), None);
        assert_eq!(sel(&json, "data.torrents[5]"), None);
        assert_eq!(sel(&json, "data.torrents.name"), None);
        assert_eq!(sel(&json, "data[0]"), None);
        assert_eq!(sel(&json, "data.torrents[0].name.x"), None);
        assert_eq!(sel(&json, "Data"), None);
        assert_eq!(
            select_token(&json, "data.torrents[*].name").unwrap_err(),
            "Path returned multiple tokens."
        );
        assert!(select_token(&json, "data.torrents[-1]")
            .unwrap_err()
            .contains("out of range"));
        assert_eq!(sel(&json, "data[-1]"), None);
    }

    #[test]
    fn select_wildcards_and_slices() {
        let json = p(r#"{"a":[0,1,2,3,4],"o":{"x":1,"y":[2],"z":{"x":3}}}"#);
        assert_eq!(all(&json, "a[1:3]"), ["1", "2"]);
        assert_eq!(all(&json, "a[-2:]"), ["3", "4"]);
        assert_eq!(all(&json, "a[:-3]"), ["0", "1"]);
        assert_eq!(all(&json, "a[::2]"), ["0", "2", "4"]);
        assert_eq!(all(&json, "a[::-1]"), ["4", "3", "2", "1", "0"]);
        assert_eq!(all(&json, "a[3:1:-1]"), ["3", "2"]);
        assert_eq!(all(&json, "a[10:]"), Vec::<String>::new());
        assert_eq!(all(&json, "a[0,4,9]"), ["0", "4"]);
        assert_eq!(all(&json, "o.*"), ["1", "[2]", r#"{"x":3}"#]);
        assert_eq!(all(&json, "o[*]"), Vec::<String>::new());
        assert_eq!(all(&json, "o['x','z']"), ["1", r#"{"x":3}"#]);
        assert_eq!(all(&json, "o..x"), ["1", "3"]);
        assert_eq!(all(&json, "..x"), ["1", "3"]);
        assert_eq!(all(&json, "o..['x','y']"), ["1", "[2]", "3"]);
        assert_eq!(
            all(&json, "o..*"),
            [
                r#"{"x":1,"y":[2],"z":{"x":3}}"#,
                "1",
                "[2]",
                "2",
                r#"{"x":3}"#,
                "3"
            ]
        );
        assert_eq!(
            select_tokens(&json, "a[::0]").unwrap_err(),
            "Step cannot be zero."
        );
    }

    #[test]
    fn scan_order_is_document_order() {
        let json = p(r#"{"id":1,"movies":[{"id":2,"torrents":[{"id":3}]},{"id":4}]}"#);
        assert_eq!(all(&json, "..id"), ["1", "2", "3", "4"]);
        assert_eq!(all(&json, "movies[0]..id"), ["2", "3"]);
    }

    #[test]
    fn select_filters() {
        let json = p(r#"{"items":[
                {"name":"a","size":10,"free":true,"cat":"tv","date":"2020-01-01T00:00:00Z"},
                {"name":"b","size":20.5,"free":false,"tags":["x","y"]},
                {"name":"c","size":"30","free":null},
                {"name":"d"}
            ]}"#);
        let names = |path: &str| -> Vec<String> {
            select_tokens(&json, path)
                .unwrap_or_else(|e| panic!("{path}: {e}"))
                .into_iter()
                .map(|t| value_string(t.get("name").unwrap()).unwrap().unwrap())
                .collect()
        };
        assert_eq!(names("items[?(@.size)]"), ["a", "b", "c"]);
        assert_eq!(names("items[?(@.name == 'b')]"), ["b"]);
        assert_eq!(names("items[?(@.name != 'b')]"), ["a", "c", "d"]);
        assert_eq!(names("items[?(@.size > 15)]"), ["b", "c"]);
        assert_eq!(names("items[?(@.size >= 10)]"), ["a", "b", "c"]);
        assert_eq!(names("items[?(@.size < 20.5)]"), ["a"]);
        assert_eq!(names("items[?(@.size == 10.0)]"), ["a"]);
        assert_eq!(names("items[?(@.size === 10)]"), ["a"]);
        assert_eq!(names("items[?(@.size == '30')]"), ["c"]);
        assert_eq!(names("items[?(@.size !== 10)]"), ["b", "c"]);
        assert_eq!(names("items[?(@.free == true)]"), ["a"]);
        assert_eq!(names("items[?(@.free == null)]"), ["c"]);
        assert_eq!(names("items[?(@.name =~ /^[AB]$/i)]"), ["a", "b"]);
        assert_eq!(names("items[?(@.name =~ /^[AB]$/)]"), Vec::<String>::new());
        assert_eq!(names("items[?(@.size > 5 && @.free == true)]"), ["a"]);
        assert_eq!(names("items[?(@.name == 'a' || @.name == 'd')]"), ["a", "d"]);
        assert_eq!(names("items[?(@.tags[*] == 'y')]"), ["b"]);
        assert_eq!(names("items[?(@.date == '2020-01-01T00:00:00Z')]"), ["a"]);
        assert_eq!(names("items[?(@.name == $.items[3].name)]"), ["d"]);
        assert_eq!(names("items[?(@.missing != 1)]"), Vec::<String>::new());
        assert_eq!(names("items[?(@.tags != 1)]"), ["b"]);
        assert_eq!(names("..[?(@.cat)]"), ["a"]);
        // A string compared with a number is converted; text that is not a number throws.
        assert!(select_tokens(&json, "items[?(@.name > 5)]")
            .unwrap_err()
            .contains("format"));
    }

    #[test]
    fn composite_precedence_is_newtonsofts() {
        // `a && b || c` groups as `a && (b || c)`.
        let json = p(r#"[{"a":1,"b":1},{"a":0,"c":1},{"a":1,"c":1}]"#);
        let found = select_tokens(&json, "[?(@.a == 1 && @.b == 1 || @.c == 1)]").unwrap();
        assert_eq!(found.len(), 2);
        // `c || a && b` groups as `c || (a && b)`.
        let found = select_tokens(&json, "[?(@.c == 1 || @.a == 1 && @.b == 1)]").unwrap();
        assert_eq!(found.len(), 3);
    }

    #[test]
    fn filter_on_object_children_needs_property_results() {
        // An object's children are properties: `@.x` never matches them.
        let json = p(r#"{"o":{"a":{"x":1}}}"#);
        assert!(select_tokens(&json, "o[?(@.x)]").unwrap().is_empty());
        assert!(select_token(&json, "o[?(@)]").is_err());
    }

    // --- Definitions -------------------------------------------------------

    /// Every JSON path the bundled definitions use (rows selector, count and
    /// attribute, fields, `jsonjoinarray`), as the engine passes them.
    #[test]
    fn definition_paths_parse() {
        use yaml_rust2::{Yaml, YamlLoader};

        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("definitions/prowlarr");
        let mut paths: Vec<(String, String)> = Vec::new();
        let mut files = 0;
        for entry in std::fs::read_dir(&dir).expect("definitions") {
            let path = entry.expect("entry").path();
            if path.extension().and_then(|e| e.to_str()) != Some("yml") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("read");
            let Ok(docs) = YamlLoader::load_from_str(&text) else {
                continue;
            };
            let Some(doc) = docs.first() else {
                continue;
            };
            let search = &doc["search"];
            let json = search["paths"]
                .as_vec()
                .is_some_and(|ps| ps.iter().any(|p| p["response"]["type"].as_str() == Some("json")));
            if !json {
                continue;
            }
            files += 1;
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let mut add = |y: &Yaml| {
                if let Some(s) = y.as_str() {
                    paths.push((name.clone(), s.to_string()));
                }
            };
            add(&search["rows"]["selector"]);
            add(&search["rows"]["attribute"]);
            add(&search["rows"]["count"]["selector"]);
            if let Some(fields) = search["fields"].as_hash() {
                for field in fields.values() {
                    add(&field["selector"]);
                    for filter in field["filters"].as_vec().into_iter().flatten() {
                        if filter["name"].as_str() == Some("jsonjoinarray") {
                            add(&filter["args"][0]);
                        }
                    }
                }
            }
        }
        assert!(files > 100, "only {files} JSON definitions found");
        assert!(paths.len() > 1000, "only {} paths found", paths.len());
        let mut failures = Vec::new();
        for (file, raw) in &paths {
            let path = raw.trim_start_matches('.');
            let path = path.split("{{").next().unwrap_or("");
            let path = path.split(':').next().unwrap_or("");
            if let Err(e) = JsonPath::parse(path) {
                failures.push(format!("{file}: {raw:?}: {e}"));
            }
        }
        assert!(
            failures.is_empty(),
            "{} paths fail:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    #[test]
    fn real_tracker_shapes() {
        let json = p(
            r#"{"status":"success","response":{"results":[{"groupName":"G","torrents":[
                {"torrentId":1,"size":1073741824,"time":"2023-01-02 03:04:05","seeders":5},
                {"torrentId":2,"size":2.5E9,"time":"2023-01-02T03:04:05+00:00","seeders":"6"}
            ],"tags":["a","b"]}],"total":"1"}}"#,
        );
        let rows = value_array(sel(&json, "response.results").unwrap())
            .unwrap()
            .unwrap();
        let row = &rows.as_array().unwrap()[0];
        let torrents = sel(row, "torrents").unwrap();
        let objects = values_objects(torrents).unwrap();
        assert_eq!(objects.len(), 2);
        let t1 = objects[0].unwrap();
        let t2 = objects[1].unwrap();
        assert_eq!(
            value_string(sel(t1, "size").unwrap()).unwrap().as_deref(),
            Some("1073741824")
        );
        assert_eq!(
            value_string(sel(t2, "size").unwrap()).unwrap().as_deref(),
            Some("2500000000")
        );
        assert_eq!(
            value_string(sel(t1, "time").unwrap()).unwrap().as_deref(),
            Some("2023-01-02 03:04:05")
        );
        assert_eq!(
            value_string(sel(t2, "time").unwrap()).unwrap().as_deref(),
            Some("01/02/2023 03:04:05")
        );
        assert_eq!(join_array(sel(row, "tags").unwrap(), ","), "a,b");
        assert_eq!(
            value_string(sel(&json, "response.total").unwrap())
                .unwrap()
                .as_deref(),
            Some("1")
        );
        assert!(to_string_indented(t1).contains("\"seeders\": 5"));
    }
}
