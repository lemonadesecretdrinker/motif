use motif_ai::{
    AiConfig, AiError, ChatProvider, ChatRequest, ChatResponse, Hosting, Part, ProviderConfig,
    Role, StopReason,
};
use motif_archimate::t;
use motif_draft::{check, draft, known_elements, preview, tool_spec, DraftError, Ref, TOOL};
use motif_edit::view::{self, Point};
use motif_edit::Document;
use motif_model::security::{Actor, SecurityLabel};
use motif_model::{Command, ObjectId};
use serde_json::{json, Value as Json};
use std::sync::{Arc, Mutex};

/// Answers with scripted responses and keeps the requests it was sent.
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
    fn requests(&self) -> Vec<ChatRequest> {
        self.seen.lock().unwrap().clone()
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
        Ok(self
            .replies
            .lock()
            .unwrap()
            .pop()
            .expect("a scripted reply"))
    }
}

fn proposal(input: Json) -> ChatResponse {
    ChatResponse {
        content: vec![
            Part::Text {
                text: "Here is the change.".into(),
            },
            Part::ToolCall {
                id: format!("call-{}", input.to_string().len()),
                name: TOOL.into(),
                input,
            },
        ],
        stop: StopReason::ToolUse,
        model: "claude-opus-5-5".into(),
    }
}

fn claude() -> ProviderConfig {
    AiConfig::default().default_provider().unwrap().clone()
}

fn actor() -> Actor {
    Actor::person("tester")
}

/// A model with a call centre role on its first view.
fn setup() -> (Document, ObjectId, ObjectId) {
    let a = actor();
    let mut doc = Document::new(Arc::new(motif_archimate::registry()), &a, "Test").unwrap();
    let v = doc.model().visible_views(&a).next().unwrap().id.clone();
    let role = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("BusinessRole"),
        "Call Centre",
        Point { x: 40.0, y: 40.0 },
        None,
    )
    .unwrap();
    doc.apply(&a, role.commands).unwrap();
    (doc, v, role.element)
}

#[test]
fn a_described_change_becomes_one_typed_undoable_edit() {
    let a = actor();
    let (mut doc, v, role) = setup();
    let ai = Scripted::new(vec![proposal(json!({
        "summary": "A claims triage service for the call centre.",
        "elements": [
            {"key": "e1", "type": "BusinessService", "name": "Claims Triage", "documentation": "Sorts incoming claims."},
            {"key": "e2", "type": "ApplicationComponent", "name": "Triage Engine", "documentation": ""}
        ],
        "relationships": [
            {"type": "ServingRelationship", "source": "e1", "target": role.0, "name": ""},
            {"type": "Serving", "source": "e2", "target": "e1", "name": ""}
        ]
    }))]);
    let d = draft(&ai, &claude(), doc.model(), &a, &v, "add claims triage").unwrap();
    assert_eq!(d.elements.len(), 2);
    assert_eq!(d.relationships.len(), 2);
    assert_eq!(d.relationships[0].target, Ref::Existing(role.clone()));
    assert!(d.dropped.is_empty());

    // The request offered one strict tool and described the model.
    let req = &ai.requests()[0];
    assert_eq!(req.tools.len(), 1);
    assert!(req.tools[0].strict);
    let Part::Text { text } = &req.messages[0].content[0] else {
        panic!()
    };
    assert!(text.contains(&format!("{} | BusinessRole | Call Centre", role)));
    assert!(text.contains("add claims triage"));

    let p = preview(doc.model(), &a, &v, &d).unwrap();
    assert_eq!((p.shapes.len(), p.lines.len()), (2, 2));
    let before = doc.model().len();
    doc.apply(&a, p.commands).unwrap();
    assert_eq!(doc.model().len(), before + 4);
    let vw = doc.model().view(&a, &v).unwrap();
    assert_eq!(vw.children.len(), 3);
    assert_eq!(vw.connections().len(), 2);
    // Placed below the existing shape, the business row above the application row.
    let y = |s: &ObjectId| view::shape_rect(vw, s).unwrap().0.y;
    assert!(y(&p.shapes[0]) > 95.0);
    assert!(y(&p.shapes[1]) > y(&p.shapes[0]));

    // One undo step takes it all away.
    doc.undo(&a).unwrap();
    assert_eq!(doc.model().len(), before);
    assert_eq!(doc.model().view(&a, &v).unwrap().children.len(), 1);
}

#[test]
fn illegal_relationships_go_back_to_be_fixed() {
    let a = actor();
    let (doc, v, role) = setup();
    let bad = json!({
        "summary": "x",
        "elements": [{"key": "d", "type": "DataObject", "name": "Claim", "documentation": ""}],
        "relationships": [{"type": "AssignmentRelationship", "source": "d", "target": role.0, "name": ""}]
    });
    let good = json!({
        "summary": "x",
        "elements": [{"key": "d", "type": "DataObject", "name": "Claim", "documentation": ""}],
        "relationships": []
    });
    let ai = Scripted::new(vec![proposal(bad), proposal(good)]);
    let d = draft(&ai, &claude(), doc.model(), &a, &v, "claims").unwrap();
    assert_eq!(d.elements.len(), 1);
    let reqs = ai.requests();
    assert_eq!(reqs.len(), 2);
    // The first answer is replayed, then the problems as a tool error.
    let fix = &reqs[1].messages;
    assert_eq!(fix[1].role, Role::Assistant);
    let Part::ToolResult {
        content, is_error, ..
    } = &fix[2].content[0]
    else {
        panic!("expected a tool result")
    };
    assert!(*is_error);
    assert!(
        content.contains(
            "does not allow AssignmentRelationship from DataObject \"Claim\" to BusinessRole"
        ),
        "{content}"
    );
}

