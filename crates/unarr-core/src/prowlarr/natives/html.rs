//! What the HTML scrapers among the native classes use of AngleSharp:
//! a page parsed once (`HtmlParser.ParseDocument`), `QuerySelector`,
//! `QuerySelectorAll`, `TextContent`, `GetAttribute`, on the DOM and
//! selectors ported for the Cardigann engine (`cardigann::dom`, `css`).

use super::ParseError;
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

    /// `OuterHtml`.
    pub fn outer_html(&self, id: NodeId) -> String {
        self.doc.outer_html(id)
    }
}

/// A selector that has to match (`QuerySelector(..).X` throws otherwise).
pub fn must(page: &Page, scope: NodeId, selector: &str) -> Result<NodeId, ParseError> {
    page.q(scope, selector)
        .ok_or_else(|| ParseError::Other("Object reference not set to an instance of an object.".into()))
}

/// `Children[i]`.
pub fn child(page: &Page, id: NodeId, i: usize) -> Result<NodeId, ParseError> {
    page.children(id).get(i).copied().ok_or_else(|| {
        ParseError::Other(
            "Index was out of range. Must be non-negative and less than the size of the collection. (Parameter 'index')"
                .into(),
        )
    })
}

/// `InnerHtml` of an element, as its outer HTML without the tags around it.
pub fn inner_html(page: &Page, id: NodeId) -> String {
    let outer = page.outer_html(id);
    let start = outer.find('>').map_or(0, |i| i + 1);
    let end = outer.rfind("</").filter(|e| *e >= start).unwrap_or(outer.len());
    outer[start..end].to_string()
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
        assert_eq!(p.children(rows[0]).len(), 2);
    }
}
