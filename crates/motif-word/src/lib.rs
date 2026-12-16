//! A published design as a Word document (.docx), poured into the
//! author's own Word template (.dotx or .docx), as TARS documents are.
//!
//! The template keeps its cover, headers, footers, page set-up and
//! styles. Motif writes the document where the template says
//! `{{content}}` (or after the template's own text when it does not), and
//! fills `{{title}}`, `{{version}}`, `{{date}}` and every other document
//! control row (`{{model-commit}}`, `{{purpose}}`...) wherever they
//! appear, headers and footers too. It adds a table of contents and lists
//! of figures and tables, as real Word fields that Word brings up to date
//! (page numbers too) when the document opens, unless the template has
//! its own. Captions are Word captions (`SEQ Figure`), headings use the
//! template's Heading styles, so Word's navigation pane, cross-references
//! and lists all work. When the template numbers its headings itself,
//! Motif leaves its own numbers out so they are not doubled.

mod package;
mod xml;

use motif_guide::publish::{Block, Doc, CONTROL_TITLE};
use motif_model::ObjectId;
use package::Package;
use xml::{esc, Style};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("this is not a Word file Motif can read: {0}")]
    NotWord(String),
    #[error("macro-enabled templates (.dotm, .docm) are not used: save the template as a Word Template (.dotx) and choose it again")]
    Macros,
}

/// A view drawn for the document: a PNG (and the same picture as SVG,
/// which Word 2016 and later show in its place, sharp at any zoom), with
/// the size to show it at, in points.
#[derive(Clone, Debug)]
pub struct Figure {
    pub png: Vec<u8>,
    pub svg: Option<String>,
    pub width_pt: f64,
    pub height_pt: f64,
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Add a table of contents, unless the template has one.
    pub contents: bool,
    /// Add a list of figures, when there are figures.
    pub figures: bool,
    /// Add a list of tables, when there are tables.
    pub tables: bool,
    /// Today, as the author writes dates (`{{date}}`).
    pub date: String,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            contents: true,
            figures: true,
            tables: true,
            date: String::new(),
        }
    }
}

/// What Motif did with the template, for the author.
#[derive(Clone, Debug, Default)]
pub struct Written {
    pub bytes: Vec<u8>,
    pub notes: Vec<String>,
}

/// What a template offers, found by reading it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TemplateInfo {
    /// It says where the document goes (`{{content}}`).
    pub content_marker: bool,
    /// The `{{...}}` markers it holds.
    pub markers: Vec<String>,
    /// It has its own table of contents.
    pub contents: bool,
    /// Its Heading 1 style numbers headings.
    pub numbered_headings: bool,
}

const MAIN_DOC: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const MAIN_TEMPLATE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";

/// Read a template, to say what it offers before it is used.
pub fn template_info(bytes: &[u8]) -> Result<TemplateInfo, Error> {
    let pkg = Package::read(bytes)?;
    let main = main_part(&pkg);
    let doc = pkg.text(&main).unwrap_or_default();
    let styles = pkg
        .text(&styles_part(&pkg, &main))
        .map(|s| xml::styles(&s))
        .unwrap_or_default();
    let mut markers = vec![];
    for p in xml::paragraphs(&doc) {
        let t = xml::para_text(&doc, &p);
        let mut rest = t.as_str();
        while let Some(i) = rest.find("{{") {
            let after = &rest[i + 2..];
            let Some(j) = after.find("}}") else { break };
            let m = after[..j].trim().to_ascii_lowercase();
            if !markers.contains(&m) {
                markers.push(m);
            }
            rest = &after[j + 2..];
        }
    }
    Ok(TemplateInfo {
        content_marker: markers.iter().any(|m| m == "content"),
        markers,
        contents: fields(&doc).contents,
        numbered_headings: numbered(&styles),
    })
}

