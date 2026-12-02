//! A small XML tree: enough to read and write Archi files faithfully.

use quick_xml::events::attributes::Attribute;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::name::QName;
use quick_xml::{Reader, Writer};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// The qualified name as written, e.g. `archimate:model` or `child`.
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
    /// Text content, for elements that hold text rather than children.
    pub text: Option<String>,
}

impl Node {
    pub fn new(name: impl Into<String>) -> Self {
        Node {
            name: name.into(),
            attrs: vec![],
            children: vec![],
            text: None,
        }
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Add an attribute (builder style).
    pub fn with(mut self, key: &str, value: impl Into<String>) -> Self {
        self.set(key, value);
        self
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        self.attrs.push((key.to_string(), value.into()));
    }

    pub fn text_node(name: &str, text: &str) -> Self {
        Node {
            text: Some(text.to_string()),
            ..Node::new(name)
        }
    }
}

pub fn parse(bytes: &[u8]) -> Result<Node, String> {
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Node> = vec![];
    let mut root = None;
    let mut buf = Vec::new();
    loop {
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| format!("XML error at byte {}: {e}", reader.buffer_position()))?;
        match event {
            Event::Start(e) => stack.push(start(&e)?),
            Event::Empty(e) => {
                let node = start(&e)?;
                close(node, &mut stack, &mut root)?;
            }
            Event::End(_) => {
                let node = stack.pop().ok_or("unbalanced end tag")?;
                close(node, &mut stack, &mut root)?;
            }
            Event::Text(t) => {
                let raw = t.decode().map_err(|e| e.to_string())?;
                let text = quick_xml::escape::unescape(&raw).map_err(|e| e.to_string())?;
                append(&mut stack, &text);
            }
            Event::GeneralRef(r) => {
                let name = r.decode().map_err(|e| e.to_string())?;
                let entity = format!("&{name};");
                let text = quick_xml::escape::unescape(&entity).map_err(|e| e.to_string())?;
                append(&mut stack, &text);
            }
            Event::CData(t) => {
                let text = String::from_utf8_lossy(&t).into_owned();
                append(&mut stack, &text);
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if !stack.is_empty() {
        return Err("the document ends inside an element".into());
    }
    root.ok_or_else(|| "no root element".into())
}

fn start(e: &BytesStart) -> Result<Node, String> {
    let mut node = Node::new(String::from_utf8_lossy(e.name().as_ref()).into_owned());
    for a in e.attributes() {
        let a = a.map_err(|e| e.to_string())?;
        let key = String::from_utf8_lossy(a.key.as_ref()).into_owned();
        let value = a.unescape_value().map_err(|e| e.to_string())?.into_owned();
        node.attrs.push((key, value));
    }
    Ok(node)
}

fn append(stack: &mut [Node], text: &str) {
    if let Some(top) = stack.last_mut() {
        top.text.get_or_insert_with(String::new).push_str(text);
    }
}

fn close(mut node: Node, stack: &mut [Node], root: &mut Option<Node>) -> Result<(), String> {
    // Whitespace between child elements is layout, not content.
    if !node.children.is_empty() && node.text.as_deref().is_some_and(|t| t.trim().is_empty()) {
        node.text = None;
    }
    match stack.last_mut() {
        Some(parent) => parent.children.push(node),
        None if root.is_none() => *root = Some(node),
        None => return Err("more than one root element".into()),
    }
    Ok(())
}

/// Write a document the way Archi does: UTF-8 declaration, two-space indent.
pub fn write(root: &Node) -> Vec<u8> {
    let mut w = Writer::new_with_indent(Vec::new(), b' ', 2);
    w.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))
        .expect("writing to memory");
    write_node(&mut w, root);
    let mut out = w.into_inner();
    out.push(b'\n');
    out
}

fn write_node(w: &mut Writer<Vec<u8>>, node: &Node) {
    let mut start = BytesStart::new(node.name.as_str());
    for (k, v) in &node.attrs {
        start.push_attribute(Attribute {
            key: QName(k.as_bytes()),
            value: escape(v, true).into_bytes().into(),
        });
    }
    if node.children.is_empty() && node.text.is_none() {
        w_event(w, Event::Empty(start));
        return;
    }
    w_event(w, Event::Start(start));
    if let Some(t) = &node.text {
        w_event(w, Event::Text(BytesText::from_escaped(escape(t, false))));
    }
    for c in &node.children {
        write_node(w, c);
    }
    w_event(w, Event::End(BytesEnd::new(node.name.as_str())));
}

fn w_event(w: &mut Writer<Vec<u8>>, e: Event) {
    w.write_event(e).expect("writing to memory");
}

/// Escape text. In attributes, line breaks and tabs are escaped too, as XML
/// would otherwise normalise them to spaces on reading; carriage returns are
/// always escaped so they survive line-ending normalisation.
fn escape(v: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(v.len());
    for ch in v.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\n' if attribute => out.push_str("&#xA;"),
            '\t' if attribute => out.push_str("&#x9;"),
            '\r' => out.push_str("&#xD;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_attributes_survive_a_round_trip() {
        let doc = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<a x=\"1 &amp; 2&#xA;three\">\n  <b>Tom &amp; Jerry&#xD;\nline</b>\n  <c/>\n</a>\n";
        let n = parse(doc.as_bytes()).unwrap();
        assert_eq!(n.attr("x"), Some("1 & 2\nthree"));
        assert_eq!(n.children[0].text.as_deref(), Some("Tom & Jerry\r\nline"));
        assert_eq!(n.text, None);
        assert_eq!(parse(&write(&n)).unwrap(), n);
    }
}
