//! BPMN rules: run on every view drawn in BPMN notation, against what its
//! elements are in BPMN (translated through the core, as the view draws
//! them), so an ArchiMate model drawn as a process is tested as one.
//!
//! - Legal: nothing flows into a start event or out of an end event, a
//!   sequence flow stays in its pool, a message flow leaves it.
//! - Consistency: every step can be reached from a start, every path
//!   ends, and every gateway splits or merges.
//! - Completeness: a process has a start and an end, and the ways out of a
//!   decision say when each is taken.

use crate::{name_of, Finding, Layer, Run, Severity};
use motif_model::security::Actor;
use motif_model::view::{View, ViewObject};
use motif_model::{Concept, Model, ObjectId};
use motif_render::notation::Notation;
use std::collections::{HashMap, HashSet, VecDeque};

/// One BPMN view as BPMN sees it.
struct Flow {
    view: ObjectId,
    view_name: String,
    /// Elements on the view, typed in BPMN.
    types: HashMap<ObjectId, String>,
    gateway: HashMap<ObjectId, String>,
    /// (relationship, source, target, name) between elements on the view.
    seq: Vec<(ObjectId, ObjectId, ObjectId, String)>,
    msg: Vec<(ObjectId, ObjectId, ObjectId)>,
    /// The pool each element is drawn in or belongs to.
    pool: HashMap<ObjectId, ObjectId>,
}

fn is_flow_node(ty: &str) -> bool {
    matches!(
        ty,
        "Task"
            | "SubProcess"
            | "CallActivity"
            | "StartEvent"
            | "IntermediateEvent"
            | "EndEvent"
            | "Gateway"
    )
}

fn flows(model: &Model, actor: &Actor) -> Vec<Flow> {
    let views: Vec<&View> = model
        .visible_views(actor)
        .filter(|v| Notation::of(v) == Notation::Bpmn)
        .collect();
    if views.is_empty() {
        return vec![];
    }
    let tr = motif_render::c4::translator(motif_render::c4::registry(model));
    let t = tr.translate(model, actor, motif_bpmn::PREFIX);
    let bpmn: HashMap<ObjectId, Concept> = t
        .concepts
        .into_iter()
        .filter(|c| c.ty.package() == motif_bpmn::PREFIX)
        .map(|c| (c.id.clone(), c))
        .collect();
    let mut out = vec![];
    for v in views {
        let mut holder: HashMap<ObjectId, ObjectId> = HashMap::new();
        let mut on: HashSet<ObjectId> = HashSet::new();
        fn walk(
            objs: &[ViewObject],
            up: Option<&ObjectId>,
            on: &mut HashSet<ObjectId>,
            holder: &mut HashMap<ObjectId, ObjectId>,
        ) {
            for o in objs {
                let next = match &o.concept {
                    Some(c) => {
                        on.insert(c.clone());
                        if let Some(u) = up {
                            holder.entry(c.clone()).or_insert(u.clone());
                        }
                        Some(c)
                    }
                    None => up,
                };
                walk(&o.children, next, on, holder);
            }
        }
        walk(&v.children, None, &mut on, &mut holder);
        let mut f = Flow {
            view: v.id.clone(),
            view_name: v.name.clone(),
            types: HashMap::new(),
            gateway: HashMap::new(),
            seq: vec![],
            msg: vec![],
            pool: HashMap::new(),
        };
        for id in &on {
            if let Some(c) = bpmn.get(id) {
                let n = c.ty.local_name().to_string();
                if n == "Gateway" {
                    if let Some(motif_meta::Value::String(g)) = c.attributes.get("gatewayType") {
                        f.gateway.insert(id.clone(), g.clone());
                    }
                }
                f.types.insert(id.clone(), n);
            }
        }
        // Pools: by drawing, then by lanes and processes.
        let ty = |id: &ObjectId| f.types.get(id).map(String::as_str).unwrap_or("");
        let mut lane_pool: HashMap<ObjectId, ObjectId> = HashMap::new();
        let mut lane_of: HashMap<ObjectId, ObjectId> = HashMap::new();
        let mut process_pool: HashMap<ObjectId, ObjectId> = HashMap::new();
        let mut in_process: HashMap<ObjectId, ObjectId> = HashMap::new();
        for c in bpmn.values() {
            let Some(e) = &c.endpoints else { continue };
            match c.ty.local_name() {
                "LaneSet" => {
                    lane_pool.insert(e.target.clone(), e.source.clone());
                }
                "LaneMembership" => {
                    lane_of.insert(e.target.clone(), e.source.clone());
                }
                "Executes" => {
                    process_pool.insert(e.target.clone(), e.source.clone());
                }
                "Contains" => {
                    in_process.insert(e.target.clone(), e.source.clone());
                }
                _ => {}
            }
        }
        for id in f.types.keys() {
            let mut at = id.clone();
            let mut pool = None;
            for _ in 0..32 {
                if ty(&at) == "Participant" {
                    pool = Some(at.clone());
                    break;
                }
                let next = holder
                    .get(&at)
                    .or_else(|| lane_of.get(&at))
                    .or_else(|| lane_pool.get(&at))
                    .or_else(|| in_process.get(&at))
                    .or_else(|| process_pool.get(&at));
                match next {
                    Some(n) => at = n.clone(),
                    None => break,
                }
            }
            if let Some(p) = pool {
                f.pool.insert(id.clone(), p);
            }
        }
        for c in bpmn.values() {
            let Some(e) = &c.endpoints else { continue };
            if !(f.types.contains_key(&e.source) && f.types.contains_key(&e.target)) {
                continue;
            }
            match c.ty.local_name() {
                "SequenceFlow" => f.seq.push((
                    c.id.clone(),
                    e.source.clone(),
                    e.target.clone(),
                    c.name.clone(),
                )),
                "MessageFlow" => f
                    .msg
                    .push((c.id.clone(), e.source.clone(), e.target.clone())),
                _ => {}
            }
        }
        out.push(f);
    }
    out
}

