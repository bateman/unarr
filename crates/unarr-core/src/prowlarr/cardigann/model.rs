//! A definition as the engine runs it (`CardigannDefinition.cs`), read
//! from the YAML as YamlDotNet fills the C# classes: camelCase property
//! names, unknown keys ignored, a scalar given to a text property read as
//! written, a repeated key taking the last value (but `search.fields`, a
//! `KeyValuePairList`, keeps every entry).
//!
//! The keys the original ignores are collected, so that the sweep over the
//! pinned copy can tell a key the engine does not know from one the
//! original does not know either.

use super::super::definitions::{boolean, load_yaml, mapping, string, string_map, strings, Node, Pairs, R};

/// A filter's arguments (`dynamic Args`): YamlDotNet gives a scalar as a
/// string, a sequence as a list, a mapping as a dictionary.
#[derive(Debug, Clone, PartialEq)]
pub enum Args {
    None,
    Text(String),
    List(Vec<Args>),
    Map(Vec<(String, Args)>),
}

impl Args {
    fn from_node(node: &Node) -> Args {
        match node {
            Node::Scalar(_, true) => Args::None,
            Node::Scalar(text, false) => Args::Text(text.clone()),
            Node::Seq(items) => Args::List(items.iter().map(Args::from_node).collect()),
            Node::Map(entries) => Args::Map(
                entries
                    .iter()
                    .map(|(k, v)| (k.clone(), Args::from_node(v)))
                    .collect(),
            ),
        }
    }

    /// `(string)filter.Args`: the text, `None` for null; a list or a
    /// dictionary cannot be cast.
    pub fn text(&self) -> Result<Option<&str>, String> {
        match self {
            Args::None => Ok(None),
            Args::Text(t) => Ok(Some(t)),
            _ => Err("Unable to cast object of type 'System.Collections.Generic.List`1[System.Object]' to type 'System.String'.".into()),
        }
    }

    /// `(string)filter.Args[i]`.
    pub fn item(&self, i: usize) -> Result<Option<&str>, String> {
        match self {
            Args::List(items) => match items.get(i) {
                Some(a) => a.text(),
                None => Err("Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')".into()),
            },
            Args::Text(_) => Err("Unable to cast object of type 'System.Char' to type 'System.String'.".into()),
            Args::None => Err("Cannot perform runtime binding on a null reference".into()),
            Args::Map(_) => Err("The given key was not present in the dictionary.".into()),
        }
    }
}

/// `FilterBlock`.
#[derive(Debug, Clone, PartialEq)]
pub struct Filter {
    pub name: Option<String>,
    pub args: Args,
}

/// `SelectorBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selector {
    pub selector: Option<String>,
    pub optional: bool,
    pub default: Option<String>,
    pub text: Option<String>,
    pub attribute: Option<String>,
    pub remove: Option<String>,
    pub filters: Option<Vec<Filter>>,
    pub case: Option<Pairs>,
}

/// `SettingsField`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Setting {
    pub name: Option<String>,
    pub kind: Option<String>,
    pub label: Option<String>,
    pub default: Option<String>,
    pub defaults: Option<Vec<Option<String>>>,
    pub options: Option<Pairs>,
}

/// `CategorymappingBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CategoryMapping {
    pub id: Option<String>,
    pub cat: Option<String>,
    pub desc: Option<String>,
    pub default: bool,
}

/// `CapabilitiesBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Caps {
    pub categories: Option<Pairs>,
    pub categorymappings: Option<Vec<CategoryMapping>>,
    pub modes: Option<Vec<(String, Option<Vec<Option<String>>>)>>,
    pub allowrawsearch: bool,
}

/// `CaptchaBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Captcha {
    pub kind: Option<String>,
    pub selector: Option<String>,
    pub input: Option<String>,
}

/// `ErrorBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ErrorBlock {
    pub path: Option<String>,
    pub selector: Option<String>,
    pub message: Option<Selector>,
}

