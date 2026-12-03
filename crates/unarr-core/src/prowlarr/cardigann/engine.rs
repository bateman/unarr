//! `CardigannBase`, the request generator's search requests and
//! `CardigannParser`: what the engine does without the network. The login
//! and the download, which send requests of their own, are the service's
//! (`service/cardigann.rs`).

use std::cmp::Ordering;
use std::sync::Arc;

use chrono::{DateTime, FixedOffset, Utc};
use serde_json::{Map, Value as JsonValue};
use unicode_normalization::UnicodeNormalization;

use super::css::{self, Selector as Css};
use super::dates;
use super::dom::{Document, NodeId};
use super::http::{self, Method, Request};
use super::jsonpath::{self, Json};
use super::magnet;
use super::model::{Definition, Filter, SearchPath, Selector, SelectorField};
use super::parseutil;
use super::template::{self, Modifier, Value, Vars};
use crate::prowlarr::categories::{self, CapabilitiesCategories, IndexerCategory};
use crate::prowlarr::release::{Protocol, Release, INTERNAL};
use crate::prowlarr::search::{Criteria, Kind};

/// The fields the parser takes as optional whatever the definition says.
const OPTIONAL_FIELDS: [&str; 12] = [
    "imdb",
    "imdbid",
    "tmdbid",
    "rageid",
    "tvdbid",
    "tvmazeid",
    "traktid",
    "doubanid",
    "poster",
    "banner",
    "description",
    "genre",
];

/// The filters the engine applies to a field (`ApplyFilters`).
pub const FIELD_FILTERS: [&str; 28] = [
    "querystring",
    "timeparse",
    "dateparse",
    "regexp",
    "re_replace",
    "split",
    "replace",
    "trim",
    "prepend",
    "append",
    "tolower",
    "toupper",
    "base64decode",
    "base64encode",
    "urldecode",
    "urlencode",
    "htmldecode",
    "htmlencode",
    "timeago",
    "reltime",
    "fuzzytime",
    "validfilename",
    "diacritics",
    "jsonjoinarray",
    "hexdump",
    "strdump",
    "validate",
    "andmatch",
];

/// The filters of `search.rows` (`ParseRowFilters`).
pub const ROW_FILTERS: [&str; 2] = ["andmatch", "strdump"];

/// Why the engine failed, as the original's exceptions sort it out.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineError {
    /// `IndexerException`: the answer is kept in the history.
    Indexer(String),
    /// `CardigannConfigException`: the definition or its settings.
    Config(String),
    /// Any other exception.
    Other(String),
}

impl EngineError {
    pub fn message(&self) -> &str {
        match self {
            EngineError::Indexer(m) | EngineError::Config(m) | EngineError::Other(m) => m,
        }
    }
}

impl From<dates::DateError> for EngineError {
    fn from(e: dates::DateError) -> EngineError {
        EngineError::Other(e.message)
    }
}

impl From<String> for EngineError {
    fn from(m: String) -> EngineError {
        EngineError::Other(m)
    }
}

type R<T> = Result<T, EngineError>;

/// `CardigannSettings`: the base URL and the definition's own fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub base_url: Option<String>,
    pub extra: Map<String, JsonValue>,
}

impl Settings {
    pub fn from_value(settings: &JsonValue) -> Settings {
        Settings {
            base_url: settings["baseUrl"].as_str().map(str::to_string),
            extra: settings["extraFieldData"]
                .as_object()
                .cloned()
                .unwrap_or_default(),
        }
    }

    pub fn text(&self, name: &str) -> Option<String> {
        match self.extra.get(name)? {
            JsonValue::String(s) => Some(s.clone()),
            JsonValue::Null => None,
            other => Some(dotnet_display(other)),
        }
    }
}

fn dotnet_display(v: &JsonValue) -> String {
    match v {
        JsonValue::Bool(true) => "True".into(),
        JsonValue::Bool(false) => "False".into(),
        JsonValue::String(s) => s.clone(),
        JsonValue::Null => String::new(),
        other => other.to_string(),
    }
}

/// The culture-aware order .NET's `OrderBy` gives the option keys of a
/// select (ICU's root collation, close enough for keys): punctuation and
/// symbols before digits before letters, letters by their lower case
/// first.
pub fn culture_cmp(a: &str, b: &str) -> Ordering {
    fn class(c: char) -> u8 {
        if c.is_alphabetic() {
            2
        } else if c.is_numeric() {
            1
        } else {
            0
        }
    }
    // ICU's root order of the common punctuation and symbols, which is not
    // the code points'.
    const PUNCTUATION: &str = "\t\n\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    let key = |s: &str| -> Vec<(u8, String)> {
        s.chars()
            .map(|c| {
                let text = match PUNCTUATION.find(c).filter(|_| class(c) == 0) {
                    Some(rank) => format!("{}", char::from(b'!' + rank as u8)),
                    None => c.to_lowercase().collect::<String>(),
                };
                (class(c), text)
            })
            .collect()
    };
    match key(a).cmp(&key(b)) {
        Ordering::Equal => {
            // Lower case before upper case, as ICU's tertiary level.
            let flip = |s: &str| -> Vec<bool> { s.chars().map(char::is_uppercase).collect() };
            flip(a).cmp(&flip(b)).then_with(|| a.cmp(b))
        }
        other => other,
    }
}

/// The options of a select, in that order.
pub fn sorted_options(options: &[(String, Option<String>)]) -> Vec<(String, Option<String>)> {
    let mut sorted = options.to_vec();
    sorted.sort_by(|x, y| culture_cmp(&x.0, &y.0));
    sorted
}

/// A request of the search, with the search path it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchRequest {
    pub request: Request,
    pub path: SearchPath,
}

/// The engine for one indexer and one definition.
#[derive(Debug, Clone)]
pub struct Engine {
    pub def: Arc<Definition>,
    pub settings: Settings,
    pub categories: CapabilitiesCategories,
    pub default_categories: Vec<String>,
    pub encoding: &'static encoding_rs::Encoding,
    /// The machine's clock, in its zone.
    pub now: DateTime<FixedOffset>,
}

impl Engine {
    /// `CardigannBase`'s constructor: the definition's categories.
    pub fn new(def: Arc<Definition>, settings: Settings, now: DateTime<FixedOffset>) -> Engine {
        let mut cats = CapabilitiesCategories::new();
        let mut defaults = Vec::new();
        if let Some(caps) = &def.caps {
            for (id, name) in caps.categories.iter().flatten() {
                match name.as_deref().and_then(categories::by_name) {
                    Some(cat) => cats.add_mapping(id, &cat, None),
                    None => tracing::error!(
                        "CardigannIndexer ({}): invalid Torznab category for id {id}: {}",
                        def.id.as_deref().unwrap_or(""),
                        name.as_deref().unwrap_or("")
                    ),
                }
            }
            for m in caps.categorymappings.iter().flatten() {
                let id = m.id.clone().unwrap_or_default();
                let cat = match m.cat.as_deref() {
                    Some(name) => match categories::by_name(name) {
                        Some(c) => c,
                        None => {
                            tracing::error!(
                                "CardigannIndexer ({}): invalid Torznab category for id {id}: {name}",
                                def.id.as_deref().unwrap_or("")
                            );
                            continue;
                        }
                    },
                    None => IndexerCategory::new(0, ""),
                };
                cats.add_mapping(&id, &cat, m.desc.as_deref());
                if m.default {
                    defaults.push(id);
                }
            }
        }
        let encoding = http::encoding_for(&def.encoding);
        Engine {
            def,
            settings,
            categories: cats,
            default_categories: defaults,
            encoding,
            now,
        }
    }

    fn def_id(&self) -> &str {
        self.def.id.as_deref().unwrap_or("")
    }

    /// `ResolveSiteLink`: the base URL, unless it is a legacy link.
    pub fn site_link(&self) -> String {
        let first = self.def.links.first().cloned().flatten().unwrap_or_default();
        match &self.settings.base_url {
            None => first,
            Some(b)
                if self
                    .def
                    .legacylinks
                    .iter()
                    .any(|l| l.as_deref() == Some(b.as_str())) =>
            {
                first
            }
            Some(b) => b.clone(),
        }
    }