#[test]
fn what_stays_wrong_is_left_out_and_listed() {
    let a = actor();
    let (doc, v, _) = setup();
    let input = json!({
        "summary": "x",
        "elements": [
            {"key": "a", "type": "BusinessElement", "name": "Abstract", "documentation": ""},
            {"key": "b", "type": "Sketchy", "name": "Untyped", "documentation": ""},
            {"key": "c", "type": "Node", "name": "Server", "documentation": ""}
        ],
        "relationships": [{"type": "Serving", "source": "c", "target": "nowhere", "name": ""}]
    });
    let ai = Scripted::new(vec![
        proposal(input.clone()),
        proposal(input.clone()),
        proposal(input),
    ]);
    let d = draft(&ai, &claude(), doc.model(), &a, &v, "x").unwrap();
    assert_eq!(ai.requests().len(), 3);
    assert_eq!(d.elements.len(), 1);
    assert_eq!(d.elements[0].ty, t("Node"));
    assert!(d.relationships.is_empty());
    assert_eq!(d.dropped.len(), 3, "{:?}", d.dropped);

    let nothing = json!({"summary": "", "elements": [
        {"key": "a", "type": "Sketchy", "name": "x", "documentation": ""}], "relationships": []});
    let ai = Scripted::new(vec![
        proposal(nothing.clone()),
        proposal(nothing.clone()),
        proposal(nothing),
    ]);
    assert!(matches!(
        draft(&ai, &claude(), doc.model(), &a, &v, "x"),
        Err(DraftError::Invalid(_))
    ));
}

#[test]
fn duplicates_reuse_existing_elements_and_relationships() {
    let a = actor();
    let (mut doc, v, role) = setup();
    let input = json!({
        "summary": "x",
        "elements": [
            {"key": "r", "type": "BusinessRole", "name": "call  centre", "documentation": ""},
            {"key": "s", "type": "BusinessService", "name": "Advice", "documentation": ""}
        ],
        "relationships": [{"type": "Serving", "source": "s", "target": "r", "name": ""}]
    });
    let known = known_elements(doc.model(), &a, &v, &claude());
    let (d, problems) = check(doc.model().registry(), &known, &input);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(d.reused, vec![("r".to_string(), role.clone())]);
    assert_eq!(d.elements.len(), 1);
    let p = preview(doc.model(), &a, &v, &d).unwrap();
    doc.apply(&a, p.commands).unwrap();
    assert_eq!(doc.model().view(&a, &v).unwrap().children.len(), 2);

    // Drafting the same relationship again, now between existing
    // elements, creates and draws nothing new.
    let mut again = motif_draft::Draft {
        relationships: d.relationships.clone(),
        ..Default::default()
    };
    again.relationships[0].source = Ref::Existing(p.elements[0].1.clone());
    again.relationships[0].target = Ref::Existing(role);
    let p2 = preview(doc.model(), &a, &v, &again).unwrap();
    assert!(p2.relationships.is_empty());
    assert!(p2.lines.is_empty());
}

#[test]
fn questions_and_refusals_are_not_drafts() {
    let a = actor();
    let (doc, v, _) = setup();
    let ask = ChatResponse {
        content: vec![Part::Text {
            text: "Which call centre do you mean?".into(),
        }],
        stop: StopReason::EndTurn,
        model: "m".into(),
    };
    let ai = Scripted::new(vec![ask]);
    match draft(&ai, &claude(), doc.model(), &a, &v, "x") {
        Err(DraftError::Answered(q)) => assert_eq!(q, "Which call centre do you mean?"),
        other => panic!("{other:?}"),
    }
    let no = ChatResponse {
        content: vec![],
        stop: StopReason::Refusal,
        model: "m".into(),
    };
    let ai = Scripted::new(vec![no]);
    assert!(matches!(
        draft(&ai, &claude(), doc.model(), &a, &v, "x"),
        Err(DraftError::Refused)
    ));
}

#[test]
fn the_tool_offers_only_concrete_types() {
    let r = motif_archimate::registry();
    let spec = tool_spec(&r);
    let props = &spec.input_schema["properties"];
    let el: Vec<&str> = props["elements"]["items"]["properties"]["type"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(el.contains(&"BusinessActor"));
    assert!(el.contains(&"Location"));
    assert!(!el.contains(&"BusinessElement"));
    assert!(!el.contains(&"ServingRelationship"));
    let rel = props["relationships"]["items"]["properties"]["type"]["enum"]
        .as_array()
        .unwrap();
    assert!(rel.contains(&json!("ServingRelationship")));
    // Strict tool use needs closed objects with every property required.
    assert_eq!(spec.input_schema["additionalProperties"], false);
    assert_eq!(
        props["elements"]["items"]["required"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn labelled_elements_stay_away_from_unlabelled_only_providers() {
    let a = actor();
    let (mut doc, v, role) = setup();
    doc.apply(
        &a,
        vec![Command::SetLabel {
            id: role.clone(),
            label: Some(SecurityLabel {
                policy_id: "NATO".into(),
                classification: Some("RESTRICTED".into()),
                categories: Default::default(),
            }),
        }],
    )
    .unwrap();
    let known = known_elements(doc.model(), &a, &v, &claude());
    assert!(known.iter().all(|k| k.id != role));
}

#[test]
fn a_prepared_draft_can_run_on_another_thread() {
    fn send<T: Send + 'static>(_: &T) {}
    let a = actor();
    let (doc, v, _) = setup();
    let prepared = motif_draft::prepare(&claude(), doc.model(), &a, &v, "x").unwrap();
    send(&prepared);
}