/// `PageTestBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageTest {
    pub path: Option<String>,
    pub selector: Option<String>,
}

/// Headers: each name with its values; the engine reads the first.
pub type Headers = Vec<(String, Option<Vec<Option<String>>>)>;

/// `LoginBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Login {
    pub path: Option<String>,
    pub submitpath: Option<String>,
    pub cookies: Option<Vec<Option<String>>>,
    pub method: Option<String>,
    pub form: Option<String>,
    pub selectors: bool,
    pub inputs: Option<Pairs>,
    pub selectorinputs: Option<Vec<(String, Selector)>>,
    pub getselectorinputs: Option<Vec<(String, Selector)>>,
    pub error: Option<Vec<ErrorBlock>>,
    pub test: Option<PageTest>,
    pub captcha: Option<Captcha>,
    pub headers: Option<Headers>,
}

/// `RowsBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rows {
    pub selector: Selector,
    pub after: i32,
    pub dateheaders: Option<Selector>,
    pub count: Option<Selector>,
    pub multiple: bool,
    pub missing_attribute_equals_no_results: bool,
}

/// `ResponseBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Response {
    pub kind: Option<String>,
    pub no_results_message: Option<String>,
}

/// `RequestBlock` and `SearchPathBlock`.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchPath {
    pub path: Option<String>,
    pub method: Option<String>,
    pub inputs: Option<Pairs>,
    pub queryseparator: Option<String>,
    pub categories: Option<Vec<Option<String>>>,
    pub inheritinputs: bool,
    pub followredirect: bool,
    pub response: Option<Response>,
}

impl Default for SearchPath {
    fn default() -> SearchPath {
        SearchPath {
            path: None,
            method: None,
            inputs: None,
            queryseparator: Some("&".into()),
            categories: None,
            inheritinputs: true,
            followredirect: false,
            response: None,
        }
    }
}

/// `SearchBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Search {
    pub path: Option<String>,
    pub paths: Option<Vec<SearchPath>>,
    pub headers: Option<Headers>,
    pub keywordsfilters: Option<Vec<Filter>>,
    pub allow_empty_inputs: bool,
    pub inputs: Option<Pairs>,
    pub error: Option<Vec<ErrorBlock>>,
    pub preprocessingfilters: Option<Vec<Filter>>,
    pub rows: Option<Rows>,
    /// Every field, a repeated name included, in the file's order.
    pub fields: Option<Vec<(String, Selector)>>,
}

/// `SelectorField`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectorField {
    pub selector: Option<String>,
    pub attribute: Option<String>,
    pub usebeforeresponse: bool,
    pub filters: Option<Vec<Filter>>,
}

/// `BeforeBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Before {
    pub request: SearchPath,
    pub pathselector: Option<SelectorField>,
}

/// `InfohashBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Infohash {
    pub hash: Option<SelectorField>,
    pub title: Option<SelectorField>,
    pub usebeforeresponse: bool,
}

/// `DownloadBlock`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Download {
    pub selectors: Option<Vec<SelectorField>>,
    pub method: Option<String>,
    pub before: Option<Before>,
    pub infohash: Option<Infohash>,
    pub headers: Option<Headers>,
}

/// `CardigannDefinition`, cleaned as `CleanIndexerDefinition` cleans it.
#[derive(Debug, Clone, PartialEq)]
pub struct Definition {
    pub file: String,
    pub id: Option<String>,
    pub settings: Vec<Setting>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub kind: Option<String>,
    pub language: Option<String>,
    pub encoding: String,
    pub request_delay: Option<f64>,
    pub links: Vec<Option<String>>,
    pub legacylinks: Vec<Option<String>>,
    pub followredirect: bool,
    pub test_link_torrent: bool,
    pub certificates: Option<Vec<Option<String>>>,
    pub caps: Option<Caps>,
    pub login: Option<Login>,
    pub ratio: Option<Selector>,
    pub search: Search,
    pub download: Option<Download>,
    /// The keys the original would ignore, by their path in the file.
    pub ignored: Vec<String>,
}