fn finding(
    rule: &str,
    layer: Layer,
    severity: Severity,
    title: String,
    f: &Flow,
    element: Option<&ObjectId>,
) -> Finding {
    Finding {
        rule: rule.into(),
        layer,
        severity,
        title,
        why: String::new(),
        element: element.cloned(),
        view: Some(f.view.clone()),
        fix: String::new(),
    }
}

pub(crate) fn rules(run: &mut Run) {
    let all = flows(run.model, run.actor);
    if all.is_empty() {
        return;
    }
    let all = &all;
    run.rule(
        "bpmn.flow-ends",
        Layer::Legal,
        "bpmn",
        "Nothing flows into a start event or out of an end event",
        |m, a| {
            let mut out = vec![];
            for f in all {
                for (id, s, t, _) in &f.seq {
                    let (st, tt) = (&f.types[s], &f.types[t]);
                    if let Some(why) = motif_bpmn::refused("SequenceFlow", st, tt) {
                        let mut x = finding(
                            "bpmn.flow-ends",
                            Layer::Legal,
                            Severity::Error,
                            format!(
                                "The flow from '{}' to '{}' breaks BPMN: {why}",
                                name_of(m, a, s),
                                name_of(m, a, t)
                            ),
                            f,
                            Some(id),
                        );
                        x.fix = "Remove the flow, or change the event's kind.".into();
                        out.push(x);
                    }
                }
            }
            out
        },
    );
    run.rule(
        "bpmn.pools",
        Layer::Legal,
        "bpmn",
        "Sequence flows stay in their pool; message flows go between pools",
        |m, a| {
            let mut out = vec![];
            for f in all {
                for (id, s, t, _) in &f.seq {
                    if let (Some(p), Some(q)) = (f.pool.get(s), f.pool.get(t)) {
                        if p != q {
                            let mut x = finding(
                                "bpmn.pools",
                                Layer::Legal,
                                Severity::Error,
                                format!(
                                    "The sequence flow from '{}' to '{}' crosses from pool '{}' to '{}'",
                                    name_of(m, a, s),
                                    name_of(m, a, t),
                                    name_of(m, a, p),
                                    name_of(m, a, q)
                                ),
                                f,
                                Some(id),
                            );
                            x.why = "Each pool runs its own process; pools only exchange messages.".into();
                            x.fix = "Make it a message flow.".into();
                            out.push(x);
                        }
                    }
                }
                for (id, s, t) in &f.msg {
                    let ps = f.pool.get(s).or(if f.types[s] == "Participant" { Some(s) } else { None });
                    let pt = f.pool.get(t).or(if f.types[t] == "Participant" { Some(t) } else { None });
                    if let (Some(p), Some(q)) = (ps, pt) {
                        if p == q {
                            let mut x = finding(
                                "bpmn.pools",
                                Layer::Legal,
                                Severity::Error,
                                format!(
                                    "The message flow from '{}' to '{}' stays inside pool '{}'",
                                    name_of(m, a, s),
                                    name_of(m, a, t),
                                    name_of(m, a, p)
                                ),
                                f,
                                Some(id),
                            );
                            x.fix = "Make it a sequence flow, or move one end to another pool.".into();
                            out.push(x);
                        }
                    }
                }
            }
            out
        },
    );
    run.rule(
        "bpmn.reachable",
        Layer::Consistency,
        "bpmn",
        "Every step can be reached from a start event",
        |m, a| {
            let mut out = vec![];
            for f in all {
                let starts: Vec<&ObjectId> = f
                    .types
                    .iter()
                    .filter(|(_, t)| *t == "StartEvent")
                    .map(|(id, _)| id)
                    .collect();
                if starts.is_empty() {
                    continue;
                }
                let mut seen: HashSet<&ObjectId> = starts.iter().copied().collect();
                let mut q: VecDeque<&ObjectId> = starts.into_iter().collect();
                // Message catches start work too: anything a message reaches.
                for (_, _, t) in &f.msg {
                    if seen.insert(t) {
                        q.push_back(t);
                    }
                }
                while let Some(n) = q.pop_front() {
                    for (_, s, t, _) in &f.seq {
                        if s == n && seen.insert(t) {
                            q.push_back(t);
                        }
                    }
                }
                let mut lost: Vec<&ObjectId> = f
                    .types
                    .iter()
                    .filter(|(id, t)| is_flow_node(t) && !seen.contains(id))
                    // Boundary-less sub-process contents start inside.
                    .map(|(id, _)| id)
                    .collect();
                lost.sort_by_key(|id| name_of(m, a, id));
                for id in lost {
                    let mut x = finding(
                        "bpmn.reachable",
                        Layer::Consistency,
                        Severity::Warning,
                        format!(
                            "'{}' cannot be reached from any start event",
                            name_of(m, a, id)
                        ),
                        f,
                        Some(id),
                    );
                    x.fix = "Join it into the flow with a sequence flow.".into();
                    out.push(x);
                }
            }
            out
        },
    );
    run.rule(
        "bpmn.dead-end",
        Layer::Consistency,
        "bpmn",
        "Every path ends in an end event",
        |m, a| {
            let mut out = vec![];
            for f in all {
                let mut ids: Vec<&ObjectId> = f
                    .types
                    .iter()
                    .filter(|(_, t)| is_flow_node(t) && *t != "EndEvent")
                    .map(|(id, _)| id)
                    .collect();
                ids.sort_by_key(|id| name_of(m, a, id));
                for id in ids {
                    let leaves = f.seq.iter().any(|(_, s, _, _)| s == id);
                    let has_any = f.seq.iter().any(|(_, s, t, _)| s == id || t == id);
                    if !leaves && has_any {
                        let mut x = finding(
                            "bpmn.dead-end",
                            Layer::Consistency,
                            Severity::Warning,
                            format!(
                                "The flow stops at '{}', which is not an end event",
                                name_of(m, a, id)
                            ),
                            f,
                            Some(id),
                        );
                        x.fix = "Add a sequence flow on, or an end event after it.".into();
                        out.push(x);
                    }
                }
            }
            out
        },
    );
    run.rule(
        "bpmn.gateway",
        Layer::Consistency,
        "bpmn",
        "Every gateway splits or merges the flow",
        |m, a| {
            let mut out = vec![];
            for f in all {
                for (id, t) in &f.types {
                    if t != "Gateway" {
                        continue;
                    }
                    let ins = f.seq.iter().filter(|(_, _, x, _)| x == id).count();
                    let outs = f.seq.iter().filter(|(_, s, _, _)| s == id).count();
                    if ins < 2 && outs < 2 {
                        out.push(finding(
                            "bpmn.gateway",
                            Layer::Consistency,
                            Severity::Warning,
                            format!(
                                "Gateway '{}' neither splits nor merges ({ins} in, {outs} out)",
                                name_of(m, a, id)
                            ),
                            f,
                            Some(id),
                        ));
                    }
                }
            }
            out
        },
    );
    run.rule(
        "bpmn.start-end",
        Layer::Completeness,
        "bpmn",
        "A process has a start event and an end event",
        |_, _| {
            let mut out = vec![];
            for f in all {
                let work = f.types.values().any(|t| is_flow_node(t));
                if !work {
                    continue;
                }
                for (kind, words) in [("StartEvent", "start"), ("EndEvent", "end")] {
                    if !f.types.values().any(|t| t == kind) {
                        let mut x = finding(
                            "bpmn.start-end",
                            Layer::Completeness,
                            Severity::Gap,
                            format!("Process view '{}' has no {words} event", f.view_name),
                            f,
                            None,
                        );
                        x.why = format!("A reader cannot tell where the process {words}s.");
                        out.push(x);
                    }
                }
            }
            out
        },
    );
    run.rule(
        "bpmn.conditions",
        Layer::Completeness,
        "bpmn",
        "Each way out of a decision says when it is taken",
        |m, a| {
            let mut out = vec![];
            for f in all {
                for (g, kind) in &f.gateway {
                    if !matches!(kind.as_str(), "exclusive" | "inclusive") {
                        continue;
                    }
                    let outs: Vec<_> = f.seq.iter().filter(|(_, s, _, _)| s == g).collect();
                    if outs.len() < 2 {
                        continue;
                    }
                    for (id, _, t, name) in outs {
                        if name.trim().is_empty() {
                            let mut x = finding(
                                "bpmn.conditions",
                                Layer::Completeness,
                                Severity::Gap,
                                format!(
                                    "The way from decision '{}' to '{}' does not say when it is taken",
                                    name_of(m, a, g),
                                    name_of(m, a, t)
                                ),
                                f,
                                Some(id),
                            );
                            x.fix = "Name the flow with its condition, such as 'yes' or 'over limit'.".into();
                            out.push(x);
                        }
                    }
                }
            }
            out
        },
    );
}
