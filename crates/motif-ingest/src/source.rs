//! Reading documents into blocks: headings, paragraphs, list items and
//! tables, each with where it came from. No language model is involved.
//!
//! Markdown, Word (`.docx`), PDF and plain text are read. Word headings come
//! from paragraph styles (and their outline levels), PDF headings from
//! numbered or short title-like lines. PDF tables are not recovered: their
//! text arrives as paragraphs.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("{path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error(
        "`{0}` is not a document Motif can read; use Markdown, Word (.docx), PDF or plain text"
    )]
    Unsupported(String),
    #[error("the Word document could not be read: {0}")]
    Word(String),
    #[error("the PDF could not be read: {0}")]
    Pdf(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Word,
    Pdf,
    Text,
}

impl Format {
    /// The format a file name's extension names.
    pub fn of(name: &str) -> Option<Format> {
        let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "md" | "markdown" | "mdown" => Format::Markdown,
            "docx" => Format::Word,
            "pdf" => Format::Pdf,
            "txt" | "text" => Format::Text,
            _ => return None,
        })
    }
}

/// Where a block is in its document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loc {
    /// The headings above the block, outermost first.
    pub section: Vec<String>,
    /// The page, for PDFs.
    pub page: Option<u32>,
    /// The line, for Markdown and text.
    pub line: Option<u32>,
    /// The block's position in the document, from 1.
    pub block: usize,
    /// The row, for a table row (the header is row 0).
    pub row: Option<usize>,
}

impl fmt::Display for Loc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = vec![];
        if let Some(s) = self.section.last() {
            parts.push(format!("\u{201c}{s}\u{201d}"));
        }
        match (self.page, self.line) {
            (Some(p), _) => parts.push(format!("page {p}")),
            (None, Some(l)) => parts.push(format!("line {l}")),
            _ => parts.push(format!("paragraph {}", self.block)),
        }
        if let (Some(r), None) = (self.row, self.line) {
            parts.push(format!("row {r}"));
        }
        f.write_str(&parts.join(", "))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Heading(u8),
    Paragraph,
    Item,
    /// Rows of cells; the first row is the header.
    Table(Vec<Vec<String>>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    /// The block's text (a table's cells, row by row).
    pub text: String,
    pub loc: Loc,
}

/// A document read into blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// The file name.
    pub name: String,
    pub format: Format,
    pub blocks: Vec<Block>,
    /// A protective marking found on the document, such as SECRET.
    pub marking: Option<String>,
}

impl Source {
    /// The document's sections: each heading's blocks (or the blocks before
    /// the first heading), as `(heading path, blocks)`.
    pub fn sections(&self) -> Vec<(Vec<String>, Vec<&Block>)> {
        let mut out: Vec<(Vec<String>, Vec<&Block>)> = vec![];
        for b in &self.blocks {
            if let BlockKind::Heading(_) = b.kind {
                out.push((b.loc.section.clone(), vec![]));
                continue;
            }
            match out.last_mut() {
                Some((s, blocks)) if *s == b.loc.section => blocks.push(b),
                _ => out.push((b.loc.section.clone(), vec![b])),
            }
        }
        out.retain(|(_, b)| !b.is_empty());
        out
    }
}

