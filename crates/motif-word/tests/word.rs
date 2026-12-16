use motif_guide::design::Design;
use motif_guide::publish::Doc;
use motif_guide::{document, sample::sample, scope_pack};
use motif_model::security::Actor;
use std::io::{Read, Write};
use std::sync::Arc;

/// A 1×1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44, 0x41, 0x54,
    0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E,
    0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn hla() -> Doc {
    let a = Actor::person("test");
    let m = sample(Arc::new(motif_archimate::registry()), &a).unwrap();
    let pack = scope_pack("hld").unwrap();
    let d = Design::read(&m).unwrap();
    document(&m, &a, &pack, &d, Some("4f2c9e1"))
}

fn figure(_: &motif_model::ObjectId) -> Option<motif_word::Figure> {
    Some(motif_word::Figure {
        png: PNG.to_vec(),
        svg: Some("<svg xmlns=\"http://www.w3.org/2000/svg\"/>".into()),
        width_pt: 600.0,
        height_pt: 300.0,
    })
}

fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut b = vec![];
            f.read_to_end(&mut b).unwrap();
            (f.name().to_string(), b)
        })
        .collect()
}

fn part(p: &[(String, Vec<u8>)], name: &str) -> String {
    String::from_utf8(p.iter().find(|(n, _)| n == name).expect(name).1.clone()).unwrap()
}

/// Every XML part parses.
fn well_formed(p: &[(String, Vec<u8>)]) {
    for (n, b) in p {
        if !(n.ends_with(".xml") || n.ends_with(".rels")) {
            continue;
        }
        let mut r = quick_xml::Reader::from_reader(b.as_slice());
        r.config_mut().check_end_names = true;
        let mut buf = vec![];
        loop {
            match r.read_event_into(&mut buf) {
                Ok(quick_xml::events::Event::Eof) => break,
                Ok(_) => {}
                Err(e) => panic!("{n} is not well formed: {e}"),
            }
            buf.clear();
        }
    }
}

