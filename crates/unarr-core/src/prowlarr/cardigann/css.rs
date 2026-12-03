//! CSS selectors with AngleSharp's semantics.
//!
//! Cardigann definitions are run by Prowlarr through AngleSharp, so a
//! selector must parse (or fail) and match exactly as AngleSharp does it, quirks
//! included. The tokenizer and the parser state machine follow AngleSharp's
//! `CssTokenizer` and `CssSelectorConstructor`; the matching follows its
//! selector classes. Notable AngleSharp behaviour reproduced here:
//!
//! - Type selectors compare local names case-insensitively, in XML too.
//! - `[a!=v]` (extension) matches when the attribute is missing or differs.
//! - `[a^=v]`, `[a$=v]`, `[a*=v]`, `[a~=v]`, `[a|=v]` never match an empty `v`.
//!   Values of the attributes HTML lists as case-insensitive (`type`,
//!   `method`, `checked`...) compare case-insensitively unless ` s` is given.
//! - `:contains(x)` (extension) tests the element's `TextContent`,
//!   case-sensitively. Its argument is the last identifier or string inside
//!   the parentheses: `:contains(Only Upload)` looks for `Upload`, and a
//!   number such as `:contains(1080p)` is a syntax error.
//! - `:has(x)` without a leading combinator tests descendants, and the rest of
//!   `x` is matched against the whole document (`:has(table a)` accepts an `a`
//!   below the element whose `table` ancestor is above it). A leading `>`, `+`
//!   or `~` anchors it at the element. `:has`, `:is`, `:where` and `:matches`
//!   skip unknown pseudo-classes instead of failing.
//! - A leading combinator at the top level is ignored (`> a` is `a`), and a
//!   selector made only of whitespace matches every element.
//! - `n-1` is a single identifier for AngleSharp, so `:nth-child(n-1)` is a
//!   syntax error, while `-n+3`, `2n+1`, `2n + 1`, `odd` and `even` work.
//! - `:scope` is the element the query runs on (the document element when the
//!   query runs on the document).
//!
//! The namespace (`ns|e`) and column (`||`) combinators and pseudo-elements,
//! valid for AngleSharp, are reported as unsupported errors; form and
//! interaction states other than `:checked`, `:disabled`, `:enabled` and a few
//! simple ones never match.

use std::fmt;

use super::dom::{Document, NodeId};

const EOF: char = '\u{FFFF}';
const MAX_NESTING: u8 = 75;

/// Attributes whose values HTML compares case-insensitively.
const INSENSITIVE_ATTRIBUTES: &[&str] = &[
    "accept",
    "accept-charset",
    "align",
    "alink",
    "axis",
    "bgcolor",
    "charset",
    "checked",
    "clear",
    "codetype",
    "color",
    "compact",
    "declare",
    "defer",
    "dir",
    "direction",
    "disabled",
    "enctype",
    "face",
    "frame",
    "hreflang",
    "http-equiv",
    "lang",
    "language",
    "link",
    "media",
    "method",
    "multiple",
    "nohref",
    "noresize",
    "noshade",
    "nowrap",
    "readonly",
    "rel",
    "rev",
    "rules",
    "scope",
    "scrolling",
    "selected",
    "shape",
    "target",
    "text",
    "type",
    "valign",
    "valuetype",
    "vlink",
];

// ---------------------------------------------------------------------------
// Tokenizer (AngleSharp `CssTokenizer`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tk {
    Whitespace,
    Hash,
    Class,
    Ident,
    Function,
    Str,
    Number,
    Dimension,
    Delim,
    Match,
    Comma,
    Colon,
    SquareOpen,
    SquareClose,
    RoundClose,
    Column,
    Descendant,
    Deep,
    Invalid,
    Eof,
}

#[derive(Debug, Clone)]
struct Token {
    kind: Tk,
    data: String,
}

impl Token {
    fn new(kind: Tk, data: impl Into<String>) -> Self {
        Token {
            kind,
            data: data.into(),
        }
    }

    fn delim(c: char) -> Self {
        Token::new(Tk::Delim, c.to_string())
    }
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

fn is_line_break(c: char) -> bool {
    c == '\n' || c == '\r'
}

fn is_non_ascii(c: char) -> bool {
    c != EOF && c as u32 >= 0x80
}

fn is_name_start(c: char) -> bool {
    is_non_ascii(c) || c.is_ascii_alphabetic() || c == '_'
}

fn is_name(c: char) -> bool {
    is_name_start(c) || c == '-' || c.is_ascii_digit()
}

struct Tokenizer {
    s: Vec<char>,
    pos: usize,
}

impl Tokenizer {
    fn new(text: &str) -> Self {
        Tokenizer {
            s: text.chars().collect(),
            pos: 0,
        }
    }

    fn cur(&self) -> char {
        self.s.get(self.pos).copied().unwrap_or(EOF)
    }

    fn next(&mut self) -> char {
        if self.pos < self.s.len() {
            self.pos += 1;
        }
        self.cur()
    }

    fn back(&mut self) -> char {
        if self.pos > 0 {
            self.pos -= 1;
        }
        self.cur()
    }

    fn peek(&self) -> char {
        self.s.get(self.pos + 1).copied().unwrap_or(EOF)
    }

    fn get(&mut self) -> Token {
        let c = self.cur();
        self.data(c)
    }

    fn data(&mut self, c: char) -> Token {
        match c {
            c if is_space(c) => {
                while is_space(self.cur()) {
                    self.next();
                }
                Token::new(Tk::Whitespace, " ")
            }
            '#' => self.hash_start(),
            '.' => {
                let c = self.next();
                if c.is_ascii_digit() {
                    let c = self.back();
                    return self.number_start(c);
                }
                let t = self.data(c);
                if t.kind == Tk::Ident {
                    Token::new(Tk::Class, t.data)
                } else {
                    Token::new(Tk::Invalid, "")
                }
            }
            '*' => self.match_or_delim('*', "*="),
            ',' => {
                self.next();
                Token::new(Tk::Comma, ",")
            }
            '>' => {
                if self.next() == '>' {
                    if self.next() == '>' {
                        self.next();
                        return Token::new(Tk::Deep, ">>>");
                    }
                    return Token::new(Tk::Descendant, ">>");
                }
                Token::delim('>')
            }
            '-' => {
                let c1 = self.next();
                if c1 != EOF {
                    let c2 = self.next();
                    self.back();
                    self.back();
                    if c1.is_ascii_digit() || (c1 == '.' && c2.is_ascii_digit()) {
                        return self.number_start('-');
                    } else if is_name_start(c1) || (c1 == '\\' && !is_line_break(c2) && c2 != EOF) {
                        return self.ident_start('-');
                    } else if c1 == '-' && c2 == '>' {
                        self.next();
                        self.next();
                        return Token::new(Tk::Invalid, "");
                    }
                    self.next();
                }
                Token::delim('-')
            }
            '+' => {
                let c1 = self.next();
                if c1 != EOF {
                    let c2 = self.next();
                    self.back();
                    if c1.is_ascii_digit() || (c1 == '.' && c2.is_ascii_digit()) {
                        self.back();
                        return self.number_start('+');
                    }
                }
                Token::delim('+')
            }
            ':' => {
                self.next();
                Token::new(Tk::Colon, ":")
            }
            '0'..='9' => self.number_start(c),
            '"' | '\'' => self.string(c),
            'U' | 'u' => {
                if self.next() == '+' {
                    let c = self.next();
                    if c.is_ascii_hexdigit() || c == '?' {
                        // Unicode ranges have no place in a selector.
                        return Token::new(Tk::Invalid, "");
                    }
                    self.back();
                }
                let c = self.back();
                self.ident_start(c)
            }
            '[' => {
                self.next();
                Token::new(Tk::SquareOpen, "[")
            }
            ']' => {
                self.next();
                Token::new(Tk::SquareClose, "]")
            }
            ')' => {
                self.next();
                Token::new(Tk::RoundClose, ")")
            }
            '/' => {
                if self.next() == '*' {
                    let c = self.skip_comment();
                    return self.data(c);
                }
                Token::delim('/')
            }
            '\\' => {
                let c = self.next();
                if is_line_break(c) || c == EOF {
                    return Token::delim('\\');
                }
                let c = self.back();
                self.ident_start(c)
            }
            '^' => self.match_or_delim('^', "^="),
            '$' => self.match_or_delim('$', "$="),
            '~' => self.match_or_delim('~', "~="),
            '!' => self.match_or_delim('!', "!="),
            '|' => match self.next() {
                '=' => {
                    self.next();
                    Token::new(Tk::Match, "|=")
                }
                '|' => {
                    self.next();
                    Token::new(Tk::Column, "||")
                }
                _ => Token::delim('|'),
            },
            EOF => Token::new(Tk::Eof, ""),
            // At-keywords, brackets and semicolons make any selector invalid.
            '@' | '(' | '{' | '}' | ';' => {
                self.next();
                Token::new(Tk::Invalid, "")
            }
            c if is_name_start(c) => self.ident_start(c),
            c => {
                self.next();
                Token::delim(c)
            }
        }
    }

    fn match_or_delim(&mut self, c: char, op: &str) -> Token {
        if self.next() == '=' {
            self.next();
            Token::new(Tk::Match, op)
        } else {
            Token::delim(c)
        }
    }

    fn skip_comment(&mut self) -> char {
        let mut c = self.next();
        while c != EOF {
            if c == '*' {
                c = self.next();
                if c == '/' {
                    return self.next();
                }
            } else {
                c = self.next();
            }
        }
        c
    }

    fn is_valid_escape(&self) -> bool {
        self.cur() == '\\' && {
            let c = self.peek();
            c != EOF && !is_line_break(c)
        }
    }