impl Definition {
    /// Parse and clean a definition file.
    pub fn parse(file: &str, text: &str) -> Result<Definition, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let root = load_yaml(text)?;
        let mut reader = Reader::default();
        let mut def = reader.definition(&root)?;
        def.file = file.to_string();
        def.ignored = reader.ignored;
        Ok(def)
    }

    /// The search paths: `paths`, then `path` as one more
    /// (`CleanIndexerDefinition`).
    pub fn search_paths(&self) -> Vec<SearchPath> {
        let mut paths = self.search.paths.clone().unwrap_or_default();
        if let Some(path) = &self.search.path {
            paths.push(SearchPath {
                path: Some(path.clone()),
                ..SearchPath::default()
            });
        }
        paths
    }
}

#[derive(Default)]
struct Reader {
    ignored: Vec<String>,
    at: Vec<String>,
}

macro_rules! keys {
    ($self:ident, $node:expr, $what:expr, |$key:ident, $value:ident| { $($k:literal => $e:expr),* $(,)? }) => {{
        if let Some(entries) = mapping($node, $what)? {
            for ($key, $value) in entries {
                match $key.as_str() {
                    $($k => { $e; })*
                    _ => $self.ignore($key),
                }
            }
        }
    }};
}

impl Reader {
    fn ignore(&mut self, key: &str) {
        let mut path = self.at.join(".");
        if !path.is_empty() {
            path.push('.');
        }
        path.push_str(key);
        self.ignored.push(path);
    }

    fn within<T>(&mut self, what: &str, f: impl FnOnce(&mut Reader) -> R<T>) -> R<T> {
        self.at.push(what.to_string());
        let out = f(self);
        self.at.pop();
        out
    }

    fn definition(&mut self, root: &Node) -> R<Definition> {
        if mapping(root, "definition")?.is_none() {
            return Err("empty definition".into());
        }
        let mut def = Definition {
            file: String::new(),
            id: None,
            settings: Vec::new(),
            name: None,
            description: None,
            kind: None,
            language: None,
            encoding: String::new(),
            request_delay: None,
            links: Vec::new(),
            legacylinks: Vec::new(),
            followredirect: false,
            test_link_torrent: true,
            certificates: None,
            caps: None,
            login: None,
            ratio: None,
            search: Search::default(),
            download: None,
            ignored: Vec::new(),
        };
        let mut settings = None;
        let mut encoding = None;
        let mut links = None;
        let mut search = None;
        keys!(self, root, "definition", |key, value| {
            "id" => def.id = string(value, key)?,
            "settings" => settings = self.within(key, |r| r.settings(value))?,
            "name" => def.name = string(value, key)?,
            "description" => def.description = string(value, key)?,
            "type" => def.kind = string(value, key)?,
            "language" => def.language = string(value, key)?,
            "encoding" => encoding = string(value, key)?,
            "requestDelay" => def.request_delay = double(value, key)?,
            "links" => links = strings(value, key)?,
            "legacylinks" => def.legacylinks = strings(value, key)?.unwrap_or_default(),
            "followredirect" => def.followredirect = boolean(value, key)?,
            "testLinkTorrent" => def.test_link_torrent = boolean(value, key)?,
            "certificates" => def.certificates = strings(value, key)?,
            "caps" => def.caps = self.within(key, |r| r.caps(value))?,
            "login" => def.login = self.within(key, |r| r.login(value))?,
            "ratio" => def.ratio = self.within(key, |r| r.selector(value, key))?,
            "search" => search = self.within(key, |r| r.search(value))?,
            "download" => def.download = self.within(key, |r| r.download(value))?,
        });
        def.settings = settings.unwrap_or_else(default_settings);
        def.encoding = encoding.unwrap_or_else(|| "UTF-8".into());
        def.links = links.unwrap_or_default();
        if let Some(login) = def.login.as_mut() {
            login.method.get_or_insert_with(|| "form".into());
        }
        def.search =
            search.ok_or_else(|| "Object reference not set to an instance of an object.".to_string())?;
        Ok(def)
    }