/// A small Word template: a cover with markers, a header, outline-numbered
/// headings and, if `toc`, its own table of contents.
fn template(numbered: bool, toc: bool) -> Vec<u8> {
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let num = if numbered {
        "<w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"7\"/></w:numPr><w:outlineLvl w:val=\"0\"/></w:pPr>"
    } else {
        "<w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr>"
    };
    let toc = if toc {
        "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> TOC \\o &quot;1-3&quot; \\h </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>"
    } else {
        ""
    };
    let files: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml\"/></Types>".into()),
        ("_rels/.rels", "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>".into()),
        ("word/_rels/document.xml.rels", "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/></Relationships>".into()),
        ("word/document.xml", format!("<?xml version=\"1.0\"?><w:document xmlns:w=\"{w}\"><w:body><w:p><w:r><w:t>{{{{ti</w:t></w:r><w:r><w:t>tle}}}}</w:t></w:r></w:p><w:p><w:r><w:t>Issue {{{{version}}}} on {{{{date}}}}</w:t></w:r></w:p>{toc}<w:p><w:r><w:t>{{{{content}}}}</w:t></w:r></w:p><w:p><w:r><w:t>Annex: signatures</w:t></w:r></w:p><w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:left=\"1800\" w:right=\"1800\" w:top=\"1440\" w:bottom=\"1440\"/></w:sectPr></w:body></w:document>")),
        ("word/header1.xml", format!("<?xml version=\"1.0\"?><w:hdr xmlns:w=\"{w}\"><w:p><w:r><w:t>{{{{title}}}} commit {{{{model-commit}}}}</w:t></w:r></w:p></w:hdr>")),
        ("word/styles.xml", format!("<?xml version=\"1.0\"?><w:styles xmlns:w=\"{w}\"><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style><w:style w:type=\"paragraph\" w:styleId=\"berschrift1\"><w:name w:val=\"heading 1\"/>{num}</w:style></w:styles>")),
    ];
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (n, b) in files {
        z.start_file(n, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(b.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

#[test]
fn without_a_template_motif_writes_its_own_plain_document() {
    let doc = hla();
    let w = motif_word::write(&doc, None, &figure, &Default::default()).unwrap();
    let p = parts(&w.bytes);
    well_formed(&p);
    let body = part(&p, "word/document.xml");
    // Document control is section 1, the first written section is 2.
    let control = body.find(">1. Document control<").expect("section 1");
    let first = body
        .find(">2. Introduction and method<")
        .expect("section 2");
    assert!(control < first);
    // Contents, figures and tables lists, as Word fields with entries.
    assert!(body.contains("TOC \\o &quot;1-2&quot;"), "contents");
    assert!(body.contains("TOC \\h \\z \\c &quot;Figure&quot;"));
    assert!(body.contains("TOC \\h \\z \\c &quot;Table&quot;"));
    assert!(body.contains("w:anchor=\"_TocMotifH1\""));
    // Captions are numbered by Word.
    assert!(body.contains(" SEQ Figure \\* ARABIC "));
    assert!(body.contains(" SEQ Table \\* ARABIC "));
    assert!(!body.contains("{{content}}"));
    // Pictures are in the package, PNG and SVG.
    assert!(p.iter().any(|(n, _)| n == "word/media/motif-figure-1.png"));
    assert!(p.iter().any(|(n, _)| n == "word/media/motif-figure-1.svg"));
    let rels = part(&p, "word/_rels/document.xml.rels");
    assert!(rels.contains("Target=\"media/motif-figure-1.png\""));
    assert!(part(&p, "word/settings.xml").contains("<w:updateFields w:val=\"true\"/>"));
    assert!(part(&p, "docProps/core.xml")
        .contains("<dc:title>ArchiSurance online claims: High-Level Architecture</dc:title>"));
    // The added styles are there.
    let styles = part(&p, "word/styles.xml");
    for id in [
        "Heading1",
        "Heading2",
        "Caption",
        "TOC1",
        "TableGrid",
        "Title",
    ] {
        assert!(styles.contains(&format!("w:styleId=\"{id}\"")), "{id}");
    }
}

#[test]
fn a_template_keeps_its_own_text_and_takes_the_design_at_its_marker() {
    let doc = hla();
    let t = template(true, true);
    let info = motif_word::template_info(&t).unwrap();
    assert!(info.content_marker && info.contents && info.numbered_headings);
    assert_eq!(info.markers, ["title", "version", "date", "content"]);
    let w = motif_word::write(
        &doc,
        Some(&t),
        &figure,
        &motif_word::Options {
            date: "16 December 2026".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let p = parts(&w.bytes);
    well_formed(&p);
    // A template becomes a document.
    let types = part(&p, "[Content_Types].xml");
    assert!(types.contains("wordprocessingml.document.main+xml"));
    assert!(!types.contains("template.main+xml"));
    assert!(types.contains("Extension=\"png\""));
    let body = part(&p, "word/document.xml");
    // Markers filled, split runs and all; the title is on the cover, so
    // Motif adds no title of its own.
    assert!(body.contains("ArchiSurance online claims: High-Level Architecture</w:t>"));
    assert!(body.contains("Issue 0.3 draft on 16 December 2026"));
    assert!(!body.contains("{{"));
    assert!(!body.contains("w:val=\"Title\""));
    // The design sits at the marker, before the template's annex.
    let at = body.find("Document control").unwrap();
    assert!(at < body.find("Annex: signatures").unwrap());
    assert!(body.find("Issue 0.3").unwrap() < at);
    // The template's contents is used, not doubled; its numbered
    // headings number the sections, so Motif's numbers come off.
    assert_eq!(body.matches(" TOC \\o").count(), 1);
    assert!(
        body.contains("w:val=\"berschrift1\""),
        "the template's Heading 1 id"
    );
    assert!(body.contains(">Introduction and method<"));
    assert!(!body.contains(">2. Introduction and method<"));
    assert!(w.notes.iter().any(|n| n.contains("own table of contents")));
    // Headers carry markers too.
    let header = part(&p, "word/header1.xml");
    assert!(
        header.contains("High-Level Architecture commit 4f2c9e1"),
        "{header}"
    );
    // Figures fit between the template's margins (8640 twips = 432 pt).
    assert!(
        body.contains("<wp:extent cx=\"5486400\""),
        "fits 432 pt wide"
    );
    assert!(body.contains("xmlns:wp="));
}

#[test]
fn a_template_without_a_marker_gets_the_design_after_its_text() {
    let doc = hla();
    let t = String::from_utf8(
        parts(&template(false, false))
            .into_iter()
            .find(|(n, _)| n == "word/document.xml")
            .unwrap()
            .1,
    )
    .unwrap();
    assert!(t.contains("{{content}}"));
    // Same template with the marker taken out.
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(template(false, false))).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut b = vec![];
        f.read_to_end(&mut b).unwrap();
        if f.name() == "word/document.xml" {
            b = String::from_utf8(b)
                .unwrap()
                .replace("{{content}}", "")
                .into_bytes();
        }
        out.start_file(f.name(), zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&b).unwrap();
    }
    let t = out.finish().unwrap().into_inner();
    let w = motif_word::write(&doc, Some(&t), &figure, &Default::default()).unwrap();
    let p = parts(&w.bytes);
    well_formed(&p);
    let body = part(&p, "word/document.xml");
    assert!(body.find("Annex: signatures").unwrap() < body.find("1. Document control").unwrap());
    // The body's section properties stay last.
    assert!(body.rfind("<w:sectPr").unwrap() > body.rfind("Document control").unwrap());
    assert!(
        body.contains(" TOC \\o"),
        "Motif's contents, as the template has none"
    );
}

#[test]
fn macro_templates_are_refused() {
    let t = String::from_utf8(template(false, false)).unwrap_or_default();
    let _ = t;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(template(false, false))).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let mut b = vec![];
        f.read_to_end(&mut b).unwrap();
        if f.name() == "[Content_Types].xml" {
            b = String::from_utf8(b)
                .unwrap()
                .replace(
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml",
                    "application/vnd.ms-word.template.macroEnabledTemplate.main+xml",
                )
                .into_bytes();
        }
        out.start_file(f.name(), zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&b).unwrap();
    }
    let t = out.finish().unwrap().into_inner();
    assert!(matches!(
        motif_word::write(&hla(), Some(&t), &figure, &Default::default()),
        Err(motif_word::Error::Macros)
    ));
}
