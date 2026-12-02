//! An arena DOM for the Cardigann engine.
//!
//! Prowlarr parses search pages with AngleSharp's `HtmlParser` (or `XmlParser`
//! for XML responses) and then queries and edits the tree. This module keeps
//! the parts of that DOM the engine relies on: element names, attributes in
//! source order, text and comment nodes, sibling navigation, `TextContent`,
//! HTML serialization and the two mutations the engine performs (removing
//! nodes and moving child nodes into another row).
//!
//! HTML goes through html5ever, which implements the same WHATWG tree
//! construction as AngleSharp (implied `tbody`, `html`/`head`/`body`, misnested
//! tags). XML goes through roxmltree. Like AngleSharp.Xml, an element written
//! `prefix:local` gets `local` as its local name; the qualified name is kept
//! for serialization and for the `*-of-type` pseudo-classes, which compare
//! qualified names. Attributes keep the name as written (`prefix:local`).

use std::fmt::Write as _;

use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// Index of a node in a [`Document`]. Ids stay valid for the life of the
/// document, also for nodes that have been detached.
pub type NodeId = usize;

/// An attribute, with its name and value as the parser produced them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attr {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone)]
struct ElementData {
    /// Local name: lowercased by the parser for HTML, as written for XML.
    local: String,
    /// Qualified name (`prefix:local` when a prefix was written).
    qname: String,
    attrs: Vec<Attr>,
}

#[derive(Debug, Clone)]
enum NodeKind {
    Document,
    Element(ElementData),
    Text(String),
    Comment(String),
}

#[derive(Debug, Clone)]
struct Node {
    parent: Option<NodeId>,
    /// Position in the parent's child list, kept up to date on mutation.
    index: usize,
    children: Vec<NodeId>,
    kind: NodeKind,
}

/// A parsed HTML or XML document.
#[derive(Debug, Clone)]
pub struct Document {
    nodes: Vec<Node>,
    is_html: bool,
}

const ROOT: NodeId = 0;

/// Elements whose text children are serialized without escaping.
const RAW_TEXT: &[&str] = &[
    "style",
    "script",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
];

/// Elements serialized without an end tag.
const VOID: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input", "keygen",
    "link", "meta", "param", "source", "track", "wbr",
];

impl Document {
    fn empty(is_html: bool) -> Self {
        Document {
            nodes: vec![Node {
                parent: None,
                index: 0,
                children: Vec::new(),
                kind: NodeKind::Document,
            }],
            is_html,
        }
    }

    fn push(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        let id = self.nodes.len();
        let index = self.nodes[parent].children.len();
        self.nodes.push(Node {
            parent: Some(parent),
            index,
            children: Vec::new(),
            kind,
        });
        self.nodes[parent].children.push(id);
        id
    }