/// The document as a .docx, in `template` (a .dotx or .docx) or in
/// Motif's plain one. `figure` draws a view.
pub fn write(
    doc: &Doc,
    template: Option<&[u8]>,
    figure: &dyn Fn(&ObjectId) -> Option<Figure>,
    opts: &Options,
) -> Result<Written, Error> {
    let mut pkg = match template {
        Some(b) => Package::read(b)?,
        None => package::plain(),
    };
    let mut notes = vec![];
    let mut types = pkg.text("[Content_Types].xml").unwrap_or_default();
    if types.contains("macroEnabled") {
        return Err(Error::Macros);
    }
    // A template becomes a document.
    types = types.replace(MAIN_TEMPLATE, MAIN_DOC);
    for (ext, ty) in [("png", "image/png"), ("svg", "image/svg+xml")] {
        if !types.contains(&format!("Extension=\"{ext}\"")) {
            types = types.replace(
                "</Types>",
                &format!("<Default Extension=\"{ext}\" ContentType=\"{ty}\"/></Types>"),
            );
        }
    }
    let main = main_part(&pkg);
    let dir = main.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let rels_path = rels_of(&main);

    // Styles: the template's, with any Motif needs and it lacks.
    let styles_path = styles_part(&pkg, &main);
    let mut rels = pkg.text(&rels_path).unwrap_or_else(|| {
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>".into()
    });
    let styles_xml = match pkg.text(&styles_path) {
        Some(s) => s,
        None => {
            // A template with no styles part: give it Motif's.
            let s = package::plain().text("word/styles.xml").unwrap_or_default();
            rels = rels.replace("</Relationships>", "<Relationship Id=\"rIdMotifStyles\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>");
            types = types.replace("</Types>", &format!("<Override PartName=\"/{styles_path}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/></Types>"));
            s
        }
    };
    let have = xml::styles(&styles_xml);
    let numbered = numbered(&have);
    let (ids, added) = style_ids(&have);
    let styles_xml = if added.is_empty() {
        styles_xml
    } else {
        styles_xml.replace("</w:styles>", &format!("{added}</w:styles>"))
    };
    pkg.set(&styles_path, styles_xml.into_bytes());

    // The body.
    let mut body_xml = pkg.text(&main).unwrap_or_default();
    let has = fields(&body_xml);
    let paras = xml::paragraphs(&body_xml);
    let title_marker = paras
        .iter()
        .any(|p| xml::para_text(&body_xml, p).contains("{{title}}"));
    let width = text_width(&body_xml);
    let mut b = Body::new(ids, numbered, width);
    if opts.contents && has.contents {
        notes.push("The template has its own table of contents; Motif used it.".into());
    }
    if numbered {
        notes.push("The template numbers its headings, so Motif left its own numbers out.".into());
    }
    let content = b.document(
        doc,
        figure,
        &Lists {
            title: !title_marker,
            contents: opts.contents && !has.contents,
            figures: opts.figures && !has.figures,
            tables: opts.tables && !has.tables,
        },
    );
    if b.missing_figures > 0 {
        notes.push(format!(
            "{} figure(s) could not be drawn and are left out.",
            b.missing_figures
        ));
    }
    let marker = paras
        .iter()
        .find(|p| xml::para_text(&body_xml, p).trim() == "{{content}}");
    body_xml = match marker {
        Some(p) => format!("{}{content}{}", &body_xml[..p.start], &body_xml[p.end..]),
        None => {
            notes.push(
                "The template has no {{content}} marker, so the document follows its own text."
                    .into(),
            );
            let at = body_sect_pr(&body_xml)
                .or_else(|| body_xml.rfind("</w:body>"))
                .unwrap_or(body_xml.len());
            format!("{}{content}{}", &body_xml[..at], &body_xml[at..])
        }
    };
    let values = markers(doc, opts);
    let value = |k: &str| values.iter().find(|(m, _)| m == k).map(|(_, v)| v.clone());
    body_xml = xml::fill_markers(&body_xml, &value);
    for (prefix, uri) in [("w", NS_W), ("r", NS_R), ("wp", NS_WP)] {
        body_xml = xml::ensure_ns(&body_xml, "w:document", prefix, uri);
    }
    pkg.set(&main, body_xml.into_bytes());

    // Headers and footers carry markers too.
    let others: Vec<String> = pkg
        .names()
        .filter(|n| {
            n.starts_with(&format!("{dir}/header")) || n.starts_with(&format!("{dir}/footer"))
        })
        .filter(|n| n.ends_with(".xml"))
        .map(str::to_string)
        .collect();
    for n in others {
        if let Some(t) = pkg.text(&n) {
            pkg.set(&n, xml::fill_markers(&t, &value).into_bytes());
        }
    }

    // Pictures.
    for m in &b.media {
        rels = rels.replace(
            "</Relationships>",
            &format!(
                "<Relationship Id=\"{}\" Type=\"{REL_IMAGE}\" Target=\"media/{}\"/></Relationships>",
                m.rid, m.file
            ),
        );
        pkg.set(&format!("{dir}/media/{}", m.file), m.bytes.clone());
    }
    pkg.set(&rels_path, rels.into_bytes());
    pkg.set("[Content_Types].xml", types.into_bytes());

    // Word brings the contents, lists and caption numbers up to date
    // when the document opens.
    let settings_path = format!("{dir}/settings.xml");
    if let Some(s) = pkg.text(&settings_path) {
        if !s.contains("<w:updateFields") {
            let s = xml::insert_before_any(
                &s,
                "<w:updateFields w:val=\"true\"/>",
                SETTINGS_AFTER_UPDATE,
                "</w:settings>",
            );
            pkg.set(&settings_path, s.into_bytes());
        }
    }
    // The document's title, for Finder, Spotlight and Word's Title field.
    if let Some(core) = pkg.text("docProps/core.xml") {
        pkg.set(
            "docProps/core.xml",
            set_title(&core, &doc.title).into_bytes(),
        );
    }
    Ok(Written {
        bytes: pkg.write(),
        notes,
    })
}