    /// `ResolvePath(path, currentUrl)`.
    pub fn resolve(&self, path: &str, current: Option<&str>) -> R<String> {
        let base = current.map(str::to_string).unwrap_or_else(|| self.site_link());
        http::resolve(&base, path).ok_or_else(|| EngineError::Other(format!("Invalid URI: {base} {path}")))
    }

    /// `GetBaseTemplateVariables`.
    pub fn base_vars(&self) -> R<Vars> {
        let mut vars = Vars::new();
        vars.insert(".Config.sitelink".into(), Value::Text(self.site_link()));
        vars.insert(".True".into(), "True".into());
        vars.insert(".False".into(), Value::Null);
        vars.insert(
            ".Today.Year".into(),
            Value::Text(self.now.format("%Y").to_string()),
        );
        for setting in &self.def.settings {
            let name = format!(".Config.{}", setting.name.as_deref().unwrap_or(""));
            let kind = setting.kind.as_deref().unwrap_or("");
            let key = setting.name.as_deref().unwrap_or("");
            let stored = self.settings.extra.get(key);
            match kind {
                "text" | "password" => {
                    let v = match stored {
                        Some(JsonValue::Null) => Value::Null,
                        Some(other) => Value::Text(dotnet_display(other)),
                        None => setting.default.clone().into(),
                    };
                    vars.insert(name, v);
                }
                "checkbox" => {
                    let on = match stored {
                        Some(JsonValue::Bool(b)) => *b,
                        Some(JsonValue::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
                            "true" => true,
                            "false" => false,
                            _ => return Err(cast("System.String", "System.Boolean")),
                        },
                        Some(JsonValue::Null) => return Err(null_reference()),
                        Some(_) => return Err(cast("System.Int64", "System.Boolean")),
                        None => match setting.default.as_deref().map(|d| d.trim().to_ascii_lowercase()) {
                            Some(d) if d == "true" => true,
                            Some(d) if d == "false" => false,
                            None => return Err(null_reference()),
                            Some(_) => return Err(cast("System.String", "System.Boolean")),
                        },
                    };
                    vars.insert(name, if on { ".True".into() } else { Value::Null });
                }
                "select" => {
                    let sorted = sorted_options(setting.options.as_deref().unwrap_or_default());
                    let index = match stored {
                        Some(JsonValue::Number(n)) => {
                            n.as_i64().ok_or_else(|| cast("System.Double", "System.Int64"))?
                        }
                        Some(JsonValue::Null) => return Err(null_reference()),
                        Some(JsonValue::String(_)) => return Err(cast("System.String", "System.Int64")),
                        Some(_) => return Err(cast("System.Boolean", "System.Int64")),
                        None => sorted
                            .iter()
                            .position(|(k, _)| Some(k) == setting.default.as_ref())
                            .map_or(-1, |p| p as i64),
                    };
                    let selected = usize::try_from(index).ok().and_then(|i| sorted.get(i)).ok_or_else(|| {
                        EngineError::Other("Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')".into())
                    })?;
                    vars.insert(name, Value::Text(selected.0.clone()));
                }
                "info" | "info_cookie" | "info_flaresolverr" | "info_useragent" | "info_category_8000"
                | "cardigannCaptcha" => {}
                other => return Err(EngineError::Other(format!("Type {other} is not supported."))),
            }
        }
        Ok(vars)
    }

    /// `ApplyGoTemplateText`, the base variables when none are given.
    pub fn apply(&self, text: &str, vars: Option<&Vars>, modifier: Option<Modifier>) -> R<String> {
        if text.trim().is_empty() || !text.contains("{{") {
            return Ok(text.to_string());
        }
        match vars {
            Some(v) => Ok(template::apply(text, v, modifier)?),
            None => Ok(template::apply(text, &self.base_vars()?, modifier)?),
        }
    }

    fn apply_opt(&self, text: Option<&str>, vars: Option<&Vars>) -> R<Option<String>> {
        text.map(|t| self.apply(t, vars, None)).transpose()
    }

    // --- filters

    /// `ApplyFilters`.
    pub fn apply_filters(
        &self,
        data: Option<String>,
        filters: Option<&[Filter]>,
        vars: Option<&Vars>,
    ) -> R<Option<String>> {
        let Some(filters) = filters else {
            return Ok(data);
        };
        let mut data = data;
        for filter in filters {
            let name = filter.name.as_deref().unwrap_or("");
            let text = |d: &Option<String>| -> R<String> { d.clone().ok_or_else(null_reference) };
            match name {
                "querystring" => {
                    let param = filter.args.text()?.unwrap_or("");
                    data = Some(parseutil::get_argument_from_query_string(&text(&data)?, param)?);
                }
                "timeparse" | "dateparse" => {
                    let layout = filter.args.text()?.unwrap_or("");
                    let current = text(&data)?;
                    match dates::parse_date_time_golang(&current, layout, self.now) {
                        Ok(d) => data = Some(dates::rfc1123z(&d)),
                        Err(e) if e.is_invalid_date() => tracing::debug!("{}: {}", self.def_id(), e.message),
                        Err(e) => return Err(EngineError::Other(e.message)),
                    }
                }
                "regexp" => {
                    let re = template::dotnet_regex(filter.args.text()?.unwrap_or(""))?;
                    let current = text(&data)?;
                    let got = re
                        .captures(&current)
                        .and_then(|c| c.numbered(1).map(str::to_string))
                        .unwrap_or_default();
                    data = Some(got);
                }
                "re_replace" => {
                    let pattern = filter.args.item(0)?.unwrap_or("");
                    let replacement = self.apply(filter.args.item(1)?.unwrap_or(""), vars, None)?;
                    let re = template::dotnet_regex(pattern)?;
                    data = Some(template::regex_replace(&re, &text(&data)?, &replacement));
                }
                "split" => {
                    let sep = filter.args.item(0)?.unwrap_or("");
                    let pos = filter.args.item(1)?.unwrap_or("");
                    let mut pos: i64 = pos.trim().parse().map_err(|_| {
                        EngineError::Other("The input string was not in a correct format.".into())
                    })?;
                    let sep = sep.chars().next().ok_or_else(|| {
                        EngineError::Other("Index was outside the bounds of the array.".into())
                    })?;
                    let current = text(&data)?;
                    let parts: Vec<&str> = current.split(sep).collect();
                    if pos < 0 {
                        pos += parts.len() as i64;
                    }
                    let part = usize::try_from(pos)
                        .ok()
                        .and_then(|p| parts.get(p))
                        .ok_or_else(|| {
                            EngineError::Other("Index was outside the bounds of the array.".into())
                        })?;
                    data = Some(part.to_string());
                }
                "replace" => {
                    let from = filter.args.item(0)?.unwrap_or("");
                    let to = self.apply(filter.args.item(1)?.unwrap_or(""), vars, None)?;
                    if from.is_empty() {
                        return Err(EngineError::Other(
                            "The value cannot be an empty string. (Parameter 'oldValue')".into(),
                        ));
                    }
                    data = Some(text(&data)?.replace(from, &to));
                }
                "trim" => {
                    let current = text(&data)?;
                    data = Some(match filter.args.text()?.and_then(|c| c.chars().next()) {
                        Some(c) => current.trim_matches(c).to_string(),
                        None => current.trim().to_string(),
                    });
                }
                "prepend" => {
                    let s = self.apply(filter.args.text()?.unwrap_or(""), vars, None)?;
                    data = Some(s + data.as_deref().unwrap_or(""));
                }
                "append" => {
                    let s = self.apply(filter.args.text()?.unwrap_or(""), vars, None)?;
                    data = Some(data.unwrap_or_default() + &s);
                }
                "tolower" => data = Some(text(&data)?.to_lowercase()),
                "toupper" => data = Some(text(&data)?.to_uppercase()),
                "base64decode" => {
                    use base64::Engine as _;
                    let current = text(&data)?;
                    let trimmed = current.trim_end_matches('=');
                    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
                        .decode(trimmed)
                        .map_err(|_| EngineError::Other("Malformed URL encoded Base64".into()))?;
                    data = Some(String::from_utf8_lossy(&bytes).into_owned());
                }
                "base64encode" => {
                    use base64::Engine as _;
                    data = Some(
                        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(text(&data)?.as_bytes()),
                    );
                }
                "urldecode" => {
                    let current = data.clone().unwrap_or_default();
                    data = Some(if current.is_empty() {
                        String::new()
                    } else {
                        http::url_decode(&current, self.encoding)
                    });
                }
                "urlencode" => {
                    let current = data.clone().unwrap_or_default();
                    data = Some(if current.is_empty() {
                        String::new()
                    } else {
                        http::url_encode(&current, self.encoding)
                    });
                }
                "htmldecode" => data = Some(html_decode(&text(&data)?)),
                "htmlencode" => data = Some(html_encode(&text(&data)?)),
                "timeago" | "reltime" => {
                    let d = dates::from_time_ago(&text(&data)?, self.now)?;
                    data = Some(dates::rfc1123z(&d));
                }
                "fuzzytime" => {
                    let d = dates::from_unknown(&text(&data)?, None, self.now)?;
                    data = Some(dates::rfc1123z(&d));
                }
                "validfilename" => {
                    data = Some(parseutil::make_valid_file_name(&text(&data)?, Some('_'), false))
                }
                "diacritics" => {
                    if filter.args.text()? == Some("replace") {
                        let decomposed: String = text(&data)?
                            .nfd()
                            .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
                            .collect();
                        data = Some(decomposed.nfc().collect());
                    } else {
                        return Err(EngineError::Other(
                            "unsupported diacritics filter argument".into(),
                        ));
                    }
                }
                "jsonjoinarray" => {
                    let path = filter.args.item(0)?.unwrap_or("");
                    let sep = filter.args.item(1)?.unwrap_or("");
                    let parsed = jsonpath::parse(&text(&data)?)?;
                    if !parsed.is_object() {
                        return Err(EngineError::Other(
                            "Error reading JObject from JsonReader. Current JsonReader item is not an object.".into(),
                        ));
                    }
                    let found = jsonpath::select_token(&parsed, path)?.ok_or_else(null_reference)?;
                    data = Some(jsonpath::join_array(found, sep));
                }
                "hexdump" => {
                    let current = text(&data)?;
                    let dump: String = current
                        .chars()
                        .map(|c| format!("{c}({:02X})", c as u32))
                        .collect();
                    tracing::debug!("CardigannIndexer ({}): strdump: {dump}", self.def_id());
                }
                "strdump" => {
                    let current = text(&data)?;
                    let tag = match filter.args.text()? {
                        Some(t) => format!("({t}):"),
                        None => ":".into(),
                    };
                    tracing::debug!(
                        "CardigannIndexer ({}): strdump{tag} {}",
                        self.def_id(),
                        current
                            .replace('\r', "\\r")
                            .replace('\n', "\\n")
                            .replace('\u{a0}', "\\xA0")
                    );
                }
                "validate" => {
                    const DELIMITERS: [char; 12] =
                        [',', ' ', '/', ')', '(', '.', ';', '[', ']', '"', '|', ':'];
                    let args = filter.args.text()?.ok_or_else(null_reference)?.to_lowercase();
                    let valid: Vec<&str> = args
                        .split(DELIMITERS)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect();
                    let current = text(&data)?.to_lowercase();
                    let have: Vec<&str> = current
                        .split(DELIMITERS)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect();
                    let mut out: Vec<&str> = Vec::new();
                    for v in valid {
                        if have.contains(&v) && !out.contains(&v) {
                            out.push(v);
                        }
                    }
                    data = Some(out.join(", "));
                }
                other => tracing::error!(
                    "CardigannIndexer ({}): Unsupported field filter: {other}",
                    self.def_id()
                ),
            }
        }
        Ok(data)
    }

