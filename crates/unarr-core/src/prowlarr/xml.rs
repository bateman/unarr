//! The XML Prowlarr writes, as `System.Xml.Linq` prints it: a declaration
//! line, then the document indented by two spaces, an empty element as
//! `<name />`, an element whose text is empty as `<name></name>`.

/// An element: its name (with its prefix), attributes and content.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Element>,
    /// `Some("")` prints `<name></name>`; `None` with no children `<name />`.
    text: Option<String>,
}

impl Element {
    pub fn new(name: &str) -> Element {
        Element {
            name: name.to_string(),
            ..Element::default()
        }
    }

    pub fn attr(mut self, name: &str, value: impl ToString) -> Element {
        self.attributes.push((name.to_string(), value.to_string()));
        self
    }

    pub fn attr_opt(self, name: &str, value: Option<impl ToString>) -> Element {
        match value {
            Some(v) => self.attr(name, v),
            None => self,
        }
    }

    pub fn text(mut self, text: impl ToString) -> Element {
        self.text = Some(text.to_string());
        self
    }

    pub fn text_opt(mut self, text: Option<impl ToString>) -> Element {
        self.text = text.map(|t| t.to_string());
        self
    }

    pub fn child(mut self, child: Element) -> Element {
        self.children.push(child);
        self
    }

    pub fn child_opt(self, child: Option<Element>) -> Element {
        match child {
            Some(c) => self.child(c),
            None => self,
        }
    }

    pub fn children(mut self, children: impl IntoIterator<Item = Element>) -> Element {
        self.children.extend(children);
        self
    }

    /// `xdoc.Declaration + Environment.NewLine + xdoc`.
    pub fn document(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        self.write(&mut out, 0);
        out
    }

    fn write(&self, out: &mut String, depth: usize) {
        out.push('<');
        out.push_str(&self.name);
        for (name, value) in &self.attributes {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            escape_attribute(out, value);
            out.push('"');
        }
        if self.children.is_empty() {
            match &self.text {
                None => out.push_str(" />"),
                Some(text) => {
                    out.push('>');
                    escape_text(out, text);
                    out.push_str("</");
                    out.push_str(&self.name);
                    out.push('>');
                }
            }
            return;
        }
        out.push('>');
        if let Some(text) = &self.text {
            // Mixed content is printed on one line, as XLinq does.
            escape_text(out, text);
            for child in &self.children {
                child.write(out, depth + 1);
            }
        } else {
            for child in &self.children {
                out.push('\n');
                indent(out, depth + 1);
                child.write(out, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn escape_text(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

fn escape_attribute(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            '\t' => out.push_str("&#x9;"),
            c => out.push(c),
        }
    }
}

/// `NewznabController.CreateErrorXML`.
pub fn error(code: u16, description: &str) -> String {
    Element::new("error")
        .attr("code", code)
        .attr("description", description)
        .document()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_as_xlinq_does() {
        let doc = Element::new("rss")
            .attr("version", "1.0")
            .child(Element::new("title").text("A & B"))
            .child(Element::new("empty"))
            .child(Element::new("blank").text(""))
            .child(Element::new("mixed").attr("id", 1).text("x"));
        assert_eq!(
            doc.document(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"1.0\">\n  <title>A &amp; B</title>\n  <empty />\n  <blank></blank>\n  <mixed id=\"1\">x</mixed>\n</rss>"
        );
    }

    #[test]
    fn an_error_is_one_element() {
        assert_eq!(
            error(200, "Missing parameter (t)"),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<error code=\"200\" description=\"Missing parameter (t)\" />"
        );
    }
}
