//! The sweep of milestone 5c: every definition of the pinned copy
//! (`upstream/prowlarr-definitions.pin`, put in place by `make ui`) is
//! loaded and checked against what the engine knows. It fails on a key,
//! a filter, a setting type, a login method, a selector, a JSON path or a
//! regular expression the engine cannot take, and on a search path whose
//! template does not render for the RSS search. A key the original ignores
//! too is not a failure, and is listed below.

use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::TimeZone;
use unarr_core::prowlarr::cardigann::engine::{Engine, Settings, FIELD_FILTERS, ROW_FILTERS};
use unarr_core::prowlarr::cardigann::jsonpath::JsonPath;
use unarr_core::prowlarr::cardigann::model::{Definition, Filter, Selector};
use unarr_core::prowlarr::cardigann::{css, template};
use unarr_core::prowlarr::search::Criteria;

/// Keys some definitions write that the original's classes have no
/// property for (YamlDotNet's `IgnoreUnmatchedProperties`): ignored there,
/// ignored here.
const IGNORED_BY_THE_ORIGINAL: &[&str] = &["caps.allowtvsearchimdb", "replaces", "testlinktorrent"];

/// Definitions the original cannot search either until their settings are
/// saved, with the error both give: a select whose default is none of its
/// options, a checkbox with no default.
const FAIL_IN_THE_ORIGINAL: &[(&str, &str)] = &[
    ("hdonly-api", "Object reference not set to an instance of an object."),
    ("korsar", "Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')"),
    ("rousi-pro", "Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')"),
];

const SETTING_TYPES: &[&str] = &[
    "text",
    "password",
    "checkbox",
    "select",
    "info",
    "info_cookie",
    "info_flaresolverr",
    "info_useragent",
    "info_category_8000",
    "cardigannCaptcha",
];

const LOGIN_METHODS: &[&str] = &["post", "form", "cookie", "get", "oneurl"];

fn definitions() -> Vec<(String, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/definitions/prowlarr");
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir)
        .expect("the pinned definitions (make ui)")
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let key = name.strip_suffix(".yml")?.to_string();
            Some((key, std::fs::read_to_string(e.path()).ok()?))
        })
        .collect();
    out.sort();
    out
}

fn templated(s: &str) -> bool {
    s.contains("{{")
}

struct Sweep {
    problems: BTreeMap<String, Vec<String>>,
}

impl Sweep {
    fn fail(&mut self, file: &str, what: String) {
        self.problems.entry(file.to_string()).or_default().push(what);
    }

    fn filters(&mut self, file: &str, filters: Option<&[Filter]>, known: &[&str]) {
        for f in filters.into_iter().flatten() {
            let name = f.name.as_deref().unwrap_or("");
            if !known.contains(&name) {
                self.fail(file, format!("filter '{name}'"));
            }
            let pattern = match name {
                "regexp" => f.args.text().ok().flatten(),
                "re_replace" => f.args.item(0).ok().flatten(),
                _ => None,
            };
            if let Some(p) = pattern.filter(|p| !templated(p)) {
                if let Err(e) = template::dotnet_regex(p) {
                    self.fail(file, format!("regex: {e}"));
                }
            }
        }
    }

    fn css(&mut self, file: &str, selector: Option<&str>) {
        let Some(s) = selector.filter(|s| !templated(s) && !s.trim().is_empty()) else {
            return;
        };
        let s = s.strip_prefix(":root").unwrap_or(s);
        if let Err(e) = css::Selector::parse(s) {
            self.fail(file, format!("selector: {e}"));
        }
    }

    fn json(&mut self, file: &str, selector: Option<&str>) {
        let Some(s) = selector.filter(|s| !templated(s)) else {
            return;
        };
        let path = s.trim_start_matches('.').split(':').next().unwrap_or("");
        if !path.trim().is_empty() {
            if let Err(e) = JsonPath::parse(path) {
                self.fail(file, format!("JSON path '{path}': {e}"));
            }
        }
    }

    fn selector(&mut self, file: &str, sel: &Selector, json: bool) {
        if json {
            self.json(file, sel.selector.as_deref());
        } else {
            self.css(file, sel.selector.as_deref());
            self.css(file, sel.remove.as_deref());
            for (k, _) in sel.case.iter().flatten() {
                if k != "*" {
                    self.css(file, Some(k));
                }
            }
        }
        self.filters(file, sel.filters.as_deref(), &FIELD_FILTERS);
    }
}

