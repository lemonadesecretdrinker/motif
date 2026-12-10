//! Apple property lists in their XML form, which is what OmniGraffle
//! writes. Dictionaries keep their key order, so a file read and written
//! back diffs cleanly.

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Plist {
    Dict(Vec<(String, Plist)>),
    Array(Vec<Plist>),
    String(String),
    Integer(i64),
    Real(f64),
    Bool(bool),
    /// Base64 text, kept as written.
    Data(String),
    Date(String),
}

impl Plist {
    pub fn dict() -> Self {
        Plist::Dict(vec![])
    }

    pub fn get(&self, key: &str) -> Option<&Plist> {
        match self {
            Plist::Dict(d) => d.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Plist::String(s) => Some(s),
            _ => None,
        }
    }

    /// A number, whether written as an integer, a real or a string.
    pub fn num(&self, key: &str) -> Option<f64> {
        match self.get(key)? {
            Plist::Integer(i) => Some(*i as f64),
            Plist::Real(r) => Some(*r),
            Plist::String(s) => s.trim().parse().ok(),
            Plist::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            _ => None,
        }
    }

    /// A flag, written as a boolean, `YES`/`NO` or a number.
    pub fn flag(&self, key: &str) -> Option<bool> {
        match self.get(key)? {
            Plist::Bool(b) => Some(*b),
            Plist::String(s) => Some(matches!(s.as_str(), "YES" | "yes" | "true" | "1")),
            Plist::Integer(i) => Some(*i != 0),
            _ => None,
        }
    }

    pub fn array(&self, key: &str) -> &[Plist] {
        match self.get(key) {
            Some(Plist::Array(a)) => a,
            _ => &[],
        }
    }

    pub fn entries(&self) -> &[(String, Plist)] {
        match self {
            Plist::Dict(d) => d,
            _ => &[],
        }
    }

    /// Add a key (or replace it), keeping order.
    pub fn set(&mut self, key: &str, value: Plist) {
        if let Plist::Dict(d) = self {
            match d.iter_mut().find(|(k, _)| k == key) {
                Some((_, v)) => *v = value,
                None => d.push((key.to_string(), value)),
            }
        }
    }

    pub fn with(mut self, key: &str, value: Plist) -> Self {
        self.set(key, value);
        self
    }

    pub fn s(v: impl Into<String>) -> Plist {
        Plist::String(v.into())
    }

    /// The value as plain text, for key/value data shown to people.
    pub fn text(&self) -> String {
        match self {
            Plist::String(s) | Plist::Date(s) | Plist::Data(s) => s.clone(),
            Plist::Integer(i) => i.to_string(),
            Plist::Real(r) => r.to_string(),
            Plist::Bool(b) => b.to_string(),
            Plist::Array(a) => a.iter().map(Plist::text).collect::<Vec<_>>().join(", "),
            Plist::Dict(_) => String::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PlistError {
    #[error("not a property list: {0}")]
    Xml(String),
    #[error("a binary property list; save the file from OmniGraffle as XML")]
    Binary,
    #[error("the property list ends early")]
    Truncated,
}

/// Read an XML property list.
pub fn parse(bytes: &[u8]) -> Result<Plist, PlistError> {
    if bytes.starts_with(b"bplist") {
        return Err(PlistError::Binary);
    }
    let mut r = Reader::from_reader(bytes);
    r.config_mut().trim_text(false);
    let mut buf = vec![];
    // Find the first value inside <plist>.
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.name().as_ref() != b"plist" => {
                let e = e.into_owned();
                return value(&mut r, &e);
            }
            Ok(Event::Empty(e)) => return Ok(empty(&e)),
            Ok(Event::Eof) => return Err(PlistError::Truncated),
            Err(e) => return Err(PlistError::Xml(e.to_string())),
            _ => {}
        }
        buf.clear();
    }
}

fn empty(e: &BytesStart) -> Plist {
    match e.name().as_ref() {
        b"true" => Plist::Bool(true),
        b"false" => Plist::Bool(false),
        b"dict" => Plist::Dict(vec![]),
        b"array" => Plist::Array(vec![]),
        b"integer" => Plist::Integer(0),
        b"real" => Plist::Real(0.0),
        b"data" => Plist::Data(String::new()),
        _ => Plist::String(String::new()),
    }
}

/// The text up to the end tag of the element just started.
fn text(r: &mut Reader<&[u8]>) -> Result<String, PlistError> {
    let mut out = String::new();
    let mut buf = vec![];
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Text(t)) => {
                let raw = String::from_utf8_lossy(t.as_ref()).into_owned();
                out.push_str(&unescape(&raw));
            }
            Ok(Event::CData(t)) => out.push_str(&String::from_utf8_lossy(t.as_ref())),
            Ok(Event::GeneralRef(g)) => {
                let name = String::from_utf8_lossy(g.as_ref()).into_owned();
                out.push_str(&unescape(&format!("&{name};")));
            }
            Ok(Event::End(_)) => return Ok(out),
            Ok(Event::Eof) => return Err(PlistError::Truncated),
            Err(e) => return Err(PlistError::Xml(e.to_string())),
            _ => {}
        }
        buf.clear();
    }
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let Some(end) = after.find(';') else {
            out.push_str(after);
            return out;
        };
        let name = &after[1..end];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n if n.starts_with("#x") => u32::from_str_radix(&n[2..], 16)
                .ok()
                .and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => out.push(c),
            None => out.push_str(&after[..=end]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn value(r: &mut Reader<&[u8]>, start: &BytesStart) -> Result<Plist, PlistError> {
    Ok(match start.name().as_ref() {
        b"dict" => {
            let mut d = vec![];
            let mut key: Option<String> = None;
            let mut buf = vec![];
            loop {
                match r.read_event_into(&mut buf) {
                    Ok(Event::Start(e)) => {
                        let e = e.into_owned();
                        if e.name().as_ref() == b"key" {
                            key = Some(text(r)?);
                        } else {
                            let v = value(r, &e)?;
                            d.push((key.take().unwrap_or_default(), v));
                        }
                    }
                    Ok(Event::Empty(e)) => {
                        if e.name().as_ref() == b"key" {
                            key = Some(String::new());
                        } else {
                            d.push((key.take().unwrap_or_default(), empty(&e)));
                        }
                    }
                    Ok(Event::End(_)) => break,
                    Ok(Event::Eof) => return Err(PlistError::Truncated),
                    Err(e) => return Err(PlistError::Xml(e.to_string())),
                    _ => {}
                }
                buf.clear();
            }
            Plist::Dict(d)
        }
        b"array" => {
            let mut a = vec![];
            let mut buf = vec![];
            loop {
                match r.read_event_into(&mut buf) {
                    Ok(Event::Start(e)) => {
                        let e = e.into_owned();
                        a.push(value(r, &e)?);
                    }
                    Ok(Event::Empty(e)) => a.push(empty(&e)),
                    Ok(Event::End(_)) => break,
                    Ok(Event::Eof) => return Err(PlistError::Truncated),
                    Err(e) => return Err(PlistError::Xml(e.to_string())),
                    _ => {}
                }
                buf.clear();
            }
            Plist::Array(a)
        }
        b"integer" => {
            let t = text(r)?;
            let t = t.trim();
            t.parse()
                .map(Plist::Integer)
                .or_else(|_| t.parse().map(Plist::Real))
                .unwrap_or(Plist::Integer(0))
        }
        b"real" => Plist::Real(text(r)?.trim().parse().unwrap_or(0.0)),
        b"data" => Plist::Data(text(r)?.split_whitespace().collect()),
        b"date" => Plist::Date(text(r)?),
        b"true" => {
            text(r)?;
            Plist::Bool(true)
        }
        b"false" => {
            text(r)?;
            Plist::Bool(false)
        }
        _ => Plist::String(text(r)?),
    })
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c if (c as u32) < 0x20 && !matches!(c, '\n' | '\r' | '\t') => {}
            c => out.push(c),
        }
    }
    out
}