    fn settings(&mut self, node: &Node) -> R<Option<Vec<Setting>>> {
        let Some(items) = seq(node, "settings")? else {
            return Ok(None);
        };
        let mut out = Vec::new();
        for item in items {
            let mut s = Setting::default();
            keys!(self, item, "settings", |key, value| {
                "name" => s.name = string(value, key)?,
                "type" => s.kind = string(value, key)?,
                "label" => s.label = string(value, key)?,
                "default" => s.default = string(value, key)?,
                "defaults" => s.defaults = strings(value, key)?,
                "options" => s.options = string_map(value, key)?,
            });
            out.push(s);
        }
        Ok(Some(out))
    }

    fn caps(&mut self, node: &Node) -> R<Option<Caps>> {
        if mapping(node, "caps")?.is_none() {
            return Ok(None);
        }
        let mut caps = Caps::default();
        keys!(self, node, "caps", |key, value| {
            "categories" => caps.categories = string_map(value, key)?,
            "categorymappings" => caps.categorymappings = self.within(key, |r| r.category_mappings(value))?,
            "modes" => caps.modes = match mapping(value, key)? {
                None => None,
                Some(modes) => Some(
                    modes
                        .into_iter()
                        .map(|(k, v)| Ok((k.clone(), strings(v, k)?)))
                        .collect::<R<Vec<_>>>()?,
                ),
            },
            "allowrawsearch" => caps.allowrawsearch = boolean(value, key)?,
        });
        Ok(Some(caps))
    }

    fn category_mappings(&mut self, node: &Node) -> R<Option<Vec<CategoryMapping>>> {
        let Some(items) = seq(node, "categorymappings")? else {
            return Ok(None);
        };
        let mut out = Vec::new();
        for item in items {
            let mut m = CategoryMapping::default();
            keys!(self, item, "categorymappings", |key, value| {
                "id" => m.id = string(value, key)?,
                "cat" => m.cat = string(value, key)?,
                "desc" => m.desc = string(value, key)?,
                "default" => m.default = boolean(value, key)?,
            });
            out.push(m);
        }
        Ok(Some(out))
    }

    fn login(&mut self, node: &Node) -> R<Option<Login>> {
        if mapping(node, "login")?.is_none() {
            return Ok(None);
        }
        let mut l = Login::default();
        keys!(self, node, "login", |key, value| {
            "path" => l.path = string(value, key)?,
            "submitpath" => l.submitpath = string(value, key)?,
            "cookies" => l.cookies = strings(value, key)?,
            "method" => l.method = string(value, key)?,
            "form" => l.form = string(value, key)?,
            "selectors" => l.selectors = boolean(value, key)?,
            "inputs" => l.inputs = string_map(value, key)?,
            "selectorinputs" => l.selectorinputs = self.within(key, |r| r.selector_map(value, key))?,
            "getselectorinputs" => l.getselectorinputs = self.within(key, |r| r.selector_map(value, key))?,
            "error" => l.error = self.within(key, |r| r.errors(value))?,
            "test" => l.test = self.within(key, |r| r.page_test(value))?,
            "captcha" => l.captcha = self.within(key, |r| r.captcha(value))?,
            "headers" => l.headers = headers(value, key)?,
        });
        Ok(Some(l))
    }

    fn captcha(&mut self, node: &Node) -> R<Option<Captcha>> {
        if mapping(node, "captcha")?.is_none() {
            return Ok(None);
        }
        let mut c = Captcha::default();
        keys!(self, node, "captcha", |key, value| {
            "type" => c.kind = string(value, key)?,
            "selector" => c.selector = string(value, key)?,
            "image" => return Err("Deprecated, please use login/captcha/selector instead of image".into()),
            "input" => c.input = string(value, key)?,
        });
        Ok(Some(c))
    }