/// Elements that come after `w:updateFields` in a settings part.
const SETTINGS_AFTER_UPDATE: &[&str] = &[
    "<w:hdrShapeDefaults",
    "<w:footnotePr",
    "<w:endnotePr",
    "<w:compat",
    "<w:docVars",
    "<w:rsids",
    "<m:mathPr",
    "<w:attachedSchema",
    "<w:themeFontLang",
    "<w:clrSchemeMapping",
    "<w:doNotIncludeSubdocsInStats",
    "<w:doNotAutoCompressPictures",
    "<w:forceUpgrade",
    "<w:captions",
    "<w:readModeInkLockDown",
    "<w:smartTagType",
    "<sl:schemaLibrary",
    "<w:shapeDefaults",
    "<w:doNotEmbedSmartTags",
    "<w:decimalSymbol",
    "<w:listSeparator",
];

fn set_title(core: &str, title: &str) -> String {
    let t = esc(title);
    if let (Some(i), Some(j)) = (core.find("<dc:title>"), core.find("</dc:title>")) {
        return format!("{}<dc:title>{t}{}", &core[..i], &core[j..]);
    }
    if let Some(i) = core.find("<dc:title/>") {
        return format!(
            "{}<dc:title>{t}</dc:title>{}",
            &core[..i],
            &core[i + "<dc:title/>".len()..]
        );
    }
    if core.contains("xmlns:dc=") {
        return core.replace(
            "</cp:coreProperties>",
            &format!("<dc:title>{t}</dc:title></cp:coreProperties>"),
        );
    }
    core.to_string()
}

/// The `{{marker}}` values: the title, today and each document control
/// row by its label ("Model commit" is `{{model-commit}}`).
fn markers(doc: &Doc, opts: &Options) -> Vec<(String, String)> {
    let mut v = vec![
        ("title".to_string(), doc.title.clone()),
        ("date".into(), opts.date.clone()),
    ];
    for (k, val) in &doc.control {
        let key: String = k
            .to_ascii_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("-");
        // "0.3 draft" is the version row; {{version}} is "0.3 draft".
        v.push((key, val.clone()));
    }
    // Rows a design may not have yet are blank, not left as markers.
    for k in ["purpose", "design-set", "model-commit", "version"] {
        if !v.iter().any(|(m, _)| m == k) {
            v.push((k.into(), String::new()));
        }
    }
    v
}

fn main_part(pkg: &Package) -> String {
    let rels = pkg.text("_rels/.rels").unwrap_or_default();
    let mut at = 0;
    while let Some(i) = rels[at..].find("<Relationship ").map(|i| at + i) {
        let e = xml::tag_end(&rels, i).unwrap_or(rels.len());
        let tag = &rels[i..e];
        if xml::attr(tag, "Type").is_some_and(|t| t.ends_with("/officeDocument")) {
            if let Some(t) = xml::attr(tag, "Target") {
                return t.trim_start_matches('/').to_string();
            }
        }
        at = e;
    }
    "word/document.xml".into()
}