    /// Parses an HTML document the way a browser (and AngleSharp) does.
    /// Scripting is off, as in AngleSharp's default `HtmlParser`, so the
    /// content of `<noscript>` is parsed as markup.
    pub fn parse_html(html: &str) -> Document {
        let opts = html5ever::ParseOpts {
            tree_builder: html5ever::tree_builder::TreeBuilderOpts {
                scripting_enabled: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let dom = html5ever::parse_document(RcDom::default(), opts).one(html);
        let mut doc = Document::empty(true);
        let mut stack: Vec<(Handle, NodeId)> = dom
            .document
            .children
            .borrow()
            .iter()
            .rev()
            .map(|h| (h.clone(), ROOT))
            .collect();
        while let Some((handle, parent)) = stack.pop() {
            let kind = match &handle.data {
                NodeData::Element { name, attrs, .. } => {
                    let local = name.local.to_string();
                    let qname = match &name.prefix {
                        Some(p) => format!("{}:{}", p, local),
                        None => local.clone(),
                    };
                    let attrs = attrs
                        .borrow()
                        .iter()
                        .map(|a| Attr {
                            name: match &a.name.prefix {
                                Some(p) => format!("{}:{}", p, a.name.local),
                                None => a.name.local.to_string(),
                            },
                            value: a.value.to_string(),
                        })
                        .collect();
                    NodeKind::Element(ElementData { local, qname, attrs })
                }
                NodeData::Text { contents } => NodeKind::Text(contents.borrow().to_string()),
                NodeData::Comment { contents } => NodeKind::Comment(contents.to_string()),
                // Doctypes and processing instructions play no part in queries.
                _ => continue,
            };
            let id = doc.push(parent, kind);
            for child in handle.children.borrow().iter().rev() {
                stack.push((child.clone(), id));
            }
        }
        doc
    }

    /// Parses an XML document. Element and attribute names are case-sensitive
    /// here, as they are in AngleSharp.Xml, which also trims attribute values.
    /// Malformed XML is an error, as AngleSharp.Xml throws on it.
    pub fn parse_xml(xml: &str) -> Result<Document, String> {
        let opts = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
        let tree = roxmltree::Document::parse_with_options(xml, opts).map_err(|e| e.to_string())?;
        let mut doc = Document::empty(false);
        let mut stack: Vec<(roxmltree::Node, NodeId)> =
            tree.root().children().rev().map(|n| (n, ROOT)).collect();
        while let Some((node, parent)) = stack.pop() {
            let kind = if node.is_element() {
                let tag = node.tag_name();
                let local = tag.name().to_string();
                let qname = match tag.namespace().and_then(|ns| node.lookup_prefix(ns)) {
                    Some(p) if !p.is_empty() => format!("{}:{}", p, local),
                    _ => local.clone(),
                };
                let mut attrs: Vec<Attr> = node
                    .namespaces()
                    .filter(|ns| {
                        // Only the declarations written on this element.
                        node.parent_element().is_none_or(|p| {
                            p.namespaces()
                                .all(|pn| pn.name() != ns.name() || pn.uri() != ns.uri())
                        })
                    })
                    .map(|ns| Attr {
                        name: match ns.name() {
                            Some(p) => format!("xmlns:{}", p),
                            None => "xmlns".to_string(),
                        },
                        value: ns.uri().trim().to_string(),
                    })
                    .filter(|a| a.name != "xmlns:xml")
                    .collect();
                for a in node.attributes() {
                    let name = match a.namespace().and_then(|ns| node.lookup_prefix(ns)) {
                        Some(p) if !p.is_empty() => format!("{}:{}", p, a.name()),
                        _ => a.name().to_string(),
                    };
                    attrs.push(Attr {
                        name,
                        value: a.value().trim().to_string(),
                    });
                }
                NodeKind::Element(ElementData { local, qname, attrs })
            } else if node.is_text() {
                NodeKind::Text(node.text().unwrap_or_default().to_string())
            } else if node.is_comment() {
                NodeKind::Comment(node.text().unwrap_or_default().to_string())
            } else {
                continue;
            };
            let id = doc.push(parent, kind);
            for child in node.children().rev() {
                stack.push((child, id));
            }
        }
        Ok(doc)
    }

    /// True for a document parsed from HTML.
    pub fn is_html(&self) -> bool {
        self.is_html
    }

    /// The document node.
    pub fn root(&self) -> NodeId {
        ROOT
    }

    /// The first element child of the document node (AngleSharp
    /// `FirstElementChild` / `DocumentElement`).
    pub fn document_element(&self) -> Option<NodeId> {
        self.element_children(ROOT).next()
    }

    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.nodes[id].children
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].parent
    }