    fn page_test(&mut self, node: &Node) -> R<Option<PageTest>> {
        if mapping(node, "test")?.is_none() {
            return Ok(None);
        }
        let mut t = PageTest::default();
        keys!(self, node, "test", |key, value| {
            "path" => t.path = string(value, key)?,
            "selector" => t.selector = string(value, key)?,
        });
        Ok(Some(t))
    }

    fn errors(&mut self, node: &Node) -> R<Option<Vec<ErrorBlock>>> {
        let Some(items) = seq(node, "error")? else {
            return Ok(None);
        };
        let mut out = Vec::new();
        for item in items {
            let mut e = ErrorBlock::default();
            keys!(self, item, "error", |key, value| {
                "path" => e.path = string(value, key)?,
                "selector" => e.selector = string(value, key)?,
                "message" => e.message = self.within(key, |r| r.selector(value, key))?,
            });
            out.push(e);
        }
        Ok(Some(out))
    }

    fn selector_map(&mut self, node: &Node, what: &str) -> R<Option<Vec<(String, Selector)>>> {
        let Some(entries) = mapping(node, what)? else {
            return Ok(None);
        };
        let mut out = Vec::new();
        for (k, v) in entries {
            let s = self.within(k, |r| r.selector(v, k))?.unwrap_or_default();
            out.push((k.clone(), s));
        }
        Ok(Some(out))
    }

    fn selector(&mut self, node: &Node, what: &str) -> R<Option<Selector>> {
        if mapping(node, what)?.is_none() {
            return Ok(None);
        }
        let mut s = Selector::default();
        self.selector_into(node, what, &mut s, |_, _, _| Ok(false))?;
        Ok(Some(s))
    }