    fn consume_escape(&mut self) -> String {
        let mut c = self.next();
        if c.is_ascii_hexdigit() {
            let mut code: u32 = 0;
            let mut len = 0;
            while c.is_ascii_hexdigit() && len < 6 {
                code = code * 16 + c.to_digit(16).unwrap_or(0);
                len += 1;
                c = self.next();
            }
            if !is_space(c) {
                self.back();
            }
            return match char::from_u32(code) {
                Some(ch) if code != 0 => ch.to_string(),
                _ => '\u{FFFD}'.to_string(),
            };
        }
        c.to_string()
    }

    fn string(&mut self, quote: char) -> Token {
        let mut buf = String::new();
        loop {
            let c = self.next();
            match c {
                c if c == quote || c == EOF => {
                    self.next();
                    return Token::new(Tk::Str, buf);
                }
                '\x0c' | '\n' => return Token::new(Tk::Str, buf),
                '\\' => {
                    let c = self.next();
                    if is_line_break(c) {
                        buf.push('\n');
                    } else if c != EOF {
                        self.back();
                        buf.push_str(&self.consume_escape());
                    } else {
                        return Token::new(Tk::Str, buf);
                    }
                }
                c => buf.push(c),
            }
        }
    }

    fn hash_start(&mut self) -> Token {
        let c = self.next();
        let mut buf = String::new();
        if is_name_start(c) || c == '-' {
            buf.push(c);
        } else if self.is_valid_escape() {
            buf.push_str(&self.consume_escape());
        } else {
            return Token::delim('#');
        }
        loop {
            let c = self.next();
            if is_name(c) {
                buf.push(c);
            } else if self.is_valid_escape() {
                buf.push_str(&self.consume_escape());
            } else {
                return Token::new(Tk::Hash, buf);
            }
        }
    }

    fn ident_start(&mut self, c: char) -> Token {
        let mut buf = String::new();
        if c == '-' {
            let c = self.next();
            if is_name_start(c) || self.is_valid_escape() {
                buf.push('-');
                return self.ident_rest(c, buf);
            }
            Token::delim('-')
        } else if is_name_start(c) {
            buf.push(c);
            let c = self.next();
            self.ident_rest(c, buf)
        } else if c == '\\' && self.is_valid_escape() {
            buf.push_str(&self.consume_escape());
            let c = self.next();
            self.ident_rest(c, buf)
        } else {
            self.data(c)
        }
    }

    fn ident_rest(&mut self, mut c: char, mut buf: String) -> Token {
        loop {
            if is_name(c) {
                buf.push(c);
            } else if self.is_valid_escape() {
                buf.push_str(&self.consume_escape());
            } else if c == '(' {
                if buf.eq_ignore_ascii_case("url") {
                    // url() tokens are never valid in a selector.
                    return Token::new(Tk::Invalid, "");
                }
                self.next();
                return Token::new(Tk::Function, buf);
            } else {
                return Token::new(Tk::Ident, buf);
            }
            c = self.next();
        }
    }

    fn number_start(&mut self, c: char) -> Token {
        let mut buf = String::new();
        match c {
            '+' | '-' => {
                buf.push(c);
                let c = self.next();
                if c == '.' {
                    buf.push(c);
                    buf.push(self.next());
                    return self.number_fraction(buf);
                }
                buf.push(c);
                self.number_rest(buf)
            }
            '.' => {
                buf.push(c);
                buf.push(self.next());
                self.number_fraction(buf)
            }
            _ => {
                buf.push(c);
                self.number_rest(buf)
            }
        }
    }

    fn number_rest(&mut self, mut buf: String) -> Token {
        let mut c = self.next();
        loop {
            if c.is_ascii_digit() {
                buf.push(c);
            } else if is_name_start(c) {
                buf.push(c);
                return self.dimension(buf);
            } else if self.is_valid_escape() {
                buf.push_str(&self.consume_escape());
                return self.dimension(buf);
            } else {
                break;
            }
            c = self.next();
        }
        match c {
            '.' => {
                let c = self.next();
                if c.is_ascii_digit() {
                    buf.push('.');
                    buf.push(c);
                    return self.number_fraction(buf);
                }
                Token::new(Tk::Number, buf)
            }
            '%' => {
                self.next();
                buf.push('%');
                Token::new(Tk::Dimension, buf)
            }
            'e' | 'E' => self.number_exponential(c, buf),
            '-' => self.number_dash(buf),
            _ => Token::new(Tk::Number, buf),
        }
    }

    fn number_fraction(&mut self, mut buf: String) -> Token {
        let mut c = self.next();
        loop {
            if c.is_ascii_digit() {
                buf.push(c);
            } else if is_name_start(c) {
                buf.push(c);
                return self.dimension(buf);
            } else if self.is_valid_escape() {
                buf.push_str(&self.consume_escape());
                return self.dimension(buf);
            } else {
                break;
            }
            c = self.next();
        }
        match c {
            'e' | 'E' => self.number_exponential(c, buf),
            '%' => {
                self.next();
                buf.push('%');
                Token::new(Tk::Dimension, buf)
            }
            '-' => self.number_dash(buf),
            _ => Token::new(Tk::Number, buf),
        }
    }

    fn dimension(&mut self, mut buf: String) -> Token {
        loop {
            let c = self.next();
            if c.is_ascii_alphabetic() {
                buf.push(c);
            } else if self.is_valid_escape() {
                buf.push_str(&self.consume_escape());
            } else {
                return Token::new(Tk::Dimension, buf);
            }
        }
    }

    fn sci_notation(&mut self, mut buf: String) -> Token {
        loop {
            let c = self.next();
            if c.is_ascii_digit() {
                buf.push(c);
            } else {
                return Token::new(Tk::Number, buf);
            }
        }
    }

    fn number_exponential(&mut self, letter: char, mut buf: String) -> Token {
        let c = self.next();
        if c.is_ascii_digit() {
            buf.push(letter);
            buf.push(c);
            return self.sci_notation(buf);
        } else if c == '+' || c == '-' {
            let c2 = self.next();
            if c2.is_ascii_digit() {
                buf.push(letter);
                buf.push(c);
                buf.push(c2);
                return self.sci_notation(buf);
            }
            self.back();
        }
        buf.push(letter);
        self.back();
        self.dimension(buf)
    }