/// Write an XML property list, tab-indented as Apple's tools do.
pub fn write(v: &Plist) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n",
    );
    put(&mut s, v, 0);
    s.push_str("</plist>\n");
    s
}

fn put(s: &mut String, v: &Plist, depth: usize) {
    let pad = "\t".repeat(depth);
    match v {
        Plist::Dict(d) if d.is_empty() => {
            let _ = writeln!(s, "{pad}<dict/>");
        }
        Plist::Dict(d) => {
            let _ = writeln!(s, "{pad}<dict>");
            for (k, v) in d {
                let _ = writeln!(s, "{pad}\t<key>{}</key>", esc(k));
                put(s, v, depth + 1);
            }
            let _ = writeln!(s, "{pad}</dict>");
        }
        Plist::Array(a) if a.is_empty() => {
            let _ = writeln!(s, "{pad}<array/>");
        }
        Plist::Array(a) => {
            let _ = writeln!(s, "{pad}<array>");
            for v in a {
                put(s, v, depth + 1);
            }
            let _ = writeln!(s, "{pad}</array>");
        }
        Plist::String(t) => {
            let _ = writeln!(s, "{pad}<string>{}</string>", esc(t));
        }
        Plist::Integer(i) => {
            let _ = writeln!(s, "{pad}<integer>{i}</integer>");
        }
        Plist::Real(r) => {
            let _ = writeln!(s, "{pad}<real>{r}</real>");
        }
        Plist::Bool(true) => {
            let _ = writeln!(s, "{pad}<true/>");
        }
        Plist::Bool(false) => {
            let _ = writeln!(s, "{pad}<false/>");
        }
        Plist::Data(d) => {
            let _ = writeln!(s, "{pad}<data>{d}</data>");
        }
        Plist::Date(d) => {
            let _ = writeln!(s, "{pad}<date>{}</date>", esc(d));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_back() {
        let v = Plist::dict()
            .with("Name", Plist::s("A & <B>"))
            .with("N", Plist::Integer(3))
            .with("R", Plist::Real(1.5))
            .with("Yes", Plist::Bool(true))
            .with(
                "List",
                Plist::Array(vec![Plist::s("x"), Plist::dict(), Plist::Array(vec![])]),
            );
        let text = write(&v);
        assert_eq!(parse(text.as_bytes()).unwrap(), v);
    }

    #[test]
    fn reads_entities_and_empty_strings() {
        let src = "<plist version=\"1.0\"><dict><key>T</key><string>{\\rtf1 a&#x2019;b &amp; c}</string><key>E</key><string/></dict></plist>";
        let v = parse(src.as_bytes()).unwrap();
        assert_eq!(v.str("T"), Some("{\\rtf1 a\u{2019}b & c}"));
        assert_eq!(v.str("E"), Some(""));
    }
}
