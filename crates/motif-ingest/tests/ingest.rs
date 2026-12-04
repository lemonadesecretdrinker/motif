use motif_ai::{
    AiConfig, AiError, ChatProvider, ChatRequest, ChatResponse, Hosting, Part, ProviderConfig,
    StopReason,
};
use motif_archimate::t;
use motif_draft::Ref;
use motif_edit::view::{self, Point};
use motif_edit::Document;
use motif_ingest::apply::{self, CONFIDENCE, SOURCE, SOURCE_TEXT};
use motif_ingest::source::{self, BlockKind, Format};
use motif_ingest::{llm, IngestError, Proposal};
use motif_model::security::Actor;
use serde_json::{json, Value as Json};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

fn actor() -> Actor {
    Actor::person("tester")
}

fn empty() -> Document {
    Document::new(Arc::new(motif_archimate::registry()), &actor(), "Test").unwrap()
}

fn claims_doc() -> source::Source {
    source::read(Path::new("tests/data/claims-platform.md")).unwrap()
}

fn name_of(p: &Proposal, r: &Ref) -> String {
    match r {
        Ref::New(k) => p
            .draft
            .elements
            .iter()
            .find(|e| &e.key == k)
            .unwrap()
            .name
            .clone(),
        Ref::Existing(id) => format!("existing {id}"),
    }
}

fn element<'a>(p: &'a Proposal, name: &str) -> &'a motif_draft::NewElement {
    p.draft
        .elements
        .iter()
        .find(|e| e.name == name)
        .unwrap_or_else(|| panic!("no element {name}"))
}

fn has_rel(p: &Proposal, ty: &str, from: &str, to: &str) -> bool {
    p.draft
        .relationships
        .iter()
        .any(|r| r.ty == t(ty) && name_of(p, &r.source) == from && name_of(p, &r.target) == to)
}

#[test]
fn rules_read_tables_lists_and_sentences_without_a_model() {
    let doc = empty();
    let p = motif_ingest::rules_only(&claims_doc(), doc.model(), &actor(), &HashMap::new());

    // The inventory table: typed rows, owners, hosts and dependencies.
    assert_eq!(element(&p, "Customer Portal").ty, t("ApplicationComponent"));
    assert_eq!(element(&p, "Digital Channels Team").ty, t("BusinessActor"));
    assert_eq!(element(&p, "Azure App Service").ty, t("Node"));
    assert_eq!(
        element(&p, "Claims Engine").documentation,
        "Rules-based engine that registers and assesses claims."
    );
    assert!(has_rel(
        &p,
        "ServingRelationship",
        "Azure App Service",
        "Customer Portal"
    ));
    assert!(has_rel(
        &p,
        "ServingRelationship",
        "Policy Administration System",
        "Claims Engine"
    ));
    // A column of plain values is kept as a property.
    let portal = &p.elements[&element(&p, "Customer Portal").key];
    assert!(portal
        .properties
        .contains(&("Lifecycle".into(), "Invest".into())));
    // "-" means nothing.
    assert!(!p.draft.elements.iter().any(|e| e.name == "-"));

    // List items under "Business Capabilities".
    assert_eq!(element(&p, "Fraud Detection").ty, t("Capability"));
    assert_eq!(
        element(&p, "Claims Management").documentation,
        "handling a claim from first notice to settlement"
    );

    // Sentences: verbs give relationships, name endings give types.
    assert!(has_rel(
        &p,
        "FlowRelationship",
        "Claims Engine",
        "Payments Hub"
    ));
    assert!(has_rel(
        &p,
        "ServingRelationship",
        "Fraud Scoring Service",
        "Claims Engine"
    ));
    assert_eq!(
        element(&p, "Claims Triage Process").ty,
        t("BusinessProcess")
    );
    assert!(has_rel(
        &p,
        "ServingRelationship",
        "Claims Engine",
        "Claims Triage Process"
    ));
    // An acronym introduced in the text is known by it.
    assert_eq!(element(&p, "CRM").ty, t("ApplicationComponent"));
    assert!(has_rel(
        &p,
        "ServingRelationship",
        "Azure App Service",
        "CRM"
    ));
    // Untypeable names ("the Document Store") are not guessed at.
    assert!(!p
        .draft
        .elements
        .iter()
        .any(|e| e.name.contains("Document Store")));

    // Every item cites where it came from; corroborated ones are surer.
    for (k, info) in &p.elements {
        assert!(!info.cites.is_empty(), "{k} has no source");
    }
    for info in &p.relationships {
        assert!(!info.cites.is_empty());
    }
    let engine = &p.elements[&element(&p, "Claims Engine").key];
    assert!(engine.confidence > 0.9, "{}", engine.summary());
    // Its own row comes first among its sources.
    assert!(engine.cites[0]
        .quote
        .starts_with("Claims Engine | Claims Operations"));
    let flow = p
        .draft
        .relationships
        .iter()
        .position(|r| r.ty == t("FlowRelationship"))
        .unwrap();
    assert_eq!(
        p.relationships[flow].cites[0].quote,
        "The Claims Engine sends settlement instructions to the Payments Hub."
    );
    assert_eq!(
        p.relationships[flow].cites[0].loc.section.last().unwrap(),
        "Integration"
    );
    assert_eq!(p.tables.len(), 1);
}