    // --- selectors

    /// `QuerySelector`, with `:root` taken from the top of the document.
    fn query(&self, doc: &Document, element: NodeId, selector: &str) -> R<Option<NodeId>> {
        if let Some(rest) = selector.strip_prefix(":root") {
            let top = doc.document_element().unwrap_or(element);
            let sel = Css::parse(rest).map_err(EngineError::Other)?;
            return Ok(css::query_selector(doc, top, &sel));
        }
        let sel = Css::parse(selector).map_err(EngineError::Other)?;
        Ok(css::query_selector(doc, element, &sel))
    }

    fn matches(&self, doc: &Document, element: NodeId, selector: &str) -> R<bool> {
        let sel = Css::parse(selector).map_err(EngineError::Other)?;
        Ok(css::matches(doc, element, &sel))
    }

    /// `HandleSelector`.
    pub fn handle_selector(
        &self,
        sel: &Selector,
        doc: &mut Document,
        node: NodeId,
        vars: Option<&Vars>,
        required: bool,
    ) -> R<Option<String>> {
        if let Some(text) = &sel.text {
            let t = self.apply(text, vars, None)?;
            return self.apply_filters(Some(t), sel.filters.as_deref(), vars);
        }
        let mut selection = node;
        if let Some(selector) = &sel.selector {
            let s = self.apply(selector, vars, None)?;
            let found = if self.matches(doc, node, &s)? {
                Some(node)
            } else {
                self.query(doc, node, &s)?
            };
            match found {
                Some(f) => selection = f,
                None if required => {
                    return Err(EngineError::Other(format!(
                        "Selector \"{s}\" didn't match {}",
                        doc.to_html_pretty(node)
                    )))
                }
                None => return Ok(None),
            }
        }
        if let Some(remove) = &sel.remove {
            let r = Css::parse(remove).map_err(EngineError::Other)?;
            for i in css::query_selector_all(doc, selection, &r) {
                doc.remove(i);
            }
        }
        let value = if let Some(cases) = &sel.case {
            let mut value = None;
            for (key, v) in cases {
                if self.matches(doc, selection, key)? || self.query(doc, selection, key)?.is_some() {
                    value = Some(self.apply(v.as_deref().unwrap_or(""), vars, None)?);
                    break;
                }
            }
            match value {
                Some(v) => v,
                None if required => {
                    let keys: Vec<String> = cases
                        .iter()
                        .map(|(k, v)| format!("[{k}, {}]", v.as_deref().unwrap_or("")))
                        .collect();
                    return Err(EngineError::Other(format!(
                        "None of the case selectors \"{}\" matched {}",
                        keys.join(","),
                        doc.to_html_pretty(selection)
                    )));
                }
                None => return Ok(None),
            }
        } else if let Some(attribute) = &sel.attribute {
            match doc.attr(selection, attribute) {
                Some(v) => v.to_string(),
                None if required => {
                    return Err(EngineError::Other(format!(
                        "Attribute \"{attribute}\" is not set for element {}",
                        doc.to_html_pretty(selection)
                    )))
                }
                None => return Ok(None),
            }
        } else {
            doc.text_content(selection)
        };
        self.apply_filters(Some(value.trim().to_string()), sel.filters.as_deref(), vars)
    }

    /// `HandleJsonSelector`.
    pub fn handle_json_selector(
        &self,
        sel: &Selector,
        parent: &Json,
        vars: Option<&Vars>,
        required: bool,
    ) -> R<Option<String>> {
        if let Some(text) = &sel.text {
            let t = self.apply(text, vars, None)?;
            return self.apply_filters(Some(t), sel.filters.as_deref(), vars);
        }
        let mut value: Option<String> = None;
        if let Some(selector) = &sel.selector {
            let s = self.apply(selector.trim_start_matches('.'), vars, None)?;
            let selection = match self.json_field_selector(parent, &s)? {
                Some(path) => jsonpath::select_token(parent, &path)?,
                None => None,
            };
            let Some(selection) = selection else {
                if required {
                    return Err(EngineError::Other(format!(
                        "Selector \"{s}\" didn't match JSON content"
                    )));
                }
                return Ok(None);
            };
            value = if selection.is_array() {
                Some(jsonpath::join_array(selection, ","))
            } else {
                jsonpath::value_string(selection)?
            };
        }
        if let Some(cases) = &sel.case {
            let mut matched = false;
            for (key, v) in cases {
                if value.as_deref() == Some(key.as_str()) || key == "*" {
                    value = Some(self.apply(v.as_deref().unwrap_or(""), vars, None)?);
                    matched = true;
                    break;
                }
            }
            if !matched && value.is_none() {
                if required {
                    let keys: Vec<String> = cases
                        .iter()
                        .map(|(k, v)| format!("[{k}, {}]", v.as_deref().unwrap_or("")))
                        .collect();
                    return Err(EngineError::Other(format!(
                        "None of the case selectors \"{}\" matched JSON content",
                        keys.join(",")
                    )));
                }
                return Ok(None);
            }
        }
        self.apply_filters(value.map(|v| v.trim().to_string()), sel.filters.as_deref(), vars)
    }