fn rels_of(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((d, f)) => format!("{d}/_rels/{f}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

fn styles_part(pkg: &Package, main: &str) -> String {
    let dir = main.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let rels = pkg.text(&rels_of(main)).unwrap_or_default();
    let mut at = 0;
    while let Some(i) = rels[at..].find("<Relationship ").map(|i| at + i) {
        let e = xml::tag_end(&rels, i).unwrap_or(rels.len());
        let tag = &rels[i..e];
        if xml::attr(tag, "Type").is_some_and(|t| t.ends_with("/styles")) {
            if let Some(t) = xml::attr(tag, "Target") {
                return format!("{dir}/{t}");
            }
        }
        at = e;
    }
    format!("{dir}/styles.xml")
}

/// The template's Heading 1 numbers itself (outline numbering).
fn numbered(styles: &[Style]) -> bool {
    styles
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case("heading 1"))
        .is_some_and(|s| s.xml.contains("<w:numPr>") && !s.xml.contains("<w:numId w:val=\"0\"/>"))
}

/// Which lists the body already has, by their fields.
#[derive(Default)]
struct Has {
    contents: bool,
    figures: bool,
    tables: bool,
}

fn fields(body: &str) -> Has {
    let mut has = Has::default();
    let mut look = |instr: &str| {
        let i = instr.trim();
        if !i.starts_with("TOC") {
            return;
        }
        if let Some(c) = i.find("\\c") {
            let label = i[c + 2..].trim().trim_matches('"').to_ascii_lowercase();
            if label.starts_with("figure") {
                has.figures = true;
            } else if label.starts_with("table") {
                has.tables = true;
            }
        } else {
            has.contents = true;
        }
    };
    let mut at = 0;
    while let Some(i) = body[at..].find("<w:instrText").map(|i| at + i) {
        let e = xml::tag_end(body, i).unwrap_or(body.len());
        let close = body[e..].find("</w:instrText>").map(|j| e + j).unwrap_or(e);
        look(&body[e..close].replace("&quot;", "\""));
        at = close.max(e);
    }
    at = 0;
    while let Some(i) = body[at..].find("<w:fldSimple").map(|i| at + i) {
        let e = xml::tag_end(body, i).unwrap_or(body.len());
        if let Some(instr) = xml::attr(&body[i..e], "w:instr") {
            look(&instr.replace("&quot;", "\""));
        }
        at = e;
    }
    has
}

/// The body's own last section properties (not a section break inside a
/// paragraph).
fn body_sect_pr(body: &str) -> Option<usize> {
    let end = body.rfind("</w:body>")?;
    let i = body[..end].rfind("<w:sectPr")?;
    // Inside a paragraph when a paragraph closes after it.
    (!body[i..end].contains("</w:p>")).then_some(i)
}

/// Width between the margins, in twentieths of a point.
fn text_width(body: &str) -> i64 {
    let at = body.rfind("<w:sectPr").unwrap_or(0);
    let s = &body[at..];
    let num = |tag: &str, a: &str| -> Option<i64> {
        let i = s.find(tag)?;
        let e = xml::tag_end(s, i)?;
        xml::attr(&s[i..e], a)?.parse().ok()
    };
    match (
        num("<w:pgSz", "w:w"),
        num("<w:pgMar", "w:left"),
        num("<w:pgMar", "w:right"),
    ) {
        (Some(w), Some(l), Some(r)) if w > l + r => w - l - r,
        _ => 9026,
    }
}

/// The style ids Motif writes with, found in the template by name (ids
/// differ between languages of Word), and the styles to add for those it
/// lacks.
#[derive(Clone, Debug)]
struct Ids {
    title: String,
    h1: String,
    h2: String,
    caption: String,
    toc_heading: String,
    toc1: String,
    toc2: String,
    tof: String,
    table: String,
    list: Option<String>,
}

fn style_ids(have: &[Style]) -> (Ids, String) {
    let mut added = String::new();
    let mut get = |name: &str, kind: &str, id: &str, xml: &str| -> String {
        if let Some(s) = have
            .iter()
            .find(|s| s.kind == kind && s.name.eq_ignore_ascii_case(name))
        {
            return s.id.clone();
        }
        // An id the template uses for something else is not reused.
        let mut use_id = id.to_string();
        while have.iter().any(|s| s.id == use_id) {
            use_id.push('M');
        }
        added.push_str(&format!(
            "<w:style w:type=\"{kind}\" w:styleId=\"{use_id}\"><w:name w:val=\"{name}\"/>{xml}</w:style>"
        ));
        use_id
    };
    let h1 = get("heading 1", "paragraph", "Heading1", "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"9\"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before=\"360\" w:after=\"120\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"1F3864\"/><w:sz w:val=\"32\"/><w:szCs w:val=\"32\"/></w:rPr>");
    let h2 = get("heading 2", "paragraph", "Heading2", "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"9\"/><w:unhideWhenUsed/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/><w:spacing w:before=\"240\" w:after=\"80\"/><w:outlineLvl w:val=\"1\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"1F3864\"/><w:sz w:val=\"26\"/><w:szCs w:val=\"26\"/></w:rPr>");
    let ids = Ids {
        title: get("Title", "paragraph", "Title", "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"10\"/><w:qFormat/><w:pPr><w:spacing w:after=\"240\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"48\"/><w:szCs w:val=\"48\"/></w:rPr>"),
        caption: get("caption", "paragraph", "Caption", "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"35\"/><w:unhideWhenUsed/><w:qFormat/><w:pPr><w:spacing w:after=\"200\"/></w:pPr><w:rPr><w:i/><w:color w:val=\"595959\"/><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr>"),
        toc_heading: get("TOC Heading", "paragraph", "TOCHeading", "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"39\"/><w:unhideWhenUsed/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"360\" w:after=\"120\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"1F3864\"/><w:sz w:val=\"32\"/><w:szCs w:val=\"32\"/></w:rPr>"),
        toc1: get("toc 1", "paragraph", "TOC1", "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"39\"/><w:unhideWhenUsed/><w:pPr><w:spacing w:after=\"60\"/></w:pPr>"),
        toc2: get("toc 2", "paragraph", "TOC2", "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"39\"/><w:unhideWhenUsed/><w:pPr><w:spacing w:after=\"40\"/><w:ind w:left=\"220\"/></w:pPr>"),
        tof: get("table of figures", "paragraph", "TableofFigures", "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"99\"/><w:unhideWhenUsed/><w:pPr><w:spacing w:after=\"40\"/></w:pPr>"),
        table: get("Table Grid", "table", "TableGrid", "<w:basedOn w:val=\"TableNormal\"/><w:uiPriority w:val=\"39\"/><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:tblPr><w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/><w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/></w:tblBorders><w:tblCellMar><w:top w:w=\"40\" w:type=\"dxa\"/><w:bottom w:w=\"40\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr>"),
        list: have
            .iter()
            .find(|s| s.kind == "paragraph" && s.name.eq_ignore_ascii_case("List Bullet"))
            .map(|s| s.id.clone()),
        h1,
        h2,
    };
    (ids, added)
}

struct Lists {
    title: bool,
    contents: bool,
    figures: bool,
    tables: bool,
}

struct Media {
    rid: String,
    file: String,
    bytes: Vec<u8>,
}

/// One entry of a contents list: its level, text and bookmark.
struct Entry {
    level: u8,
    text: String,
    mark: String,
}

/// Writes the document's body.
struct Body {
    ids: Ids,
    numbered: bool,
    width: i64,
    media: Vec<Media>,
    mark: usize,
    missing_figures: usize,
}

impl Body {
    fn new(ids: Ids, numbered: bool, width: i64) -> Self {
        Body {
            ids,
            numbered,
            width,
            media: vec![],
            mark: 0,
            missing_figures: 0,
        }
    }

    /// Heading text, without Motif's number when the template numbers.
    fn heading_text(&self, h: &str) -> String {
        if self.numbered {
            strip_number(h).to_string()
        } else {
            h.to_string()
        }
    }

    fn document(
        &mut self,
        doc: &Doc,
        figure: &dyn Fn(&ObjectId) -> Option<Figure>,
        lists: &Lists,
    ) -> String {
        // First pass: what the lists hold, so their entries are there
        // before Word updates them.
        let control = doc
            .control_heading()
            .unwrap_or_else(|| CONTROL_TITLE.to_string());
        let mut heads = vec![Entry {
            level: 1,
            text: self.heading_text(&control),
            mark: "_TocMotifH0".into(),
        }];
        let mut figs = vec![];
        let mut tabs = vec![];
        let mut last_title = String::new();
        let mut tables = 0;
        for b in &doc.blocks {
            match b {
                Block::Heading(h) | Block::Subheading(h) => {
                    let level = if matches!(b, Block::Heading(_)) { 1 } else { 2 };
                    heads.push(Entry {
                        level,
                        text: self.heading_text(h),
                        mark: format!("_TocMotifH{}", heads.len()),
                    });
                    last_title = strip_number(h).to_string();
                }
                Block::Figure { caption, .. } => {
                    let n = figs.len() + 1;
                    figs.push(Entry {
                        level: 1,
                        text: format!("Figure {n}. {}", caption_name(caption)),
                        mark: format!("_TocMotifF{n}"),
                    });
                }
                Block::Table { .. } => {
                    tables += 1;
                    tabs.push(Entry {
                        level: 1,
                        text: format!("Table {tables}. {last_title}"),
                        mark: format!("_TocMotifT{tables}"),
                    });
                }
                _ => {}
            }
        }
        if !doc.open.is_empty() {
            heads.push(Entry {
                level: 1,
                text: open_title(doc),
                mark: format!("_TocMotifH{}", heads.len()),
            });
        }

        let mut out = String::new();
        if lists.title {
            out.push_str(&self.para(&self.ids.title.clone(), &run(&doc.title), ""));
        }
        // 1. Document control.
        out.push_str(&self.heading(
            &self.ids.h1.clone(),
            &heads[0],
            doc.control_number.is_none(),
        ));
        out.push_str(
            &self.table(
                &[],
                &doc.control
                    .iter()
                    .map(|(k, v)| vec![k.clone(), v.clone()])
                    .collect::<Vec<_>>(),
                true,
            ),
        );
        let any_list = lists.contents
            || (lists.figures && !figs.is_empty())
            || (lists.tables && !tabs.is_empty());
        if any_list {
            out.push_str(PAGE_BREAK);
        }
        if lists.contents {
            out.push_str(&self.list_heading("Contents"));
            out.push_str(&self.toc(" TOC \\o \"1-2\" \\h \\z \\u ", &heads, true));
        }
        if lists.figures && !figs.is_empty() {
            out.push_str(&self.list_heading("Figures"));
            out.push_str(&self.toc(" TOC \\h \\z \\c \"Figure\" ", &figs, false));
        }
        if lists.tables && !tabs.is_empty() {
            out.push_str(&self.list_heading("Tables"));
            out.push_str(&self.toc(" TOC \\h \\z \\c \"Table\" ", &tabs, false));
        }
        if any_list {
            out.push_str(PAGE_BREAK);
        }

        // Second pass: the document.
        let mut h = 1;
        let mut f = 0;
        let mut t = 0;
        for b in &doc.blocks {
            match b {
                Block::Heading(_) => {
                    out.push_str(&self.heading(&self.ids.h1.clone(), &heads[h], false));
                    h += 1;
                }
                Block::Subheading(_) => {
                    out.push_str(&self.heading(&self.ids.h2.clone(), &heads[h], false));
                    h += 1;
                }
                Block::Para(p) => out.push_str(&self.para("", &run(p), "")),
                Block::Missing(m) => out.push_str(&self.para(
                    "",
                    &format!(
                        "<w:r><w:rPr><w:i/><w:color w:val=\"B25000\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                        esc(m)
                    ),
                    "",
                )),
                Block::Figure { view, caption, .. } => {
                    f += 1;
                    match figure(view) {
                        Some(pic) => {
                            out.push_str(&self.picture(&pic, f, caption));
                            out.push_str(&self.caption("Figure", f, &figs[f - 1].mark, caption_name(caption)));
                        }
                        None => self.missing_figures += 1,
                    }
                }
                Block::Table { head, rows } => {
                    t += 1;
                    let e = &tabs[t - 1];
                    let name = e.text.split_once(". ").map(|(_, n)| n).unwrap_or("").to_string();
                    out.push_str(&self.caption("Table", t, &e.mark.clone(), &name));
                    out.push_str(&self.table(head, rows, false));
                }
            }
        }
        if !doc.open.is_empty() {
            out.push_str(&self.heading(&self.ids.h1.clone(), &heads[h], false));
            for o in &doc.open {
                match self.ids.list.clone() {
                    Some(id) => out.push_str(&self.para(&id, &run(o), "")),
                    None => out.push_str(&self.para("", &run(&format!("\u{2022} {o}")), "")),
                }
            }
        }
        out
    }

    fn para(&self, style: &str, runs: &str, ppr: &str) -> String {
        let st = if style.is_empty() {
            String::new()
        } else {
            format!("<w:pStyle w:val=\"{style}\"/>")
        };
        if st.is_empty() && ppr.is_empty() {
            format!("<w:p>{runs}</w:p>")
        } else {
            format!("<w:p><w:pPr>{st}{ppr}</w:pPr>{runs}</w:p>")
        }
    }

    fn next_mark(&mut self) -> usize {
        self.mark += 1;
        90000 + self.mark
    }

    /// A heading with a bookmark the contents link to. `plain`: not
    /// numbered by the template either.
    fn heading(&mut self, style: &str, e: &Entry, plain: bool) -> String {
        let id = self.next_mark();
        let ppr = if plain && self.numbered {
            NO_NUMBER
        } else {
            ""
        };
        self.para(
            style,
            &format!(
                "<w:bookmarkStart w:id=\"{id}\" w:name=\"{}\"/>{}<w:bookmarkEnd w:id=\"{id}\"/>",
                e.mark,
                run(&e.text)
            ),
            ppr,
        )
    }

    fn list_heading(&self, text: &str) -> String {
        let ppr = if self.numbered { NO_NUMBER } else { "" };
        self.para(&self.ids.toc_heading, &run(text), ppr)
    }

    /// A Word field list (contents, figures, tables) with its entries
    /// already written, linked to their places. Word adds the page
    /// numbers when it updates the field.
    fn toc(&self, instr: &str, entries: &[Entry], contents: bool) -> String {
        let tabs = format!(
            "<w:tabs><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"{}\"/></w:tabs>",
            self.width
        );
        let style = |level: u8| {
            if !contents {
                self.ids.tof.clone()
            } else if level == 1 {
                self.ids.toc1.clone()
            } else {
                self.ids.toc2.clone()
            }
        };
        let begin = format!(
            "<w:r><w:fldChar w:fldCharType=\"begin\" w:dirty=\"true\"/></w:r><w:r><w:instrText xml:space=\"preserve\">{}</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>",
            esc(instr)
        );
        let end = "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
        if entries.is_empty() {
            return self.para(
                &style(1),
                &format!(
                    "{begin}{}{end}",
                    run("Update this field to list the entries.")
                ),
                &tabs,
            );
        }
        let mut out = String::new();
        for (i, e) in entries.iter().enumerate() {
            let link = format!(
                "<w:hyperlink w:anchor=\"{}\" w:history=\"1\">{}</w:hyperlink>",
                e.mark,
                run(&e.text)
            );
            let mut runs = String::new();
            if i == 0 {
                runs.push_str(&begin);
            }
            runs.push_str(&link);
            if i + 1 == entries.len() {
                runs.push_str(end);
            }
            out.push_str(&self.para(&style(e.level), &runs, &tabs));
        }
        out
    }

    /// "Figure 3. Name" as a Word caption: the number is a SEQ field, so
    /// Word renumbers and lists it.
    fn caption(&mut self, label: &str, n: usize, mark: &str, name: &str) -> String {
        let id = self.next_mark();
        let keep = if label == "Table" {
            "<w:keepNext/>"
        } else {
            ""
        };
        self.para(
            &self.ids.caption.clone(),
            &format!(
                "<w:bookmarkStart w:id=\"{id}\" w:name=\"{mark}\"/>{}<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> SEQ {label} \\* ARABIC </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>{n}</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>{}<w:bookmarkEnd w:id=\"{id}\"/>",
                run(&format!("{label} ")),
                run(&format!(". {name}")),
            ),
            keep,
        )
    }

    fn picture(&mut self, pic: &Figure, n: usize, caption: &str) -> String {
        // Fit between the margins, and within most of a page's height.
        let max_w = self.width as f64 / 20.0;
        let max_h = 600.0;
        let (mut w, mut h) = (pic.width_pt.max(1.0), pic.height_pt.max(1.0));
        let k = (max_w / w).min(max_h / h).min(1.0);
        w *= k;
        h *= k;
        let emu = |pt: f64| (pt * 12700.0).round() as i64;
        let (cx, cy) = (emu(w), emu(h));
        let rid = format!("rIdMotifFig{n}");
        self.media.push(Media {
            rid: rid.clone(),
            file: format!("motif-figure-{n}.png"),
            bytes: pic.png.clone(),
        });
        let svg = match &pic.svg {
            Some(s) => {
                let sid = format!("rIdMotifSvg{n}");
                self.media.push(Media {
                    rid: sid.clone(),
                    file: format!("motif-figure-{n}.svg"),
                    bytes: s.clone().into_bytes(),
                });
                format!("<a:extLst><a:ext uri=\"{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}\"><asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" r:embed=\"{sid}\"/></a:ext></a:extLst>")
            }
            None => String::new(),
        };
        let id = 70000 + n;
        let descr = esc(caption);
        self.para(
            "",
            &format!(
                "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:docPr id=\"{id}\" name=\"Figure {n}\" descr=\"{descr}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"motif-figure-{n}.png\" descr=\"{descr}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rid}\">{svg}</a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
            ),
            "<w:keepNext/><w:jc w:val=\"center\"/>",
        )
    }

    /// A table across the text width. `labels`: the first column names
    /// the row (document control), so it is bold.
    fn table(&self, head: &[String], rows: &[Vec<String>], labels: bool) -> String {
        let cols = head
            .len()
            .max(rows.iter().map(Vec::len).max().unwrap_or(1))
            .max(1);
        let widths: Vec<i64> = if labels && cols == 2 {
            let l = self.width * 28 / 100;
            vec![l, self.width - l]
        } else {
            vec![self.width / cols as i64; cols]
        };
        let mut out = format!(
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"{}\"/><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"1\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>",
            self.ids.table
        );
        for w in &widths {
            out.push_str(&format!("<w:gridCol w:w=\"{w}\"/>"));
        }
        out.push_str("</w:tblGrid>");
        let cell = |i: usize, text: &str, strong: bool, shade: bool| {
            let w = widths.get(i).copied().unwrap_or(widths[0]);
            let shd = if shade {
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F2F2F2\"/>"
            } else {
                ""
            };
            let rpr = if strong { "<w:rPr><w:b/></w:rPr>" } else { "" };
            let mut paras = String::new();
            for line in text.split('\n') {
                paras.push_str(&format!(
                    "<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/></w:pPr><w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                    esc(line)
                ));
            }
            format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>{shd}</w:tcPr>{paras}</w:tc>")
        };
        if !head.is_empty() {
            out.push_str("<w:tr><w:trPr><w:tblHeader/></w:trPr>");
            for i in 0..cols {
                out.push_str(&cell(
                    i,
                    head.get(i).map(String::as_str).unwrap_or(""),
                    true,
                    true,
                ));
            }
            out.push_str("</w:tr>");
        }
        for r in rows {
            out.push_str("<w:tr><w:trPr><w:cantSplit/></w:trPr>");
            for i in 0..cols {
                let strong = labels && i == 0;
                out.push_str(&cell(
                    i,
                    r.get(i).map(String::as_str).unwrap_or(""),
                    strong,
                    strong,
                ));
            }
            out.push_str("</w:tr>");
        }
        out.push_str("</w:tbl>");
        // Word needs a paragraph between two tables, and after one.
        out.push_str("<w:p/>");
        out
    }
}

const PAGE_BREAK: &str = "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>";
/// Turns a numbered heading style's numbering off for one paragraph.
const NO_NUMBER: &str = "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"0\"/></w:numPr>";

fn run(text: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(text))
}