/// Read a document from disk.
pub fn read(path: &Path) -> Result<Source, SourceError> {
    let bytes = std::fs::read(path).map_err(|source| SourceError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    parse(&name, &bytes)
}

/// Read a document's bytes, by its file name's extension.
pub fn parse(name: &str, bytes: &[u8]) -> Result<Source, SourceError> {
    let format = Format::of(name).ok_or_else(|| SourceError::Unsupported(name.to_string()))?;
    let blocks = match format {
        Format::Markdown => markdown(&String::from_utf8_lossy(bytes)),
        Format::Text => text(&String::from_utf8_lossy(bytes), None),
        Format::Word => word(bytes)?,
        Format::Pdf => pdf(bytes)?,
    };
    let marking = marking(&blocks);
    Ok(Source {
        name: name.to_string(),
        format,
        blocks,
        marking,
    })
}

/// Builds blocks, keeping track of the headings above them.
#[derive(Default)]
struct Builder {
    blocks: Vec<Block>,
    headings: Vec<(u8, String)>,
}

impl Builder {
    fn push(&mut self, kind: BlockKind, text: &str, page: Option<u32>, line: Option<u32>) {
        let text = clean(text);
        if text.is_empty() {
            return;
        }
        if let BlockKind::Heading(level) = kind {
            self.headings.retain(|(l, _)| *l < level);
            self.headings.push((level, text.clone()));
        }
        let loc = Loc {
            section: self.headings.iter().map(|(_, t)| t.clone()).collect(),
            page,
            line,
            block: self.blocks.len() + 1,
            row: None,
        };
        self.blocks.push(Block { kind, text, loc });
    }

    fn table(&mut self, rows: Vec<Vec<String>>, page: Option<u32>, line: Option<u32>) {
        let rows: Vec<Vec<String>> = rows
            .into_iter()
            .map(|r| r.iter().map(|c| clean(c)).collect::<Vec<_>>())
            .filter(|r: &Vec<String>| r.iter().any(|c| !c.is_empty()))
            .collect();
        if rows.len() < 2 {
            for r in rows {
                self.push(BlockKind::Paragraph, &r.join(" "), page, line);
            }
            return;
        }
        let text = rows
            .iter()
            .map(|r| r.join(" | "))
            .collect::<Vec<_>>()
            .join("\n");
        self.blocks.push(Block {
            kind: BlockKind::Table(rows),
            text,
            loc: Loc {
                section: self.headings.iter().map(|(_, t)| t.clone()).collect(),
                page,
                line,
                block: self.blocks.len() + 1,
                row: None,
            },
        });
    }
}

/// Collapse whitespace.
pub fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ---------------------------------------------------------------------------
// Markdown

fn markdown(src: &str) -> Vec<Block> {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let line_at =
        |offset: usize| -> u32 { src[..offset.min(src.len())].matches('\n').count() as u32 + 1 };
    let mut b = Builder::default();
    let mut buf = String::new();
    let mut start_line = 1;
    let mut heading: Option<u8> = None;
    let mut items = 0usize;
    let mut code = false;
    let mut table: Option<Vec<Vec<String>>> = None;
    let mut cell = String::new();
    for (event, range) in Parser::new_ext(src, Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some(level as u8);
                buf.clear();
                start_line = line_at(range.start);
            }
            Event::End(TagEnd::Heading(_)) => {
                let level = heading.take().unwrap_or(1);
                b.push(BlockKind::Heading(level), &buf, None, Some(start_line));
                buf.clear();
            }
            Event::Start(Tag::Paragraph) if items == 0 && table.is_none() => {
                buf.clear();
                start_line = line_at(range.start);
            }
            Event::End(TagEnd::Paragraph) if items == 0 && table.is_none() => {
                b.push(BlockKind::Paragraph, &buf, None, Some(start_line));
                buf.clear();
            }
            Event::End(TagEnd::Paragraph) if items > 0 => buf.push(' '),
            Event::Start(Tag::Item) => {
                // A nested list ends its parent item's own text.
                if items > 0 {
                    b.push(BlockKind::Item, &buf, None, Some(start_line));
                }
                items += 1;
                buf.clear();
                start_line = line_at(range.start);
            }
            Event::End(TagEnd::Item) => {
                b.push(BlockKind::Item, &buf, None, Some(start_line));
                buf.clear();
                items = items.saturating_sub(1);
            }
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock) => code = false,
            Event::Start(Tag::Table(_)) => {
                table = Some(vec![]);
                start_line = line_at(range.start);
            }
            Event::End(TagEnd::Table) => {
                if let Some(rows) = table.take() {
                    b.table(rows, None, Some(start_line));
                }
            }
            Event::Start(Tag::TableHead) | Event::Start(Tag::TableRow) => {
                if let Some(t) = table.as_mut() {
                    t.push(vec![]);
                }
            }
            Event::Start(Tag::TableCell) => cell.clear(),
            Event::End(TagEnd::TableCell) => {
                if let Some(row) = table.as_mut().and_then(|t| t.last_mut()) {
                    row.push(std::mem::take(&mut cell));
                }
            }
            Event::Text(t) | Event::Code(t) if !code => {
                if table.is_some() {
                    cell.push_str(&t);
                } else {
                    buf.push_str(&t);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if table.is_some() {
                    cell.push(' ');
                } else {
                    buf.push(' ');
                }
            }
            _ => {}
        }
    }
    b.blocks
}