    /// `JsonParseRowsSelector`.
    fn json_rows(&self, parsed: &Json, selector: &str) -> R<Option<Vec<Json>>> {
        let selector = self.apply(selector, None, None)?;
        let path = selector.split(':').next().unwrap_or("").to_string();
        let rows = match jsonpath::select_token(parsed, &path) {
            Ok(Some(r)) => r,
            _ => return Ok(None),
        };
        let Some(items) = rows.as_array() else {
            return Ok(None);
        };
        let rest = &selector[path.len()..];
        let mut out = Vec::new();
        for item in items {
            if !item.is_object() {
                return Ok(None);
            }
            if self.json_field_selector(item, rest)?.is_some() {
                out.push(item.clone());
            }
        }
        Ok(Some(out))
    }

    /// `JsonParseFieldSelector`: the path before the first `:`, and the
    /// `:has`, `:not` and `:contains` that follow it.
    fn json_field_selector(&self, parsed: &Json, selector: &str) -> R<Option<String>> {
        let path = selector.split(':').next().unwrap_or("").to_string();
        let object: &Json = if path.trim().is_empty() {
            parsed
        } else {
            match jsonpath::select_token(parsed, &path)? {
                Some(o) => o,
                None => return Ok(None),
            }
        };
        for (filter, key) in json_filters(selector) {
            match filter.as_str() {
                "has" | "not" => {
                    let present = if json_filters(&key).is_empty() {
                        jsonpath::select_token(object, &key)?.is_some()
                    } else {
                        self.json_field_selector(object, &key)?.is_some()
                    };
                    if present != (filter == "has") {
                        return Ok(None);
                    }
                }
                "contains" => {
                    if !jsonpath::to_string_indented(object).contains(&key) {
                        return Ok(None);
                    }
                }
                _ => tracing::error!(
                    "CardigannIndexer ({}): Unsupported selector: {selector}",
                    self.def_id()
                ),
            }
        }
        Ok(Some(path))
    }

    // --- the search requests

    /// `GetQueryVariableDefaults` and the variables of each search type.
    pub fn query_vars(&self, c: &Criteria) -> R<Vars> {
        let mut v = self.base_vars()?;
        let text = |s: &Option<String>| -> Value { s.clone().into() };
        let num = |n: Option<i32>| -> Value { n.map(|n| n.to_string()).into() };
        v.insert(".Query.Type".into(), Value::Text(c.search_type.clone()));
        v.insert(".Query.Q".into(), text(&c.search_term));
        v.insert(".Query.Categories".into(), Value::Ints(c.categories.clone()));
        v.insert(".Query.Limit".into(), num(c.limit));
        v.insert(".Query.Offset".into(), num(c.offset));
        for k in [
            "Extended",
            "APIKey",
            "Genre",
            "Movie",
            "Year",
            "IMDBID",
            "IMDBIDShort",
            "TMDBID",
            "Series",
            "Ep",
            "Season",
            "TVDBID",
            "TVRageID",
            "TVMazeID",
            "TraktID",
            "DoubanID",
            "Episode",
            "Album",
            "Artist",
            "Label",
            "Track",
            "Author",
            "Title",
            "Publisher",
        ] {
            v.insert(format!(".Query.{k}"), Value::Null);
        }
        let imdb_short = c.imdb_id.clone().filter(|s| !s.trim().is_empty());
        match c.kind {
            Kind::Movie => {
                v.insert(".Query.Year".into(), num(c.year));
                v.insert(".Query.Genre".into(), text(&c.genre));
                v.insert(".Query.IMDBID".into(), c.full_imdb_id().into());
                v.insert(".Query.IMDBIDShort".into(), imdb_short.into());
                v.insert(".Query.TMDBID".into(), num(c.tmdb_id));
                v.insert(".Query.TraktID".into(), num(c.trakt_id));
                v.insert(".Query.DoubanID".into(), num(c.douban_id));
            }
            Kind::Music => {
                v.insert(".Query.Album".into(), text(&c.album));
                v.insert(".Query.Artist".into(), text(&c.artist));
                v.insert(".Query.Label".into(), text(&c.label));
                v.insert(".Query.Genre".into(), text(&c.genre));
                v.insert(".Query.Year".into(), num(c.year));
                v.insert(".Query.Track".into(), text(&c.track));
            }
            Kind::Tv => {
                v.insert(".Query.Ep".into(), text(&c.episode));
                v.insert(".Query.Season".into(), num(c.season));
                v.insert(".Query.Genre".into(), text(&c.genre));
                v.insert(".Query.Year".into(), num(c.year));
                v.insert(".Query.IMDBID".into(), c.full_imdb_id().into());
                v.insert(".Query.IMDBIDShort".into(), imdb_short.into());
                v.insert(".Query.TVDBID".into(), num(c.tvdb_id));
                v.insert(".Query.TMDBID".into(), num(c.tmdb_id));
                v.insert(".Query.TVRageID".into(), num(c.rid));
                v.insert(".Query.TVMazeID".into(), num(c.tvmaze_id));
                v.insert(".Query.TraktID".into(), num(c.trakt_id));
                v.insert(".Query.DoubanID".into(), num(c.douban_id));
                v.insert(".Query.Episode".into(), Value::Text(episode_search_string(c)));
            }
            Kind::Book => {
                v.insert(".Query.Author".into(), text(&c.author));
                v.insert(".Query.Title".into(), text(&c.title));
                v.insert(".Query.Genre".into(), text(&c.genre));
                v.insert(".Query.Publisher".into(), text(&c.publisher));
                v.insert(".Query.Year".into(), num(c.year));
            }
            Kind::Basic => {}
        }
        Ok(v)
    }

    /// The first part of `GetRequest`: the categories asked for, as the
    /// site names them, and the keywords.
    pub fn prepare_search(&self, vars: &mut Vars) -> R<Vec<String>> {
        let query_cats = match vars.get(".Query.Categories") {
            Some(Value::Ints(c)) => c.clone(),
            _ => Vec::new(),
        };
        let mut mapped = self.categories.map_to_trackers(&query_cats);
        if mapped.is_empty() {
            mapped = self.default_categories.clone();
        }
        let mut tokens = Vec::new();
        for key in ["Q", "Series", "Movie", "Year"] {
            if let Some(t) = vars.get(&format!(".Query.{key}")).and_then(Value::as_text) {
                if !t.trim().is_empty() {
                    tokens.push(t.to_string());
                }
            }
        }
        if let Some(ep) = vars.get(".Query.Episode").and_then(Value::as_text) {
            if !ep.trim().is_empty() {
                tokens.push(ep.to_string());
            }
        }
        let keywords = tokens.join(" ");
        vars.insert(".Query.Keywords".into(), Value::Text(keywords.clone()));
        let filtered = self.apply_filters(
            Some(keywords),
            self.def.search.keywordsfilters.as_deref(),
            Some(vars),
        )?;
        vars.insert(".Keywords".into(), filtered.into());
        Ok(mapped)
    }