fn open_title(doc: &Doc) -> String {
    format!("Still open ({}). Blank is not yes.", doc.open.len())
}

/// "2.1 Purpose" → "Purpose"; "3. Context" → "Context".
pub fn strip_number(h: &str) -> &str {
    let t = h.trim_start();
    let mut digits = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(t.len());
    // "5.7a Service levels": a lettered item.
    if t[digits..].starts_with(|c: char| c.is_ascii_lowercase()) && t[digits + 1..].starts_with(' ')
    {
        digits += 1;
    }
    let num = &t[..digits];
    if digits == 0 || !num.starts_with(|c: char| c.is_ascii_digit()) || !num.contains('.') {
        return h;
    }
    match t[digits..].strip_prefix(' ') {
        Some(rest) => rest.trim_start(),
        None => h,
    }
}

/// "Figure 3. Logical view" → "Logical view".
fn caption_name(caption: &str) -> &str {
    caption
        .strip_prefix("Figure ")
        .and_then(|r| r.split_once(". "))
        .map(|(_, n)| n)
        .unwrap_or(caption)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_come_off_headings() {
        assert_eq!(strip_number("2.1 Purpose and scope"), "Purpose and scope");
        assert_eq!(strip_number("10. Traceability"), "Traceability");
        assert_eq!(strip_number("Still open"), "Still open");
        assert_eq!(strip_number("5.7a Service levels"), "Service levels");
        assert_eq!(strip_number("2026 plan"), "2026 plan");
    }
}
