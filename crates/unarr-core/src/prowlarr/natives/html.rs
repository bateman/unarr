//! What the HTML scrapers among the native classes use of AngleSharp:
//! a page parsed once (`HtmlParser.ParseDocument`), `QuerySelector`,
//! `QuerySelectorAll`, `TextContent`, `GetAttribute`, on the DOM and
//! selectors ported for the Cardigann engine (`cardigann::dom`, `css`).

use crate::prowlarr::cardigann::css;
pub use crate::prowlarr::cardigann::dom::{Document, NodeId};

/// A parsed page.
pub struct Page {
    pub doc: Document,
}

impl Page {
    /// `new HtmlParser().ParseDocument(html)`.
    pub fn parse(html: &str) -> Page {
        Page {
            doc: Document::parse_html(html),
        }
    }

    pub fn root(&self) -> NodeId {
        self.doc.root()
    }

    /// `QuerySelector`: the first match under `scope`; a selector that
    /// does not parse matches nothing.
    pub fn q(&self, scope: NodeId, selector: &str) -> Option<NodeId> {
        css::select_first(&self.doc, scope, selector).ok().flatten()
    }

    /// `QuerySelectorAll`.
    pub fn qa(&self, scope: NodeId, selector: &str) -> Vec<NodeId> {
        css::Selector::parse(selector)
            .map(|sel| css::query_selector_all(&self.doc, scope, &sel))
            .unwrap_or_default()
    }

    /// `TextContent`.
    pub fn text(&self, id: NodeId) -> String {
        self.doc.text_content(id)
    }

    /// `QuerySelector(selector)?.TextContent`.
    pub fn q_text(&self, scope: NodeId, selector: &str) -> Option<String> {
        self.q(scope, selector).map(|n| self.text(n))
    }

    /// `GetAttribute(name)`.
    pub fn attr(&self, id: NodeId, name: &str) -> Option<String> {
        self.doc.attr(id, name).map(str::to_string)
    }

    /// `QuerySelector(selector)?.GetAttribute(name)`.
    pub fn q_attr(&self, scope: NodeId, selector: &str, name: &str) -> Option<String> {
        self.q(scope, selector).and_then(|n| self.attr(n, name))
    }

    /// `Children`: the element children.
    pub fn children(&self, id: NodeId) -> Vec<NodeId> {
        self.doc.element_children(id).collect()
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.doc.parent_element(id)
    }

    pub fn next(&self, id: NodeId) -> Option<NodeId> {
        self.doc.next_element_sibling(id)
    }

    pub fn previous(&self, id: NodeId) -> Option<NodeId> {
        self.doc.previous_element_sibling(id)
    }

    /// `ClassList.Contains(name)`.
    pub fn has_class(&self, id: NodeId, name: &str) -> bool {
        self.attr(id, "class")
            .is_some_and(|c| c.split_ascii_whitespace().any(|x| x == name))
    }

    /// `Matches(selector)`.
    pub fn matches(&self, id: NodeId, selector: &str) -> bool {
        css::Selector::parse(selector).is_ok_and(|sel| css::matches(&self.doc, id, &sel))
    }

    /// `OuterHtml`.
    pub fn outer_html(&self, id: NodeId) -> String {
        self.doc.outer_html(id)
    }

    pub fn local_name(&self, id: NodeId) -> String {
        self.doc.local_name(id).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_answers_the_selectors_the_scrapers_ask() {
        let p = Page::parse(
            r#"<table id="t"><tr class="row x"><td><a href="/d?id=1">One</a></td><td>2 GB</td></tr></table>"#,
        );
        let rows = p.qa(p.root(), "table#t tr.row");
        assert_eq!(rows.len(), 1);
        assert_eq!(
            p.q_attr(rows[0], "a[href^=\"/d\"]", "href").as_deref(),
            Some("/d?id=1")
        );
        assert_eq!(p.q_text(rows[0], "td:nth-of-type(2)").as_deref(), Some("2 GB"));
        assert!(p.has_class(rows[0], "x"));
        assert_eq!(p.children(rows[0]).len(), 2);
    }
}