    /// The request of one search path, `None` when its categories rule it
    /// out or it repeats an earlier one.
    pub fn search_request(
        &self,
        path: &SearchPath,
        mapped: &[String],
        vars: &mut Vars,
        seen: &mut Vec<String>,
    ) -> R<Option<SearchRequest>> {
        let search = &self.def.search;
        vars.insert(".Categories".into(), Value::List(mapped.to_vec()));
        if let (Some(cats), false) = (&path.categories, mapped.is_empty()) {
            let cats: Vec<String> = cats.iter().map(|c| c.clone().unwrap_or_default()).collect();
            let mut intersect = mapped.iter().any(|m| cats.contains(m));
            if cats.first().map(String::as_str) == Some("!") {
                intersect = !intersect;
            }
            if !intersect {
                vars.insert(
                    ".Categories".into(),
                    Value::List(mapped.iter().filter(|m| !cats.contains(m)).cloned().collect()),
                );
                return Ok(None);
            }
            let mut both: Vec<String> = Vec::new();
            for m in mapped {
                if cats.contains(m) && !both.contains(m) {
                    both.push(m.clone());
                }
            }
            vars.insert(".Categories".into(), Value::List(both));
        }
        let applied = self.apply(
            path.path.as_deref().unwrap_or(""),
            Some(vars),
            Some(http::web_url_encode),
        )?;
        let mut url = self.resolve(&applied.replace('+', "%20"), None)?;
        let method = if path
            .method
            .as_deref()
            .is_some_and(|m| m.eq_ignore_ascii_case("post"))
        {
            Method::Post
        } else {
            Method::Get
        };
        let mut query: Vec<(String, String)> = Vec::new();
        let mut inputs: Vec<&Vec<(String, Option<String>)>> = Vec::new();
        if path.inheritinputs {
            if let Some(i) = &search.inputs {
                inputs.push(i);
            }
        }
        if let Some(i) = &path.inputs {
            inputs.push(i);
        }
        for list in inputs {
            for (key, value) in list {
                let value = value.as_deref().unwrap_or("");
                if key == "$raw" {
                    let raw = self.apply(value, Some(vars), Some(http::web_url_encode))?;
                    for part in raw.split('&') {
                        let (k, v) = part.split_once('=').unwrap_or((part, ""));
                        if !k.is_empty() {
                            query.push((k.to_string(), v.to_string()));
                        }
                    }
                } else {
                    let v = self.apply(value, Some(vars), None)?;
                    if !v.trim().is_empty() || search.allow_empty_inputs {
                        query.push((key.clone(), v));
                    }
                }
            }
        }
        if method == Method::Get && !query.is_empty() {
            url.push('?');
            url.push_str(&http::query_string(&query, self.encoding, "&"));
        }
        if method == Method::Get && seen.contains(&url) {
            tracing::trace!("Skip duplicated request: {url}");
            return Ok(None);
        }
        seen.push(url.clone());
        let mut request = Request::new(method, url);
        request.encoding = self.encoding;
        if method == Method::Post {
            request.set_form(&query);
        }
        if let Some(headers) = &search.headers {
            for (k, v) in self.custom_headers(Some(headers), Some(vars))? {
                request.set_header(&k, Some(&v));
            }
        }
        if path.followredirect {
            request.allow_auto_redirect = true;
        }
        Ok(Some(SearchRequest {
            request,
            path: path.clone(),
        }))
    }

    /// `ParseCustomHeaders`: the first value of each header.
    pub fn custom_headers(
        &self,
        headers: Option<&super::model::Headers>,
        vars: Option<&Vars>,
    ) -> R<Vec<(String, String)>> {
        let mut out: Vec<(String, String)> = Vec::new();
        for (name, values) in headers.into_iter().flatten() {
            if out.iter().any(|(n, _)| n == name) {
                return Err(EngineError::Other(format!(
                    "An item with the same key has already been added. Key: {name}"
                )));
            }
            let first = values
                .as_ref()
                .and_then(|v| v.first().cloned())
                .ok_or_else(|| EngineError::Other("Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')".into()))?;
            out.push((
                name.clone(),
                self.apply(first.as_deref().unwrap_or(""), vars, None)?,
            ));
        }
        Ok(out)
    }

    // --- login checks

    /// `CheckIfLoginIsNeeded`.
    pub fn login_needed(&self, response: &http::Response) -> bool {
        let Some(login) = &self.def.login else {
            return false;
        };
        if response.has_redirect() {
            let hint = self.redirect_domain_hint(&response.request.url, &response.redirect_url());
            if let Some(h) = hint {
                tracing::warn!("Got redirected to another domain. Try changing the indexer URL to {h}.");
            }
            return true;
        }
        if response.has_http_error() {
            return true;
        }
        if let Some(sel) = login.test.as_ref().and_then(|t| t.selector.as_deref()) {
            if response.content_type().is_none_or(|c| c.contains("text/html")) {
                let doc = Document::parse_html(&response.content());
                let found = Css::parse(sel)
                    .map(|s| !css::query_selector_all(&doc, doc.root(), &s).is_empty())
                    .unwrap_or(false);
                if !found {
                    return true;
                }
            }
        }
        false
    }

    fn redirect_domain_hint(&self, request: &str, redirect: &str) -> Option<String> {
        let host = |u: &str| {
            reqwest::Url::parse(u)
                .ok()
                .and_then(|u| u.host_str().map(str::to_string))
        };
        let site = host(&self.site_link())?;
        let (from, to) = (host(request)?, reqwest::Url::parse(redirect).ok()?);
        let to_host = to.host_str()?.to_string();
        (from.starts_with(&site) && !to_host.starts_with(&site))
            .then(|| format!("{}://{to_host}/", to.scheme()))
    }

    // --- the parser

    /// `CardigannParser.ParseResponse`; the cookies to forget when the
    /// site sent the search to its login page.
    pub fn parse(
        &self,
        response: &http::Response,
        request: &SearchRequest,
        vars: &mut Vars,
    ) -> Result<Vec<Release>, (EngineError, bool)> {
        if response.has_redirect() {
            let to = response.redirect_url();
            if !to.trim().is_empty() {
                tracing::warn!("Redirected to {to} from indexer request");
                if to.to_lowercase().contains("/login.php") {
                    return Err((
                        EngineError::Indexer("We are being redirected to the login page. Most likely your session expired or was killed. Recheck your cookie or credentials and try testing the indexer.".into()),
                        true,
                    ));
                }
                return Err((
                    EngineError::Indexer(format!("Redirected to {to} from indexer request")),
                    false,
                ));
            }
        }
        if response.status != 200 {
            return Err((
                EngineError::Indexer(format!(
                    "Unexpected response status {} code from indexer request",
                    crate::indexers::reason_phrase(response.status).replace(' ', "")
                )),
                false,
            ));
        }
        self.parse_content(response.content(), &response.request.url, request, vars)
            .map_err(|e| (e, false))
    }