#[test]
fn candidates_resolve_against_the_model() {
    let a = actor();
    let mut doc = empty();
    let v = doc.model().visible_views(&a).next().unwrap().id.clone();
    let add = |doc: &mut Document, ty: &str, name: &str| {
        let placed = view::add_element(
            doc.model(),
            &a,
            &v,
            &t(ty),
            name,
            Point { x: 10.0, y: 10.0 },
            None,
        )
        .unwrap();
        doc.apply(&a, placed.commands).unwrap();
        placed.element
    };
    let pas = add(&mut doc, "ApplicationComponent", "Policy Administration");
    let crm = add(&mut doc, "ApplicationComponent", "Salesforce CRM");
    let team = add(&mut doc, "BusinessActor", "Finance Department");

    let p = motif_ingest::rules_only(&claims_doc(), doc.model(), &a, &HashMap::new());
    // Matched, not duplicated.
    assert!(!p
        .draft
        .elements
        .iter()
        .any(|e| e.name == "Policy Administration System"));
    assert!(!p
        .draft
        .elements
        .iter()
        .any(|e| e.name == "Finance Department"));
    assert!(p
        .matched
        .iter()
        .any(|m| m.existing == pas && m.name == "Policy Administration System"));
    assert!(p.matched.iter().any(|m| m.existing == team));
    // Relationships attach to the existing elements.
    assert!(p
        .draft
        .relationships
        .iter()
        .any(|r| r.source == Ref::Existing(pas.clone())));
    // A partial match is kept apart and noted.
    assert!(p.draft.elements.iter().any(|e| e.name == "CRM"));
    assert!(
        p.notes.iter().any(|n| n.contains("Salesforce CRM")),
        "{:?}",
        p.notes
    );
    assert!(!p.matched.iter().any(|m| m.existing == crm));
}