    /// The parent when it is an element (the document element has none).
    pub fn parent_element(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].parent.filter(|&p| self.is_element(p))
    }

    pub fn element_children(&self, id: NodeId) -> impl DoubleEndedIterator<Item = NodeId> + '_ {
        self.nodes[id]
            .children
            .iter()
            .copied()
            .filter(|&c| self.is_element(c))
    }

    pub fn previous_element_sibling(&self, id: NodeId) -> Option<NodeId> {
        let node = &self.nodes[id];
        let siblings = &self.nodes[node.parent?].children;
        siblings[..node.index]
            .iter()
            .rev()
            .copied()
            .find(|&s| self.is_element(s))
    }

    pub fn next_element_sibling(&self, id: NodeId) -> Option<NodeId> {
        let node = &self.nodes[id];
        let siblings = &self.nodes[node.parent?].children;
        siblings[node.index + 1..]
            .iter()
            .copied()
            .find(|&s| self.is_element(s))
    }

    pub fn is_element(&self, id: NodeId) -> bool {
        matches!(self.nodes[id].kind, NodeKind::Element(_))
    }

    pub fn is_text(&self, id: NodeId) -> bool {
        matches!(self.nodes[id].kind, NodeKind::Text(_))
    }

    pub fn is_comment(&self, id: NodeId) -> bool {
        matches!(self.nodes[id].kind, NodeKind::Comment(_))
    }

    /// The data of a text or comment node.
    pub fn node_text(&self, id: NodeId) -> Option<&str> {
        match &self.nodes[id].kind {
            NodeKind::Text(t) | NodeKind::Comment(t) => Some(t),
            _ => None,
        }
    }

    fn element(&self, id: NodeId) -> Option<&ElementData> {
        match &self.nodes[id].kind {
            NodeKind::Element(e) => Some(e),
            _ => None,
        }
    }

    /// The local name of an element, `""` for other nodes.
    pub fn local_name(&self, id: NodeId) -> &str {
        self.element(id).map_or("", |e| &e.local)
    }

    /// The qualified name (`prefix:local`) of an element, `""` for other nodes.
    pub fn qualified_name(&self, id: NodeId) -> &str {
        self.element(id).map_or("", |e| &e.qname)
    }

    /// An attribute value. Names are case-insensitive in HTML documents, as
    /// AngleSharp lowercases the name for HTML elements; exact in XML.
    pub fn attr(&self, id: NodeId, name: &str) -> Option<&str> {
        let e = self.element(id)?;
        let found = if self.is_html {
            e.attrs.iter().find(|a| a.name.eq_ignore_ascii_case(name))
        } else {
            e.attrs.iter().find(|a| a.name == name)
        };
        found.map(|a| a.value.as_str())
    }

    pub fn has_attr(&self, id: NodeId, name: &str) -> bool {
        self.attr(id, name).is_some()
    }

    /// All attributes of an element, in source order.
    pub fn attributes(&self, id: NodeId) -> &[Attr] {
        self.element(id).map_or(&[], |e| &e.attrs)
    }

    /// Visits the text nodes under `id` in document order until `f` returns
    /// true; returns whether it did.
    pub(crate) fn any_text(&self, id: NodeId, mut f: impl FnMut(&str) -> bool) -> bool {
        let mut stack: Vec<NodeId> = self.nodes[id].children.iter().rev().copied().collect();
        while let Some(n) = stack.pop() {
            match &self.nodes[n].kind {
                NodeKind::Text(t) => {
                    if f(t) {
                        return true;
                    }
                }
                NodeKind::Element(_) => stack.extend(self.nodes[n].children.iter().rev()),
                _ => {}
            }
        }
        false
    }

    /// The DOM `TextContent`: all descendant text, comments excluded. For the
    /// document node, AngleSharp returns null; the engine then reads the
    /// document element, so that is what this returns.
    pub fn text_content(&self, id: NodeId) -> String {
        match &self.nodes[id].kind {
            NodeKind::Text(t) | NodeKind::Comment(t) => t.clone(),
            NodeKind::Document => self
                .document_element()
                .map(|e| self.text_content(e))
                .unwrap_or_default(),
            NodeKind::Element(_) => {
                let mut out = String::new();
                self.any_text(id, |t| {
                    out.push_str(t);
                    false
                });
                out
            }
        }
    }

    /// True when the element is `id` or one of its descendants.
    pub fn is_inclusive_ancestor(&self, ancestor: NodeId, mut id: NodeId) -> bool {
        loop {
            if id == ancestor {
                return true;
            }
            match self.nodes[id].parent {
                Some(p) => id = p,
                None => return false,
            }
        }
    }

    /// Detaches a node from its parent, as DOM `Remove()` does.
    pub fn remove(&mut self, id: NodeId) {
        let Some(parent) = self.nodes[id].parent.take() else {
            return;
        };
        let index = self.nodes[id].index;
        self.nodes[parent].children.remove(index);
        for i in index..self.nodes[parent].children.len() {
            let c = self.nodes[parent].children[i];
            self.nodes[c].index = i;
        }
    }

    /// Moves the nodes, in order, to the end of `target`'s children, as DOM
    /// `Append` does. A node that contains `target` cannot be moved into it
    /// (the DOM throws); such nodes are skipped.
    pub fn append_children(&mut self, target: NodeId, ids: &[NodeId]) {
        for &id in ids {
            if id == ROOT || self.is_inclusive_ancestor(id, target) {
                continue;
            }
            self.remove(id);
            let index = self.nodes[target].children.len();
            self.nodes[target].children.push(id);
            let node = &mut self.nodes[id];
            node.parent = Some(target);
            node.index = index;
        }
    }

    fn is_html_element(&self, id: NodeId, names: &[&str]) -> bool {
        self.is_html && names.contains(&self.local_name(id))
    }

    /// The `type` of an `<input>`, lowercased, `"text"` when missing.
    pub fn input_type(&self, id: NodeId) -> String {
        match self.attr(id, "type") {
            Some(t) if !t.is_empty() => t.to_ascii_lowercase(),
            _ => "text".to_string(),
        }
    }

    /// AngleSharp's `IsDisabled()`: form controls are disabled by their own
    /// `disabled` attribute or by a disabled ancestor `<fieldset>` (unless they
    /// sit in its first `<legend>`); options by their attribute; `optgroup`,
    /// `menuitem` and `fieldset` only by a non-empty `disabled` attribute.
    pub fn is_disabled(&self, id: NodeId) -> bool {
        if self.is_html_element(id, &["button", "input", "select", "textarea"]) {
            self.has_attr(id, "disabled") || self.is_fieldset_disabled(id)
        } else if self.is_html_element(id, &["option"]) {
            self.has_attr(id, "disabled")
        } else if self.is_html_element(id, &["optgroup", "menuitem", "fieldset"]) {
            self.attr(id, "disabled").is_some_and(|v| !v.is_empty())
        } else {
            false
        }
    }

    fn fieldset_property_disabled(&self, id: NodeId) -> bool {
        self.has_attr(id, "disabled") || self.is_fieldset_disabled(id)
    }

    fn is_fieldset_disabled(&self, id: NodeId) -> bool {
        let mut cur = self.parent_element(id);
        while let Some(f) = cur {
            if self.is_html_element(f, &["fieldset"]) && self.fieldset_property_disabled(f) {
                let legend = self
                    .children(f)
                    .iter()
                    .copied()
                    .find(|&c| self.is_html_element(c, &["legend"]));
                return legend.is_none_or(|l| !self.is_inclusive_ancestor(l, id));
            }
            cur = self.parent_element(f);
        }
        false
    }

    /// AngleSharp's `IsEnabled()`, the counterpart of [`Self::is_disabled`]
    /// for the elements that can be disabled; false for every other element.
    pub fn is_enabled(&self, id: NodeId) -> bool {
        if self.is_html_element(
            id,
            &[
                "button", "input", "select", "textarea", "option", "optgroup", "menuitem", "fieldset",
            ],
        ) {
            !self.is_disabled(id)
        } else {
            false
        }
    }

    /// AngleSharp's `IsChecked()`: a checkbox or radio `<input>` with a
    /// `checked` attribute, or an `<option>` with a `selected` attribute.
    pub fn is_checked(&self, id: NodeId) -> bool {
        if self.is_html_element(id, &["input"]) {
            let t = self.input_type(id);
            (t == "checkbox" || t == "radio") && self.has_attr(id, "checked")
        } else if self.is_html_element(id, &["option"]) {
            self.has_attr(id, "selected")
        } else {
            false
        }
    }

    /// HTML serialization of the node and its subtree.
    pub fn outer_html(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.serialize(id, true, &mut out);
        out
    }

    /// HTML serialization of the node's children.
    pub fn inner_html(&self, id: NodeId) -> String {
        let mut out = String::new();
        self.serialize(id, false, &mut out);
        out
    }

    /// The markup used in error messages (AngleSharp `ToHtmlPretty`); this
    /// port does not re-indent it.
    pub fn to_html_pretty(&self, id: NodeId) -> String {
        self.outer_html(id)
    }

    fn serialize(&self, id: NodeId, include_self: bool, out: &mut String) {
        enum Step {
            Open(NodeId),
            Close(NodeId),
        }
        let mut stack = Vec::new();
        if include_self {
            stack.push(Step::Open(id));
        } else {
            stack.extend(self.nodes[id].children.iter().rev().map(|&c| Step::Open(c)));
        }
        while let Some(step) = stack.pop() {
            match step {
                Step::Close(n) => {
                    let _ = write!(out, "</{}>", self.element(n).map_or("", |e| e.qname.as_str()));
                }
                Step::Open(n) => match &self.nodes[n].kind {
                    NodeKind::Document => {
                        stack.extend(self.nodes[n].children.iter().rev().map(|&c| Step::Open(c)));
                    }
                    NodeKind::Comment(t) => {
                        let _ = write!(out, "<!--{}-->", t);
                    }
                    NodeKind::Text(t) => {
                        let raw = self.is_html
                            && self.nodes[n]
                                .parent
                                .is_some_and(|p| self.is_html_element(p, RAW_TEXT));
                        if raw {
                            out.push_str(t);
                        } else {
                            escape(t, false, out);
                        }
                    }
                    NodeKind::Element(e) => {
                        out.push('<');
                        out.push_str(&e.qname);
                        for a in &e.attrs {
                            out.push(' ');
                            out.push_str(&a.name);
                            out.push_str("=\"");
                            escape(&a.value, true, out);
                            out.push('"');
                        }
                        let children = &self.nodes[n].children;
                        if self.is_html && VOID.contains(&e.local.as_str()) {
                            out.push('>');
                        } else if !self.is_html && children.is_empty() {
                            out.push_str(" />");
                        } else {
                            out.push('>');
                            stack.push(Step::Close(n));
                            stack.extend(children.iter().rev().map(|&c| Step::Open(c)));
                        }
                    }
                },
            }
        }
    }
}