    fn parse_content(
        &self,
        mut results: String,
        search_url: &str,
        request: &SearchRequest,
        vars: &mut Vars,
    ) -> R<Vec<Release>> {
        let search = &self.def.search;
        let rows_block = search.rows.clone().unwrap_or_default();
        let fields = search.fields.clone().unwrap_or_default();
        let mut releases = Vec::new();
        let kind = request.path.response.as_ref().and_then(|r| r.kind.clone());
        if kind.as_deref() == Some("json") {
            if let Some(no_results) = request
                .path
                .response
                .as_ref()
                .and_then(|r| r.no_results_message.as_deref())
            {
                if (!no_results.trim().is_empty() && results.contains(no_results))
                    || (no_results.trim().is_empty() && results.trim().is_empty())
                {
                    return Ok(releases);
                }
            }
            let parsed = jsonpath::parse(&results).map_err(|e| {
                tracing::error!("Unable to parse JSON response from indexer: {e}");
                EngineError::Indexer("Error Parsing Json Response".into())
            })?;
            if parsed.is_null() {
                return Err(EngineError::Indexer("Error Parsing Json Response".into()));
            }
            if let Some(count) = &rows_block.count {
                match self.handle_json_selector(count, &parsed, Some(vars), true) {
                    Ok(v) => {
                        if v.as_deref()
                            .and_then(|v| v.trim().parse::<i32>().ok())
                            .is_some_and(|n| n < 1)
                        {
                            return Ok(releases);
                        }
                    }
                    Err(e) => tracing::debug!("Failed to parse JSON rows count. {}", e.message()),
                }
            }
            let rows = match self.json_rows(&parsed, rows_block.selector.selector.as_deref().unwrap_or(""))? {
                Some(r) => r,
                None if rows_block.missing_attribute_equals_no_results => return Ok(releases),
                None => return Err(EngineError::Indexer("Error Parsing Rows Selector".into())),
            };
            for row in &rows {
                let mut selected: Option<&Json> = Some(row);
                if let Some(attr) = &rows_block.selector.attribute {
                    selected = jsonpath::select_token(row, attr)?;
                    if selected.is_none() && rows_block.missing_attribute_equals_no_results {
                        continue;
                    }
                }
                let items: Vec<Option<&Json>> = if rows_block.multiple {
                    match selected {
                        Some(s) => jsonpath::values_objects(s)?,
                        None => return Err(EngineError::Other(null_reference_text())),
                    }
                } else {
                    match selected {
                        Some(s) => vec![jsonpath::value_object(s)?],
                        None => vec![None],
                    }
                };
                for item in items {
                    let mut release = Release::new(Protocol::Torrent);
                    for (key, field) in &fields {
                        let (name, modifiers) = split_field(key);
                        let var_key = format!(".Result.{name}");
                        let optional = OPTIONAL_FIELDS.contains(&key.as_str())
                            || modifiers.contains(&"optional")
                            || field.optional;
                        let parent: Option<&Json> =
                            if field.selector.as_deref().is_some_and(|s| s.starts_with("..")) {
                                Some(row)
                            } else {
                                item
                            };
                        let outcome = (|| -> R<Option<String>> {
                            let parent = parent.ok_or_else(null_reference)?;
                            let mut value =
                                self.handle_json_selector(field, parent, Some(vars), !optional)?;
                            if optional && value.as_deref().is_none_or(|v| v.trim().is_empty()) {
                                let default = self.apply_opt(field.default.as_deref(), Some(vars))?;
                                match default.filter(|d| !d.trim().is_empty()) {
                                    None => return Ok(None),
                                    Some(d) => value = Some(d),
                                }
                            }
                            self.parse_field(value, name, &mut release, &modifiers, search_url)
                                .map(Some)
                        })();
                        match outcome {
                            Ok(v) => {
                                vars.insert(var_key, v.into());
                            }
                            Err(e) => {
                                if !vars.contains_key(&var_key) || optional {
                                    vars.insert(var_key, Value::Null);
                                }
                                if optional {
                                    continue;
                                }
                                return Err(EngineError::Other(format!(
                                    "Error while parsing field={key}, selector={}, value=<null>: {}",
                                    field.selector.as_deref().unwrap_or(""),
                                    e.message()
                                )));
                            }
                        }
                    }
                    self.row_filters(rows_block.selector.filters.as_deref(), || {
                        jsonpath::to_string_indented(row)
                    });
                    releases.push(release);
                }
            }
        } else {
            let xml = kind.as_deref() == Some("xml");
            let parse = |text: &str| -> R<Document> {
                if xml {
                    Document::parse_xml(text).map_err(EngineError::Other)
                } else {
                    Ok(Document::parse_html(text))
                }
            };
            let mut doc = parse(&results)?;
            if let Some(pre) = &search.preprocessingfilters {
                results = self
                    .apply_filters(Some(results), Some(pre), Some(vars))?
                    .unwrap_or_default();
                doc = parse(&results)?;
            }
            let rows_selector = self.apply(
                rows_block.selector.selector.as_deref().unwrap_or(""),
                Some(vars),
                None,
            )?;
            let sel = Css::parse(&rows_selector).map_err(EngineError::Other)?;
            let mut rows = css::query_selector_all(&doc, doc.root(), &sel);
            if rows_block.after > 0 {
                let after = rows_block.after as usize;
                let mut i = 0;
                while i < rows.len() {
                    for j in 0..after {
                        let merge = *rows.get(i + j + 1).ok_or_else(|| {
                            EngineError::Other("Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')".into())
                        })?;
                        let nodes: Vec<NodeId> = doc.children(merge).to_vec();
                        doc.append_children(rows[i], &nodes);
                    }
                    rows.drain(i + 1..i + 1 + after);
                    i += 1;
                }
            }
            for row in rows {
                if super::budget::expired() {
                    return Err(EngineError::Other(super::budget::EXPIRED.into()));
                }
                match self.parse_row(&mut doc, row, &fields, &rows_block, vars, search_url) {
                    Ok(Some(r)) => releases.push(r),
                    Ok(None) => {}
                    Err(e) => tracing::error!(
                        "CardigannIndexer ({}): Error while parsing row: {}",
                        self.def_id(),
                        e.message()
                    ),
                }
            }
        }
        for r in &mut releases {
            let torrent = r.torrent.get_or_insert_with(Default::default);
            if torrent.magnet_url.is_none()
                && torrent.info_hash.as_deref().is_some_and(|h| !h.trim().is_empty())
                && self.def.kind.as_deref() != Some("private")
            {
                let hash = torrent.info_hash.clone().unwrap_or_default();
                torrent.magnet_url =
                    magnet::build_public_magnet_link(&hash, r.title.as_deref().unwrap_or("")).ok();
            }
            if torrent.magnet_url.is_some()
                && torrent.info_hash.as_deref().is_none_or(|h| h.trim().is_empty())
            {
                torrent.info_hash = torrent
                    .magnet_url
                    .as_deref()
                    .and_then(magnet::get_info_hash_from_magnet);
            }
            if r.description
                .as_deref()
                .is_some_and(|d| !d.trim().is_empty() && d.starts_with("Internal"))
                && !r.flags.contains(&INTERNAL)
            {
                r.flags.push(INTERNAL);
            }
        }
        Ok(releases)
    }

    fn parse_row(
        &self,
        doc: &mut Document,
        row: NodeId,
        fields: &[(String, Selector)],
        rows_block: &super::model::Rows,
        vars: &mut Vars,
        search_url: &str,
    ) -> R<Option<Release>> {
        let mut release = Release::new(Protocol::Torrent);
        for (key, field) in fields {
            let (name, modifiers) = split_field(key);
            let var_key = format!(".Result.{name}");
            let optional =
                OPTIONAL_FIELDS.contains(&key.as_str()) || modifiers.contains(&"optional") || field.optional;
            let outcome = (|| -> R<Option<String>> {
                let mut value = self.handle_selector(field, doc, row, Some(vars), !optional)?;
                if optional && value.as_deref().is_none_or(|v| v.trim().is_empty()) {
                    let default = self.apply_opt(field.default.as_deref(), Some(vars))?;
                    match default.filter(|d| !d.trim().is_empty()) {
                        None => return Ok(None),
                        Some(d) => value = Some(d),
                    }
                }
                self.parse_field(value, name, &mut release, &modifiers, search_url)
                    .map(Some)
            })();
            match outcome {
                Ok(v) => {
                    vars.insert(var_key, v.into());
                }
                Err(e) => {
                    if !vars.contains_key(&var_key) || optional {
                        vars.insert(var_key, Value::Null);
                    }
                    if !optional {
                        tracing::trace!("Error while parsing field={key}: {}", e.message());
                    }
                }
            }
        }
        self.row_filters(rows_block.selector.filters.as_deref(), || doc.to_html_pretty(row));
        if release.publish_date.is_none() {
            if let Some(headers) = &rows_block.dateheaders {
                let mut prev = doc.previous_element_sibling(row);
                if prev.is_none() {
                    prev = doc
                        .parent_element(row)
                        .and_then(|p| doc.previous_element_sibling(p));
                }
                let mut value = None;
                while let Some(current) = prev {
                    if let Ok(v) = self.handle_selector(headers, doc, current, None, true) {
                        value = v;
                        break;
                    }
                    prev = doc.previous_element_sibling(current);
                    if prev.is_none() {
                        prev = doc
                            .parent_element(current)
                            .and_then(|p| doc.previous_element_sibling(p));
                    }
                }
                match value {
                    None if !headers.optional => {
                        return Err(EngineError::Other(format!(
                            "No date header row found for {}",
                            release.title.as_deref().unwrap_or("")
                        )))
                    }
                    Some(v) => {
                        release.publish_date = Some(
                            dates::from_unknown(&v, None, self.now)?
                                .to_fixed()
                                .with_timezone(&Utc),
                        )
                    }
                    None => {}
                }
            }
        }
        Ok(Some(release))
    }