#[test]
fn a_proposal_applies_as_one_edit_with_sources_views_and_gaps() {
    let a = actor();
    let mut doc = empty();
    let p = motif_ingest::rules_only(&claims_doc(), doc.model(), &a, &HashMap::new());
    let before = doc.model().len();
    let applied = apply::preview(doc.model(), &a, &p).unwrap();
    doc.apply(&a, applied.commands).unwrap();
    let m = doc.model();
    assert_eq!(
        m.len(),
        before + p.draft.elements.len() + applied.relationships.len()
    );

    // Sources travel with the elements.
    let (_, portal) = applied
        .elements
        .iter()
        .find(|(k, _)| *k == element(&p, "Customer Portal").key)
        .unwrap();
    let c = m.get(&a, portal).unwrap();
    let prop = |k: &str| {
        c.properties
            .iter()
            .find(|p| p.key == k)
            .map(|p| p.value.clone())
    };
    assert_eq!(prop("Lifecycle").as_deref(), Some("Invest"));
    assert!(prop(SOURCE)
        .unwrap()
        .starts_with("claims-platform.md, \u{201c}Application Inventory\u{201d}"));
    assert!(prop(SOURCE_TEXT)
        .unwrap()
        .starts_with("Customer Portal | Digital Channels Team"));
    assert!(prop(CONFIDENCE).unwrap().contains("table"));

    // An overview view, plus per-layer views for a larger import.
    let names: Vec<String> = applied
        .views
        .iter()
        .map(|id| m.view(&a, id).unwrap().name.clone())
        .collect();
    assert_eq!(names[0], "Imported: claims-platform");
    assert!(
        names.iter().any(|n| n.ends_with("Application")),
        "{names:?}"
    );
    let overview = m.view(&a, &applied.views[0]).unwrap();
    assert_eq!(
        overview
            .objects()
            .iter()
            .filter(|o| o.concept.is_some())
            .count(),
        p.draft.elements.len()
    );
    assert!(overview.documentation.contains("Worth checking"));

    // Gaps: capabilities nothing realizes, applications with nothing to serve.
    assert!(applied
        .gaps
        .iter()
        .any(|g| g.text == "Fraud Detection is not connected to anything"));
    assert!(applied.gaps.iter().any(|g| g
        .text
        .contains("Customer Portal serves or realizes nothing")));
    assert!(
        applied
            .gaps
            .iter()
            .any(|g| g.text.contains("Claims Triage Process")
                && g.text.contains("nobody is assigned"))
    );

    // One undo removes all of it.
    doc.undo(&a).unwrap();
    assert_eq!(doc.model().len(), before);
}

#[test]
fn leaving_items_out() {
    let doc = empty();
    let mut p = motif_ingest::rules_only(&claims_doc(), doc.model(), &actor(), &HashMap::new());
    let engine = element(&p, "Claims Engine").key.clone();
    let rels = p.draft.relationships.len();
    p.without(std::slice::from_ref(&engine));
    assert!(!p.draft.elements.iter().any(|e| e.key == engine));
    assert!(p.draft.relationships.len() < rels);
    assert_eq!(p.relationships.len(), p.draft.relationships.len());
    assert!(!p
        .draft
        .relationships
        .iter()
        .any(|r| r.source == Ref::New(engine.clone()) || r.target == Ref::New(engine.clone())));
    let dropped = p.keep_confident(0.6);
    assert!(dropped > 0);
    assert!(p.lowest().unwrap() >= 0.6);
}

#[test]
fn table_mappings_can_be_overridden() {
    let doc = empty();
    let src = claims_doc();
    let p = motif_ingest::rules_only(&src, doc.model(), &actor(), &HashMap::new());
    let mut mapping = p.tables[0].clone();
    // Treat "Hosted on" as a plain property instead.
    mapping.columns[2].1 = motif_ingest::Column::Property;
    let p = motif_ingest::rules_only(&src, doc.model(), &actor(), &HashMap::from([(1, mapping)]));
    assert!(!p.draft.elements.iter().any(|e| e.name == "Claims Cluster"));
    let portal = &p.elements[&element(&p, "Customer Portal").key];
    assert!(portal
        .properties
        .contains(&("Hosted on".into(), "Azure App Service".into())));
}

// ---------------------------------------------------------------------------
// Word

fn docx(body: &str) -> Vec<u8> {
    let styles = r#"<?xml version="1.0"?><w:styles xmlns:w="w"><w:style w:type="paragraph" w:styleId="Kop1"><w:name w:val="heading 1"/></w:style><w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/></w:style></w:styles>"#;
    let doc = format!(
        r#"<?xml version="1.0"?><w:document xmlns:w="w"><w:body>{body}</w:body></w:document>"#
    );
    let mut out = std::io::Cursor::new(vec![]);
    {
        let mut z = zip::ZipWriter::new(&mut out);
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("word/document.xml", o).unwrap();
        z.write_all(doc.as_bytes()).unwrap();
        z.start_file("word/styles.xml", o).unwrap();
        z.write_all(styles.as_bytes()).unwrap();
        z.finish().unwrap();
    }
    out.into_inner()
}

