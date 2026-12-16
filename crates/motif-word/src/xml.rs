//! Small, careful edits to WordprocessingML text. A template is the
//! author's file: Motif changes only what it must and keeps the rest byte
//! for byte.

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The value of `name="..."` in a start tag.
pub fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let i = tag.find(&key)? + key.len();
    let j = tag[i..].find('"')?;
    Some(&tag[i..i + j])
}

/// Where a start tag ends (the index after its `>`).
pub fn tag_end(s: &str, from: usize) -> Option<usize> {
    s[from..].find('>').map(|i| from + i + 1)
}

/// True when `s[i..]` starts an element named exactly `name` (so `w:p`
/// does not match `w:pPr`).
pub fn opens(s: &str, i: usize, name: &str) -> bool {
    let rest = &s[i..];
    rest.starts_with('<')
        && rest[1..].starts_with(name)
        && matches!(
            rest.as_bytes().get(1 + name.len()),
            Some(b' ' | b'>' | b'/' | b'\n' | b'\r' | b'\t')
        )
}

/// One style in styles.xml.
#[derive(Clone, Debug)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub xml: String,
}

pub fn styles(xml: &str) -> Vec<Style> {
    let mut out = vec![];
    let mut at = 0;
    while let Some(i) = xml[at..].find("<w:style ").map(|i| at + i) {
        let Some(end) = xml[i..]
            .find("</w:style>")
            .map(|j| i + j + "</w:style>".len())
        else {
            break;
        };
        let chunk = &xml[i..end];
        let head_end = tag_end(chunk, 0).unwrap_or(chunk.len());
        let head = &chunk[..head_end];
        let name = chunk
            .find("<w:name ")
            .and_then(|n| tag_end(chunk, n).map(|e| &chunk[n..e]))
            .and_then(|t| attr(t, "w:val"))
            .unwrap_or_default();
        out.push(Style {
            id: attr(head, "w:styleId").unwrap_or_default().to_string(),
            name: name.to_string(),
            kind: attr(head, "w:type").unwrap_or("paragraph").to_string(),
            xml: chunk.to_string(),
        });
        at = end;
    }
    out
}

/// Replace `{{key}}` markers in every paragraph of a part. Word splits
/// text into runs as it likes, so a paragraph holding a marker has its
/// text joined into its first run (that run's formatting wins).
pub fn fill_markers(xml: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    let paras = paragraphs(xml);
    let mut edits: Vec<(usize, usize, String)> = vec![];
    for p in &paras {
        let joined: String = p.texts.iter().map(|&(a, b)| &xml[a..b]).collect();
        if !joined.contains("{{") {
            continue;
        }
        let filled = replace_markers(&joined, value);
        if filled == joined {
            continue;
        }
        for (k, &(a, b)) in p.texts.iter().enumerate() {
            edits.push((
                a,
                b,
                if k == 0 {
                    filled.clone()
                } else {
                    String::new()
                },
            ));
        }
    }
    apply(xml, edits)
}

