//! BPMN 2.0 XML: read a `.bpmn` file (as Camunda Modeler, bpmn.io, Signavio
//! and most BPMN tools write it) into BPMN-typed concepts and the diagram's
//! geometry, and write them back out.
//!
//! Only meaning goes into concepts: pools, lanes, processes, activities,
//! events, gateways, data and the flows between them. Where things are drawn
//! (BPMN DI) comes back as [`DiShape`]s and [`DiEdge`]s, in the file's own
//! absolute coordinates; turning those into a view is the caller's job.
//!
//! What has no place in the Motif BPMN types (text annotations, groups,
//! conversations, choreographies) is listed in [`Diagram::skipped`], never
//! dropped silently.

use crate::t;
use motif_meta::{TypeRef, Value};
use motif_model::{Concept, ObjectId, Property};
use quick_xml::events::Event;
use quick_xml::Reader;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

/// A BPMN file's meaning and drawing.
#[derive(Clone, Debug, Default)]
pub struct Diagram {
    /// The diagram's name (the first process or collaboration name).
    pub name: String,
    /// BPMN-typed elements and relationships, ids as in the file.
    pub concepts: Vec<Concept>,
    /// Where each element is drawn.
    pub shapes: Vec<DiShape>,
    /// Where each flow is drawn.
    pub edges: Vec<DiEdge>,
    /// What was in the file but has no Motif type: "textAnnotation 'Note'".
    pub skipped: Vec<String>,
}