#[test]
fn every_pinned_definition_is_one_the_engine_runs() {
    let defs = definitions();
    assert!(
        defs.len() > 500,
        "the pinned copy is there ({} files)",
        defs.len()
    );
    let now = chrono::FixedOffset::east_opt(0)
        .unwrap()
        .with_ymd_and_hms(2026, 12, 2, 12, 0, 0)
        .unwrap();
    let mut sweep = Sweep {
        problems: BTreeMap::new(),
    };
    for (file, text) in &defs {
        let def = match Definition::parse(file, text) {
            Ok(d) => d,
            Err(e) => {
                sweep.fail(file, format!("does not load: {e}"));
                continue;
            }
        };
        for key in &def.ignored {
            if !IGNORED_BY_THE_ORIGINAL.contains(&key.as_str()) {
                sweep.fail(file, format!("key '{key}'"));
            }
        }
        for s in &def.settings {
            let kind = s.kind.as_deref().unwrap_or("");
            if !SETTING_TYPES.contains(&kind) {
                sweep.fail(file, format!("setting type '{kind}'"));
            }
        }
        if let Some(login) = &def.login {
            let method = login.method.as_deref().unwrap_or("form");
            if !LOGIN_METHODS.contains(&method) {
                sweep.fail(file, format!("login method '{method}'"));
            }
            if let Some(c) = &login.captcha {
                if c.kind.as_deref() != Some("image") {
                    sweep.fail(
                        file,
                        format!("captcha type '{}'", c.kind.as_deref().unwrap_or("")),
                    );
                }
            }
            sweep.css(file, login.form.as_deref());
            sweep.css(file, login.test.as_ref().and_then(|t| t.selector.as_deref()));
            for e in login.error.iter().flatten() {
                sweep.css(file, e.selector.as_deref());
            }
            for (_, s) in login
                .selectorinputs
                .iter()
                .flatten()
                .chain(login.getselectorinputs.iter().flatten())
            {
                sweep.selector(file, s, false);
            }
        }
        let search = &def.search;
        let paths = def.search_paths();
        let json = paths
            .iter()
            .any(|p| p.response.as_ref().and_then(|r| r.kind.as_deref()) == Some("json"));
        for p in &paths {
            if let Some(kind) = p.response.as_ref().and_then(|r| r.kind.as_deref()) {
                if !matches!(kind, "json" | "xml" | "html") {
                    sweep.fail(file, format!("response type '{kind}'"));
                }
            }
        }
        sweep.filters(file, search.keywordsfilters.as_deref(), &FIELD_FILTERS);
        sweep.filters(file, search.preprocessingfilters.as_deref(), &FIELD_FILTERS);
        if let Some(rows) = &search.rows {
            if json {
                sweep.json(file, rows.selector.selector.as_deref());
                sweep.json(file, rows.selector.attribute.as_deref());
                if let Some(c) = &rows.count {
                    sweep.json(file, c.selector.as_deref());
                }
            } else {
                sweep.css(file, rows.selector.selector.as_deref());
                if let Some(d) = &rows.dateheaders {
                    sweep.selector(file, d, false);
                }
            }
            sweep.filters(file, rows.selector.filters.as_deref(), &ROW_FILTERS);
        }
        for (_, field) in search.fields.iter().flatten() {
            sweep.selector(file, field, json);
        }
        if let Some(d) = &def.download {
            for s in d.selectors.iter().flatten() {
                sweep.css(file, s.selector.as_deref());
                sweep.filters(file, s.filters.as_deref(), &FIELD_FILTERS);
            }
        }
        // The RSS search, with the settings' defaults: every search path
        // renders.
        let engine = Engine::new(Arc::new(def.clone()), Settings::default(), now);
        let criteria = Criteria {
            search_type: "search".into(),
            ..Criteria::default()
        };
        let rendered = (|| -> Result<(), String> {
            let mut vars = engine
                .query_vars(&criteria)
                .map_err(|e| e.message().to_string())?;
            let mapped = engine
                .prepare_search(&mut vars)
                .map_err(|e| e.message().to_string())?;
            let mut seen = Vec::new();
            for p in &paths {
                engine
                    .search_request(p, &mapped, &mut vars, &mut seen)
                    .map_err(|e| e.message().to_string())?;
            }
            Ok(())
        })();
        let expected = FAIL_IN_THE_ORIGINAL
            .iter()
            .find(|(f, _)| f == file)
            .map(|(_, e)| *e);
        match (rendered, expected) {
            (Ok(()), None) => {}
            (Err(e), Some(want)) if e == want => {}
            (Err(e), _) => sweep.fail(file, format!("RSS search: {e}")),
            (Ok(()), Some(want)) => sweep.fail(
                file,
                format!("RSS search passes where the original fails with {want}"),
            ),
        }
    }
    let report: Vec<String> = sweep
        .problems
        .iter()
        .map(|(f, p)| format!("{f}: {}", p.join("; ")))
        .collect();
    assert!(
        report.is_empty(),
        "{} definitions the engine cannot run:\n{}",
        report.len(),
        report.join("\n")
    );
}