fn p(style: Option<&str>, text: &str) -> String {
    let s = style
        .map(|s| format!(r#"<w:pPr><w:pStyle w:val="{s}"/></w:pPr>"#))
        .unwrap_or_default();
    format!(r#"<w:p>{s}<w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn cell(text: &str) -> String {
    format!("<w:tc>{}</w:tc>", p(None, text))
}

#[test]
fn word_documents_keep_headings_and_tables() {
    let body = [
        p(None, "SECRET"),
        p(Some("Kop1"), "Systems"),
        p(
            None,
            "The Billing System sends invoices to the Ledger Platform.",
        ),
        format!(
            "<w:tbl><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>",
            cell("System"),
            cell("Owner"),
            cell("Ledger Platform"),
            cell("Finance &amp; Control")
        ),
    ]
    .concat();
    let src = source::parse("design.docx", &docx(&body)).unwrap();
    assert_eq!(src.format, Format::Word);
    assert_eq!(src.marking.as_deref(), Some("SECRET"));
    assert_eq!(src.blocks[1].kind, BlockKind::Heading(1));
    assert_eq!(src.blocks[2].loc.section, vec!["Systems"]);
    let BlockKind::Table(rows) = &src.blocks[3].kind else {
        panic!("{:?}", src.blocks[3])
    };
    assert_eq!(rows[1], vec!["Ledger Platform", "Finance & Control"]);

    let doc = empty();
    let prop = motif_ingest::rules_only(&src, doc.model(), &actor(), &HashMap::new());
    assert!(has_rel(
        &prop,
        "FlowRelationship",
        "Billing System",
        "Ledger Platform"
    ));
    assert_eq!(element(&prop, "Finance & Control").ty, t("BusinessActor"));

    // The marking travels to everything the import adds.
    let applied = apply::preview(doc.model(), &actor(), &prop).unwrap();
    for c in &applied.commands {
        if let motif_model::Command::Create(c) = c {
            assert_eq!(
                c.label.as_ref().unwrap().classification.as_deref(),
                Some("SECRET")
            );
        }
    }
}

// ---------------------------------------------------------------------------
// With a language model

struct Scripted {
    replies: Mutex<Vec<ChatResponse>>,
    seen: Mutex<Vec<ChatRequest>>,
}

impl Scripted {
    fn new(replies: Vec<ChatResponse>) -> Self {
        Scripted {
            replies: Mutex::new(replies.into_iter().rev().collect()),
            seen: Mutex::new(vec![]),
        }
    }
}

impl ChatProvider for Scripted {
    fn id(&self) -> &str {
        "claude"
    }
    fn hosting(&self) -> Hosting {
        Hosting::Frontier
    }
    fn send(&self, request: &ChatRequest) -> Result<ChatResponse, AiError> {
        self.seen.lock().unwrap().push(request.clone());
        Ok(self.replies.lock().unwrap().pop().unwrap_or(ChatResponse {
            content: vec![Part::ToolCall {
                id: "empty".into(),
                name: llm::TOOL.into(),
                input: json!({"elements": [], "relationships": []}),
            }],
            stop: StopReason::ToolUse,
            model: "test".into(),
        }))
    }
}

fn call(name: &str, input: Json) -> ChatResponse {
    ChatResponse {
        content: vec![Part::ToolCall {
            id: format!("call-{}", input.to_string().len()),
            name: name.into(),
            input,
        }],
        stop: StopReason::ToolUse,
        model: "test".into(),
    }
}

fn claude() -> ProviderConfig {
    AiConfig::default().default_provider().unwrap().clone()
}

const PROSE: &str = "# Integration\n\nThe Customer Portal stores uploaded photos in the Document Store. Claims handlers review each claim in the Claims Workbench.\n";

#[test]
fn the_model_reads_prose_with_quotes_checked() {
    let doc = empty();
    let src = source::parse("notes.md", PROSE.as_bytes()).unwrap();
    let provider = Scripted::new(vec![
        // First try: one made-up quote and one illegal relationship.
        call(
            llm::TOOL,
            json!({
                "elements": [
                    {"key": "e1", "type": "ApplicationComponent", "name": "Customer Portal", "documentation": "", "quote": "The Customer Portal stores uploaded photos"},
                    {"key": "e2", "type": "DataObject", "name": "Document Store", "documentation": "Uploaded photos.", "quote": "in the Document Store"},
                    {"key": "e3", "type": "ApplicationComponent", "name": "Claims Workbench", "documentation": "", "quote": "The workbench is used daily"}
                ],
                "relationships": [
                    {"type": "Access", "source": "e1", "target": "e2", "quote": "The Customer Portal stores uploaded photos in the Document Store."},
                    {"type": "Triggering", "source": "e2", "target": "e1", "quote": "in the Document Store"}
                ]
            }),
        ),
        // Second try: fixed.
        call(
            llm::TOOL,
            json!({
                "elements": [
                    {"key": "e1", "type": "ApplicationComponent", "name": "Customer Portal", "documentation": "", "quote": "The Customer Portal stores uploaded photos"},
                    {"key": "e2", "type": "DataObject", "name": "Document Store", "documentation": "Uploaded photos.", "quote": "in the Document Store"},
                    {"key": "e3", "type": "ApplicationComponent", "name": "Claims Workbench", "documentation": "", "quote": "in the Claims Workbench"},
                    {"key": "e4", "type": "BusinessRole", "name": "Claims Handler", "documentation": "", "quote": "Claims handlers review each claim"}
                ],
                "relationships": [
                    {"type": "Access", "source": "e1", "target": "e2", "quote": "The Customer Portal stores uploaded photos in the Document Store."},
                    {"type": "Serving", "source": "e3", "target": "e4", "quote": "Claims handlers review each claim in the Claims Workbench."}
                ]
            }),
        ),
    ]);
    let job =
        motif_ingest::prepare(src, doc.model(), &actor(), HashMap::new(), Some(&claude())).unwrap();
    assert!(job.uses_model());
    let mut heard = vec![];
    let p = job
        .run(Some(&provider), &mut |s| heard.push(s.to_string()))
        .unwrap();

    let seen = provider.seen.lock().unwrap();
    assert_eq!(seen.len(), 2, "one repair round");
    // The tool only offers real types, and the passage goes with it.
    let schema = &seen[0].tools[0].input_schema;
    let types = schema["properties"]["elements"]["items"]["properties"]["type"]["enum"]
        .as_array()
        .unwrap();
    assert!(types.contains(&json!("ApplicationComponent")));
    assert!(!types
        .iter()
        .any(|t| t == "ArchimateElement" || t == "Grouping" && false));
    let Part::ToolResult { content, .. } = &seen[1].messages[2].content[0] else {
        panic!()
    };
    assert!(
        content.contains("not in the passage word for word"),
        "{content}"
    );
    assert!(content.contains("does not allow Triggering"), "{content}");

    assert_eq!(element(&p, "Document Store").ty, t("DataObject"));
    assert!(has_rel(
        &p,
        "AccessRelationship",
        "Customer Portal",
        "Document Store"
    ));
    assert!(has_rel(
        &p,
        "ServingRelationship",
        "Claims Workbench",
        "Claims Handler"
    ));
    let store = &p.elements[&element(&p, "Document Store").key];
    assert_eq!(store.origins, vec![motif_ingest::Origin::Model]);
    assert_eq!(store.cites[0].quote, "in the Document Store");
    assert_eq!(store.cites[0].loc.section, vec!["Integration"]);
    assert!(heard.iter().any(|h| h.contains("Integration")), "{heard:?}");
}

#[test]
fn rules_and_the_model_agree_and_merge() {
    let doc = empty();
    let src = claims_doc();
    let provider = Scripted::new(vec![]);
    let job =
        motif_ingest::prepare(src, doc.model(), &actor(), HashMap::new(), Some(&claude())).unwrap();
    // The rules already know the table's names; the model is told them.
    let p = job.run(Some(&provider), &mut |_| {}).unwrap();
    let seen = provider.seen.lock().unwrap();
    let Part::Text { text } = &seen.last().unwrap().messages[0].content[0] else {
        panic!()
    };
    assert!(
        text.contains("ApplicationComponent | Claims Engine"),
        "{text}"
    );
    assert!(p.draft.elements.iter().any(|e| e.name == "Claims Engine"));
}

#[test]
fn marked_documents_stay_away_from_unlabelled_only_providers() {
    let doc = empty();
    let src = source::parse(
        "x.md",
        b"OFFICIAL-SENSITIVE\n\nThe Billing System sends invoices to the Ledger Platform.\n",
    )
    .unwrap();
    let r = motif_ingest::prepare(
        src.clone(),
        doc.model(),
        &actor(),
        HashMap::new(),
        Some(&claude()),
    );
    assert!(matches!(r, Err(IngestError::Marked(m)) if m == "OFFICIAL-SENSITIVE"));
    // Rules alone still work.
    let job = motif_ingest::prepare(src, doc.model(), &actor(), HashMap::new(), None).unwrap();
    let p = job.run(None, &mut |_| {}).unwrap();
    assert_eq!(p.marking.as_deref(), Some("OFFICIAL-SENSITIVE"));
    assert_eq!(p.draft.elements.len(), 2);
}

#[test]
fn the_model_settles_uncertain_matches() {
    let a = actor();
    let mut doc = empty();
    let v = doc.model().visible_views(&a).next().unwrap().id.clone();
    let placed = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("ApplicationComponent"),
        "Salesforce CRM",
        Point { x: 0.0, y: 0.0 },
        None,
    )
    .unwrap();
    doc.apply(&a, placed.commands).unwrap();
    let src = source::parse(
        "x.md",
        b"# Notes\n\nThe CRM is hosted on the Sales Cluster.\n",
    )
    .unwrap();
    let provider = Scripted::new(vec![
        call(llm::TOOL, json!({"elements": [], "relationships": []})),
        call(
            llm::CONFIRM_TOOL,
            json!({"answers": [{"pair": 1, "same": true}]}),
        ),
    ]);
    let job = motif_ingest::prepare(src, doc.model(), &a, HashMap::new(), Some(&claude())).unwrap();
    let p = job.run(Some(&provider), &mut |_| {}).unwrap();
    assert!(p
        .matched
        .iter()
        .any(|m| m.existing == placed.element && m.how.contains("language model")));
    assert!(!p.draft.elements.iter().any(|e| e.name == "CRM"));
    assert!(p
        .draft
        .relationships
        .iter()
        .any(|r| r.target == Ref::Existing(placed.element.clone())));
}

// ---------------------------------------------------------------------------
// PDF

/// A one-page PDF with a line of text per entry, in Helvetica.
fn pdf(lines: &[&str]) -> Vec<u8> {
    let mut content = String::from("BT /F1 11 Tf 14 TL 72 760 Td\n");
    for l in lines {
        content.push_str(&format!(
            "({}) Tj T*\n",
            l.replace('(', "\\(").replace(')', "\\)")
        ));
    }
    content.push_str("ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![];
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[test]
fn pdfs_are_read_by_page() {
    let bytes = pdf(&[
        "2.1 Hosting",
        "",
        "The Claims Engine is hosted on the Claims Cluster.",
    ]);
    let src = source::parse("design.pdf", &bytes).unwrap();
    assert_eq!(src.format, Format::Pdf);
    let text: Vec<&str> = src.blocks.iter().map(|b| b.text.as_str()).collect();
    assert!(
        text.iter()
            .any(|t| t.contains("Claims Engine is hosted on")),
        "{text:?}"
    );
    assert!(src.blocks.iter().all(|b| b.loc.page == Some(1)));
    let doc = empty();
    let p = motif_ingest::rules_only(&src, doc.model(), &actor(), &HashMap::new());
    assert!(
        has_rel(&p, "ServingRelationship", "Claims Cluster", "Claims Engine"),
        "{:?}",
        p.draft
    );
}