/// A rectangle in absolute diagram coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Bounds {
    pub fn centre(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    /// Where a line from the centre towards `(x, y)` leaves the box.
    pub fn edge_towards(&self, x: f64, y: f64) -> (f64, f64) {
        let (cx, cy) = self.centre();
        let (dx, dy) = (x - cx, y - cy);
        if dx == 0.0 && dy == 0.0 {
            return (cx, cy);
        }
        let sx = if dx != 0.0 {
            (self.w / 2.0) / dx.abs()
        } else {
            f64::INFINITY
        };
        let sy = if dy != 0.0 {
            (self.h / 2.0) / dy.abs()
        } else {
            f64::INFINITY
        };
        let s = sx.min(sy);
        (cx + dx * s, cy + dy * s)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiShape {
    /// The element drawn.
    pub id: ObjectId,
    pub bounds: Bounds,
    /// A sub-process drawn open, with its contents inside.
    pub expanded: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiEdge {
    /// The relationship drawn.
    pub id: ObjectId,
    /// Every waypoint, ends included.
    pub points: Vec<(f64, f64)>,
}

// ---------------------------------------------------------------------------
// A small tree of the file, enough to walk it.

#[derive(Clone, Debug, Default)]
struct Node {
    name: String,
    attrs: BTreeMap<String, String>,
    children: Vec<Node>,
    text: String,
}

impl Node {
    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.get(k).map(String::as_str)
    }
    fn kids<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
    fn kid(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }
}

fn local(name: &[u8]) -> String {
    let s = String::from_utf8_lossy(name);
    s.rsplit(':').next().unwrap_or(&s).to_string()
}

fn parse_tree(xml: &str) -> Result<Node, String> {
    let mut r = Reader::from_str(xml);
    let mut stack: Vec<Node> = vec![Node::default()];
    let open = |e: &quick_xml::events::BytesStart| -> Result<Node, String> {
        let mut n = Node {
            name: local(e.name().as_ref()),
            ..Default::default()
        };
        for a in e.attributes() {
            let a = a.map_err(|e| e.to_string())?;
            let v = a.unescape_value().map_err(|e| e.to_string())?.into_owned();
            n.attrs.insert(local(a.key.as_ref()), v);
        }
        Ok(n)
    };
    loop {
        match r.read_event().map_err(|e| format!("not BPMN XML: {e}"))? {
            Event::Start(e) => stack.push(open(&e)?),
            Event::Empty(e) => {
                let n = open(&e)?;
                stack.last_mut().unwrap().children.push(n);
            }
            Event::End(_) => {
                let n = stack.pop().ok_or("unbalanced XML")?;
                stack.last_mut().ok_or("unbalanced XML")?.children.push(n);
            }
            Event::Text(t) => {
                if let Some(n) = stack.last_mut() {
                    let s = t.decode().map_err(|e| e.to_string())?;
                    let s = quick_xml::escape::unescape(&s)
                        .map_err(|e| e.to_string())?
                        .into_owned();
                    n.text.push_str(&s);
                }
            }
            Event::CData(t) => {
                if let Some(n) = stack.last_mut() {
                    n.text.push_str(&String::from_utf8_lossy(&t));
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let root = stack.pop().ok_or("empty file")?;
    root.children
        .into_iter()
        .find(|c| c.name == "definitions")
        .ok_or_else(|| "not a BPMN file: no <definitions>".into())
}

// ---------------------------------------------------------------------------
// Reading

/// BPMN element names and the Motif type and attribute they become.
fn flow_node(name: &str) -> Option<(&'static str, Option<(&'static str, &'static str)>)> {
    Some(match name {
        "task" => ("Task", None),
        "userTask" => ("Task", Some(("taskType", "user"))),
        "serviceTask" => ("Task", Some(("taskType", "service"))),
        "sendTask" => ("Task", Some(("taskType", "send"))),
        "receiveTask" => ("Task", Some(("taskType", "receive"))),
        "manualTask" => ("Task", Some(("taskType", "manual"))),
        "scriptTask" => ("Task", Some(("taskType", "script"))),
        "businessRuleTask" => ("Task", Some(("taskType", "businessRule"))),
        "subProcess" | "adHocSubProcess" | "transaction" => ("SubProcess", None),
        "callActivity" => ("CallActivity", None),
        "startEvent" => ("StartEvent", None),
        "endEvent" => ("EndEvent", None),
        "intermediateCatchEvent" | "intermediateThrowEvent" | "boundaryEvent" => {
            ("IntermediateEvent", None)
        }
        "exclusiveGateway" => ("Gateway", Some(("gatewayType", "exclusive"))),
        "parallelGateway" => ("Gateway", Some(("gatewayType", "parallel"))),
        "inclusiveGateway" => ("Gateway", Some(("gatewayType", "inclusive"))),
        "eventBasedGateway" => ("Gateway", Some(("gatewayType", "eventBased"))),
        "complexGateway" => ("Gateway", Some(("gatewayType", "complex"))),
        "dataObjectReference" => ("DataObject", None),
        "dataStoreReference" => ("DataStore", None),
        _ => return None,
    })
}

fn trigger_of(n: &Node) -> Option<&'static str> {
    n.children.iter().find_map(|c| {
        Some(match c.name.as_str() {
            "messageEventDefinition" => "message",
            "timerEventDefinition" => "timer",
            "signalEventDefinition" => "signal",
            "errorEventDefinition" => "error",
            "escalationEventDefinition" => "escalation",
            "conditionalEventDefinition" => "conditional",
            "terminateEventDefinition" => "terminate",
            _ => return None,
        })
    })
}

struct Reading {
    concepts: Vec<Concept>,
    have: HashSet<String>,
    skipped: Vec<String>,
    /// Data input/output targets that are only placeholders (`property`).
    placeholders: HashSet<String>,
}

impl Reading {
    fn element(&mut self, id: &str, ty: &str, name: &str) -> &mut Concept {
        self.have.insert(id.to_string());
        let mut c = Concept::element(t(ty), name.trim()).with_id(id);
        c.name = c.name.split_whitespace().collect::<Vec<_>>().join(" ");
        self.concepts.push(c);
        self.concepts.last_mut().unwrap()
    }

    fn relation(&mut self, id: Option<&str>, ty: &str, s: &str, tg: &str) -> Option<&mut Concept> {
        if s.is_empty() || tg.is_empty() {
            return None;
        }
        let id = id
            .map(str::to_string)
            .unwrap_or_else(|| format!("{ty}_{s}_{tg}"));
        self.concepts.push(
            Concept::relationship(t(ty), ObjectId(s.into()), ObjectId(tg.into())).with_id(id),
        );
        self.concepts.last_mut()
    }

    fn skip(&mut self, n: &Node) {
        let name = n.attr("name").or(n.attr("text")).unwrap_or("");
        let text = n.kid("text").map(|t| t.text.trim()).unwrap_or(name);
        self.skipped.push(if text.is_empty() {
            n.name.clone()
        } else {
            format!("{} '{}'", n.name, text)
        });
    }

    /// The flow elements of a process or sub-process, contained by
    /// `owner`.
    fn flow_elements(&mut self, scope: &Node, owner: &str, names: &HashMap<String, String>) {
        let mut flows = vec![];
        for n in &scope.children {
            let id = n.attr("id").unwrap_or("");
            if let Some((ty, attr)) = flow_node(&n.name) {
                let mut name = n.attr("name").unwrap_or("").to_string();
                // A data reference may take its name from what it points at.
                if name.is_empty() {
                    if let Some(r) = n.attr("dataObjectRef").or(n.attr("dataStoreRef")) {
                        name = names.get(r).cloned().unwrap_or_default();
                    }
                }
                let c = self.element(id, ty, &name);
                if let Some((k, v)) = attr {
                    c.attributes.insert(k.into(), Value::String(v.into()));
                }
                if ty.ends_with("Event") {
                    if let Some(tr) = trigger_of(n) {
                        c.attributes
                            .insert("trigger".into(), Value::String(tr.into()));
                    }
                }
                if let Some(a) = n.attr("attachedToRef") {
                    c.properties.push(Property {
                        key: "bpmn:attachedToRef".into(),
                        value: a.into(),
                    });
                }
                if n.name == "intermediateThrowEvent" {
                    c.properties.push(Property {
                        key: "bpmn:throws".into(),
                        value: "true".into(),
                    });
                }
                if let Some(d) = n.kid("documentation") {
                    c.documentation = d.text.trim().to_string();
                }
                if !owner.is_empty() {
                    self.relation(None, "Contains", owner, id);
                }
                if ty == "SubProcess" {
                    self.flow_elements(n, id, names);
                }
                // Data read and written by an activity.
                for d in n.kids("dataInputAssociation") {
                    for s in d.kids("sourceRef") {
                        self.relation(d.attr("id"), "DataInputAssociation", s.text.trim(), id);
                    }
                    for p in d.kids("targetRef") {
                        self.placeholders.insert(p.text.trim().to_string());
                    }
                }
                for d in n.kids("dataOutputAssociation") {
                    for tg in d.kids("targetRef") {
                        self.relation(d.attr("id"), "DataOutputAssociation", id, tg.text.trim());
                    }
                }
            } else {
                match n.name.as_str() {
                    "sequenceFlow" => flows.push(n),
                    "dataObject"
                    | "dataStore"
                    | "laneSet"
                    | "documentation"
                    | "property"
                    | "extensionElements"
                    | "ioSpecification"
                    | "incoming"
                    | "outgoing"
                    | "association"
                    | "multiInstanceLoopCharacteristics"
                    | "standardLoopCharacteristics"
                    | "dataInputAssociation"
                    | "dataOutputAssociation" => {}
                    "textAnnotation" | "group" => self.skip(n),
                    _ if n.name.ends_with("EventDefinition") => {}
                    _ => self.skip(n),
                }
            }
        }
        for n in flows {
            let (s, tg) = (
                n.attr("sourceRef").unwrap_or(""),
                n.attr("targetRef").unwrap_or(""),
            );
            let name = n.attr("name").unwrap_or("").trim().to_string();
            let cond = n
                .kid("conditionExpression")
                .map(|c| c.text.trim().to_string());
            if let Some(c) = self.relation(n.attr("id"), "SequenceFlow", s, tg) {
                c.name = name;
                if let Some(x) = cond.filter(|x| !x.is_empty()) {
                    c.properties.push(Property {
                        key: "bpmn:condition".into(),
                        value: x,
                    });
                }
            }
        }
    }

    fn lanes(&mut self, set: &Node, owner: &str, owner_is_lane: bool) {
        for l in set.kids("lane") {
            let id = l.attr("id").unwrap_or("");
            self.element(id, "Lane", l.attr("name").unwrap_or(""));
            if !owner.is_empty() {
                let rel = if owner_is_lane { "Contains" } else { "LaneSet" };
                self.relation(None, rel, owner, id);
            }
            for r in l.kids("flowNodeRef") {
                self.relation(None, "LaneMembership", id, r.text.trim());
            }
            if let Some(child) = l.kid("childLaneSet") {
                self.lanes(child, id, true);
            }
        }
    }
}

/// Read a BPMN 2.0 XML file.
pub fn read(xml: &str) -> Result<Diagram, String> {
    let defs = parse_tree(xml)?;
    let mut rd = Reading {
        concepts: vec![],
        have: HashSet::new(),
        skipped: vec![],
        placeholders: HashSet::new(),
    };
    // Names of data objects and stores, which references may borrow.
    let mut names: HashMap<String, String> = HashMap::new();
    fn collect(n: &Node, names: &mut HashMap<String, String>) {
        for c in &n.children {
            if matches!(c.name.as_str(), "dataObject" | "dataStore") {
                if let (Some(i), Some(nm)) = (c.attr("id"), c.attr("name")) {
                    names.insert(i.into(), nm.into());
                }
            }
            collect(c, names);
        }
    }
    collect(&defs, &mut names);

    let processes: Vec<&Node> = defs.kids("process").collect();
    let mut pool_of: HashMap<String, String> = HashMap::new();
    let mut name = String::new();
    for collab in defs.kids("collaboration") {
        if name.is_empty() {
            name = collab.attr("name").unwrap_or("").to_string();
        }
        for p in collab.kids("participant") {
            let id = p.attr("id").unwrap_or("");
            rd.element(id, "Participant", p.attr("name").unwrap_or(""));
            if let Some(r) = p.attr("processRef") {
                pool_of.insert(r.into(), id.into());
            }
        }
    }
    for p in &processes {
        let id = p.attr("id").unwrap_or("");
        let pool = pool_of.get(id).cloned().unwrap_or_default();
        let mut pname = p.attr("name").unwrap_or("").to_string();
        if pname.is_empty() {
            pname = rd
                .concepts
                .iter()
                .find(|c| c.id.0 == pool)
                .map(|c| c.name.clone())
                .unwrap_or_default();
        }
        if name.is_empty() {
            name = pname.clone();
        }
        rd.element(id, "Process", &pname);
        if !pool.is_empty() {
            rd.relation(None, "Executes", &pool, id);
        }
        for set in p.kids("laneSet") {
            rd.lanes(set, &pool, false);
        }
        rd.flow_elements(p, id, &names);
    }
    for collab in defs.kids("collaboration") {
        for f in collab.kids("messageFlow") {
            let (s, tg) = (
                f.attr("sourceRef").unwrap_or(""),
                f.attr("targetRef").unwrap_or(""),
            );
            let nm = f.attr("name").unwrap_or("").trim().to_string();
            if let Some(c) = rd.relation(f.attr("id"), "MessageFlow", s, tg) {
                c.name = nm;
            }
        }
        for n in &collab.children {
            if matches!(
                n.name.as_str(),
                "textAnnotation" | "group" | "conversation" | "callConversation"
            ) {
                rd.skip(n);
            }
        }
    }
    for n in &defs.children {
        if matches!(n.name.as_str(), "choreography" | "globalConversation") {
            rd.skip(n);
        }
    }
    // Drop relationships to things that were not read.
    let have = rd.have.clone();
    let before = rd.concepts.len();
    rd.concepts.retain(|c| match &c.endpoints {
        Some(e) => have.contains(&e.source.0) && have.contains(&e.target.0),
        None => true,
    });
    let dropped = before - rd.concepts.len();
    if dropped > 0 {
        rd.skipped
            .push(format!("{dropped} link(s) to things not read"));
    }
    // De-duplicate ids made up for unnamed links.
    let mut seen = HashSet::new();
    rd.concepts.retain(|c| seen.insert(c.id.clone()));

    // The drawing.
    let mut shapes = vec![];
    let mut edges = vec![];
    if let Some(diagram) = defs.kid("BPMNDiagram") {
        if let Some(plane) = diagram.kid("BPMNPlane") {
            for s in plane.kids("BPMNShape") {
                let Some(el) = s.attr("bpmnElement") else {
                    continue;
                };
                if !have.contains(el) {
                    continue;
                }
                let Some(b) = s.kid("Bounds") else { continue };
                let f = |k: &str| b.attr(k).and_then(|v| v.parse().ok()).unwrap_or(0.0);
                shapes.push(DiShape {
                    id: ObjectId(el.into()),
                    bounds: Bounds {
                        x: f("x"),
                        y: f("y"),
                        w: f("width"),
                        h: f("height"),
                    },
                    expanded: s.attr("isExpanded") == Some("true"),
                });
            }
            let rels: HashSet<&str> = rd
                .concepts
                .iter()
                .filter(|c| c.endpoints.is_some())
                .map(|c| c.id.0.as_str())
                .collect();
            for e in plane.kids("BPMNEdge") {
                let Some(el) = e.attr("bpmnElement") else {
                    continue;
                };
                if !rels.contains(el) {
                    continue;
                }
                let points = e
                    .kids("waypoint")
                    .map(|w| {
                        let f = |k: &str| w.attr(k).and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        (f("x"), f("y"))
                    })
                    .collect();
                edges.push(DiEdge {
                    id: ObjectId(el.into()),
                    points,
                });
            }
        }
    }
    Ok(Diagram {
        name,
        concepts: rd.concepts,
        shapes,
        edges,
        skipped: rd.skipped,
    })
}

// ---------------------------------------------------------------------------
// Writing

pub const NS_MODEL: &str = "http://www.omg.org/spec/BPMN/20100524/MODEL";
pub const NS_DI: &str = "http://www.omg.org/spec/BPMN/20100524/DI";
pub const NS_DC: &str = "http://www.omg.org/spec/DD/20100524/DC";
pub const NS_DDI: &str = "http://www.omg.org/spec/DD/20100524/DI";

fn esc(s: &str) -> String {
    quick_xml::escape::escape(s).into_owned()
}

/// An id that is a valid XML name.
pub fn xml_id(id: &ObjectId) -> String {
    let s: String =
        id.0.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
    match s.chars().next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => s,
        _ => format!("_{s}"),
    }
}

fn attr_of<'a>(c: &'a Concept, k: &str) -> &'a str {
    match c.attributes.get(k) {
        Some(Value::String(s)) => s,
        _ => "",
    }
}

fn tag_of(c: &Concept) -> Option<&'static str> {
    let ty = c.ty.local_name();
    Some(match ty {
        "Task" => match attr_of(c, "taskType") {
            "user" => "userTask",
            "service" => "serviceTask",
            "send" => "sendTask",
            "receive" => "receiveTask",
            "manual" => "manualTask",
            "script" => "scriptTask",
            "businessRule" => "businessRuleTask",
            _ => "task",
        },
        "SubProcess" => "subProcess",
        "CallActivity" => "callActivity",
        "StartEvent" => "startEvent",
        "EndEvent" => "endEvent",
        "IntermediateEvent" => {
            if c.properties.iter().any(|p| p.key == "bpmn:attachedToRef") {
                "boundaryEvent"
            } else if c
                .properties
                .iter()
                .any(|p| p.key == "bpmn:throws" && p.value == "true")
            {
                "intermediateThrowEvent"
            } else {
                "intermediateCatchEvent"
            }
        }
        "Gateway" => match attr_of(c, "gatewayType") {
            "parallel" => "parallelGateway",
            "inclusive" => "inclusiveGateway",
            "eventBased" => "eventBasedGateway",
            "complex" => "complexGateway",
            _ => "exclusiveGateway",
        },
        "DataObject" => "dataObjectReference",
        "DataStore" => "dataStoreReference",
        _ => return None,
    })
}

/// Write BPMN 2.0 XML with its diagram (BPMN DI), which BPMN tools open
/// and draw as laid out here. Every element is written into the process of
/// the pool it belongs to (by `Executes`, `Contains` and lanes); elements
/// that belong to no process go into one more, unnamed.
pub fn write(d: &Diagram) -> String {
    let by_id: HashMap<&ObjectId, &Concept> = d.concepts.iter().map(|c| (&c.id, c)).collect();
    let is = |id: &ObjectId, ty: &str| by_id.get(id).is_some_and(|c| c.ty == t(ty));
    let rels = |ty: &'static str| {
        d.concepts
            .iter()
            .filter(move |c| c.ty == t(ty))
            .filter_map(|c| c.endpoints.as_ref().map(|e| (c, &e.source, &e.target)))
    };
    let elements: Vec<&Concept> = d
        .concepts
        .iter()
        .filter(|c| c.endpoints.is_none())
        .collect();

    // Pools and their processes.
    let pools: Vec<&Concept> = elements
        .iter()
        .copied()
        .filter(|c| c.ty == t("Participant"))
        .collect();
    let mut process_of_pool: HashMap<ObjectId, ObjectId> = HashMap::new();
    for (_, s, tg) in rels("Executes") {
        process_of_pool.entry(s.clone()).or_insert(tg.clone());
    }
    // Who directly contains each element.
    let mut parent: HashMap<ObjectId, ObjectId> = HashMap::new();
    for (_, s, tg) in rels("Contains") {
        if !is(s, "Lane") {
            parent.entry(tg.clone()).or_insert(s.clone());
        }
    }
    // Lanes: the pool each top lane belongs to, child lanes, members.
    let mut lane_pool: HashMap<ObjectId, ObjectId> = HashMap::new();
    for (_, s, tg) in rels("LaneSet") {
        lane_pool.insert(tg.clone(), s.clone());
    }
    let mut child_lanes: HashMap<ObjectId, Vec<ObjectId>> = HashMap::new();
    let mut lane_parent: HashMap<ObjectId, ObjectId> = HashMap::new();
    for (_, s, tg) in rels("Contains") {
        if is(s, "Lane") && is(tg, "Lane") {
            child_lanes.entry(s.clone()).or_default().push(tg.clone());
            lane_parent.insert(tg.clone(), s.clone());
        }
    }
    let top_lane = |mut l: ObjectId| {
        while let Some(p) = lane_parent.get(&l) {
            l = p.clone();
        }
        l
    };
    let mut members: HashMap<ObjectId, Vec<ObjectId>> = HashMap::new();
    let mut lane_of: HashMap<ObjectId, ObjectId> = HashMap::new();
    for (_, s, tg) in rels("LaneMembership") {
        members.entry(s.clone()).or_default().push(tg.clone());
        lane_of.entry(tg.clone()).or_insert(s.clone());
    }

    // Every process: those named in the model, one per pool that has none,
    // and a spare for loose elements.
    let mut processes: Vec<(String, String, Option<ObjectId>)> = vec![]; // (id, name, model id)
    let mut proc_xml_of: HashMap<ObjectId, String> = HashMap::new(); // process concept -> xml id
    for c in &elements {
        if c.ty == t("Process") {
            let x = xml_id(&c.id);
            processes.push((x.clone(), c.name.clone(), Some(c.id.clone())));
            proc_xml_of.insert(c.id.clone(), x);
        }
    }
    let mut pool_proc: HashMap<ObjectId, String> = HashMap::new();
    for p in &pools {
        let x = match process_of_pool
            .get(&p.id)
            .and_then(|pr| proc_xml_of.get(pr))
        {
            Some(x) => x.clone(),
            None => {
                let x = format!("Process_{}", xml_id(&p.id));
                processes.push((x.clone(), p.name.clone(), None));
                x
            }
        };
        pool_proc.insert(p.id.clone(), x);
    }
    let proc_pool: HashMap<&String, &ObjectId> = pool_proc.iter().map(|(a, b)| (b, a)).collect();
    // The process a top-level flow element goes in: by its lane or what
    // contains it, else by what it is joined to (sequence flows and data
    // links never leave a process).
    let direct = |id: &ObjectId| -> Option<String> {
        if let Some(l) = lane_of.get(id) {
            if let Some(pool) = lane_pool.get(&top_lane(l.clone())) {
                return pool_proc.get(pool).cloned();
            }
        }
        let mut at = id.clone();
        while let Some(p) = parent.get(&at) {
            if is(p, "Process") {
                return proc_xml_of.get(p).cloned();
            }
            at = p.clone();
        }
        None
    };
    let mut homes: HashMap<ObjectId, String> = HashMap::new();
    for c in &elements {
        if let Some(h) = direct(&c.id) {
            homes.insert(c.id.clone(), h);
        }
    }
    let joins: Vec<(ObjectId, ObjectId)> = [
        "SequenceFlow",
        "DataInputAssociation",
        "DataOutputAssociation",
    ]
    .into_iter()
    .flat_map(|r| rels(r).map(|(_, s, tg)| (s.clone(), tg.clone())))
    .collect();
    loop {
        let mut grew = false;
        for (a, b) in &joins {
            match (homes.get(a).cloned(), homes.get(b).cloned()) {
                (Some(h), None) => {
                    homes.insert(b.clone(), h);
                    grew = true;
                }
                (None, Some(h)) => {
                    homes.insert(a.clone(), h);
                    grew = true;
                }
                _ => {}
            }
        }
        if !grew {
            break;
        }
    }
    let home = |id: &ObjectId| homes.get(id).cloned();
    // A flow element's container: a sub-process, or (None) its process.
    let in_sub = |id: &ObjectId| parent.get(id).filter(|p| is(p, "SubProcess")).cloned();

    let flow: Vec<&Concept> = elements
        .iter()
        .copied()
        .filter(|c| tag_of(c).is_some())
        .collect();
    let mut spare = false;
    let mut placed: HashMap<String, Vec<&Concept>> = HashMap::new(); // process -> top elements
    for c in &flow {
        if in_sub(&c.id).is_some() {
            continue;
        }
        let p = home(&c.id).unwrap_or_else(|| {
            spare = true;
            "Process_loose".to_string()
        });
        placed.entry(p).or_default().push(c);
    }
    if spare {
        processes.push(("Process_loose".into(), String::new(), None));
    }

    // Top lanes by process: a pool's lanes go in its process; a lane with
    // no pool goes in the process of the work in it, or is left out.
    let mut lanes_in: HashMap<String, Vec<ObjectId>> = HashMap::new();
    let mut written_lanes: HashSet<ObjectId> = HashSet::new();
    for c in elements.iter().filter(|c| c.ty == t("Lane")) {
        if lane_parent.contains_key(&c.id) {
            continue;
        }
        let p = lane_pool
            .get(&c.id)
            .and_then(|pool| pool_proc.get(pool).cloned())
            .or_else(|| members.get(&c.id).into_iter().flatten().find_map(&home));
        if let Some(p) = p {
            lanes_in.entry(p).or_default().push(c.id.clone());
            let mut stack = vec![c.id.clone()];
            while let Some(l) = stack.pop() {
                stack.extend(child_lanes.get(&l).cloned().unwrap_or_default());
                written_lanes.insert(l);
            }
        }
    }
    let mut out = String::new();
    let _ = writeln!(out, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        out,
        r#"<bpmn:definitions xmlns:bpmn="{NS_MODEL}" xmlns:bpmndi="{NS_DI}" xmlns:dc="{NS_DC}" xmlns:di="{NS_DDI}" id="Definitions_motif" targetNamespace="http://motif.dev/bpmn" exporter="Motif" exporterVersion="{}">"#,
        env!("CARGO_PKG_VERSION")
    );
    let collab_id = "Collaboration_motif";
    let message_flows: Vec<_> = rels("MessageFlow").collect();
    // BPMN tools draw only the processes of a diagram's pools, so a
    // process with no pool gets one round what it holds.
    let with_content: Vec<&(String, String, Option<ObjectId>)> = processes
        .iter()
        .filter(|(pid, ..)| placed.contains_key(pid) || lanes_in.contains_key(pid))
        .collect();
    let mut synthetic: Vec<(String, String, String, Bounds)> = vec![]; // (id, name, process, bounds)
    if !pools.is_empty() || with_content.len() > 1 {
        for (pid, pname, _) in with_content {
            if proc_pool.contains_key(pid) {
                continue;
            }
            let inside: Vec<Bounds> = d
                .shapes
                .iter()
                .filter(|s| {
                    placed
                        .get(pid)
                        .is_some_and(|v| v.iter().any(|c| c.id == s.id))
                        || lanes_in.get(pid).is_some_and(|l| l.contains(&s.id))
                })
                .map(|s| s.bounds)
                .collect();
            if inside.is_empty() {
                continue;
            }
            let x0 = inside.iter().map(|b| b.x).fold(f64::INFINITY, f64::min);
            let y0 = inside.iter().map(|b| b.y).fold(f64::INFINITY, f64::min);
            let x1 = inside
                .iter()
                .map(|b| b.x + b.w)
                .fold(f64::NEG_INFINITY, f64::max);
            let y1 = inside
                .iter()
                .map(|b| b.y + b.h)
                .fold(f64::NEG_INFINITY, f64::max);
            let b = Bounds {
                x: x0 - 50.0,
                y: y0 - 20.0,
                w: x1 - x0 + 70.0,
                h: y1 - y0 + 50.0,
            };
            let name = if pname.is_empty() {
                "Process".to_string()
            } else {
                pname.clone()
            };
            synthetic.push((format!("Participant_{pid}"), name, pid.clone(), b));
        }
    }
    let has_collab = !pools.is_empty() || !synthetic.is_empty();
    if has_collab {
        let _ = writeln!(out, r#"  <bpmn:collaboration id="{collab_id}">"#);
        for p in &pools {
            let _ = writeln!(
                out,
                r#"    <bpmn:participant id="{}" name="{}" processRef="{}" />"#,
                xml_id(&p.id),
                esc(&p.name),
                pool_proc[&p.id]
            );
        }
        for (id, name, pid, _) in &synthetic {
            let _ = writeln!(
                out,
                r#"    <bpmn:participant id="{id}" name="{}" processRef="{pid}" />"#,
                esc(name)
            );
        }
        for (c, s, tg) in &message_flows {
            let _ = writeln!(
                out,
                r#"    <bpmn:messageFlow id="{}" name="{}" sourceRef="{}" targetRef="{}" />"#,
                xml_id(&c.id),
                esc(&c.name),
                xml_id(s),
                xml_id(tg)
            );
        }
        let _ = writeln!(out, "  </bpmn:collaboration>");
    }
    let seq: Vec<_> = rels("SequenceFlow").collect();
    let inputs: Vec<_> = rels("DataInputAssociation").collect();
    let outputs: Vec<_> = rels("DataOutputAssociation").collect();
    let known: HashSet<&ObjectId> = flow.iter().map(|c| &c.id).collect();

    // Writes one flow element and, for a sub-process, what it holds.
    #[allow(clippy::too_many_arguments)]
    fn element(
        out: &mut String,
        c: &Concept,
        indent: usize,
        flow: &[&Concept],
        parent: &HashMap<ObjectId, ObjectId>,
        seq: &[(&Concept, &ObjectId, &ObjectId)],
        inputs: &[(&Concept, &ObjectId, &ObjectId)],
        outputs: &[(&Concept, &ObjectId, &ObjectId)],
    ) {
        let pad = " ".repeat(indent);
        let tag = tag_of(c).unwrap();
        let id = xml_id(&c.id);
        let mut attrs = format!(r#"id="{id}" name="{}""#, esc(&c.name));
        match tag {
            "dataObjectReference" => {
                let _ = write!(attrs, r#" dataObjectRef="DataObject_{id}""#);
                let _ = writeln!(out, r#"{pad}<bpmn:dataObject id="DataObject_{id}" />"#);
            }
            "boundaryEvent" => {
                if let Some(p) = c.properties.iter().find(|p| p.key == "bpmn:attachedToRef") {
                    let _ = write!(attrs, r#" attachedToRef="{}""#, esc(&p.value));
                }
            }
            _ => {}
        }
        let mut body = String::new();
        if !c.documentation.is_empty() {
            let _ = writeln!(
                body,
                "{pad}  <bpmn:documentation>{}</bpmn:documentation>",
                esc(&c.documentation)
            );
        }
        for (f, s, _) in seq {
            if *s == &c.id {
                let _ = writeln!(
                    body,
                    "{pad}  <bpmn:outgoing>{}</bpmn:outgoing>",
                    xml_id(&f.id)
                );
            }
        }
        for (f, _, tg) in seq {
            if *tg == &c.id {
                let _ = writeln!(
                    body,
                    "{pad}  <bpmn:incoming>{}</bpmn:incoming>",
                    xml_id(&f.id)
                );
            }
        }
        let ins: Vec<_> = inputs.iter().filter(|(_, _, tg)| *tg == &c.id).collect();
        if !ins.is_empty() {
            let _ = writeln!(
                body,
                r#"{pad}  <bpmn:property id="Property_{id}" name="__targetRef_placeholder" />"#
            );
        }
        for (f, s, _) in ins {
            let _ = writeln!(
                body,
                r#"{pad}  <bpmn:dataInputAssociation id="{}"><bpmn:sourceRef>{}</bpmn:sourceRef><bpmn:targetRef>Property_{id}</bpmn:targetRef></bpmn:dataInputAssociation>"#,
                xml_id(&f.id),
                xml_id(s)
            );
        }
        for (f, _, tg) in outputs.iter().filter(|(_, s, _)| *s == &c.id) {
            let _ = writeln!(
                body,
                r#"{pad}  <bpmn:dataOutputAssociation id="{}"><bpmn:targetRef>{}</bpmn:targetRef></bpmn:dataOutputAssociation>"#,
                xml_id(&f.id),
                xml_id(tg)
            );
        }
        if tag.ends_with("Event") {
            let tr = attr_of(c, "trigger");
            if !tr.is_empty() && tr != "none" {
                let _ = writeln!(body, r#"{pad}  <bpmn:{tr}EventDefinition />"#);
            }
        }
        if tag == "subProcess" {
            let inner: Vec<&Concept> = flow
                .iter()
                .copied()
                .filter(|x| parent.get(&x.id) == Some(&c.id))
                .collect();
            for x in &inner {
                element(&mut body, x, indent + 2, flow, parent, seq, inputs, outputs);
            }
            let ids: HashSet<&ObjectId> = inner.iter().map(|x| &x.id).collect();
            sequence(&mut body, indent + 2, seq, &ids);
        }
        if body.is_empty() {
            let _ = writeln!(out, "{pad}<bpmn:{tag} {attrs} />");
        } else {
            let _ = writeln!(out, "{pad}<bpmn:{tag} {attrs}>");
            out.push_str(&body);
            let _ = writeln!(out, "{pad}</bpmn:{tag}>");
        }
    }
    fn sequence(
        out: &mut String,
        indent: usize,
        seq: &[(&Concept, &ObjectId, &ObjectId)],
        ids: &HashSet<&ObjectId>,
    ) {
        let pad = " ".repeat(indent);
        for (f, s, tg) in seq {
            if !ids.contains(s) {
                continue;
            }
            let cond = f.properties.iter().find(|p| p.key == "bpmn:condition");
            let open = format!(
                r#"{pad}<bpmn:sequenceFlow id="{}" name="{}" sourceRef="{}" targetRef="{}""#,
                xml_id(&f.id),
                esc(&f.name),
                xml_id(s),
                xml_id(tg)
            );
            match cond {
                Some(c) => {
                    let _ = writeln!(
                        out,
                        r#"{open}><bpmn:conditionExpression xsi:type="bpmn:tFormalExpression" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">{}</bpmn:conditionExpression></bpmn:sequenceFlow>"#,
                        esc(&c.value)
                    );
                }
                None => {
                    let _ = writeln!(out, "{open} />");
                }
            }
        }
    }
    fn lane_xml(
        out: &mut String,
        lane: &ObjectId,
        indent: usize,
        by_id: &HashMap<&ObjectId, &Concept>,
        members: &HashMap<ObjectId, Vec<ObjectId>>,
        child_lanes: &HashMap<ObjectId, Vec<ObjectId>>,
        known: &HashSet<&ObjectId>,
    ) {
        let pad = " ".repeat(indent);
        let name = by_id.get(lane).map(|c| c.name.as_str()).unwrap_or("");
        let _ = writeln!(
            out,
            r#"{pad}<bpmn:lane id="{}" name="{}">"#,
            xml_id(lane),
            esc(name)
        );
        for m in members.get(lane).into_iter().flatten() {
            if known.contains(m) {
                let _ = writeln!(
                    out,
                    "{pad}  <bpmn:flowNodeRef>{}</bpmn:flowNodeRef>",
                    xml_id(m)
                );
            }
        }
        if let Some(kids) = child_lanes.get(lane) {
            let _ = writeln!(
                out,
                r#"{pad}  <bpmn:childLaneSet id="LaneSet_{}">"#,
                xml_id(lane)
            );
            for k in kids {
                lane_xml(out, k, indent + 4, by_id, members, child_lanes, known);
            }
            let _ = writeln!(out, "{pad}  </bpmn:childLaneSet>");
        }
        let _ = writeln!(out, "{pad}</bpmn:lane>");
    }

    for (pid, pname, _) in &processes {
        let _ = writeln!(
            out,
            r#"  <bpmn:process id="{pid}" name="{}" isExecutable="false">"#,
            esc(pname)
        );
        if let Some(lanes) = lanes_in.get(pid) {
            let mut tops = lanes.clone();
            tops.sort_by_key(|l| {
                d.shapes
                    .iter()
                    .find(|s| &s.id == l)
                    .map(|s| s.bounds.y as i64)
            });
            let _ = writeln!(out, r#"    <bpmn:laneSet id="LaneSet_{pid}">"#);
            for l in &tops {
                lane_xml(&mut out, l, 6, &by_id, &members, &child_lanes, &known);
            }
            let _ = writeln!(out, "    </bpmn:laneSet>");
        }
        let tops = placed.get(pid).cloned().unwrap_or_default();
        for c in &tops {
            element(&mut out, c, 4, &flow, &parent, &seq, &inputs, &outputs);
        }
        let ids: HashSet<&ObjectId> = tops.iter().map(|c| &c.id).collect();
        sequence(&mut out, 4, &seq, &ids);
        let _ = writeln!(out, "  </bpmn:process>");
    }

    // The drawing.
    let plane_of = if has_collab {
        collab_id.to_string()
    } else {
        processes
            .first()
            .map(|p| p.0.clone())
            .unwrap_or_else(|| "Process_loose".into())
    };
    let _ = writeln!(out, r#"  <bpmndi:BPMNDiagram id="BPMNDiagram_motif">"#);
    let _ = writeln!(
        out,
        r#"    <bpmndi:BPMNPlane id="BPMNPlane_motif" bpmnElement="{plane_of}">"#
    );
    for (id, _, _, b) in &synthetic {
        let _ = writeln!(
            out,
            r#"      <bpmndi:BPMNShape id="{id}_di" bpmnElement="{id}" isHorizontal="true"><dc:Bounds x="{}" y="{}" width="{}" height="{}" /></bpmndi:BPMNShape>"#,
            b.x.round(),
            b.y.round(),
            b.w.round(),
            b.h.round()
        );
    }
    let drawn: HashSet<&ObjectId> = by_id.keys().copied().collect();
    for s in &d.shapes {
        let Some(c) = by_id.get(&s.id) else { continue };
        let horiz = matches!(c.ty.local_name(), "Participant" | "Lane");
        if !(horiz || tag_of(c).is_some()) {
            continue;
        }
        if c.ty == t("Lane") && !written_lanes.contains(&c.id) {
            continue;
        }
        let mut extra = String::new();
        if horiz {
            extra.push_str(r#" isHorizontal="true""#);
        }
        if c.ty == t("SubProcess") {
            let _ = write!(extra, r#" isExpanded="{}""#, s.expanded);
        }
        if tag_of(c) == Some("exclusiveGateway") {
            extra.push_str(r#" isMarkerVisible="true""#);
        }
        let b = s.bounds;
        let _ = writeln!(
            out,
            r#"      <bpmndi:BPMNShape id="{}_di" bpmnElement="{}"{extra}><dc:Bounds x="{}" y="{}" width="{}" height="{}" /></bpmndi:BPMNShape>"#,
            xml_id(&s.id),
            xml_id(&s.id),
            b.x.round(),
            b.y.round(),
            b.w.round(),
            b.h.round()
        );
    }
    for e in &d.edges {
        let Some(c) = by_id.get(&e.id) else { continue };
        let writes = matches!(
            c.ty.local_name(),
            "SequenceFlow" | "MessageFlow" | "DataInputAssociation" | "DataOutputAssociation"
        );
        let ends_known = c
            .endpoints
            .as_ref()
            .is_some_and(|x| drawn.contains(&x.source) && drawn.contains(&x.target));
        if !writes || !ends_known || e.points.len() < 2 {
            continue;
        }
        let _ = write!(
            out,
            r#"      <bpmndi:BPMNEdge id="{}_di" bpmnElement="{}">"#,
            xml_id(&e.id),
            xml_id(&e.id)
        );
        for (x, y) in &e.points {
            let _ = write!(
                out,
                r#"<di:waypoint x="{}" y="{}" />"#,
                x.round(),
                y.round()
            );
        }
        let _ = writeln!(out, "</bpmndi:BPMNEdge>");
    }
    let _ = writeln!(out, "    </bpmndi:BPMNPlane>");
    let _ = writeln!(out, "  </bpmndi:BPMNDiagram>");
    let _ = writeln!(out, "</bpmn:definitions>");
    out
}

/// The type a BPMN element tag becomes, for tools that list them.
pub fn type_of_tag(tag: &str) -> Option<TypeRef> {
    flow_node(tag).map(|(ty, _)| t(ty))
}