// ---------------------------------------------------------------------------
// Plain text (and PDF pages)

/// Is this line a heading? Numbered ("2.3 Integration") or a short line in
/// title case with no closing full stop.
fn heading_level(line: &str, next_blank: bool) -> Option<u8> {
    let t = line.trim();
    if t.is_empty() || t.len() > 80 || t.ends_with('.') || t.ends_with(',') || t.ends_with(':') {
        return None;
    }
    if let Some(rest) = t.strip_prefix('#') {
        let hashes = 1 + rest.chars().take_while(|c| *c == '#').count();
        return Some(hashes.min(6) as u8);
    }
    let first = t.split_whitespace().next().unwrap_or_default();
    let numbered = first
        .trim_end_matches('.')
        .split('.')
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    if numbered && t.split_whitespace().count() > 1 {
        let depth = first.trim_end_matches('.').split('.').count();
        let rest = &t[first.len()..].trim_start();
        if rest.chars().next().is_some_and(char::is_uppercase)
            && rest.split_whitespace().count() <= 10
        {
            return Some(depth.min(6) as u8);
        }
        return None;
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    let capitalised = words
        .iter()
        .filter(|w| w.chars().next().is_some_and(char::is_uppercase))
        .count();
    let small = [
        "and", "or", "of", "the", "for", "to", "in", "on", "a", "an", "with", "&",
    ];
    let title_case = words.iter().all(|w| {
        w.chars()
            .next()
            .is_some_and(|c| c.is_uppercase() || !c.is_alphabetic())
            || small.contains(w)
    });
    if next_blank && words.len() <= 8 && capitalised >= 1 && title_case {
        return Some(2);
    }
    None
}

fn text(src: &str, page: Option<u32>) -> Vec<Block> {
    let mut b = Builder::default();
    text_into(&mut b, src, page);
    b.blocks
}

fn text_into(b: &mut Builder, src: &str, page: Option<u32>) {
    let lines: Vec<&str> = src.lines().collect();
    let mut para = String::new();
    let mut start = 0u32;
    let flush = |b: &mut Builder, para: &mut String, start: u32| {
        if !para.trim().is_empty() {
            b.push(
                BlockKind::Paragraph,
                para,
                page,
                if page.is_some() { None } else { Some(start) },
            );
        }
        para.clear();
    };
    for (i, line) in lines.iter().enumerate() {
        let n = i as u32 + 1;
        let t = line.trim();
        if t.is_empty() {
            flush(b, &mut para, start);
            continue;
        }
        let bullet = ["- ", "* ", "\u{2022} ", "\u{2013} "]
            .iter()
            .find_map(|p| t.strip_prefix(p));
        if let Some(item) = bullet {
            flush(b, &mut para, start);
            b.push(
                BlockKind::Item,
                item,
                page,
                if page.is_some() { None } else { Some(n) },
            );
            continue;
        }
        let prev_blank = i == 0 || lines[i - 1].trim().is_empty();
        let next_blank = lines.get(i + 1).map_or(true, |l| l.trim().is_empty());
        if prev_blank {
            if let Some(level) = heading_level(t, next_blank) {
                flush(b, &mut para, start);
                b.push(
                    BlockKind::Heading(level),
                    t.trim_start_matches('#'),
                    page,
                    if page.is_some() { None } else { Some(n) },
                );
                continue;
            }
        }
        if para.is_empty() {
            start = n;
        } else {
            para.push(' ');
        }
        para.push_str(t);
    }
    flush(b, &mut para, start);
}

// ---------------------------------------------------------------------------
// PDF

fn pdf(bytes: &[u8]) -> Result<Vec<Block>, SourceError> {
    let pages = pdf_extract::extract_text_from_mem_by_pages(bytes)
        .map_err(|e| SourceError::Pdf(e.to_string()))?;
    let mut b = Builder::default();
    for (i, page) in pages.iter().enumerate() {
        text_into(&mut b, page, Some(i as u32 + 1));
    }
    Ok(b.blocks)
}

// ---------------------------------------------------------------------------
// Word

/// A paragraph style: its name and outline level.
#[derive(Default, Clone)]
struct Style {
    name: String,
    outline: Option<u8>,
}

fn word(bytes: &[u8]) -> Result<Vec<Block>, SourceError> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| SourceError::Word(e.to_string()))?;
    let mut part = |name: &str| -> Option<Vec<u8>> {
        let mut f = zip.by_name(name).ok()?;
        let mut out = vec![];
        f.read_to_end(&mut out).ok()?;
        Some(out)
    };
    let document = part("word/document.xml")
        .ok_or_else(|| SourceError::Word("it has no word/document.xml".into()))?;
    let styles = part("word/styles.xml")
        .map(|s| word_styles(&s))
        .unwrap_or_default();
    word_body(&document, &styles).map_err(SourceError::Word)
}