    /// The rows' filters; the row's text, which only `strdump` prints, is
    /// made only for it.
    fn row_filters(&self, filters: Option<&[Filter]>, row: impl Fn() -> String) {
        for f in filters.into_iter().flatten() {
            match f.name.as_deref().unwrap_or("") {
                "andmatch" => {}
                "strdump" => tracing::debug!("CardigannIndexer ({}): row strdump: {}", self.def_id(), row()),
                other => tracing::error!(
                    "CardigannIndexer ({}): Unsupported rows filter: {other}",
                    self.def_id()
                ),
            }
        }
    }

    /// `ParseFields`: the value given to a release, and what the variable
    /// `.Result.<name>` holds after.
    fn parse_field(
        &self,
        value: Option<String>,
        name: &str,
        r: &mut Release,
        modifiers: &[&str],
        search_url: &str,
    ) -> R<String> {
        let v = value.clone().unwrap_or_default();
        let torrent = r.torrent.get_or_insert_with(Default::default);
        let coerce_int = |s: &str| parseutil::coerce_int(s).map_err(EngineError::Other);
        let coerce_long = |s: &str| parseutil::coerce_long(s).map_err(EngineError::Other);
        let coerce_double = |s: &str| parseutil::coerce_double(s).map_err(EngineError::Other);
        let id_of =
            |s: &str| -> R<i64> { Ok(parseutil::get_long_from_string(s)?.unwrap_or(0) as i32 as i64) };
        let out = match name {
            "download" => {
                if v.is_empty() {
                    r.download_url = None;
                    return Ok(String::new());
                }
                let link = if v.starts_with("magnet:") {
                    torrent.magnet_url = Some(v.clone());
                    v.clone()
                } else {
                    let u = self.resolve(&v, Some(search_url))?;
                    r.download_url = Some(u.clone());
                    u
                };
                r.guid = Some(link.clone());
                link
            }
            "magnet" => {
                let m = value.clone().ok_or_else(null_reference)?;
                torrent.magnet_url = Some(m.clone());
                m
            }
            "infohash" => {
                torrent.info_hash = value.clone();
                v
            }
            "details" => {
                let u = self.resolve(&v, Some(search_url))?;
                r.info_url = Some(u.clone());
                u
            }
            "comments" => {
                let u = self.resolve(&v, Some(search_url))?;
                if r.comment_url.is_none() {
                    r.comment_url = Some(u.clone());
                }
                u
            }
            "title" => {
                let t = if modifiers.contains(&"append") {
                    r.title.clone().unwrap_or_default() + &v
                } else {
                    v.clone()
                };
                r.title = Some(t.clone());
                t
            }
            "description" => {
                let t = if modifiers.contains(&"append") {
                    r.description.clone().unwrap_or_default() + &v
                } else {
                    v.clone()
                };
                r.description = Some(t.clone());
                t
            }
            "category" | "categorydesc" => {
                if modifiers.contains(&"noappend") {
                    tracing::warn!("The \"noappend\" modifier is deprecated. Please switch to \"default\". See the Definition Format in the Wiki for more information.");
                }
                let mut cats: Vec<IndexerCategory> = Vec::new();
                for part in v.split(',').map(str::trim).filter(|p| !p.is_empty()) {
                    let found = if name == "category" {
                        self.categories.map_tracker_to_newznab(part)
                    } else {
                        self.categories.map_tracker_desc_to_newznab(part)
                    };
                    for c in found {
                        if !cats.contains(&c) {
                            cats.push(c);
                        }
                    }
                }
                if !cats.is_empty() {
                    if r.categories.is_empty() || modifiers.contains(&"noappend") {
                        r.categories = cats;
                    } else {
                        for c in cats {
                            if !r.categories.contains(&c) {
                                r.categories.push(c);
                            }
                        }
                    }
                }
                if !v.trim().is_empty() && r.categories.is_empty() {
                    tracing::warn!("[{}] Invalid category for value: '{v}'", self.def_id());
                    v
                } else {
                    r.categories
                        .iter()
                        .map(|c| c.id.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                }
            }
            "size" => {
                let size = parseutil::get_bytes(&v)?;
                r.size = Some(size);
                size.to_string()
            }
            "leechers" => {
                let mut leechers = coerce_long(&v)?;
                if leechers >= 5_000_000 {
                    leechers = 0;
                }
                torrent.peers = Some(torrent.peers.unwrap_or(0).wrapping_add(leechers as i32));
                leechers.to_string()
            }
            "seeders" => {
                let mut seeders = coerce_int(&v)?;
                if seeders >= 5_000_000 {
                    seeders = 0;
                }
                torrent.seeders = Some(seeders);
                torrent.peers = Some(torrent.peers.unwrap_or(0).wrapping_add(seeders));
                seeders.to_string()
            }
            "date" => {
                let d = dates::from_unknown(&v, None, self.now)?;
                r.publish_date = Some(d.to_fixed().with_timezone(&Utc));
                dates::rfc1123z(&d)
            }
            "files" => {
                let n = coerce_int(&v)?;
                r.files = Some(n);
                n.to_string()
            }
            "grabs" => {
                let n = coerce_int(&v)?;
                r.grabs = Some(n);
                n.to_string()
            }
            "downloadvolumefactor" => {
                let n = coerce_double(&v)?;
                torrent.download_volume_factor = Some(n);
                jsonpath::format_double(n)
            }
            "uploadvolumefactor" => {
                let n = coerce_double(&v)?;
                torrent.upload_volume_factor = Some(n);
                jsonpath::format_double(n)
            }
            "minimumratio" => {
                let n = coerce_double(&v)?;
                torrent.minimum_ratio = Some(n);
                jsonpath::format_double(n)
            }
            "minimumseedtime" => {
                let n = coerce_long(&v)?;
                torrent.minimum_seed_time = Some(n);
                n.to_string()
            }
            "imdb" | "imdbid" => {
                r.imdb_id = id_of(&v)?;
                r.imdb_id.to_string()
            }
            "tmdbid" => {
                r.tmdb_id = id_of(&v)?;
                r.tmdb_id.to_string()
            }
            "rageid" => {
                r.tvrage_id = id_of(&v)?;
                r.tvrage_id.to_string()
            }
            "tvdbid" => {
                r.tvdb_id = id_of(&v)?;
                r.tvdb_id.to_string()
            }
            "tvmazeid" => {
                r.tvmaze_id = id_of(&v)?;
                r.tvmaze_id.to_string()
            }
            "traktid" => {
                r.trakt_id = id_of(&v)?;
                r.trakt_id.to_string()
            }
            "doubanid" => {
                r.douban_id = id_of(&v)?;
                r.douban_id.to_string()
            }
            "poster" => {
                if !v.trim().is_empty() {
                    r.poster_url = Some(self.resolve(&v, Some(search_url))?);
                }
                r.poster_url.clone().unwrap_or_default()
            }
            "genre" => {
                const DELIMITERS: [char; 12] = [',', ' ', '/', ')', '(', '.', ';', '[', ']', '"', '|', ':'];
                let mut genres = r.genres.clone();
                for g in v.split(DELIMITERS).map(str::trim).filter(|s| !s.is_empty()) {
                    if !genres.iter().any(|x| x == g) {
                        genres.push(g.to_string());
                    }
                }
                let mut out: Vec<String> = Vec::new();
                for g in genres.into_iter().map(|g| g.replace('_', " ")) {
                    out.push(g);
                }
                r.genres = out;
                r.genres.join(", ")
            }
            "year" => {
                let n = coerce_int(&v)?;
                r.year = n as i64;
                n.to_string()
            }
            "author" => {
                r.author = value.clone();
                v
            }
            "booktitle" => {
                r.book_title = value.clone();
                v
            }
            "publisher" => {
                r.publisher = value.clone();
                v
            }
            "artist" => {
                r.artist = value.clone();
                v
            }
            "album" => {
                r.album = value.clone();
                v
            }
            "label" => {
                r.label = value.clone();
                v
            }
            "track" => {
                r.track = value.clone();
                v
            }
            _ => v,
        };
        Ok(out)
    }

    // --- the download

    /// `MatchSelector`: an element of a page, its attribute or text, the
    /// filters applied; `None` when nothing matches.
    pub fn match_selector(&self, page: &str, field: &SelectorField, vars: &Vars) -> R<Option<String>> {
        let selector = self.apply(field.selector.as_deref().unwrap_or(""), Some(vars), None)?;
        let doc = Document::parse_html(page);
        let sel = Css::parse(&selector).map_err(EngineError::Other)?;
        let Some(element) = css::query_selector(&doc, doc.root(), &sel) else {
            tracing::debug!(
                "CardigannIndexer ({}): Selector {selector} could not match any elements.",
                self.def_id()
            );
            return Ok(None);
        };
        let value = match &field.attribute {
            Some(a) => match doc.attr(element, a) {
                Some(v) => v.to_string(),
                None => {
                    return Err(EngineError::Other(format!(
                        "Attribute \"{a}\" is not set for element {}",
                        doc.to_html_pretty(element)
                    )))
                }
            },
            None => doc.text_content(element),
        };
        self.apply_filters(Some(value), field.filters.as_deref(), Some(vars))
    }

    /// `AddTemplateVariablesFromUri`.
    pub fn add_uri_vars(&self, vars: &mut Vars, uri: &str, prefix: &str) {
        let Ok(u) = reqwest::Url::parse(uri) else {
            return;
        };
        let query = u.query().map(|q| format!("?{q}")).unwrap_or_default();
        let port = u.port_or_known_default().map_or(-1, i64::from);
        vars.insert(format!("{prefix}.AbsoluteUri"), Value::Text(u.to_string()));
        vars.insert(
            format!("{prefix}.AbsolutePath"),
            Value::Text(u.path().to_string()),
        );
        vars.insert(format!("{prefix}.Scheme"), Value::Text(u.scheme().to_string()));
        vars.insert(
            format!("{prefix}.Host"),
            Value::Text(u.host_str().unwrap_or("").to_string()),
        );
        vars.insert(format!("{prefix}.Port"), Value::Text(port.to_string()));
        vars.insert(
            format!("{prefix}.PathAndQuery"),
            Value::Text(format!("{}{query}", u.path())),
        );
        vars.insert(format!("{prefix}.Query"), Value::Text(query));
        for (k, v) in u.query_pairs() {
            let key = format!("{prefix}.Query.{k}");
            vars.entry(key).or_insert(Value::Text(v.into_owned()));
        }
    }

    /// `IndexerBase.FilterReleasesByQuery`, which `andmatch` asks for.
    pub fn filter_by_query(&self, releases: Vec<Release>, criteria: &Criteria) -> Vec<Release> {
        let and_match = self
            .def
            .search
            .rows
            .as_ref()
            .and_then(|r| r.selector.filters.as_ref())
            .is_some_and(|f| f.iter().any(|f| f.name.as_deref() == Some("andmatch")));
        if !and_match || criteria.is_rss() || criteria.is_id_search() {
            return releases;
        }
        const COMMON: [&str; 4] = ["and", "the", "an", "of"];
        let term = criteria.search_term.clone().unwrap_or_default();
        let splitter = fancy_regex::Regex::new(r"[^\w]+").expect("a valid pattern");
        let terms: Vec<String> = splitter
            .split(&term)
            .filter_map(Result::ok)
            .filter(|t| {
                !t.trim().is_empty()
                    && t.chars().count() > 1
                    && !COMMON.iter().any(|c| c.eq_ignore_ascii_case(t))
            })
            .map(str::to_lowercase)
            .collect();
        releases
            .into_iter()
            .filter(|r| {
                let hits = terms
                    .iter()
                    .filter(|t| {
                        r.title
                            .as_deref()
                            .is_some_and(|x| x.to_lowercase().contains(t.as_str()))
                            || r.description
                                .as_deref()
                                .is_some_and(|x| x.to_lowercase().contains(t.as_str()))
                    })
                    .count();
                if terms.len() > 1 {
                    hits > 1
                } else {
                    hits > 0
                }
            })
            .collect()
    }
}

/// `TvSearchCriteria.EpisodeSearchString`.
pub fn episode_search_string(c: &Criteria) -> String {
    let Some(season) = c.season.filter(|s| *s != 0) else {
        return String::new();
    };
    let episode = c.episode.clone().unwrap_or_default();
    if let Ok(d) = chrono::NaiveDate::parse_from_str(&format!("{season} {episode}"), "%Y %m/%d") {
        if format!("{season} {episode}").len() == 10 {
            return d.format("%Y.%m.%d").to_string();
        }
    }
    if episode.trim().is_empty() {
        return format!("S{season:02}");
    }
    match parseutil::coerce_int(&episode) {
        Ok(e) => format!("S{season:02}E{e:02}"),
        Err(_) => format!("S{season:02}E{episode}"),
    }
}

fn split_field(key: &str) -> (&str, Vec<&str>) {
    let mut parts = key.split('|');
    let name = parts.next().unwrap_or("");
    (name, parts.collect())
}

/// The `:filter(key)` parts of a JSON selector.
fn json_filters(selector: &str) -> Vec<(String, String)> {
    static RE: std::sync::LazyLock<fancy_regex::Regex> = std::sync::LazyLock::new(|| {
        fancy_regex::Regex::new(r"\:(?<filter>.+?)\((?<key>.+?)\)(?=:|\z)").expect("a valid pattern")
    });
    RE.captures_iter(selector)
        .filter_map(Result::ok)
        .map(|c| {
            (
                c.name("filter").map_or("", |m| m.as_str()).to_string(),
                c.name("key").map_or("", |m| m.as_str()).to_string(),
            )
        })
        .collect()
}

fn null_reference_text() -> String {
    "Object reference not set to an instance of an object.".into()
}

fn null_reference() -> EngineError {
    EngineError::Other(null_reference_text())
}

fn cast(from: &str, to: &str) -> EngineError {
    EngineError::Other(format!("Unable to cast object of type '{from}' to type '{to}'."))
}

/// `WebUtility.HtmlDecode`.
pub fn html_decode(text: &str) -> String {
    crate::indexers::rss::html_decode(text)
}

/// `WebUtility.HtmlEncode`.
pub fn html_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '&' => out.push_str("&amp;"),
            c if (c as u32) >= 160 && (c as u32) < 256 => out.push_str(&format!("&#{};", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_sort_as_dotnet_orders_them() {
        let keys = ["recent", "100", "200", "_", "d", "magnet:", "//itorrents."];
        let mut v: Vec<&str> = keys.to_vec();
        v.sort_by(|a, b| culture_cmp(a, b));
        assert_eq!(v, ["_", "//itorrents.", "100", "200", "d", "magnet:", "recent"]);
    }

    #[test]
    fn episode_strings() {
        let c = |s: Option<i32>, e: Option<&str>| Criteria {
            season: s,
            episode: e.map(str::to_string),
            ..Criteria::default()
        };
        assert_eq!(episode_search_string(&c(Some(1), Some("2"))), "S01E02");
        assert_eq!(episode_search_string(&c(Some(1), None)), "S01");
        assert_eq!(episode_search_string(&c(Some(2024), Some("05/06"))), "2024.05.06");
        assert_eq!(episode_search_string(&c(None, Some("2"))), "");
    }

    #[test]
    fn html_entities() {
        assert_eq!(html_decode("a &amp; b &#39;c&#39; &lt;d&gt;"), "a & b 'c' <d>");
        // As `WebUtility.HtmlDecode`: an entity without its `;` stays, the
        // HTML 4 names are known.
        assert_eq!(
            html_decode("Tom &amp Jerry &eacute;&Omega;&euro;&bogus;"),
            "Tom &amp Jerry éΩ€&bogus;"
        );
        assert_eq!(html_encode("a & <b> é"), "a &amp; &lt;b&gt; &#233;");
    }
}