    /// The keys of a `SelectorBlock`; `more` reads those of a subclass
    /// and says whether it took the key.
    fn selector_into(
        &mut self,
        node: &Node,
        what: &str,
        s: &mut Selector,
        mut more: impl FnMut(&mut Reader, &str, &Node) -> R<bool>,
    ) -> R<()> {
        if let Some(entries) = mapping(node, what)? {
            for (key, value) in entries {
                match key.as_str() {
                    "selector" => s.selector = string(value, key)?,
                    "optional" => s.optional = boolean(value, key)?,
                    "default" => s.default = string(value, key)?,
                    "text" => s.text = string(value, key)?,
                    "attribute" => s.attribute = string(value, key)?,
                    "remove" => s.remove = string(value, key)?,
                    "filters" => s.filters = filters(value, key)?,
                    "case" => s.case = string_map(value, key)?,
                    _ => {
                        if !more(self, key, value)? {
                            self.ignore(key);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn search(&mut self, node: &Node) -> R<Option<Search>> {
        if mapping(node, "search")?.is_none() {
            return Ok(None);
        }
        let mut s = Search::default();
        keys!(self, node, "search", |key, value| {
            "path" => s.path = string(value, key)?,
            "paths" => s.paths = self.within(key, |r| r.search_paths(value))?,
            "headers" => s.headers = headers(value, key)?,
            "keywordsfilters" => s.keywordsfilters = filters(value, key)?,
            "allowEmptyInputs" => s.allow_empty_inputs = boolean(value, key)?,
            "inputs" => s.inputs = string_map(value, key)?,
            "error" => s.error = self.within(key, |r| r.errors(value))?,
            "preprocessingfilters" => s.preprocessingfilters = filters(value, key)?,
            "rows" => s.rows = self.within(key, |r| r.rows(value))?,
            "fields" => s.fields = self.within(key, |r| r.fields(value))?,
        });
        Ok(Some(s))
    }

    fn fields(&mut self, node: &Node) -> R<Option<Vec<(String, Selector)>>> {
        match node {
            Node::Map(entries) => {
                let mut out = Vec::new();
                for (k, v) in entries {
                    let s = self.within(k, |r| r.selector(v, k))?.unwrap_or_default();
                    out.push((k.clone(), s));
                }
                Ok(Some(out))
            }
            n if n.is_null() => Ok(None),
            _ => Err("fields: expected a mapping".into()),
        }
    }

    fn rows(&mut self, node: &Node) -> R<Option<Rows>> {
        if mapping(node, "rows")?.is_none() {
            return Ok(None);
        }
        let mut rows = Rows::default();
        let mut selector = Selector::default();
        self.selector_into(node, "rows", &mut selector, |r, key, value| {
            match key {
                "after" => rows.after = int(value, key)?,
                "dateheaders" => rows.dateheaders = r.within(key, |r| r.selector(value, key))?,
                "count" => rows.count = r.within(key, |r| r.selector(value, key))?,
                "multiple" => rows.multiple = boolean(value, key)?,
                "missingAttributeEqualsNoResults" => {
                    rows.missing_attribute_equals_no_results = boolean(value, key)?
                }
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        rows.selector = selector;
        Ok(Some(rows))
    }

    fn search_paths(&mut self, node: &Node) -> R<Option<Vec<SearchPath>>> {
        let Some(items) = seq(node, "paths")? else {
            return Ok(None);
        };
        let mut out = Vec::new();
        for item in items {
            out.push(self.request(item, "paths", true)?);
        }
        Ok(Some(out))
    }

    /// A `RequestBlock`, with `SearchPathBlock`'s keys when `search`.
    fn request(&mut self, node: &Node, what: &str, search: bool) -> R<SearchPath> {
        let mut p = SearchPath::default();
        if let Some(entries) = mapping(node, what)? {
            for (key, value) in entries {
                match key.as_str() {
                    "path" => p.path = string(value, key)?,
                    "method" => p.method = string(value, key)?,
                    "inputs" => p.inputs = string_map(value, key)?,
                    "queryseparator" => p.queryseparator = string(value, key)?,
                    "categories" if search => p.categories = strings(value, key)?,
                    "inheritinputs" if search => p.inheritinputs = boolean(value, key)?,
                    "followredirect" if search => p.followredirect = boolean(value, key)?,
                    "response" if search => p.response = self.within(key, |r| r.response(value))?,
                    "pathselector" if !search => {}
                    _ => self.ignore(key),
                }
            }
        }
        Ok(p)
    }

    fn response(&mut self, node: &Node) -> R<Option<Response>> {
        if mapping(node, "response")?.is_none() {
            return Ok(None);
        }
        let mut r = Response::default();
        keys!(self, node, "response", |key, value| {
            "type" => r.kind = string(value, key)?,
            "noResultsMessage" => r.no_results_message = string(value, key)?,
        });
        Ok(Some(r))
    }

    fn download(&mut self, node: &Node) -> R<Option<Download>> {
        if mapping(node, "download")?.is_none() {
            return Ok(None);
        }
        let mut d = Download::default();
        keys!(self, node, "download", |key, value| {
            "selectors" => d.selectors = match seq(value, key)? {
                None => None,
                Some(items) => Some(
                    items
                        .iter()
                        .map(|i| self.within(key, |r| r.selector_field(i, key)))
                        .collect::<R<Vec<_>>>()?
                        .into_iter()
                        .map(Option::unwrap_or_default)
                        .collect(),
                ),
            },
            "method" => d.method = string(value, key)?,
            "before" => d.before = self.within(key, |r| r.before(value))?,
            "infohash" => d.infohash = self.within(key, |r| r.infohash(value))?,
            "headers" => d.headers = headers(value, key)?,
        });
        Ok(Some(d))
    }

    fn before(&mut self, node: &Node) -> R<Option<Before>> {
        if mapping(node, "before")?.is_none() {
            return Ok(None);
        }
        let request = self.request(node, "before", false)?;
        let mut pathselector = None;
        if let Some(entries) = mapping(node, "before")? {
            for (key, value) in entries {
                if key == "pathselector" {
                    pathselector = self.within(key, |r| r.selector_field(value, key))?;
                }
            }
        }
        Ok(Some(Before {
            request,
            pathselector,
        }))
    }

    fn infohash(&mut self, node: &Node) -> R<Option<Infohash>> {
        if mapping(node, "infohash")?.is_none() {
            return Ok(None);
        }
        let mut h = Infohash::default();
        keys!(self, node, "infohash", |key, value| {
            "hash" => h.hash = self.within(key, |r| r.selector_field(value, key))?,
            "title" => h.title = self.within(key, |r| r.selector_field(value, key))?,
            "usebeforeresponse" => h.usebeforeresponse = boolean(value, key)?,
        });
        Ok(Some(h))
    }

    fn selector_field(&mut self, node: &Node, what: &str) -> R<Option<SelectorField>> {
        if mapping(node, what)?.is_none() {
            return Ok(None);
        }
        let mut f = SelectorField::default();
        keys!(self, node, what, |key, value| {
            "selector" => f.selector = string(value, key)?,
            "attribute" => f.attribute = string(value, key)?,
            "usebeforeresponse" => f.usebeforeresponse = boolean(value, key)?,
            "filters" => f.filters = filters(value, key)?,
        });
        Ok(Some(f))
    }
}

fn default_settings() -> Vec<Setting> {
    vec![
        Setting {
            name: Some("username".into()),
            kind: Some("text".into()),
            label: Some("Username".into()),
            ..Setting::default()
        },
        Setting {
            name: Some("password".into()),
            kind: Some("password".into()),
            label: Some("Password".into()),
            ..Setting::default()
        },
    ]
}

fn seq<'a>(node: &'a Node, what: &str) -> R<Option<&'a [Node]>> {
    match node {
        Node::Seq(items) => Ok(Some(items)),
        n if n.is_null() => Ok(None),
        _ => Err(format!("{what}: expected a sequence")),
    }
}

fn filters(node: &Node, what: &str) -> R<Option<Vec<Filter>>> {
    let Some(items) = seq(node, what)? else {
        return Ok(None);
    };
    let mut out = Vec::new();
    for item in items {
        let mut f = Filter {
            name: None,
            args: Args::None,
        };
        if let Some(entries) = mapping(item, what)? {
            for (key, value) in entries {
                match key.as_str() {
                    "name" => f.name = string(value, key)?,
                    "args" => f.args = Args::from_node(value),
                    _ => {}
                }
            }
        }
        out.push(f);
    }
    Ok(Some(out))
}

fn headers(node: &Node, what: &str) -> R<Option<Headers>> {
    let Some(entries) = mapping(node, what)? else {
        return Ok(None);
    };
    entries
        .into_iter()
        .map(|(k, v)| Ok((k.clone(), strings(v, k)?)))
        .collect::<R<Vec<_>>>()
        .map(Some)
}

fn int(node: &Node, what: &str) -> R<i32> {
    match node {
        Node::Scalar(_, true) => Ok(0),
        Node::Scalar(text, false) => text
            .trim()
            .parse()
            .map_err(|_| format!("{what}: '{text}' is not an integer")),
        _ => Err(format!("{what}: expected a scalar")),
    }
}

fn double(node: &Node, what: &str) -> R<Option<f64>> {
    match node {
        Node::Scalar(_, true) => Ok(None),
        Node::Scalar(text, false) => text
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| format!("{what}: '{text}' is not a number")),
        _ => Err(format!("{what}: expected a scalar")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_sweep() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/definitions/prowlarr");
        let mut ignored = std::collections::BTreeMap::<String, Vec<String>>::new();
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(key) = name.strip_suffix(".yml") else {
                continue;
            };
            let text = std::fs::read_to_string(e.path()).unwrap();
            match Definition::parse(key, &text) {
                Ok(d) => {
                    for i in d.ignored {
                        ignored.entry(i).or_default().push(key.to_string())
                    }
                }
                Err(err) => println!("ERR {key}: {err}"),
            }
        }
        for (k, v) in ignored {
            println!("IGN {k}: {} {:?}", v.len(), &v[..v.len().min(4)]);
        }
    }
}