fn attr(e: &quick_xml::events::BytesStart, key: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

fn word_styles(xml: &[u8]) -> HashMap<String, Style> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buf = vec![];
    let mut out = HashMap::new();
    let mut current: Option<(String, Style)> = None;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match e.name().as_ref() {
                b"w:style" => {
                    if let Some(id) = attr(&e, b"w:styleId") {
                        current = Some((id, Style::default()));
                    }
                }
                b"w:name" => {
                    if let (Some((_, s)), Some(v)) = (current.as_mut(), attr(&e, b"w:val")) {
                        s.name = v;
                    }
                }
                b"w:outlineLvl" => {
                    if let (Some((_, s)), Some(v)) = (current.as_mut(), attr(&e, b"w:val")) {
                        s.outline = v.parse::<u8>().ok();
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) if e.name().as_ref() == b"w:style" => {
                if let Some((id, s)) = current.take() {
                    out.insert(id, s);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

/// The heading level a paragraph style gives, if any.
fn style_level(id: &str, styles: &HashMap<String, Style>) -> Option<u8> {
    let style = styles.get(id);
    if let Some(l) = style.and_then(|s| s.outline) {
        if l < 9 {
            return Some(l + 1);
        }
    }
    let name = style
        .map(|s| s.name.as_str())
        .filter(|n| !n.is_empty())
        .unwrap_or(id)
        .to_ascii_lowercase()
        .replace(' ', "");
    if name == "title" {
        return Some(1);
    }
    name.strip_prefix("heading")
        .and_then(|n| n.parse::<u8>().ok())
        .filter(|n| (1..=9).contains(n))
}

fn word_body(xml: &[u8], styles: &HashMap<String, Style>) -> Result<Vec<Block>, String> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut buf = vec![];
    let mut b = Builder::default();
    let mut para = String::new();
    let mut style: Option<String> = None;
    let mut listed = false;
    let mut in_text = false;
    // Open tables, innermost last: rows of cells.
    let mut tables: Vec<Vec<Vec<String>>> = vec![];
    let mut cell = String::new();
    loop {
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| format!("XML error at byte {}: {e}", reader.buffer_position()))?;
        match event {
            Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                b"w:p" => {
                    para.clear();
                    style = None;
                    listed = false;
                }
                b"w:pStyle" => style = attr(&e, b"w:val"),
                b"w:numPr" => listed = true,
                b"w:t" => in_text = true,
                b"w:tab" | b"w:br" | b"w:cr" => para.push(' '),
                b"w:tbl" => tables.push(vec![]),
                b"w:tr" => {
                    if let Some(t) = tables.last_mut() {
                        t.push(vec![]);
                    }
                }
                b"w:tc" if tables.len() == 1 => {
                    cell.clear();
                }
                _ => {}
            },
            Event::End(e) => match e.name().as_ref() {
                b"w:t" => in_text = false,
                b"w:p" => {
                    if tables.is_empty() {
                        let level = style.as_deref().and_then(|s| style_level(s, styles));
                        let kind = match (level, listed) {
                            (Some(l), _) => BlockKind::Heading(l),
                            (None, true) => BlockKind::Item,
                            (None, false) => BlockKind::Paragraph,
                        };
                        b.push(kind, &para, None, None);
                    } else {
                        if !cell.is_empty() {
                            cell.push(' ');
                        }
                        cell.push_str(&para);
                    }
                    para.clear();
                }
                b"w:tc" => {
                    if tables.len() == 1 {
                        if let Some(row) = tables.last_mut().and_then(|t| t.last_mut()) {
                            row.push(std::mem::take(&mut cell));
                        }
                    }
                }
                b"w:tbl" => {
                    let rows = tables.pop().unwrap_or_default();
                    if tables.is_empty() {
                        b.table(rows, None, None);
                    }
                }
                _ => {}
            },
            Event::Text(t) if in_text => {
                let raw = t.decode().map_err(|e| e.to_string())?;
                let text = quick_xml::escape::unescape(&raw).map_err(|e| e.to_string())?;
                para.push_str(&text);
            }
            Event::GeneralRef(r) if in_text => {
                let name = r.decode().map_err(|e| e.to_string())?;
                let entity = format!("&{name};");
                if let Ok(text) = quick_xml::escape::unescape(&entity) {
                    para.push_str(&text);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(b.blocks)
}

// ---------------------------------------------------------------------------
// Protective markings

/// Classifications recognised as protective markings, most restrictive first.
const MARKINGS: [&str; 9] = [
    "TOP SECRET",
    "COSMIC TOP SECRET",
    "NATO SECRET",
    "SECRET",
    "NATO CONFIDENTIAL",
    "CONFIDENTIAL",
    "NATO RESTRICTED",
    "OFFICIAL-SENSITIVE",
    "RESTRICTED",
];

/// A protective marking at the top or foot of the document, or on a line
/// of its own: SECRET, OFFICIAL-SENSITIVE and so on.
pub fn marking(blocks: &[Block]) -> Option<String> {
    let n = blocks.len();
    let ends = blocks
        .iter()
        .enumerate()
        .filter(|(i, b)| *i < 3 || *i + 3 >= n || b.text.len() <= 40)
        .map(|(_, b)| b);
    for b in ends {
        let upper = b.text.to_uppercase();
        let t = upper.trim();
        for m in MARKINGS {
            // The marking is the line, or leads it ("SECRET UK EYES ONLY",
            // "OFFICIAL-SENSITIVE: COMMERCIAL").
            let leads = t == m
                || t.strip_prefix(m)
                    .is_some_and(|rest| rest.starts_with([' ', ':', '/', '-']) && t.len() <= 60)
                || t.starts_with(&format!("CLASSIFICATION: {m}"));
            if leads {
                return Some(m.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_keeps_sections_lists_and_tables() {
        let md = "# Systems\n\nThe Portal uses the CRM.\n\n## Inventory\n\n| Application | Owner |\n| --- | --- |\n| CRM | Sales |\n\n- First item\n- Second item\n";
        let blocks = markdown(md);
        let kinds: Vec<_> = blocks.iter().map(|b| &b.kind).collect();
        assert!(matches!(kinds[0], BlockKind::Heading(1)));
        assert_eq!(blocks[1].text, "The Portal uses the CRM.");
        assert_eq!(blocks[1].loc.section, vec!["Systems"]);
        assert_eq!(blocks[1].loc.line, Some(3));
        let BlockKind::Table(rows) = &blocks[3].kind else {
            panic!("{:?}", blocks[3]);
        };
        assert_eq!(
            rows,
            &vec![vec!["Application", "Owner"], vec!["CRM", "Sales"]]
        );
        assert_eq!(blocks[3].loc.section, vec!["Systems", "Inventory"]);
        assert_eq!(blocks[4].kind, BlockKind::Item);
        assert_eq!(blocks[5].text, "Second item");
    }

    #[test]
    fn text_finds_numbered_headings_and_bullets() {
        let t = "OFFICIAL-SENSITIVE\n\n1 Introduction\n\nThis is about claims.\nIt continues here.\n\n2.1 Claims Handling\n\n- Triage\n";
        let blocks = text(t, None);
        assert_eq!(blocks[1].kind, BlockKind::Heading(1));
        assert_eq!(blocks[2].text, "This is about claims. It continues here.");
        assert_eq!(blocks[3].kind, BlockKind::Heading(2));
        assert_eq!(blocks[4].kind, BlockKind::Item);
        assert_eq!(marking(&blocks).as_deref(), Some("OFFICIAL-SENSITIVE"));
    }

    #[test]
    fn unmarked_documents_have_no_marking() {
        let blocks = text("We keep secret recipes.\n\nNothing else.", None);
        assert_eq!(marking(&blocks), None);
    }
}