fn escape(text: &str, attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            '"' if attribute => out.push_str("&quot;"),
            '<' if !attribute => out.push_str("&lt;"),
            '>' if !attribute => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(doc: &Document, name: &str) -> NodeId {
        (0..doc.nodes.len()).find(|&i| doc.local_name(i) == name).unwrap()
    }

    #[test]
    fn html_tree_has_implied_elements() {
        let doc = Document::parse_html("<table><tr><td>a</td><td>b</td></tr></table>");
        let html = doc.document_element().unwrap();
        assert_eq!(doc.local_name(html), "html");
        let tr = first(&doc, "tr");
        assert_eq!(doc.local_name(doc.parent_element(tr).unwrap()), "tbody");
        assert_eq!(doc.text_content(tr), "ab");
        assert_eq!(doc.text_content(doc.root()), "ab");
        assert!(doc.parent_element(html).is_none());
        assert_eq!(doc.parent(html), Some(doc.root()));
    }

    #[test]
    fn siblings_and_attributes() {
        let doc = Document::parse_html("<div><a HREF='x' class=c>1</a> text <b>2</b><!--c--></div>");
        let a = first(&doc, "a");
        let b = first(&doc, "b");
        assert_eq!(doc.next_element_sibling(a), Some(b));
        assert_eq!(doc.previous_element_sibling(b), Some(a));
        assert_eq!(doc.previous_element_sibling(a), None);
        assert_eq!(doc.attr(a, "href"), Some("x"));
        assert_eq!(doc.attr(a, "HREF"), Some("x"));
        assert_eq!(
            doc.attributes(a)[1],
            Attr {
                name: "class".into(),
                value: "c".into()
            }
        );
        let div = first(&doc, "div");
        assert_eq!(doc.text_content(div), "1 text 2");
        assert_eq!(doc.element_children(div).count(), 2);
    }

    #[test]
    fn serialization() {
        let doc =
            Document::parse_html("<p id=\"a&amp;b\">x &lt; y<br>&nbsp;<script>if (a<b) {}</script></p>");
        let p = first(&doc, "p");
        assert_eq!(
            doc.outer_html(p),
            "<p id=\"a&amp;b\">x &lt; y<br>&nbsp;<script>if (a<b) {}</script></p>"
        );
        assert_eq!(doc.inner_html(first(&doc, "script")), "if (a<b) {}");
    }

    #[test]
    fn remove_and_append() {
        let mut doc =
            Document::parse_html("<table><tr id=1><td>a</td></tr><tr id=2><td>b</td><td>c</td></tr></table>");
        let trs: Vec<_> = (0..doc.nodes.len())
            .filter(|&i| doc.local_name(i) == "tr")
            .collect();
        let moved = doc.children(trs[1]).to_vec();
        doc.append_children(trs[0], &moved);
        assert_eq!(doc.text_content(trs[0]), "abc");
        assert_eq!(doc.children(trs[1]).len(), 0);
        let last = *doc.children(trs[0]).last().unwrap();
        assert_eq!(doc.previous_element_sibling(last), Some(moved[0]));
        doc.remove(moved[0]);
        assert_eq!(doc.text_content(trs[0]), "ac");
        assert_eq!(doc.parent(moved[0]), None);
        assert_eq!(doc.previous_element_sibling(last), Some(doc.children(trs[0])[0]));
    }

    #[test]
    fn form_helpers() {
        let doc = Document::parse_html(
            "<form><input name=a disabled><input name=b type=CHECKBOX checked>\
             <fieldset disabled><legend><input name=c></legend><input name=d></fieldset>\
             <input name=e></form>",
        );
        let input = |n: &str| {
            (0..doc.nodes.len())
                .find(|&i| doc.attr(i, "name") == Some(n))
                .unwrap()
        };
        assert!(doc.is_disabled(input("a")));
        assert!(!doc.is_disabled(input("b")));
        assert!(doc.is_checked(input("b")));
        assert_eq!(doc.input_type(input("b")), "checkbox");
        assert_eq!(doc.input_type(input("a")), "text");
        assert!(!doc.is_disabled(input("c")));
        assert!(doc.is_disabled(input("d")));
        assert!(doc.is_enabled(input("e")));
        assert!(!doc.is_checked(input("e")));
    }

    #[test]
    fn xml_names() {
        let doc = Document::parse_xml(
            "<?xml version=\"1.0\"?><rss xmlns:torznab=\"http://torznab.com/schemas/2015/feed\">\
             <channel><item><title>T</title><torznab:attr name=\" seeders \" value=\"5\"/></item>\
             </channel></rss>",
        )
        .unwrap();
        let rss = doc.document_element().unwrap();
        assert_eq!(doc.local_name(rss), "rss");
        let attr = first(&doc, "attr");
        assert_eq!(doc.qualified_name(attr), "torznab:attr");
        assert_eq!(doc.attr(attr, "name"), Some("seeders"));
        assert_eq!(doc.attr(attr, "NAME"), None);
        assert_eq!(doc.text_content(first(&doc, "item")), "T");
        assert!(Document::parse_xml("<a><b></a>").is_err());
    }
}