    fn number_dash(&mut self, mut buf: String) -> Token {
        let c = self.next();
        if is_name_start(c) {
            buf.push('-');
            buf.push(c);
            self.dimension(buf)
        } else if self.is_valid_escape() {
            buf.push('-');
            buf.push_str(&self.consume_escape());
            self.dimension(buf)
        } else {
            self.back();
            Token::new(Tk::Number, buf)
        }
    }
}

// ---------------------------------------------------------------------------
// Selector tree
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Comb {
    Descendant,
    Child,
    Adjacent,
    Sibling,
    Column,
    Namespace,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AttrOp {
    Exists,
    Equals,
    NotEquals,
    InList,
    Hyphen,
    Begins,
    Ends,
    Contains,
}

#[derive(Debug, Clone)]
struct AttrSel {
    /// The name looked up, `prefix:name` when a namespace prefix was given.
    name: String,
    op: AttrOp,
    value: String,
    insensitive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NthKind {
    Child,
    LastChild,
    OfType,
    LastOfType,
    Column,
}

#[derive(Debug, Clone)]
struct Nth {
    kind: NthKind,
    step: i32,
    offset: i32,
    of: Option<Sel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reach {
    Descendants,
    FollowingSiblings,
    ParentSubtree,
}

#[derive(Debug, Clone)]
struct Has {
    sel: Sel,
    reach: Reach,
    /// How many levels below the start a match can lie (`None`: any).
    max_depth: Option<usize>,
    next_sibling_only: bool,
}

#[derive(Debug, Clone)]
enum Pseudo {
    Root,
    Scope,
    FirstChild,
    LastChild,
    OnlyChild,
    FirstOfType,
    LastOfType,
    OnlyOfType,
    Empty,
    Enabled,
    Disabled,
    Checked,
    Unchecked,
    Link,
    Defined,
    Required,
    Optional,
    ReadWrite,
    ReadOnly,
    PlaceholderShown,
    /// Interaction states and the like, which never hold in a parsed page.
    Never,
    Nth(Box<Nth>),
    Not(Box<Sel>),
    Is(Box<Sel>),
    Has(Box<Has>),
    Contains(String),
    Lang(String),
    Dir(String),
}

#[derive(Debug, Clone)]
enum Sel {
    All,
    Type(String),
    Id(String),
    Class(String),
    Attr(Box<AttrSel>),
    Pseudo(Pseudo),
    Compound(Vec<Sel>),
    /// Parts from left to right, each with the combinator that links it to
    /// the next part (`Comb::None` on the last).
    Complex(Vec<(Sel, Comb)>),
    List(Vec<Sel>),
}

impl Sel {
    fn contains_scope(&self) -> bool {
        match self {
            Sel::Pseudo(Pseudo::Scope) => true,
            Sel::Pseudo(Pseudo::Not(s) | Pseudo::Is(s)) => s.contains_scope(),
            Sel::Pseudo(Pseudo::Has(h)) => h.sel.contains_scope(),
            Sel::Pseudo(Pseudo::Nth(n)) => n.of.as_ref().is_some_and(Sel::contains_scope),
            Sel::Compound(v) | Sel::List(v) => v.iter().any(Sel::contains_scope),
            Sel::Complex(v) => v.iter().any(|(s, _)| s.contains_scope()),
            _ => false,
        }
    }

    /// True for the parts worth testing last: they walk a subtree.
    fn is_costly(&self) -> bool {
        matches!(self, Sel::Pseudo(Pseudo::Has(_) | Pseudo::Contains(_)))
    }
}

fn simple_pseudo(name: &str) -> Option<Pseudo> {
    let p = match name.to_ascii_lowercase().as_str() {
        "root" => Pseudo::Root,
        "scope" => Pseudo::Scope,
        "only-of-type" => Pseudo::OnlyOfType,
        "first-of-type" => Pseudo::FirstOfType,
        "last-of-type" => Pseudo::LastOfType,
        "only-child" => Pseudo::OnlyChild,
        "first-child" => Pseudo::FirstChild,
        "last-child" => Pseudo::LastChild,
        "empty" => Pseudo::Empty,
        "any-link" | "link" => Pseudo::Link,
        "enabled" => Pseudo::Enabled,
        "disabled" => Pseudo::Disabled,
        "checked" => Pseudo::Checked,
        "unchecked" => Pseudo::Unchecked,
        "defined" => Pseudo::Defined,
        "required" => Pseudo::Required,
        "optional" => Pseudo::Optional,
        "read-write" => Pseudo::ReadWrite,
        "read-only" => Pseudo::ReadOnly,
        "placeholder-shown" => Pseudo::PlaceholderShown,
        "visited" | "active" | "hover" | "focus" | "target" | "default" | "indeterminate" | "open"
        | "valid" | "invalid" | "in-range" | "out-of-range" | "shadow" | "focus-visible" | "focus-within"
        | "host" | "before" | "after" | "first-line" | "first-letter" => Pseudo::Never,
        _ => return None,
    };
    Some(p)
}

/// The pseudo-elements AngleSharp's default factory knows.
const PSEUDO_ELEMENTS: &[&str] = &[
    "after",
    "before",
    "checkmark",
    "content",
    "first-letter",
    "first-line",
    "footnote-call",
    "footnote-marker",
    "picker-icon",
    "selection",
];

// ---------------------------------------------------------------------------
// Parser (AngleSharp `CssSelectorConstructor`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Data,
    Function,
    Attribute,
    AttributeOperator,
    AttributeValue,
    AttributeEnd,
    PseudoClass,
    PseudoElement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaseMode {
    Auto,
    Insensitive,
    Sensitive,
}

struct Ctor {
    combinators: Vec<Comb>,
    state: State,
    temp: Option<Sel>,
    group: Option<Vec<Sel>>,
    complex: Option<Vec<(Sel, Comb)>>,
    attr_name: Option<String>,
    attr_value: Option<String>,
    attr_op: String,
    attr_ns: Option<String>,
    attr_case: CaseMode,
    valid: bool,
    nested: bool,
    ready: bool,
    invoked: bool,
    forgiving: bool,
    depth: u8,
    function: Option<Box<Func>>,
    /// Valid AngleSharp syntax this port does not implement.
    unsupported: Option<&'static str>,
}

impl Ctor {
    fn new(invoked: bool, forgiving: bool, depth: u8) -> Self {
        Ctor {
            combinators: Vec::new(),
            state: State::Data,
            temp: None,
            group: None,
            complex: None,
            attr_name: None,
            attr_value: None,
            attr_op: String::new(),
            attr_ns: None,
            attr_case: CaseMode::Auto,
            valid: true,
            nested: false,
            ready: true,
            invoked,
            forgiving,
            depth,
            function: None,
            unsupported: None,
        }
    }

    fn child(&self, forgiving: bool) -> Box<Ctor> {
        Box::new(Ctor::new(true, forgiving, self.depth + 1))
    }

    fn is_valid(&self) -> bool {
        self.invoked && self.valid && self.ready
    }

    fn result(&mut self) -> Option<Sel> {
        if !self.is_valid() {
            return None;
        }
        if let Some(mut complex) = self.complex.take() {
            complex.push((self.temp.take()?, Comb::None));
            self.temp = Some(self.check_complex(complex));
        }
        match self.group.take() {
            None => Some(self.temp.take().unwrap_or(if self.forgiving {
                Sel::List(Vec::new())
            } else {
                Sel::All
            })),
            Some(g) if g.is_empty() => Some(self.temp.take().unwrap_or(if self.forgiving {
                Sel::List(Vec::new())
            } else {
                Sel::All
            })),
            Some(mut g) => {
                if self.temp.is_none() && g.len() == 1 {
                    return g.pop();
                }
                if let Some(t) = self.temp.take() {
                    g.push(t);
                }
                Some(Sel::List(g))
            }
        }
    }

    fn check_complex(&mut self, complex: Vec<(Sel, Comb)>) -> Sel {
        if complex
            .iter()
            .any(|(_, c)| matches!(c, Comb::Column | Comb::Namespace))
        {
            self.unsupported.get_or_insert("namespace and column combinators");
        }
        Sel::Complex(complex)
    }

    fn apply(&mut self, t: &Token) {
        self.invoked = true;
        match self.state {
            State::Data => self.on_data(t),
            State::Attribute => self.on_attribute(t),
            State::AttributeOperator => self.on_attribute_operator(t),
            State::AttributeValue => self.on_attribute_value(t),
            State::AttributeEnd => self.on_attribute_end(t),
            State::PseudoClass => self.on_pseudo_class(t),
            State::PseudoElement => self.on_pseudo_element(t),
            State::Function => self.on_function(t),
        }
    }

    fn on_data(&mut self, t: &Token) {
        match t.kind {
            Tk::SquareOpen => {
                self.attr_name = None;
                self.attr_value = None;
                self.attr_op.clear();
                self.attr_ns = None;
                self.attr_case = CaseMode::Auto;
                self.state = State::Attribute;
                self.ready = false;
            }
            Tk::Colon => {
                self.state = State::PseudoClass;
                self.ready = false;
            }
            Tk::Hash => {
                self.insert(Sel::Id(t.data.clone()));
                self.ready = true;
            }
            Tk::Class => {
                self.insert(Sel::Class(t.data.clone()));
                self.ready = true;
            }
            Tk::Ident => {
                self.insert(Sel::Type(t.data.clone()));
                self.ready = true;
            }
            Tk::Whitespace => self.combinators.push(Comb::Descendant),
            Tk::Delim => self.on_delim(t),
            Tk::Comma => {
                self.insert_or();
                self.ready = false;
            }
            Tk::Column => {
                self.combinators.push(Comb::Column);
                self.ready = false;
            }
            Tk::Descendant | Tk::Deep => {
                self.combinators.push(Comb::Descendant);
                self.ready = false;
            }
            _ => self.valid = false,
        }
    }

    fn on_delim(&mut self, t: &Token) {
        match t.data.chars().next().unwrap_or(' ') {
            ',' => {
                self.insert_or();
                self.ready = false;
            }
            '>' => {
                self.combinators.push(Comb::Child);
                self.ready = false;
            }
            '+' => {
                self.combinators.push(Comb::Adjacent);
                self.ready = false;
            }
            '~' => {
                self.combinators.push(Comb::Sibling);
                self.ready = false;
            }
            '*' => {
                self.insert(Sel::All);
                self.ready = true;
            }
            '|' => {
                if self.combinators.last() == Some(&Comb::Descendant) {
                    self.insert(Sel::Type(String::new()));
                }
                self.combinators.push(Comb::Namespace);
                self.ready = false;
            }
            '&' => {
                // The nesting selector stands for the scoping element.
                self.insert(Sel::Pseudo(Pseudo::Scope));
                self.ready = true;
            }
            _ => self.valid = false,
        }
    }

    fn on_attribute(&mut self, t: &Token) {
        match t.kind {
            Tk::Whitespace => {}
            Tk::Ident | Tk::Str => {
                self.state = State::AttributeOperator;
                self.attr_name = Some(t.data.clone());
            }
            Tk::Delim if t.data == "|" => {
                self.state = State::Attribute;
                self.attr_ns = Some(String::new());
            }
            Tk::Delim if t.data == "*" => {
                self.state = State::AttributeOperator;
                self.attr_name = Some("*".to_string());
            }
            _ => {
                self.state = State::Data;
                self.valid = false;
            }
        }
    }

    fn on_attribute_operator(&mut self, t: &Token) {
        match t.kind {
            Tk::Whitespace => {}
            Tk::SquareClose => {
                self.state = State::AttributeValue;
                self.on_attribute_end(t);
            }
            Tk::Match | Tk::Delim => {
                self.state = State::AttributeValue;
                self.attr_op = t.data.clone();
                if self.attr_op == "|" {
                    self.attr_ns = self.attr_name.take();
                    self.attr_op.clear();
                    self.state = State::Attribute;
                }
            }
            _ => {
                self.state = State::AttributeEnd;
                self.valid = false;
            }
        }
    }

    fn on_attribute_value(&mut self, t: &Token) {
        match t.kind {
            Tk::Whitespace => {}
            Tk::Ident | Tk::Str | Tk::Number => {
                self.state = State::AttributeEnd;
                self.attr_value = Some(t.data.clone());
            }
            _ => {
                self.state = State::Data;
                self.valid = false;
            }
        }
    }

    fn on_attribute_end(&mut self, t: &Token) {
        if self.attr_case == CaseMode::Auto && t.kind == Tk::Ident {
            if t.data.eq_ignore_ascii_case("i") {
                self.attr_case = CaseMode::Insensitive;
                return;
            }
            if t.data.eq_ignore_ascii_case("s") {
                self.attr_case = CaseMode::Sensitive;
                return;
            }
        }
        if t.kind == Tk::Whitespace {
            return;
        }
        self.state = State::Data;
        self.ready = true;
        if t.kind != Tk::SquareClose {
            self.valid = false;
            return;
        }
        let name = self.attr_name.take().unwrap_or_default();
        let insensitive = match self.attr_case {
            CaseMode::Insensitive => true,
            CaseMode::Sensitive => false,
            CaseMode::Auto => INSENSITIVE_ATTRIBUTES.contains(&name.as_str()),
        };
        let op = match self.attr_op.as_str() {
            "=" => AttrOp::Equals,
            "!=" => AttrOp::NotEquals,
            "~=" => AttrOp::InList,
            "|=" => AttrOp::Hyphen,
            "^=" => AttrOp::Begins,
            "$=" => AttrOp::Ends,
            "*=" => AttrOp::Contains,
            // AngleSharp falls back to a presence test for any other operator.
            _ => AttrOp::Exists,
        };
        let name = match self.attr_ns.take() {
            Some(ns) if !ns.is_empty() && ns != "*" => format!("{}:{}", ns, name),
            _ => name,
        };
        let value = self.attr_value.take().unwrap_or_default();
        self.attr_case = CaseMode::Auto;
        self.insert(Sel::Attr(Box::new(AttrSel {
            name,
            op,
            value,
            insensitive,
        })));
    }

    fn on_pseudo_class(&mut self, t: &Token) {
        self.state = State::Data;
        self.ready = true;
        match t.kind {
            Tk::Colon => {
                self.state = State::PseudoElement;
                return;
            }
            Tk::Function => {
                if let Some(f) = Func::create(&t.data, self) {
                    if self.depth >= MAX_NESTING {
                        self.valid = false;
                        return;
                    }
                    self.state = State::Function;
                    self.function = Some(Box::new(f));
                    self.ready = false;
                    return;
                } else if self.forgiving {
                    return;
                }
            }
            Tk::Ident => {
                if let Some(p) = simple_pseudo(&t.data) {
                    self.insert(Sel::Pseudo(p));
                    return;
                } else if self.forgiving {
                    return;
                }
            }
            _ => {}
        }
        self.valid = false;
    }

    fn on_pseudo_element(&mut self, t: &Token) {
        self.state = State::Data;
        self.ready = true;
        let known = match t.kind {
            Tk::Ident => PSEUDO_ELEMENTS.contains(&t.data.to_ascii_lowercase().as_str()),
            Tk::Function => t.data.eq_ignore_ascii_case("picker"),
            _ => false,
        };
        if known && !self.nested {
            self.unsupported.get_or_insert("pseudo-elements");
            // Keep the arguments of ::picker() out of the selector.
            if t.kind == Tk::Function {
                self.state = State::Function;
                self.function = Some(Box::new(Func::Word {
                    kind: WordFn::Picker,
                    valid: true,
                    value: None,
                }));
                self.ready = false;
            }
            return;
        }
        self.valid = false;
    }

    fn on_function(&mut self, t: &Token) {
        let Some(f) = self.function.as_mut() else { return };
        if !f.finished(t) {
            return;
        }
        let f = self.function.take().map(|f| *f);
        let is_not = matches!(f, Some(Func::Not(_)));
        let (sel, unsupported) = f.map_or((None, None), Func::produce);
        if let Some(u) = unsupported {
            self.unsupported.get_or_insert(u);
        }
        let sel = if self.nested && is_not { None } else { sel };
        self.state = State::Data;
        self.ready = true;
        match sel {
            Some(s) => self.insert(s),
            None => self.valid = false,
        }
    }

    fn insert_or(&mut self) {
        if let Some(t) = self.temp.take() {
            let mut group = self.group.take().unwrap_or_default();
            if let Some(mut complex) = self.complex.take() {
                complex.push((t, Comb::None));
                let c = self.check_complex(complex);
                group.push(c);
            } else {
                group.push(t);
            }
            self.group = Some(group);
        }
    }

    fn insert(&mut self, sel: Sel) {
        match self.temp.take() {
            Some(t) => {
                if self.combinators.is_empty() {
                    let compound = match t {
                        Sel::Compound(mut v) => {
                            v.push(sel);
                            v
                        }
                        other => vec![other, sel],
                    };
                    self.temp = Some(Sel::Compound(compound));
                } else {
                    let comb = self.take_combinator();
                    self.complex.get_or_insert_with(Vec::new).push((t, comb));
                    self.temp = Some(sel);
                }
            }
            None => {
                self.combinators.clear();
                self.temp = Some(sel);
            }
        }
    }

    fn take_combinator(&mut self) -> Comb {
        while self.combinators.len() > 1 && self.combinators.last() == Some(&Comb::Descendant) {
            self.combinators.pop();
        }
        if self.combinators.len() > 1 {
            let last = self.combinators.pop().unwrap_or(Comb::Descendant);
            while let Some(c) = self.combinators.pop() {
                self.valid = c == Comb::Descendant && self.valid;
            }
            return last;
        }
        self.combinators.pop().unwrap_or(Comb::Descendant)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WordFn {
    Dir,
    Lang,
    Contains,
    Picker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChildState {
    Initial,
    AfterInitialSign,
    Offset,
    AfterOffsetWhitespace,
    AfterOffsetSign,
    BeforeOf,
    AfterOf,
}

struct ChildFn {
    kind: NthKind,
    valid: bool,
    step: i32,
    offset: i32,
    sign: i32,
    state: ChildState,
    nested: Option<Box<Ctor>>,
    allow_of: bool,
    depth: u8,
}

enum Func {
    Not(Box<Ctor>),
    Has {
        nested: Box<Ctor>,
        first: bool,
        siblings: bool,
    },
    Matching(Box<Ctor>),
    Host(Box<Ctor>),
    Word {
        kind: WordFn,
        valid: bool,
        value: Option<String>,
    },
    Child(Box<ChildFn>),
}

/// Parses an integer the way .NET's `Int32.TryParse` does with
/// `NumberStyles.Integer`: optional surrounding blanks and one sign.
fn parse_int(s: &str) -> Option<i32> {
    let s = s.trim();
    let digits = s.strip_prefix('+').unwrap_or(s);
    if digits.starts_with('+') {
        return None;
    }
    digits.parse().ok()
}

impl Func {
    fn create(name: &str, parent: &Ctor) -> Option<Func> {
        let child = |kind, allow_of| {
            Func::Child(Box::new(ChildFn {
                kind,
                valid: true,
                step: 0,
                offset: 0,
                sign: 1,
                state: ChildState::Initial,
                nested: None,
                allow_of,
                depth: parent.depth,
            }))
        };
        let word = |kind| Func::Word {
            kind,
            valid: true,
            value: None,
        };
        Some(match name.to_ascii_lowercase().as_str() {
            "nth-child" => child(NthKind::Child, true),
            "nth-last-child" => child(NthKind::LastChild, true),
            "nth-of-type" => child(NthKind::OfType, false),
            "nth-last-of-type" => child(NthKind::LastOfType, false),
            "nth-column" | "nth-last-column" => child(NthKind::Column, false),
            "not" => {
                let mut c = parent.child(false);
                c.nested = true;
                Func::Not(c)
            }
            "dir" => word(WordFn::Dir),
            "lang" => word(WordFn::Lang),
            "contains" => word(WordFn::Contains),
            "has" => Func::Has {
                nested: parent.child(true),
                first: true,
                siblings: false,
            },
            "is" | "matches" | "where" => Func::Matching(parent.child(true)),
            "host-context" | "host" => Func::Host(parent.child(false)),
            _ => return None,
        })
    }

    fn finished(&mut self, t: &Token) -> bool {
        match self {
            Func::Not(c) | Func::Matching(c) | Func::Host(c) => {
                if t.kind != Tk::RoundClose || c.state != State::Data {
                    c.apply(t);
                    return false;
                }
                true
            }
            Func::Has {
                nested,
                first,
                siblings,
            } => {
                if t.kind != Tk::RoundClose || nested.state != State::Data {
                    if *first && t.kind == Tk::Delim {
                        // Roughly an implicit :scope, as AngleSharp does it.
                        nested.insert(Sel::Pseudo(Pseudo::Scope));
                        nested.apply(&Token::new(Tk::Whitespace, " "));
                        *siblings = true;
                    }
                    *first = false;
                    nested.apply(t);
                    return false;
                }
                true
            }
            Func::Word { kind, valid, value } => {
                let accepted = t.kind == Tk::Ident || (*kind == WordFn::Contains && t.kind == Tk::Str);
                if accepted {
                    *value = Some(t.data.clone());
                } else if t.kind == Tk::RoundClose {
                    return true;
                } else if t.kind != Tk::Whitespace {
                    *valid = false;
                }
                false
            }
            Func::Child(c) => c.on_token(t),
        }
    }

    fn produce(self) -> (Option<Sel>, Option<&'static str>) {
        match self {
            Func::Not(mut c) => {
                let valid = c.is_valid();
                let sel = c.result();
                (
                    sel.filter(|_| valid)
                        .map(|s| Sel::Pseudo(Pseudo::Not(Box::new(s)))),
                    c.unsupported,
                )
            }
            Func::Matching(mut c) => {
                let valid = c.is_valid();
                let sel = c.result();
                (
                    sel.filter(|_| valid)
                        .map(|s| Sel::Pseudo(Pseudo::Is(Box::new(s)))),
                    c.unsupported,
                )
            }
            Func::Host(mut c) => {
                // No shadow trees here: :host() and :host-context() never match.
                let valid = c.is_valid();
                let sel = c.result();
                (
                    sel.filter(|_| valid).map(|_| Sel::Pseudo(Pseudo::Never)),
                    c.unsupported,
                )
            }
            Func::Has {
                mut nested,
                first,
                siblings,
            } => {
                let valid = nested.is_valid();
                if first || !valid {
                    return (None, nested.unsupported);
                }
                let Some(sel) = nested.result() else {
                    return (None, nested.unsupported);
                };
                let anchored = siblings || sel.contains_scope();
                (
                    Some(Sel::Pseudo(Pseudo::Has(Box::new(make_has(sel, anchored))))),
                    nested.unsupported,
                )
            }
            Func::Word { kind, valid, value } => {
                let sel = match (valid, value) {
                    (true, Some(v)) => Some(Sel::Pseudo(match kind {
                        WordFn::Contains => Pseudo::Contains(v),
                        WordFn::Lang => Pseudo::Lang(v),
                        WordFn::Dir => Pseudo::Dir(v),
                        WordFn::Picker => Pseudo::Never,
                    })),
                    _ => None,
                };
                (sel, None)
            }
            Func::Child(c) => c.produce(),
        }
    }
}

fn make_has(sel: Sel, anchored: bool) -> Has {
    let mut has = Has {
        sel,
        reach: Reach::Descendants,
        max_depth: None,
        next_sibling_only: false,
    };
    if !anchored {
        return has;
    }
    has.reach = Reach::ParentSubtree;
    let Sel::Complex(parts) = &has.sel else { return has };
    if parts.len() < 2 || !matches!(parts[0].0, Sel::Pseudo(Pseudo::Scope)) {
        return has;
    }
    if parts[1..].iter().any(|(s, _)| s.contains_scope()) {
        return has;
    }
    let last = parts.len() - 1;
    let mut depth = 0;
    let mut unbounded = false;
    for (_, comb) in &parts[..last] {
        match comb {
            Comb::Child => depth += 1,
            Comb::Descendant => unbounded = true,
            Comb::Adjacent | Comb::Sibling => {}
            _ => return has,
        }
    }
    let first = parts[0].1;
    has.max_depth = if unbounded { None } else { Some(depth) };
    if first == Comb::Child || first == Comb::Descendant {
        has.reach = Reach::Descendants;
    } else {
        has.reach = Reach::FollowingSiblings;
        has.next_sibling_only = last == 1 && first == Comb::Adjacent;
    }
    has
}

impl ChildFn {
    fn produce(self) -> (Option<Sel>, Option<&'static str>) {
        let mut unsupported = None;
        let mut of = None;
        let mut nested_valid = true;
        if let Some(mut n) = self.nested {
            nested_valid = n.is_valid();
            of = n.result();
            unsupported = n.unsupported;
        }
        if !self.valid || !nested_valid {
            return (None, unsupported);
        }
        let of = of.filter(|s| !matches!(s, Sel::All));
        let sel = if self.kind == NthKind::Column {
            Sel::Pseudo(Pseudo::Never)
        } else {
            Sel::Pseudo(Pseudo::Nth(Box::new(Nth {
                kind: self.kind,
                step: self.step,
                offset: self.offset,
                of,
            })))
        };
        (Some(sel), unsupported)
    }

    fn on_token(&mut self, t: &Token) -> bool {
        match self.state {
            ChildState::Initial => self.on_initial(t),
            ChildState::AfterInitialSign => self.on_after_initial_sign(t),
            ChildState::Offset => self.on_offset(t),
            ChildState::AfterOffsetWhitespace => self.on_after_offset_whitespace(t),
            ChildState::AfterOffsetSign => self.on_after_offset_sign(t),
            ChildState::BeforeOf => self.on_before_of(t),
            ChildState::AfterOf => self.on_after(t),
        }
    }

    fn on_initial(&mut self, t: &Token) -> bool {
        if t.kind == Tk::Whitespace {
            return false;
        }
        if t.data.eq_ignore_ascii_case("odd") {
            self.state = ChildState::BeforeOf;
            self.step = 2;
            self.offset = 1;
            false
        } else if t.data.eq_ignore_ascii_case("even") {
            self.state = ChildState::BeforeOf;
            self.step = 2;
            self.offset = 0;
            false
        } else if t.kind == Tk::Delim && (t.data == "+" || t.data == "-") {
            self.sign = if t.data == "-" { -1 } else { 1 };
            self.state = ChildState::AfterInitialSign;
            false
        } else {
            self.on_after_initial_sign(t)
        }
    }

    fn on_after_initial_sign(&mut self, t: &Token) -> bool {
        if t.kind == Tk::Number {
            return self.on_offset(t);
        }
        if t.kind == Tk::Dimension {
            let ends_n = t.data.ends_with(['n', 'N']);
            let integral = &t.data[..t.data.len() - t.data.chars().last().map_or(0, char::len_utf8)];
            match parse_int(integral) {
                Some(step) if ends_n => self.step = step,
                _ => {
                    self.valid = false;
                    self.step = 0;
                }
            }
            self.step *= self.sign;
            self.sign = 1;
            self.state = ChildState::Offset;
            return false;
        } else if t.kind == Tk::Ident && t.data.eq_ignore_ascii_case("n") {
            self.step = self.sign;
            self.sign = 1;
            self.state = ChildState::Offset;
            return false;
        } else if self.state == ChildState::Initial
            && t.kind == Tk::Ident
            && t.data.eq_ignore_ascii_case("-n")
        {
            self.step = -1;
            self.state = ChildState::Offset;
            return false;
        }
        self.valid = false;
        t.kind == Tk::RoundClose
    }

    fn on_after(&mut self, t: &Token) -> bool {
        let Some(n) = self.nested.as_mut() else {
            return true;
        };
        if t.kind != Tk::RoundClose || n.state != State::Data {
            n.apply(t);
            return false;
        }
        true
    }

    fn on_before_of(&mut self, t: &Token) -> bool {
        if t.kind == Tk::Whitespace {
            return false;
        }
        if t.data.eq_ignore_ascii_case("of") {
            self.valid = self.allow_of;
            self.state = ChildState::AfterOf;
            self.nested = Some(Box::new(Ctor::new(true, false, self.depth + 1)));
            return false;
        } else if t.kind == Tk::RoundClose {
            return true;
        }
        self.valid = false;
        false
    }

    fn on_offset(&mut self, t: &Token) -> bool {
        if t.kind == Tk::Whitespace {
            self.state = ChildState::AfterOffsetWhitespace;
            return false;
        }
        if t.kind == Tk::Number {
            match parse_int(&t.data) {
                Some(o) => self.offset = o,
                None => {
                    self.valid = false;
                    self.offset = 0;
                }
            }
            self.offset *= self.sign;
            self.state = ChildState::BeforeOf;
            return false;
        }
        self.on_before_of(t)
    }

    fn on_after_offset_whitespace(&mut self, t: &Token) -> bool {
        if t.kind == Tk::Whitespace {
            return false;
        }
        if t.kind == Tk::Delim && (t.data == "+" || t.data == "-") {
            self.sign = if t.data == "-" { -1 } else { 1 };
            self.state = ChildState::AfterOffsetSign;
            return false;
        }
        self.state = ChildState::Offset;
        self.on_offset(t)
    }

    fn on_after_offset_sign(&mut self, t: &Token) -> bool {
        if t.kind == Tk::Whitespace {
            return false;
        }
        if t.kind == Tk::Number && !t.data.starts_with(['+', '-']) {
            return self.on_offset(t);
        }
        self.valid = false;
        self.on_before_of(t)
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// A parsed selector list.
#[derive(Debug, Clone)]
pub struct Selector {
    sel: Sel,
    text: String,
}

impl fmt::Display for Selector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl Selector {
    /// Parses a selector list as AngleSharp's `CssSelectorParser` does. An
    /// invalid selector gives the error AngleSharp throws (a `DomException`
    /// with "The string did not match the expected pattern").
    pub fn parse(text: &str) -> Result<Selector, String> {
        let mut tokenizer = Tokenizer::new(text);
        let mut ctor = Ctor::new(false, false, 0);
        loop {
            let t = tokenizer.get();
            if t.kind == Tk::Eof {
                break;
            }
            ctor.apply(&t);
        }
        let sel = ctor.result();
        match (sel, ctor.unsupported) {
            (Some(_), Some(what)) => Err(format!(
                "Selector \"{}\" uses {}, which are not supported",
                text, what
            )),
            (Some(sel), None) => Ok(Selector {
                sel,
                text: text.to_string(),
            }),
            (None, _) => Err(format!(
                "The string did not match the expected pattern: selector \"{}\"",
                text
            )),
        }
    }

    /// The selector as written.
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

/// The first descendant of `scope` (in document order, `scope` excluded) that
/// matches, like AngleSharp's `QuerySelector`.
pub fn query_selector(doc: &Document, scope: NodeId, sel: &Selector) -> Option<NodeId> {
    let cx = Cx::new(doc);
    let scope_el = cx.scope_element(scope);
    let mut found = None;
    cx.walk(scope, false, None, |el| {
        if cx.matches(&sel.sel, el, scope_el) {
            found = Some(el);
            true
        } else {
            false
        }
    });
    found
}

/// All descendants of `scope` that match, in document order.
pub fn query_selector_all(doc: &Document, scope: NodeId, sel: &Selector) -> Vec<NodeId> {
    let cx = Cx::new(doc);
    let scope_el = cx.scope_element(scope);
    let mut out = Vec::new();
    cx.walk(scope, false, None, |el| {
        if cx.matches(&sel.sel, el, scope_el) {
            out.push(el);
        }
        false
    });
    out
}

/// Whether the element matches, like AngleSharp's `Matches` (with the element
/// itself as `:scope`). Non-elements never match.
pub fn matches(doc: &Document, id: NodeId, sel: &Selector) -> bool {
    doc.is_element(id) && Cx::new(doc).matches(&sel.sel, id, Some(id))
}

/// [`query_selector`] with a selector string.
pub fn select_first(doc: &Document, scope: NodeId, selector: &str) -> Result<Option<NodeId>, String> {
    Ok(query_selector(doc, scope, &Selector::parse(selector)?))
}

/// [`query_selector_all`] with a selector string.
#[cfg(test)]
pub fn select_all(doc: &Document, scope: NodeId, selector: &str) -> Result<Vec<NodeId>, String> {
    Ok(query_selector_all(doc, scope, &Selector::parse(selector)?))
}

/// [`matches`] with a selector string.
#[cfg(test)]
pub fn matches_str(doc: &Document, id: NodeId, selector: &str) -> Result<bool, String> {
    Ok(matches(doc, id, &Selector::parse(selector)?))
}

// ---------------------------------------------------------------------------
// Matching
// ---------------------------------------------------------------------------

/// Answers by (selector, position, element, scope).
type Memo = std::cell::RefCell<std::collections::HashMap<(usize, usize, NodeId, Option<NodeId>), bool>>;

struct Cx<'a> {
    doc: &'a Document,
    doc_el: Option<NodeId>,
    /// Whether the selector's left part from a position matches from an
    /// element, by (selector, position, element, scope): each is computed
    /// once per query, so a chain of descendant combinators over deep
    /// nesting stays linear in the elements rather than cubic.
    memo: Memo,
    /// Whether an element or one of its ancestors passes that part, by the
    /// same key: a descendant combinator asks it of the parent, and the
    /// answer is shared by every element below.
    up: Memo,
}

/// `String.Equals` with `OrdinalIgnoreCase`, close enough: simple case folding.
fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.chars().map(fold).eq(b.chars().map(fold))
}

fn fold(c: char) -> char {
    let mut up = c.to_uppercase();
    match (up.next(), up.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

fn starts_with(s: &str, prefix: &str, insensitive: bool) -> bool {
    if !insensitive {
        return s.starts_with(prefix);
    }
    let mut it = s.chars();
    prefix
        .chars()
        .all(|p| it.next().is_some_and(|c| fold(c) == fold(p)))
}

fn ends_with(s: &str, suffix: &str, insensitive: bool) -> bool {
    if !insensitive {
        return s.ends_with(suffix);
    }
    let mut it = s.chars().rev();
    suffix
        .chars()
        .rev()
        .all(|p| it.next().is_some_and(|c| fold(c) == fold(p)))
}

fn contains(s: &str, needle: &str, insensitive: bool) -> bool {
    if !insensitive {
        return s.contains(needle);
    }
    let hay: Vec<char> = s.chars().map(fold).collect();
    let nee: Vec<char> = needle.chars().map(fold).collect();
    hay.windows(nee.len()).any(|w| w == nee.as_slice())
}

fn is_position(k: i32, step: i32, offset: i32) -> bool {
    let diff = k - offset;
    diff == 0 || (diff.signum() == step.signum() && diff % step == 0)
}

impl<'a> Cx<'a> {
    fn new(doc: &'a Document) -> Self {
        Cx {
            doc,
            doc_el: doc.document_element(),
            memo: Default::default(),
            up: Default::default(),
        }
    }

    fn scope_element(&self, scope: NodeId) -> Option<NodeId> {
        if self.doc.is_element(scope) {
            Some(scope)
        } else {
            self.doc_el
        }
    }

    /// Visits the elements below `root` (and `root` itself when asked) in
    /// document order, down to `max_depth` levels, until `f` returns true.
    fn walk(
        &self,
        root: NodeId,
        include_root: bool,
        max_depth: Option<usize>,
        mut f: impl FnMut(NodeId) -> bool,
    ) -> bool {
        if include_root && f(root) {
            return true;
        }
        let mut stack: Vec<(NodeId, usize)> = Vec::new();
        let push_children = |stack: &mut Vec<(NodeId, usize)>, n: NodeId, depth: usize| {
            if max_depth.is_none_or(|m| depth < m) {
                stack.extend(self.doc.element_children(n).rev().map(|c| (c, depth + 1)));
            }
        };
        push_children(&mut stack, root, 0);
        while let Some((n, depth)) = stack.pop() {
            if super::budget::expired() {
                return false;
            }
            if f(n) {
                return true;
            }
            push_children(&mut stack, n, depth);
        }
        false
    }

    fn matches(&self, sel: &Sel, el: NodeId, scope: Option<NodeId>) -> bool {
        let doc = self.doc;
        match sel {
            Sel::All => true,
            Sel::Type(t) => eq_ignore_case(t, doc.local_name(el)),
            Sel::Id(id) => doc.attr(el, "id") == Some(id.as_str()),
            Sel::Class(c) => doc
                .attr(el, "class")
                .is_some_and(|v| v.split(is_space).any(|x| x == c)),
            Sel::Attr(a) => self.match_attr(a, el),
            Sel::Pseudo(p) => self.match_pseudo(p, el, scope),
            Sel::Compound(parts) => {
                parts
                    .iter()
                    .filter(|s| !s.is_costly())
                    .all(|s| self.matches(s, el, scope))
                    && parts
                        .iter()
                        .filter(|s| s.is_costly())
                        .all(|s| self.matches(s, el, scope))
            }
            Sel::Complex(parts) => {
                let last = parts.len() - 1;
                self.matches(&parts[last].0, el, scope)
                    && (last == 0 || self.cascade(parts, last - 1, el, scope))
            }
            Sel::List(v) => v.iter().any(|s| self.matches(s, el, scope)),
        }
    }

    fn cascade(&self, parts: &[(Sel, Comb)], pos: usize, el: NodeId, scope: Option<NodeId>) -> bool {
        let key = (parts.as_ptr() as usize, pos, el, scope);
        if let Some(&known) = self.memo.borrow().get(&key) {
            return known;
        }
        let result = self.cascade_uncached(parts, pos, el, scope);
        self.memo.borrow_mut().insert(key, result);
        result
    }

    fn cascade_uncached(&self, parts: &[(Sel, Comb)], pos: usize, el: NodeId, scope: Option<NodeId>) -> bool {
        let (sel, comb) = &parts[pos];
        let test = |cand: NodeId| {
            self.matches(sel, cand, scope) && (pos == 0 || self.cascade(parts, pos - 1, cand, scope))
        };
        let doc = self.doc;
        match comb {
            Comb::Child => doc.parent_element(el).is_some_and(test),
            Comb::Adjacent => doc.previous_element_sibling(el).is_some_and(test),
            Comb::Descendant => {
                // Up the ancestors until one passes or one is known; the
                // answer then holds for every element walked through.
                let ptr = parts.as_ptr() as usize;
                let mut walked = Vec::new();
                let mut cur = doc.parent_element(el);
                let result = loop {
                    let Some(c) = cur else { break false };
                    if super::budget::expired() {
                        break false;
                    }
                    if let Some(&known) = self.up.borrow().get(&(ptr, pos, c, scope)) {
                        break known;
                    }
                    walked.push(c);
                    if test(c) {
                        break true;
                    }
                    cur = doc.parent_element(c);
                };
                let mut up = self.up.borrow_mut();
                for c in walked {
                    up.insert((ptr, pos, c, scope), result);
                }
                result
            }
            Comb::Sibling => {
                let mut cur = doc.previous_element_sibling(el);
                while let Some(c) = cur {
                    if super::budget::expired() {
                        return false;
                    }
                    if test(c) {
                        return true;
                    }
                    cur = doc.previous_element_sibling(c);
                }
                false
            }
            // Rejected by the parser.
            Comb::Column | Comb::Namespace | Comb::None => false,
        }
    }

    fn match_attr(&self, a: &AttrSel, el: NodeId) -> bool {
        let actual = self.doc.attr(el, &a.name);
        let i = a.insensitive;
        let equals = |v: &str| {
            if i {
                eq_ignore_case(v, &a.value)
            } else {
                v == a.value
            }
        };
        match a.op {
            AttrOp::Exists => actual.is_some(),
            AttrOp::Equals => actual.is_some_and(equals),
            AttrOp::NotEquals => !actual.is_some_and(equals),
            _ if a.value.is_empty() => false,
            AttrOp::InList => actual
                .unwrap_or("")
                .split(is_space)
                .any(|w| !w.is_empty() && equals(w)),
            AttrOp::Hyphen => {
                let s = actual.unwrap_or("");
                equals(s)
                    || (starts_with(s, &a.value, i) && s.chars().nth(a.value.chars().count()) == Some('-'))
            }
            AttrOp::Begins => starts_with(actual.unwrap_or(""), &a.value, i),
            AttrOp::Ends => ends_with(actual.unwrap_or(""), &a.value, i),
            AttrOp::Contains => contains(actual.unwrap_or(""), &a.value, i),
        }
    }

    fn is_html(&self, el: NodeId, names: &[&str]) -> bool {
        self.doc.is_html() && names.contains(&self.doc.local_name(el))
    }

    fn match_pseudo(&self, p: &Pseudo, el: NodeId, scope: Option<NodeId>) -> bool {
        let doc = self.doc;
        let parent = || doc.parent_element(el);
        let same_type = |c: NodeId| doc.qualified_name(c) == doc.qualified_name(el);
        match p {
            Pseudo::Root => self.doc_el == Some(el),
            Pseudo::Scope => scope.or(self.doc_el) == Some(el),
            Pseudo::FirstChild => parent().is_some_and(|p| doc.element_children(p).next() == Some(el)),
            Pseudo::LastChild => parent().is_some_and(|p| doc.element_children(p).next_back() == Some(el)),
            Pseudo::OnlyChild => parent().is_some_and(|p| {
                let mut it = doc.element_children(p);
                it.next() == Some(el) && it.next().is_none()
            }),
            Pseudo::FirstOfType => {
                parent().is_some_and(|p| doc.element_children(p).find(|&c| same_type(c)) == Some(el))
            }
            Pseudo::LastOfType => {
                parent().is_some_and(|p| doc.element_children(p).rev().find(|&c| same_type(c)) == Some(el))
            }
            Pseudo::OnlyOfType => {
                parent().is_some_and(|p| doc.element_children(p).all(|c| c == el || !same_type(c)))
            }
            Pseudo::Empty => {
                doc.element_children(el).next().is_none() && !doc.any_text(el, |t| !t.is_empty())
            }
            Pseudo::Enabled => doc.is_enabled(el),
            Pseudo::Disabled => doc.is_disabled(el),
            Pseudo::Checked => doc.is_checked(el),
            Pseudo::Unchecked => {
                if self.is_html(el, &["input"]) {
                    let t = doc.input_type(el);
                    (t == "checkbox" || t == "radio") && !doc.has_attr(el, "checked")
                } else {
                    self.is_html(el, &["option"]) && !doc.has_attr(el, "selected")
                }
            }
            Pseudo::Link => self.is_html(el, &["a", "area"]) && doc.has_attr(el, "href"),
            Pseudo::Defined => !doc.local_name(el).contains('-'),
            Pseudo::Required => {
                self.is_html(el, &["input", "select", "textarea"]) && doc.has_attr(el, "required")
            }
            Pseudo::Optional => {
                self.is_html(el, &["input", "select", "textarea"]) && !doc.has_attr(el, "required")
            }
            Pseudo::ReadWrite => self.is_read_write(el),
            Pseudo::ReadOnly => !self.is_read_write(el),
            Pseudo::PlaceholderShown => {
                self.is_html(el, &["input", "textarea"])
                    && doc.has_attr(el, "placeholder")
                    && doc.attr(el, "value").is_none_or(str::is_empty)
            }
            Pseudo::Never => false,
            Pseudo::Nth(n) => self.match_nth(n, el, scope),
            Pseudo::Not(s) => !self.matches(s, el, scope),
            Pseudo::Is(s) => self.matches(s, el, scope),
            Pseudo::Has(h) => self.match_has(h, el),
            Pseudo::Contains(text) => text.is_empty() || self.text_contains(el, text),
            Pseudo::Lang(v) => {
                let mut cur = Some(el);
                while let Some(c) = cur {
                    let lang = doc.attr(c, "xml:lang").or_else(|| {
                        if doc.is_html() {
                            doc.attr(c, "lang")
                        } else {
                            None
                        }
                    });
                    if let Some(l) = lang {
                        return eq_ignore_case(l, v)
                            || (l.len() > v.len()
                                && l.as_bytes()[v.len()] == b'-'
                                && starts_with(l, v, true));
                    }
                    cur = doc.parent_element(c);
                }
                false
            }
            Pseudo::Dir(v) => doc.is_html() && doc.attr(el, "dir").is_some_and(|d| eq_ignore_case(d, v)),
        }
    }

    fn is_read_write(&self, el: NodeId) -> bool {
        let doc = self.doc;
        (self.is_html(el, &["input", "textarea"]) && !doc.has_attr(el, "readonly") && !doc.is_disabled(el))
            || doc
                .attr(el, "contenteditable")
                .is_some_and(|v| v.is_empty() || v.eq_ignore_ascii_case("true"))
    }

    /// Streams the element's text nodes through a search for `needle`, as
    /// AngleSharp's `TextContainsMatcher` does, without building the string.
    fn text_contains(&self, el: NodeId, needle: &str) -> bool {
        let needle: Vec<char> = needle.chars().collect();
        let mut prefix = vec![0usize; needle.len()];
        let mut k = 0;
        for i in 1..needle.len() {
            while k > 0 && needle[i] != needle[k] {
                k = prefix[k - 1];
            }
            if needle[i] == needle[k] {
                k += 1;
            }
            prefix[i] = k;
        }
        let mut matched = 0;
        self.doc.any_text(el, |t| {
            for c in t.chars() {
                while matched > 0 && c != needle[matched] {
                    matched = prefix[matched - 1];
                }
                if c == needle[matched] {
                    matched += 1;
                    if matched == needle.len() {
                        return true;
                    }
                }
            }
            false
        })
    }

    fn match_nth(&self, n: &Nth, el: NodeId, scope: Option<NodeId>) -> bool {
        let doc = self.doc;
        let Some(parent) = doc.parent_element(el) else {
            return false;
        };
        let qname = doc.qualified_name(el);
        let counted = |c: NodeId| match n.kind {
            NthKind::OfType | NthKind::LastOfType => doc.qualified_name(c) == qname,
            _ => n.of.as_ref().is_none_or(|of| self.matches(of, c, scope)),
        };
        if !counted(el) {
            return false;
        }
        let from_end = matches!(n.kind, NthKind::LastChild | NthKind::LastOfType);
        let mut k = 0;
        let mut position = |c: NodeId| {
            if c == el || counted(c) {
                k += 1;
            }
            c == el
        };
        let found = if from_end {
            doc.element_children(parent).rev().any(&mut position)
        } else {
            doc.element_children(parent).any(&mut position)
        };
        found && is_position(k, n.step, n.offset)
    }

    fn match_has(&self, h: &Has, el: NodeId) -> bool {
        let doc = self.doc;
        let test = |c: NodeId| self.matches(&h.sel, c, Some(el));
        match h.reach {
            Reach::Descendants => self.walk(el, false, h.max_depth, test),
            Reach::FollowingSiblings => {
                let mut cur = doc.next_element_sibling(el);
                while let Some(s) = cur {
                    if self.walk(s, true, h.max_depth, test) {
                        return true;
                    }
                    if h.next_sibling_only {
                        break;
                    }
                    cur = doc.next_element_sibling(s);
                }
                false
            }
            Reach::ParentSubtree => {
                let Some(parent) = doc.parent_element(el) else {
                    return false;
                };
                doc.element_children(parent)
                    .any(|c| self.walk(c, true, None, test))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(doc: &Document, ids: &[NodeId]) -> Vec<String> {
        ids.iter()
            .map(|&i| match doc.attr(i, "id") {
                Some(id) => format!("{}#{}", doc.local_name(i), id),
                None => doc.local_name(i).to_string(),
            })
            .collect()
    }

    fn sel_all(doc: &Document, s: &str) -> Vec<String> {
        names(doc, &select_all(doc, doc.root(), s).unwrap())
    }

    fn texts(doc: &Document, s: &str) -> Vec<String> {
        select_all(doc, doc.root(), s)
            .unwrap()
            .iter()
            .map(|&i| doc.text_content(i))
            .collect()
    }

    const TABLE: &str = r#"<html><head><title>T</title></head><body>
        <table class="lista main">
          <tr><th>Name</th><th>Seeders</th></tr>
          <tr id="r1"><td>a</td><td><a href="magnet:?xt=1">m</a></td><td>5</td></tr>
          <tr id="r2"><td>b</td><td><a href="/dl/2">d</a></td><td>7</td></tr>
          <tr id="r3"><td>c</td><td><a href="magnet:?xt=3">m</a> <a href="/x">x</a></td><td>9</td></tr>
        </table></body></html>"#;

    #[test]
    fn parses_valid_and_rejects_invalid() {
        for ok in [
            "a",
            "*",
            " ",
            "> a",
            "div.a#b[c]",
            "a[href^=\"magnet:\"]",
            "a[href^='magnet:']",
            "td[colspan=2]",
            "a[title=x i]",
            "a[TITLE=\"x\" s]",
            "tr:nth-child(2n+1)",
            "tr:nth-child( 2n + 1 )",
            "tr:nth-child(-n+3)",
            "tr:nth-child(odd)",
            "tr:nth-child(+5)",
            "tr:nth-child(2 of .x)",
            "td:contains(\"Seeders\")",
            "td:contains(Seeders)",
            "td:contains(\\00a0GB)",
            "tr:has(> td)",
            "tr:has(td:has(a))",
            "tr:not(:first-child, .x)",
            "a:is(.x, :foo)",
            "a:not()",
            "a, b , c",
            "a:FIRST-CHILD",
            "a >> b",
        ] {
            assert!(Selector::parse(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "a >",
            "a,",
            "a > > b",
            "a:foo",
            "a:has()",
            "a:not(:not(b))",
            "a[href^=/x]",
            "tr:nth-child(n-1)",
            "td:contains(1080p)",
            "tr:nth-of-type(2 of a)",
            "a{",
            "a::before",
            "ns|a",
        ] {
            assert!(Selector::parse(bad).is_err(), "{bad}");
        }
        assert!(Selector::parse("a:foo")
            .unwrap_err()
            .contains("did not match the expected pattern"));
    }

    #[test]
    fn tbody_and_child_combinators() {
        let doc = Document::parse_html(TABLE);
        assert_eq!(
            sel_all(&doc, "table.lista > tbody > tr:not(:first-child)"),
            ["tr#r1", "tr#r2", "tr#r3"]
        );
        assert_eq!(sel_all(&doc, "table > tr"), Vec::<String>::new());
        assert_eq!(texts(&doc, "td:nth-child(2) > a"), ["m", "d", "m", "x"]);
        assert_eq!(texts(&doc, "tr:nth-child(2n+1) > td:first-child"), ["b"]);
        assert_eq!(sel_all(&doc, "tr:nth-last-child(1)"), ["tr#r3"]);
        assert_eq!(sel_all(&doc, "tr:nth-child(-n+2)").len(), 2);
        assert_eq!(sel_all(&doc, "#r1 + tr"), ["tr#r2"]);
        assert_eq!(sel_all(&doc, "#r1 ~ tr"), ["tr#r2", "tr#r3"]);
        assert_eq!(sel_all(&doc, "TABLE.main TR#r2"), ["tr#r2"]);
        assert_eq!(sel_all(&doc, "table.Main"), Vec::<String>::new());
    }

    #[test]
    fn has_and_contains() {
        let doc = Document::parse_html(TABLE);
        assert_eq!(sel_all(&doc, "tr:has(a[href^=\"magnet:\"])"), ["tr#r1", "tr#r3"]);
        assert_eq!(sel_all(&doc, "tr:has(> td > a[href^=\"/dl\"])"), ["tr#r2"]);
        assert_eq!(sel_all(&doc, "tr:has(> a)"), Vec::<String>::new());
        assert_eq!(sel_all(&doc, "td:has(+ td:contains(\"9\"))").len(), 1);
        assert_eq!(sel_all(&doc, "td:has(~ td a)").len(), 3);
        assert_eq!(sel_all(&doc, "tr:has(td:has(a[href=\"/x\"]))"), ["tr#r3"]);
        assert_eq!(texts(&doc, "th:contains(\"Seeders\")"), ["Seeders"]);
        assert_eq!(texts(&doc, "th:contains('seeders')"), Vec::<String>::new());
        assert_eq!(sel_all(&doc, "tr:contains(Seeders)").len(), 1);
        // AngleSharp keeps the last word only.
        assert_eq!(texts(&doc, "th:contains(Foo Name)"), ["Name"]);
        // Not anchored: the rest of the selector may match above the element.
        assert_eq!(sel_all(&doc, "td:has(table a)").len(), 3);
    }

    #[test]
    fn attribute_operators() {
        let doc = Document::parse_html(
            r#"<p><a id=1 class="x y" lang="en-US" href="/a.torrent" type="TEXT"></a><a id=2 title=""></a></p>"#,
        );
        let ids = |s: &str| {
            select_all(&doc, doc.root(), s)
                .unwrap()
                .iter()
                .map(|&i| doc.attr(i, "id").unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("a[class~=y]"), ["1"]);
        assert_eq!(ids("a[lang|=en]"), ["1"]);
        assert_eq!(ids("a[href$=\".torrent\"]"), ["1"]);
        assert_eq!(ids("a[href*=torrent]"), ["1"]);
        assert_eq!(ids("a[href!=\"/a.torrent\"]"), ["2"]);
        assert_eq!(ids("a[title]"), ["2"]);
        assert_eq!(ids("a[title^=\"\"]"), Vec::<String>::new());
        assert_eq!(ids("a[title=\"\"]"), ["2"]);
        assert_eq!(ids("a[type=text]"), ["1"]);
        assert_eq!(ids("a[type=text s]"), Vec::<String>::new());
        assert_eq!(ids("a[HREF$=TORRENT i]"), ["1"]);
        assert_eq!(ids("a.x.y"), ["1"]);
        assert_eq!(ids("#\\31"), ["1"]);
    }

    #[test]
    fn root_scope_and_matches() {
        let doc = Document::parse_html(TABLE);
        let html = doc.document_element().unwrap();
        assert!(matches_str(&doc, html, ":root").unwrap());
        let tr = select_first(&doc, doc.root(), "#r2").unwrap().unwrap();
        assert!(matches_str(&doc, tr, "tr:has(a)").unwrap());
        assert!(!matches_str(&doc, tr, ":root").unwrap());
        assert!(matches_str(&doc, tr, ":scope").unwrap());
        // From the document, the scope is the document element.
        assert_eq!(sel_all(&doc, ":scope > body").len(), 1);
        assert_eq!(sel_all(&doc, ":root title").len(), 1);
        // From an element, only descendants are searched, but ancestors count.
        assert_eq!(names(&doc, &select_all(&doc, tr, "table td > a").unwrap()), ["a"]);
        assert_eq!(
            names(&doc, &select_all(&doc, tr, ":scope > td").unwrap()).len(),
            3
        );
        assert!(select_first(&doc, tr, "tr").unwrap().is_none());
        assert_eq!(select_all(&doc, doc.root(), "html").unwrap(), [html]);
    }

    #[test]
    fn structural_pseudo_classes() {
        let doc = Document::parse_html(
            "<div><span>1</span><b>2</b><span>3</span><i><!--c--></i><u> </u></div><p><em>x</em></p>",
        );
        assert_eq!(texts(&doc, "span:first-of-type"), ["1"]);
        assert_eq!(texts(&doc, "span:last-of-type"), ["3"]);
        assert_eq!(texts(&doc, "b:only-of-type"), ["2"]);
        assert_eq!(texts(&doc, "span:nth-of-type(2)"), ["3"]);
        assert_eq!(texts(&doc, "span:nth-last-of-type(2)"), ["1"]);
        assert_eq!(texts(&doc, "em:only-child"), ["x"]);
        assert_eq!(sel_all(&doc, "div > :empty"), ["i"]);
        assert_eq!(texts(&doc, "div > :last-child"), [" "]);
        assert_eq!(texts(&doc, "div > :nth-child(odd of span, b)"), ["1", "3"]);
        assert_eq!(texts(&doc, "div > :nth-child(even)"), ["2", ""]);
        assert_eq!(texts(&doc, "div > :nth-child(3)"), ["3"]);
        assert_eq!(texts(&doc, "div > :not(span, i, u)"), ["2"]);
    }

    #[test]
    fn form_pseudo_classes() {
        let doc = Document::parse_html(
            "<form><input id=a disabled><input id=b type=checkbox checked><input id=c type=radio>\
             <select><option id=d selected>x</option></select></form>",
        );
        assert_eq!(sel_all(&doc, ":disabled"), ["input#a"]);
        assert_eq!(sel_all(&doc, "input:enabled"), ["input#b", "input#c"]);
        assert_eq!(sel_all(&doc, ":checked"), ["input#b", "option#d"]);
    }

    #[test]
    fn xml_queries() {
        let doc = Document::parse_xml(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss version="2.0" xmlns:torznab="http://torznab.com/schemas/2015/feed">
              <channel><title>Feed</title>
                <item><title>One</title><torznab:attr name="seeders" value="3"/></item>
                <item><title>Two</title><torznab:attr name="seeders" value="4"/><Size>1</Size></item>
              </channel>
            </rss>"#,
        )
        .unwrap();
        assert_eq!(texts(&doc, "rss > channel > item > title"), ["One", "Two"]);
        assert_eq!(texts(&doc, "item > title"), ["One", "Two"]);
        assert_eq!(texts(&doc, "size"), ["1"]);
        let attrs = select_all(&doc, doc.root(), "[name=seeders]").unwrap();
        assert_eq!(
            attrs
                .iter()
                .map(|&i| doc.attr(i, "value").unwrap())
                .collect::<Vec<_>>(),
            ["3", "4"]
        );
        let item = select_first(&doc, doc.root(), "item").unwrap().unwrap();
        assert_eq!(
            doc.text_content(select_first(&doc, item, "title").unwrap().unwrap()),
            "One"
        );
        assert_eq!(sel_all(&doc, "attr").len(), 2);
        assert!(matches_str(&doc, doc.document_element().unwrap(), ":root:contains(\"Two\")").unwrap());
    }

    #[test]
    fn angle_sharp_quirks() {
        let doc = Document::parse_html("<p><b>1</b><i>2</i><u>3</u></p>");
        // Whitespace alone is the universal selector; a leading combinator is dropped.
        assert_eq!(sel_all(&doc, " ").len(), 7);
        assert_eq!(sel_all(&doc, "> b"), ["b"]);
        assert_eq!(sel_all(&doc, ":not() b").len(), 0);
        assert_eq!(sel_all(&doc, "b:has(+ i)"), ["b"]);
        assert_eq!(sel_all(&doc, "b:has(+ u)"), Vec::<String>::new());
        assert_eq!(sel_all(&doc, "b:has(~ u)"), ["b"]);
        assert_eq!(sel_all(&doc, "p:is(:unknown-state)"), Vec::<String>::new());
        assert_eq!(sel_all(&doc, "p:has(b, :nope)"), ["p"]);
    }

    #[test]
    fn has_does_not_blow_up() {
        let mut html = String::from("<table>");
        for i in 0..400 {
            html.push_str(&format!(
                "<tr><td><div><span><a href='/t/{i}'>x</a></span></div></td><td>{i}</td></tr>"
            ));
        }
        html.push_str("</table>");
        let doc = Document::parse_html(&html);
        let rows = select_all(
            &doc,
            doc.root(),
            "tr:has(td:has(div span a[href^=\"/t/\"])):not(:has(b))",
        )
        .unwrap();
        assert_eq!(rows.len(), 400);
        let n = select_all(&doc, doc.root(), "body *:contains(\"39\")").unwrap();
        assert!(!n.is_empty());
    }

    #[test]
    fn descendant_chains_over_deep_nesting_stay_fast() {
        // The shape of `div[id^="details-"] div div img`, over 4,000 nested
        // elements: each element's ancestors are walked once, not once per
        // element below them.
        let depth = 4000;
        let mut html = String::from("<form id=\"details-1\">");
        for _ in 0..depth {
            html.push_str("<div><a href=x>a</a>");
        }
        html.push_str("<img src=y>");
        for _ in 0..depth {
            html.push_str("</div>");
        }
        html.push_str("</form>");
        let doc = Document::parse_html(&html);
        let started = std::time::Instant::now();
        let found = query_selector_all(&doc, doc.root(), &Selector::parse("form div div a").unwrap());
        assert_eq!(found.len(), depth - 1);
        let found = query_selector_all(
            &doc,
            doc.root(),
            &Selector::parse("[id^=\"details-\"] div div img").unwrap(),
        );
        assert_eq!(found.len(), 1);
        let none = query_selector_all(&doc, doc.root(), &Selector::parse("table div div a").unwrap());
        assert!(none.is_empty());
        assert!(
            started.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }
}