fn replace_markers(s: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("{{") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        match after.find("}}") {
            Some(j) => {
                let key = after[..j].trim().to_ascii_lowercase();
                match value(&key) {
                    Some(v) => out.push_str(&esc(&v)),
                    None => out.push_str(&rest[i..i + 2 + j + 2]),
                }
                rest = &after[j + 2..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Apply (start, end, replacement) edits that do not overlap.
pub fn apply(xml: &str, mut edits: Vec<(usize, usize, String)>) -> String {
    edits.sort_by_key(|e| e.0);
    let mut out = String::with_capacity(xml.len());
    let mut at = 0;
    for (a, b, r) in edits {
        if a < at {
            continue;
        }
        out.push_str(&xml[at..a]);
        out.push_str(&r);
        at = b;
    }
    out.push_str(&xml[at..]);
    out
}

/// A paragraph: where it starts and ends, and the spans of its own text
/// (inside `<w:t>`), not that of paragraphs nested in it (text boxes).
#[derive(Clone, Debug)]
pub struct Para {
    pub start: usize,
    pub end: usize,
    pub texts: Vec<(usize, usize)>,
}

pub fn paragraphs(xml: &str) -> Vec<Para> {
    let mut out = vec![];
    let mut stack: Vec<Para> = vec![];
    let mut i = 0;
    let b = xml.as_bytes();
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        if opens(xml, i, "w:p") {
            let e = tag_end(xml, i).unwrap_or(xml.len());
            if xml[..e].ends_with("/>") {
                i = e;
                continue;
            }
            stack.push(Para {
                start: i,
                end: 0,
                texts: vec![],
            });
            i = e;
        } else if xml[i..].starts_with("</w:p>") {
            i += "</w:p>".len();
            if let Some(mut p) = stack.pop() {
                p.end = i;
                out.push(p);
            }
        } else if opens(xml, i, "w:t") {
            let e = tag_end(xml, i).unwrap_or(xml.len());
            if xml[..e].ends_with("/>") {
                i = e;
                continue;
            }
            let close = xml[e..].find("</w:t>").map(|j| e + j).unwrap_or(e);
            if let Some(p) = stack.last_mut() {
                p.texts.push((e, close));
            }
            i = close;
        } else {
            i += 1;
        }
    }
    out.sort_by_key(|p| p.start);
    out
}

/// The text of a paragraph, escaped as in the file.
pub fn para_text(xml: &str, p: &Para) -> String {
    p.texts.iter().map(|&(a, b)| &xml[a..b]).collect()
}

/// Add `xmlns:prefix="uri"` to the root element when it is missing.
pub fn ensure_ns(xml: &str, root: &str, prefix: &str, uri: &str) -> String {
    let Some(i) = xml.find(&format!("<{root}")) else {
        return xml.to_string();
    };
    let Some(e) = tag_end(xml, i) else {
        return xml.to_string();
    };
    if xml[i..e].contains(&format!("xmlns:{prefix}=")) {
        return xml.to_string();
    }
    let at = i + 1 + root.len();
    format!("{} xmlns:{prefix}=\"{uri}\"{}", &xml[..at], &xml[at..])
}

/// Insert `add` into a settings part at its place in the schema's order,
/// before the first of `before` that is there.
pub fn insert_before_any(xml: &str, add: &str, before: &[&str], close: &str) -> String {
    let at = before
        .iter()
        .filter_map(|t| {
            let mut from = 0;
            while let Some(i) = xml[from..].find(t).map(|i| from + i) {
                if opens(xml, i, &t[1..]) {
                    return Some(i);
                }
                from = i + 1;
            }
            None
        })
        .min()
        .or_else(|| xml.rfind(close));
    match at {
        Some(i) => format!("{}{add}{}", &xml[..i], &xml[i..]),
        None => xml.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_split_over_runs_are_filled() {
        let xml = r#"<w:p><w:r><w:t>{{ti</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve">tle}} v{{version}}</w:t></w:r></w:p><w:p><w:r><w:t>{{unknown}}</w:t></w:r></w:p>"#;
        let out = fill_markers(xml, &|k| match k {
            "title" => Some("Claims & payments".into()),
            "version" => Some("0.3".into()),
            _ => None,
        });
        assert!(
            out.contains("<w:t>Claims &amp; payments v0.3</w:t>"),
            "{out}"
        );
        assert!(out.contains("{{unknown}}"));
    }

    #[test]
    fn nested_paragraphs_keep_their_own_text() {
        let xml = "<w:p><w:r><w:t>a</w:t></w:r><w:r><w:txbxContent><w:p><w:r><w:t>b</w:t></w:r></w:p></w:txbxContent></w:r><w:pPr/></w:p>";
        let ps = paragraphs(xml);
        assert_eq!(ps.len(), 2);
        assert_eq!(para_text(xml, &ps[0]), "a");
        assert_eq!(para_text(xml, &ps[1]), "b");
    }
}
