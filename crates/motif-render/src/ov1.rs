//! A view as an operational concept picture (NAF L2 / OV-1), the way
//! ArchiSense draws one: the view's elements shown where they work in a
//! scene from an ArchiSense kit (a place, drawn), each labelled in place
//! with its own name, the information they exchange (flow relationships)
//! drawn between them, and the view's activities numbered in the order
//! the model triggers them, with a key. Only what the model holds is
//! drawn, and every label stands for one typed element.
//!
//! Kits, backgrounds and drawings are read from ArchiSense packs as they
//! are; the choice of kit, the mapping of elements onto it and the
//! composition follow ArchiSense's `scenes` code (kit.py, mapping.py,
//! focus.py and ov1.py).

use crate::{esc, text_width, wrap, Rect};
use motif_model::security::Actor;
use motif_model::{Concept, Model, ObjectId};
use motif_pack::Images;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

const W: f64 = 1600.0;
const TITLE_H: f64 = 64.0;
const NAVY: &str = "#16385C";
const INK: &str = "#1B2533";
const MUTED: &str = "#5B6778";
const FONT: &str = "'Helvetica Neue', Helvetica, Arial, sans-serif";

/// Behaviour that becomes a numbered operational activity.
const BEHAVIOUR: &[&str] = &[
    "BusinessProcess",
    "BusinessFunction",
    "BusinessInteraction",
    "BusinessEvent",
    "BusinessService",
    "ValueStream",
];

/// What can be shown as a thing in the scene: actors, roles, systems,
/// technology, equipment and places (not behaviour, data or interfaces).
fn placeable(ty: &str) -> bool {
    matches!(
        ty,
        "BusinessActor"
            | "BusinessRole"
            | "BusinessCollaboration"
            | "ApplicationComponent"
            | "ApplicationCollaboration"
            | "Node"
            | "Device"
            | "SystemSoftware"
            | "TechnologyCollaboration"
            | "CommunicationNetwork"
            | "Equipment"
            | "Facility"
            | "DistributionNetwork"
    )
}

/// Scenery drawn whatever the model holds.
const SCENERY: &[&str] = &[
    "ground",
    "sea",
    "land",
    "hill",
    "river",
    "road",
    "runway",
    "airstrip",
    "apron",
    "basement",
    "basement_hall",
    "interior_wall",
    "partition",
    "compound",
    "fence",
    "column",
    "bridge",
    "terminal",
    "hangar",
];

/// A view drawn as a scene.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub svg: String,
    pub width: f64,
    pub height: f64,
    /// The pack and kit it is drawn with, and why that kit.
    pub kit: (String, String),
    pub why: String,
    /// Each label in the picture and the element it names, in picture
    /// units, so a click on a label selects the element.
    pub spots: Vec<(ObjectId, Rect)>,
    /// The view's elements the kit has no place for.
    pub left_out: Vec<ObjectId>,
}

/// One element of the view, as the scene sees it.
#[derive(Clone, Debug)]
struct El {
    id: ObjectId,
    ty: String,
    name: String,
    doc: String,
    /// Not on the view: a thing the model relates to one of its elements.
    near: bool,
}

/// Where an element goes: on a journey station (activities) or on a scene
/// object (things).
#[derive(Clone, Debug, Default)]
struct Placed {
    station: Option<String>,
    obj: Option<String>,
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
fn f(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64)
}
fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}
fn words(v: &Value, k: &str) -> Vec<String> {
    arr(v, k)
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_lowercase)
        .collect()
}
fn pt(v: &Value, k: &str) -> Option<(f64, f64)> {
    match arr(v, k) {
        [a, b, ..] => Some((a.as_f64()?, b.as_f64()?)),
        _ => None,
    }
}
fn r(v: f64) -> String {
    crate::n((v * 10.0).round() / 10.0)
}

/// How often each word appears as a whole word in `text`.
fn hits(text: &str, word: &str) -> usize {
    let t = text.to_lowercase();
    let w = word.to_lowercase();
    if w.is_empty() {
        return 0;
    }
    let alnum = |c: char| c.is_ascii_alphanumeric();
    t.match_indices(&w)
        .filter(|(i, _)| {
            let before = t[..*i].chars().next_back();
            let after = t[i + w.len()..].chars().next();
            !before.is_some_and(alnum) && !after.is_some_and(alnum)
        })
        .count()
}

/// ArchiSense's keyword score: the length of each keyword found.
fn score(text: &str, keywords: &[String]) -> (usize, Vec<String>) {
    let mut sc = 0;
    let mut found = vec![];
    for k in keywords {
        if hits(text, k) > 0 {
            sc += k.len();
            found.push(k.clone());
        }
    }
    (sc, found)
}

/// The view's elements, once each, in drawing order, then the things
/// (actors, roles, systems, equipment, places) that the model relates
/// directly to them. A view of activities alone still shows who and what
/// does them, as an OV-1 does; every one is an element of the model.
fn elements(model: &Model, actor: &Actor, view: &ObjectId) -> Vec<El> {
    let Ok(v) = model.view(actor, view) else {
        return vec![];
    };
    let el = |c: &Concept, near: bool| El {
        id: c.id.clone(),
        ty: c.ty.local_name().to_string(),
        name: c.name.clone(),
        doc: c.documentation.clone(),
        near,
    };
    let mut seen = HashSet::new();
    let mut out: Vec<El> = v
        .objects()
        .into_iter()
        .filter_map(|o| o.concept.clone())
        .filter(|c| seen.insert(c.clone()))
        .filter_map(|c| model.get(actor, &c).ok())
        .filter(|c| c.endpoints.is_none())
        .map(|c| el(c, false))
        .collect();
    let on: HashSet<ObjectId> = out.iter().map(|e| e.id.clone()).collect();
    let mut near: Vec<ObjectId> = vec![];
    for c in model.visible(actor) {
        let Some(e) = &c.endpoints else { continue };
        for (a, b) in [(&e.source, &e.target), (&e.target, &e.source)] {
            if on.contains(a) && !on.contains(b) && !near.contains(b) {
                near.push(b.clone());
            }
        }
    }
    // A view of things alone (an OV-1 of nodes, say) borrows the work they
    // do from the model: the activities assigned to them or triggering
    // each other with them become the numbered steps.
    let activities = out
        .iter()
        .filter(|e| BEHAVIOUR.contains(&e.ty.as_str()))
        .count();
    let borrow = activities < 3;
    for id in near {
        if let Ok(c) = model.get(actor, &id) {
            let ty = c.ty.local_name();
            let wanted = placeable(ty) || (borrow && BEHAVIOUR.contains(&ty));
            if c.endpoints.is_none() && wanted && seen.insert(id) {
                out.push(el(c, true));
            }
        }
    }
    out
}

/// Relationships in the model between two of these elements, as
/// (type without "Relationship", source, target, name).
fn relations(
    model: &Model,
    actor: &Actor,
    els: &[El],
) -> Vec<(String, ObjectId, ObjectId, String)> {
    let ids: HashSet<&ObjectId> = els.iter().map(|e| &e.id).collect();
    let mut out = vec![];
    for c in model.visible(actor) {
        let Some(e) = &c.endpoints else { continue };
        if ids.contains(&e.source) && ids.contains(&e.target) {
            let ty =
                c.ty.local_name()
                    .trim_end_matches("Relationship")
                    .to_string();
            out.push((ty, e.source.clone(), e.target.clone(), c.name.clone()));
        }
    }
    out
}

/// Every kit that suits the view, best first: (pack, kit, score, words
/// found). As ArchiSense's `rank`: a word many kits use counts for less,
/// a kit needs four different words, and an operational concept needs
/// three activities to draw.
pub fn rank(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    images: &Images,
) -> Vec<(String, String, usize, Vec<String>)> {
    let els = elements(model, actor, view);
    let (vname, vdoc) = model
        .view(actor, view)
        .map(|v| (v.name.clone(), v.documentation.clone()))
        .unwrap_or_default();
    let meta = model.meta();
    let names = els
        .iter()
        .map(|e| e.name.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        + " "
        + &vname
        + " "
        + &meta.name;
    let docs = els
        .iter()
        .map(|e| e.doc.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        + " "
        + &vdoc
        + " "
        + &meta.purpose;
    let text = format!("{names} {docs}");
    let profile = model_profile(&names, &docs);
    let activities = els
        .iter()
        .filter(|e| BEHAVIOUR.contains(&e.ty.as_str()))
        .count();
    // Only kits Motif can draw in full: one needing a pack's Python
    // drawings, or with mistakes, is left out (`motif kits` says why).
    let kits: Vec<_> = images
        .kits()
        .into_iter()
        .filter(|(_, _, k)| check(k, images).is_empty())
        .collect();
    let mut df: HashMap<String, usize> = HashMap::new();
    for (_, _, k) in &kits {
        for w in words(k, "detect").into_iter().collect::<BTreeSet<_>>() {
            *df.entry(w).or_default() += 1;
        }
    }
    let mut out = vec![];
    for (pack, name, k) in kits {
        let ws = words(k, "detect");
        let counted: Vec<(String, usize)> =
            ws.iter().map(|w| (w.clone(), hits(&text, w))).collect();
        let found: Vec<String> = counted
            .iter()
            .filter(|(_, n)| *n > 0)
            .map(|(w, _)| w.clone())
            .collect();
        let mut sc = 0.0;
        if found.len() >= 4 {
            sc = counted
                .iter()
                .map(|(w, n)| {
                    let weight = (3.0 / *df.get(w).unwrap_or(&1) as f64).clamp(0.2, 1.0);
                    (*n).min(5) as f64 * weight
                })
                .sum();
        }
        if s(k, "style") == "ov1" && activities < 3 {
            sc = 0.0;
        }
        // Weighted by how well the picture's balance suits the view's (a
        // maritime model on a picture of mostly sea), as ArchiSense does.
        sc *= 0.5 + fit(&profile, &kit_profile(k));
        if !found.is_empty() {
            out.push((
                pack.to_string(),
                name.to_string(),
                sc.round() as usize,
                found,
            ));
        }
    }
    out.sort_by(|a, b| b.2.cmp(&a.2).then(b.3.len().cmp(&a.3.len())));
    out
}

/// The best kit for the view, if one suits it well enough (ArchiSense's
/// `detect`: a score of eight or more).
pub fn detect(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    images: &Images,
) -> Option<(String, String, usize, Vec<String>)> {
    rank(model, actor, view, images)
        .into_iter()
        .next()
        .filter(|r| r.2 >= 8)
}

/// Activities in the order Triggering relationships chain them (none if
/// fewer than three are chained).
fn process_order(procs: &[&El], rels: &[(String, ObjectId, ObjectId, String)]) -> Vec<ObjectId> {
    let ids: Vec<&ObjectId> = procs.iter().map(|e| &e.id).collect();
    let set: HashSet<&ObjectId> = ids.iter().copied().collect();
    let mut next: HashMap<&ObjectId, Vec<&ObjectId>> = HashMap::new();
    let mut indeg: HashMap<&ObjectId, usize> = ids.iter().map(|i| (*i, 0)).collect();
    for (ty, a, b, _) in rels {
        if ty == "Triggering" && set.contains(a) && set.contains(b) && a != b {
            next.entry(a).or_default().push(b);
            *indeg.get_mut(b).unwrap() += 1;
        }
    }
    let chained: Vec<&ObjectId> = ids
        .iter()
        .copied()
        .filter(|i| next.get(i).is_some_and(|n| !n.is_empty()) || indeg[i] > 0)
        .collect();
    if chained.len() < 3 {
        return vec![];
    }
    let mut deg = indeg.clone();
    let mut ready: Vec<&ObjectId> = chained.iter().copied().filter(|i| deg[i] == 0).collect();
    let mut order: Vec<&ObjectId> = vec![];
    while !ready.is_empty() {
        let i = ready.remove(0);
        order.push(i);
        for j in next.get(i).cloned().unwrap_or_default() {
            let d = deg.get_mut(j).unwrap();
            *d -= 1;
            if *d == 0 {
                ready.push(j);
            }
        }
    }
    for i in chained {
        if !order.contains(&i) {
            order.push(i);
        }
    }
    order.into_iter().cloned().collect()
}

/// Ordered activities onto ordered stations: the best keyword matches that
/// keep both orders, then the stations between filled in order.
fn sequence_match(seq: &[&El], sts: &[&Value]) -> Vec<(ObjectId, String)> {
    let (n, k) = (seq.len(), sts.len());
    if n == 0 || k == 0 {
        return vec![];
    }
    let w: Vec<Vec<usize>> = seq
        .iter()
        .map(|e| {
            sts.iter()
                .map(|st| score(&e.name, &words(st, "keywords")).0)
                .collect()
        })
        .collect();
    let mut best = vec![vec![0usize; k + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=k {
            let sc = w[i - 1][j - 1];
            let take = if sc > 0 {
                best[i - 1][j - 1] + 100 + sc
            } else {
                0
            };
            best[i][j] = best[i - 1][j].max(best[i][j - 1]).max(take);
        }
    }
    let mut anchors = vec![];
    let (mut i, mut j) = (n, k);
    while i > 0 && j > 0 {
        let sc = w[i - 1][j - 1];
        if sc > 0 && best[i][j] == best[i - 1][j - 1] + 100 + sc {
            anchors.push((i - 1, j - 1));
            i -= 1;
            j -= 1;
        } else if best[i][j] == best[i - 1][j] {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    anchors.reverse();
    let id = |st: &Value| s(st, "id").to_string();
    let mut out: Vec<(ObjectId, String)> = anchors
        .iter()
        .map(|&(a, b)| (seq[a].id.clone(), id(sts[b])))
        .collect();
    let mut bounds: Vec<(isize, isize)> = vec![(-1, -1)];
    bounds.extend(anchors.iter().map(|&(a, b)| (a as isize, b as isize)));
    bounds.push((n as isize, k as isize));
    for win in bounds.windows(2) {
        let ((a0, b0), (a1, b1)) = (win[0], win[1]);
        let ps: Vec<usize> = ((a0 + 1)..a1).map(|x| x as usize).collect();
        let ss: Vec<usize> = ((b0 + 1)..b1).map(|x| x as usize).collect();
        if ps.is_empty() || ss.is_empty() {
            continue;
        }
        let pick = |from: &[usize], t: usize, of: usize| {
            if of > 1 {
                from[((t * (from.len() - 1)) as f64 / (of - 1) as f64).round() as usize]
            } else {
                from[0]
            }
        };
        if ps.len() >= ss.len() {
            for (t, st) in ss.iter().enumerate() {
                out.push((seq[pick(&ps, t, ss.len())].id.clone(), id(sts[*st])));
            }
        } else {
            for (t, p) in ps.iter().enumerate() {
                out.push((seq[*p].id.clone(), id(sts[pick(&ss, t, ps.len())])));
            }
        }
    }
    out
}

/// Place the view's elements on the kit (ArchiSense's `map_model`, steps 1
/// and 2: activities to journey stations, things to scene objects).
fn place(
    kit: &Value,
    els: &[El],
    rels: &[(String, ObjectId, ObjectId, String)],
) -> HashMap<ObjectId, Placed> {
    let mut out: HashMap<ObjectId, Placed> = HashMap::new();
    let stations = arr(kit, "stations");
    let procs: Vec<&El> = els
        .iter()
        .filter(|e| BEHAVIOUR.contains(&e.ty.as_str()))
        .collect();
    let chain_ids = process_order(&procs, rels);
    let by_id: HashMap<&ObjectId, &El> = els.iter().map(|e| (&e.id, e)).collect();
    let chain: Vec<&El> = chain_ids
        .iter()
        .filter_map(|i| by_id.get(i).copied())
        .collect();
    let mut used_e: HashSet<ObjectId> = HashSet::new();
    let mut used_s: HashSet<String> = HashSet::new();
    if !chain.is_empty() {
        let mut paths: Vec<&str> = vec![];
        for st in stations {
            let p = s(st, "path");
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
        for p in paths {
            let sts: Vec<&Value> = stations.iter().filter(|st| s(st, "path") == p).collect();
            let seq: Vec<&El> = chain
                .iter()
                .copied()
                .filter(|e| !used_e.contains(&e.id))
                .collect();
            for (e, st) in sequence_match(&seq, &sts) {
                used_e.insert(e.clone());
                used_s.insert(st.clone());
                out.insert(
                    e,
                    Placed {
                        station: Some(st),
                        obj: None,
                    },
                );
            }
        }
    }
    let in_chain: HashSet<&ObjectId> = chain_ids.iter().collect();
    let mut pairs = vec![];
    for e in &procs {
        if used_e.contains(&e.id) || in_chain.contains(&e.id) {
            continue;
        }
        for st in stations {
            if used_s.contains(s(st, "id")) {
                continue;
            }
            let (sc, _) = score(&e.name, &words(st, "keywords"));
            if sc > 0 {
                pairs.push((sc, e.id.clone(), s(st, "id").to_string()));
            }
        }
    }
    pairs.sort_by_key(|p| std::cmp::Reverse(p.0));
    for (_, e, st) in pairs {
        if used_e.contains(&e) || used_s.contains(&st) {
            continue;
        }
        used_e.insert(e.clone());
        used_s.insert(st.clone());
        out.insert(
            e,
            Placed {
                station: Some(st),
                obj: None,
            },
        );
    }
    // Things onto scene objects. The head of a name decides: "A330 Voyager
    // with satellite communications" is a tanker, not a satellite.
    let objects: Vec<&Value> = arr(kit, "items")
        .iter()
        .filter(|i| !s(i, "id").is_empty() && !arr(i, "keywords").is_empty())
        .collect();
    for e in els.iter().filter(|e| placeable(&e.ty)) {
        let head = head_of(&e.name);
        let best = objects
            .iter()
            .map(|o| {
                let kw = words(o, "keywords");
                (score(&e.name, &kw).0, score(&head, &kw).0, *o)
            })
            .max_by_key(|(sc, hd, _)| hd * 10 + sc);
        if let Some((sc, _, o)) = best.filter(|b| b.0 > 0) {
            let _ = sc;
            out.insert(
                e.id.clone(),
                Placed {
                    station: None,
                    obj: Some(s(o, "id").to_string()),
                },
            );
        }
    }
    out
}

fn head_of(name: &str) -> String {
    let lower = name.to_lowercase();
    let mut cut = name.len();
    for sep in [
        " with ",
        " using ",
        " carrying ",
        " fitted with ",
        " equipped with ",
        " via ",
    ] {
        if let Some(i) = lower.find(sep) {
            cut = cut.min(i);
        }
    }
    name[..cut].to_string()
}

/// The kit objects to draw: background and terrain, the objects an element
/// is placed on, items the model mentions, and their companions.
fn shown_items<'a>(items: &'a [Value], bound: &HashSet<&str>, text: &str) -> Vec<&'a Value> {
    let mut shown: Vec<usize> = vec![];
    let mut ids: HashSet<&str> = HashSet::new();
    let mentioned = |it: &Value| words(it, "when").iter().any(|w| hits(text, w) > 0);
    for (k, it) in items.iter().enumerate() {
        let id = s(it, "id");
        let p = s(it, "p");
        let ok = if it
            .get("backdrop")
            .is_some_and(|b| b.as_bool() == Some(true))
            || it.get("scenery").is_some_and(|b| b.as_bool() == Some(true))
            || (SCENERY.contains(&p) && id.is_empty())
        {
            true
        } else if !id.is_empty() {
            bound.contains(id) || mentioned(it)
        } else {
            mentioned(it)
        };
        if ok {
            shown.push(k);
            if !id.is_empty() {
                ids.insert(id);
            }
        }
    }
    for (k, it) in items.iter().enumerate() {
        let Some(w) = it.get("with") else { continue };
        if shown.contains(&k) {
            continue;
        }
        let ok = match w {
            Value::Array(list) => list
                .iter()
                .all(|x| x.as_str().is_some_and(|x| ids.contains(x))),
            Value::String(x) => ids.contains(x.as_str()),
            _ => false,
        };
        if ok {
            shown.push(k);
        }
    }
    shown.sort();
    shown.into_iter().map(|k| &items[k]).collect()
}

/// The kit's background for this view: the setting whose words the view
/// uses most, at the time of day it mentions (ArchiSense's
/// `choose_backdrop`). Returns (picture, title, halo colour).
fn backdrop(kit: &Value, text: &str) -> Option<(String, String, Option<String>)> {
    let opts = arr(kit, "backdrops");
    let as_tuple = |b: &Value| {
        (
            s(b, "picture").to_string(),
            s(b, "title").to_string(),
            b.get("halo").and_then(Value::as_str).map(str::to_string),
        )
    };
    if opts.is_empty() {
        let p = s(kit, "backdrop");
        return (!p.is_empty()).then(|| (p.to_string(), String::new(), None));
    }
    let default = opts
        .iter()
        .find(|b| s(b, "picture") == s(kit, "backdrop"))
        .unwrap_or(&opts[0]);
    let mut best = s(default, "setting").to_string();
    let mut top = 0;
    let mut seen = HashSet::new();
    for b in opts {
        if !seen.insert(s(b, "setting")) {
            continue;
        }
        let (sc, _) = score(text, &words(b, "keywords"));
        if sc > top {
            best = s(b, "setting").to_string();
            top = sc;
        }
    }
    let mut time = s(default, "time").to_string();
    if time.is_empty() {
        time = "day".into();
    }
    for (t, ws) in [
        (
            "night",
            &[
                "night",
                "night-time",
                "darkness",
                "hours of darkness",
                "nocturnal",
                "after dark",
            ][..],
        ),
        (
            "dusk",
            &[
                "dusk",
                "dawn",
                "twilight",
                "first light",
                "last light",
                "sunset",
                "sunrise",
            ][..],
        ),
    ] {
        let ws: Vec<String> = ws.iter().map(|w| w.to_string()).collect();
        if score(text, &ws).0 > 0 {
            time = t.into();
            break;
        }
    }
    let same: Vec<&Value> = opts.iter().filter(|b| s(b, "setting") == best).collect();
    let pick = same
        .iter()
        .find(|b| s(b, "time") == time)
        .or(same.first())
        .copied()
        .unwrap_or(default);
    Some(as_tuple(pick))
}

/// A drawing's size and anchor, as placed by a kit item: (left, top,
/// width, height) in scene units.
fn asset_box(images: &Images, it: &Value) -> Option<(f64, f64, f64, f64, bool, Rect)> {
    let (spec, bytes) = images.asset(s(it, "p"))?;
    let vb = view_box(bytes)?;
    let mut k = if let Some(w) = f(it, "w") {
        w / vb.w
    } else if let Some(h) = f(it, "h") {
        h / vb.h
    } else {
        spec.width.unwrap_or(vb.w) / vb.w
    };
    k *= f(it, "s").unwrap_or(1.0);
    let anchor = it
        .get("anchor")
        .and_then(Value::as_str)
        .or(spec.anchor.as_deref())
        .unwrap_or("bottom");
    let (mut fx, fy) = anchor_of(anchor);
    let flip = it.get("flip").is_some_and(|v| v.as_bool() == Some(true));
    if flip {
        fx = 1.0 - fx;
    }
    let (w, h) = (vb.w * k, vb.h * k);
    let x = f(it, "x").unwrap_or(0.0);
    let y = f(it, "y").unwrap_or(0.0);
    Some((x - fx * w, y - fy * h, w, h, flip, vb))
}

fn anchor_of(a: &str) -> (f64, f64) {
    // A point as fractions of the picture, "x,y" (ArchiSense's [x, y]).
    if let Some((x, y)) = a.split_once(',') {
        if let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse()) {
            return (x, y);
        }
    }
    match a {
        "centre" | "center" => (0.5, 0.5),
        "top-left" => (0.0, 0.0),
        "top" => (0.5, 0.0),
        "left" => (0.0, 0.5),
        "right" => (1.0, 0.5),
        "bottom-left" => (0.0, 1.0),
        "bottom-right" => (1.0, 1.0),
        _ => (0.5, 1.0),
    }
}

/// The `viewBox` of an SVG file (or its width and height).
fn view_box(bytes: &[u8]) -> Option<Rect> {
    let text = std::str::from_utf8(bytes).ok()?;
    let start = text.find("<svg")?;
    let tag = &text[start..start + text[start..].find('>')?];
    let attr = |name: &str| {
        let i = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        Some(tag[i..i + tag[i..].find('"')?].to_string())
    };
    if let Some(vb) = attr("viewBox") {
        let n: Vec<f64> = vb
            .split([' ', ','])
            .filter_map(|x| x.parse().ok())
            .collect();
        if let [x, y, w, h] = n[..] {
            return (w > 0.0 && h > 0.0).then_some(Rect { x, y, w, h });
        }
    }
    let num = |v: String| v.trim_end_matches("px").parse::<f64>().ok();
    let w = attr("width").and_then(num)?;
    let h = attr("height").and_then(num)?;
    Some(Rect {
        x: 0.0,
        y: 0.0,
        w,
        h,
    })
}

/// One kit item as SVG: a drawing from a pack (cleaned, with its ids made
/// its own), or one of the few house drawings a kit uses for scenery.
fn draw_item(images: &Images, it: &Value, n: &mut usize) -> String {
    let p = s(it, "p");
    if images.asset(p).is_some() {
        if it.get("inset").is_some_and(|v| v.as_bool() == Some(true)) {
            let (x, y) = (f(it, "x").unwrap_or(0.0), f(it, "y").unwrap_or(0.0));
            let rad = f(it, "r").unwrap_or(52.0);
            let mut inner = it.clone();
            if let Value::Object(m) = &mut inner {
                m.insert("w".into(), (rad * 1.45).into());
                m.insert("anchor".into(), "centre".into());
                m.insert("s".into(), 1.0.into());
                m.remove("inset");
            }
            return format!(
                r##"<circle cx="{x}" cy="{y}" r="{r4}" fill="#0B1726" opacity=".25"/><circle cx="{x}" cy="{y}" r="{rr}" fill="#0F1E30"/>{pic}<circle cx="{x}" cy="{y}" r="{rr}" fill="none" stroke="#FFFFFF" stroke-width="4"/>"##,
                x = r(x),
                y = r(y),
                r4 = r(rad + 4.0),
                rr = r(rad),
                pic = asset(images, &inner, n),
            );
        }
        let rep = it.get("repeat");
        let times = rep.and_then(|v| f(v, "n")).unwrap_or(1.0).max(1.0) as usize;
        let (dx, dy) = rep
            .map(|v| (f(v, "dx").unwrap_or(0.0), f(v, "dy").unwrap_or(0.0)))
            .unwrap_or((0.0, 0.0));
        let mut out = String::new();
        for i in 0..times {
            let mut one = it.clone();
            if let Value::Object(m) = &mut one {
                m.insert(
                    "x".into(),
                    (f(it, "x").unwrap_or(0.0) + i as f64 * dx).into(),
                );
                m.insert(
                    "y".into(),
                    (f(it, "y").unwrap_or(0.0) + i as f64 * dy).into(),
                );
            }
            out.push_str(&asset(images, &one, n));
        }
        return out;
    }
    house(it)
}

fn asset(images: &Images, it: &Value, n: &mut usize) -> String {
    let Some((left, top, w, _h, flip, vb)) = asset_box(images, it) else {
        return String::new();
    };
    let Some((_, bytes)) = images.asset(s(it, "p")) else {
        return String::new();
    };
    let Ok(clean) = motif_pack::svg::sanitise(bytes) else {
        return String::new();
    };
    *n += 1;
    let pre = format!("a{n}-");
    let body = inner_of(&clean)
        .replace("id=\"", &format!("id=\"{pre}"))
        .replace("url(#", &format!("url(#{pre}"))
        .replace("url('#", &format!("url('#{pre}"))
        .replace("url(\"#", &format!("url(\"#{pre}"))
        .replace("href=\"#", &format!("href=\"#{pre}"));
    let k = w / vb.w;
    let (sx, tx) = if flip { (-k, left + w) } else { (k, left) };
    let op = f(it, "opacity")
        .map(|o| format!(" opacity=\"{o}\""))
        .unwrap_or_default();
    format!(
        r#"<g transform="translate({},{}) scale({:.4},{:.4}) translate({},{})"{op}>{body}</g>"#,
        r(tx),
        r(top),
        sx,
        k,
        r(-vb.x),
        r(-vb.y)
    )
}

/// What is inside a cleaned SVG's root element.
fn inner_of(svg: &str) -> &str {
    let Some(start) = svg.find("<svg") else {
        return svg;
    };
    let Some(open) = svg[start..].find('>') else {
        return svg;
    };
    let from = start + open + 1;
    if svg[start..from].ends_with("/>") {
        return "";
    }
    let to = svg.rfind("</svg>").unwrap_or(svg.len());
    &svg[from..to.max(from)]
}

/// The house drawings kits use beside pack pictures: links, beams, labels,
/// clouds, trees and people. Others are left out.
fn house(it: &Value) -> String {
    let g = |k: &str, d: f64| f(it, k).unwrap_or(d);
    let (x, y, sc) = (g("x", 0.0), g("y", 0.0), g("s", 1.0));
    match s(it, "p") {
        "needline" => needline(
            (g("x1", 0.0), g("y1", 0.0)),
            (g("x2", 0.0), g("y2", 0.0)),
            it.get("colour")
                .and_then(Value::as_str)
                .unwrap_or("#1F6FB2"),
            s(it, "style") == "arc",
            g("bend", 0.18),
        ),
        "beam" => {
            let (x1, y1, x2, y2, w) = (
                g("x1", 0.0),
                g("y1", 0.0),
                g("x2", 0.0),
                g("y2", 0.0),
                g("w", 70.0),
            );
            let a = (y2 - y1).atan2(x2 - x1);
            let (px, py) = (-a.sin() * w / 2.0, a.cos() * w / 2.0);
            let c = it
                .get("colour")
                .and_then(Value::as_str)
                .unwrap_or("#9AE66E");
            let o = g("opacity", 0.32);
            format!(
                r#"<polygon points="{},{} {},{} {},{}" fill="{c}" opacity="{o}"/><ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="{c}" opacity="{}"/>"#,
                r(x1),
                r(y1),
                r(x2 + px),
                r(y2 + py),
                r(x2 - px),
                r(y2 - py),
                r(x2),
                r(y2),
                r(w / 2.0),
                r(w / 7.0),
                (o + 0.15).min(1.0)
            )
        }
        "label" => format!(
            r#"<text x="{}" y="{}" font-size="{}" font-weight="{}" fill="{}" text-anchor="{}" letter-spacing=".06em">{}</text>"#,
            r(x),
            r(y),
            r(g("size", 11.0) * sc),
            g("weight", 700.0),
            it.get("colour")
                .and_then(Value::as_str)
                .unwrap_or("#5B6B7C"),
            it.get("anchor").and_then(Value::as_str).unwrap_or("middle"),
            esc(s(it, "text"))
        ),
        "cloud" => format!(
            r##"<g fill="#FFFFFF" opacity=".9"><ellipse cx="{}" cy="{}" rx="{}" ry="{}"/><circle cx="{}" cy="{}" r="{}"/><circle cx="{}" cy="{}" r="{}"/></g>"##,
            r(x),
            r(y),
            r(34.0 * sc),
            r(11.0 * sc),
            r(x - 10.0 * sc),
            r(y - 8.0 * sc),
            r(12.0 * sc),
            r(x + 10.0 * sc),
            r(y - 11.0 * sc),
            r(15.0 * sc)
        ),
        "tree" => format!(
            r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#8A6A4F"/><circle cx="{}" cy="{}" r="{}" fill="#7FB069"/>"##,
            r(x - 2.0 * sc),
            r(y - 18.0 * sc),
            r(4.0 * sc),
            r(18.0 * sc),
            r(x),
            r(y - 28.0 * sc),
            r(13.0 * sc)
        ),
        "person" => format!(
            r##"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="#2B3440"/><rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="#4A6FA5"/><circle cx="{}" cy="{}" r="{}" fill="#C68E6A"/>"##,
            r(x - 5.0 * sc),
            r(y - 19.0 * sc),
            r(10.0 * sc),
            r(19.0 * sc),
            r(1.5 * sc),
            r(x - 7.0 * sc),
            r(y - 38.0 * sc),
            r(14.0 * sc),
            r(22.0 * sc),
            r(5.0 * sc),
            r(x),
            r(y - 44.0 * sc),
            r(6.0 * sc)
        ),
        _ => String::new(),
    }
}

fn curve(a: (f64, f64), b: (f64, f64), bend: f64, arc: bool) -> (f64, f64) {
    let (mx, my) = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    (
        mx - (b.1 - a.1) * bend,
        my + (b.0 - a.0) * bend - if arc { (b.0 - a.0).abs() * 0.12 } else { 0.0 },
    )
}

fn needline(a: (f64, f64), b: (f64, f64), colour: &str, arc: bool, bend: f64) -> String {
    let c = curve(a, b, bend, arc);
    let ang = (b.1 - c.1).atan2(b.0 - c.0);
    let (hx, hy) = (b.0 - 4.0 * ang.cos(), b.1 - 4.0 * ang.sin());
    let dash = if arc {
        ""
    } else {
        r#" stroke-dasharray="8 5""#
    };
    let d = format!(
        "M{},{} Q{},{} {},{}",
        r(a.0),
        r(a.1),
        r(c.0),
        r(c.1),
        r(b.0),
        r(b.1)
    );
    format!(
        r##"<path d="{d}" fill="none" stroke="#FFFFFF" stroke-width="5" opacity=".7"/><path d="{d}" fill="none" stroke="{colour}" stroke-width="2.6"{dash}/><path d="M{},{} L{},{} L{},{}Z" fill="{colour}"/>"##,
        r(b.0),
        r(b.1),
        r(hx - 9.0 * (ang - 0.45).cos()),
        r(hy - 9.0 * (ang - 0.45).sin()),
        r(hx - 9.0 * (ang + 0.45).cos()),
        r(hy - 9.0 * (ang + 0.45).sin()),
    )
}

/// Lines of text, as ArchiSense sets them.
#[allow(clippy::too_many_arguments)]
fn text(
    x: f64,
    y: f64,
    lines: &[String],
    size: f64,
    weight: u32,
    fill: &str,
    anchor: &str,
    lh: f64,
    extra: &str,
) -> String {
    // One <text> per line: macOS (CoreSVG) ignores tspan positions.
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        let _ = write!(
            out,
            r#"<text x="{}" y="{}" font-size="{size}" font-weight="{weight}" fill="{fill}" text-anchor="{anchor}"{extra}>{}</text>"#,
            r(x),
            r(y + i as f64 * size * lh),
            esc(l)
        );
    }
    out
}

type Bb = (f64, f64, f64, f64);

fn overlap(a: Bb, b: Bb, pad: f64) -> bool {
    !(a.0 + a.2 + pad < b.0
        || b.0 + b.2 + pad < a.0
        || a.1 + a.3 + pad < b.1
        || b.1 + b.3 + pad < a.1)
}

/// Where a needline meets an item, and its drawn bounds.
fn port(images: &Images, it: &Value) -> (f64, f64) {
    if let Some(p) = pt(it, "port") {
        return p;
    }
    let (x, y) = (f(it, "x").unwrap_or(0.0), f(it, "y").unwrap_or(0.0));
    if it.get("inset").is_some_and(|v| v.as_bool() == Some(true)) {
        return (x, y);
    }
    match bbox(images, it) {
        Some(b) => (b.0 + b.2 / 2.0, b.1 + b.3 * 0.35),
        None => (x, y - 24.0),
    }
}

fn bbox(images: &Images, it: &Value) -> Option<Bb> {
    if it
        .get("backdrop")
        .is_some_and(|v| v.as_bool() == Some(true))
    {
        return None;
    }
    if it.get("inset").is_some_and(|v| v.as_bool() == Some(true)) {
        let rad = f(it, "r").unwrap_or(52.0);
        let (x, y) = (f(it, "x")?, f(it, "y")?);
        return Some((x - rad, y - rad, 2.0 * rad, 2.0 * rad));
    }
    let (l, t, w, h, _, _) = asset_box(images, it)?;
    Some((l, t, w, h))
}

/// Draw a view as an operational concept picture with a kit, or with the
/// kit that suits it best. `None` when no kit suits it.
pub fn draw(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    images: &Images,
    kit: Option<(&str, &str)>,
) -> Option<Drawn> {
    let (pack, kit_name, why) = match kit {
        Some((p, k)) => (p.to_string(), k.to_string(), "chosen".to_string()),
        None => {
            let (p, k, sc, found) = detect(model, actor, view, images)?;
            let why = format!(
                "the view mentions {} (score {sc})",
                found.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
            );
            (p, k, why)
        }
    };
    let kit = images
        .kits()
        .into_iter()
        .find(|(p, k, _)| *p == pack && *k == kit_name)?
        .2
        .clone();
    let v = model.view(actor, view).ok()?;
    let els = elements(model, actor, view);
    let rels = relations(model, actor, &els);
    let placed = place(&kit, &els, &rels);
    let text_all = els
        .iter()
        .map(|e| format!("{} {}", e.name, e.doc))
        .collect::<Vec<_>>()
        .join(" ")
        + " "
        + &v.name
        + " "
        + &v.documentation;
    // The background first, then the kit's items.
    let mut items: Vec<Value> = arr(&kit, "items")
        .iter()
        .filter(|i| {
            !i.get("backdrop").is_some_and(|b| b.as_bool() == Some(true))
                || i.get("scenery").is_some_and(|b| b.as_bool() == Some(true))
        })
        .cloned()
        .collect();
    let canvas = kit.get("canvas").cloned().unwrap_or(Value::Null);
    let top = f(&canvas, "top").unwrap_or(0.0);
    let bottom = f(&canvas, "height").unwrap_or(600.0);
    let back = backdrop(&kit, &text_all);
    if let Some((pic, ..)) = &back {
        items.insert(
            0,
            serde_json::json!({"p": pic, "x": 0, "y": top, "w": f(&canvas, "width").unwrap_or(W), "anchor": "top-left", "backdrop": true}),
        );
    }
    let halo = back.as_ref().and_then(|b| b.2.clone());
    let bound: HashSet<&str> = placed.values().filter_map(|p| p.obj.as_deref()).collect();
    let shown = shown_items(&items, &bound, &text_all);
    let shown_ids: HashSet<&str> = shown
        .iter()
        .map(|i| s(i, "id"))
        .filter(|i| !i.is_empty())
        .collect();
    let objects: HashMap<&str, &Value> = items
        .iter()
        .filter(|i| !s(i, "id").is_empty())
        .map(|i| (s(i, "id"), i))
        .collect();
    let sh = bottom - top;
    let mut n = 0usize;
    let mut o = String::new();
    let _ = write!(
        o,
        r#"<g transform="translate(0,{})"><clipPath id="ov1clip"><rect x="0" y="{}" width="{W}" height="{}"/></clipPath><g clip-path="url(#ov1clip)">"#,
        r(TITLE_H - top),
        r(top),
        r(sh)
    );
    let backs: String = shown
        .iter()
        .filter(|i| i.get("backdrop").is_some_and(|b| b.as_bool() == Some(true)))
        .map(|i| draw_item(images, i, &mut n))
        .collect();
    let fronts: String = shown
        .iter()
        .filter(|i| !i.get("backdrop").is_some_and(|b| b.as_bool() == Some(true)))
        .map(|i| draw_item(images, i, &mut n))
        .collect();
    o.push_str(&backs);
    if halo.is_some() {
        let _ = write!(o, r#"<g filter="url(#halo)">{fronts}</g>"#);
    } else {
        o.push_str(&fronts);
    }

    let mut boxes: Vec<Bb> = vec![];
    let mut late: Vec<String> = vec![];
    let mut spots: Vec<(ObjectId, Rect)> = vec![];
    let to_scene = |b: Bb| Rect {
        x: b.0,
        y: b.1 + TITLE_H - top,
        w: b.2,
        h: b.3,
    };
    let solid0: Vec<Bb> = shown
        .iter()
        .filter(|i| !matches!(s(i, "p"), "beam" | "needline"))
        .filter_map(|i| bbox(images, i))
        .collect();
    // The view's purpose over the sky, where it covers least.
    let purpose = if !v.documentation.trim().is_empty() {
        v.documentation.trim().to_string()
    } else {
        model.meta().purpose.trim().to_string()
    };
    if !purpose.is_empty() {
        let at = arr(&kit, "mission_at");
        let get = |i: usize, d: f64| at.get(i).and_then(Value::as_f64).unwrap_or(d);
        let (mx, my, mw) = (get(0, 16.0), get(1, top + 12.0), get(2, 330.0));
        let lines = sentences(&purpose, mw - 24.0, 12.0, 6);
        let mh = 34.0 + 16.0 * lines.len() as f64;
        let clash = |x: f64, y: f64| -> f64 {
            solid0
                .iter()
                .map(|q| {
                    ((x + mw).min(q.0 + q.2) - x.max(q.0)).max(0.0)
                        * ((y + mh).min(q.1 + q.3) - y.max(q.1)).max(0.0)
                })
                .sum()
        };
        let cands = [
            (mx, my),
            (W - mw - 16.0, my),
            (mx, my + 150.0),
            (W - mw - 16.0, my + 150.0),
            ((W - mw) / 2.0, my),
        ];
        let (bx, by) = cands
            .iter()
            .copied()
            .enumerate()
            .min_by(|a, b| {
                clash(a.1 .0, a.1 .1)
                    .partial_cmp(&clash(b.1 .0, b.1 .1))
                    .unwrap()
                    .then(a.0.cmp(&b.0))
            })
            .map(|(_, c)| c)
            .unwrap();
        boxes.push((bx, by, mw, mh));
        late.push(format!(
            r##"<rect x="{}" y="{}" width="{mw}" height="{mh}" rx="8" fill="#FFFFFF" opacity=".9"/>{}{}"##,
            r(bx),
            r(by),
            text(bx + 12.0, by + 20.0, &["PURPOSE".into()], 10.5, 800, NAVY, "start", 1.25, r#" letter-spacing=".1em""#),
            text(bx + 12.0, by + 38.0, &lines, 12.0, 500, INK, "start", 1.3, "")
        ));
    }

    // Activities, numbered in the model's order.
    let procs: Vec<&El> = els
        .iter()
        .filter(|e| BEHAVIOUR.contains(&e.ty.as_str()))
        .collect();
    let mut chain = process_order(&procs, &rels);
    if chain.is_empty() {
        chain = procs
            .iter()
            .filter(|e| placed.get(&e.id).is_some_and(|p| p.station.is_some()))
            .map(|e| e.id.clone())
            .collect();
    }
    let stations: HashMap<&str, &Value> = arr(&kit, "stations")
        .iter()
        .map(|st| (s(st, "id"), st))
        .collect();
    let mut badges = vec![];
    for (k, id) in chain.iter().enumerate() {
        let Some(st) = placed
            .get(id)
            .and_then(|p| p.station.as_deref())
            .and_then(|st| stations.get(st))
        else {
            continue;
        };
        let Some((x, y)) = pt(st, "at") else { continue };
        boxes.push((x - 17.0, y - 17.0, 34.0, 34.0));
        spots.push((id.clone(), to_scene((x - 17.0, y - 17.0, 34.0, 34.0))));
        badges.push(format!(
            r##"<circle cx="{}" cy="{}" r="15" fill="{NAVY}" stroke="#FFFFFF" stroke-width="3"/>{}"##,
            r(x),
            r(y),
            text(x, y + 5.0, &[(k + 1).to_string()], 13.0, 800, "#FFFFFF", "middle", 1.25, "")
        ));
    }
    let solid: Vec<Bb> = solid0.iter().copied().filter(|b| b.2 < 500.0).collect();
    let free = |b: Bb, boxes: &[Bb]| {
        !boxes.iter().any(|q| overlap(b, *q, 4.0))
            && !solid.iter().any(|q| overlap(b, *q, 0.0))
            && b.0 >= 4.0
            && b.0 + b.2 <= W - 4.0
            && b.1 >= top + 4.0
            && b.1 + b.3 <= bottom - 6.0
    };

    // Information exchanges between the things the view places.
    let on: HashMap<&ObjectId, &str> = placed
        .iter()
        .filter_map(|(e, p)| {
            p.obj
                .as_deref()
                .filter(|o| shown_ids.contains(o))
                .map(|o| (e, o))
        })
        .collect();
    let mut seen = HashSet::new();
    let needle = if halo.is_some() { "#F59E0B" } else { "#B45309" };
    for (ty, a, b, name) in &rels {
        if ty != "Flow" {
            continue;
        }
        let (Some(oa), Some(ob)) = (on.get(a), on.get(b)) else {
            continue;
        };
        if oa == ob || !seen.insert((*oa, *ob, name.clone())) {
            continue;
        }
        let (p1, p2) = (port(images, objects[oa]), port(images, objects[ob]));
        o.push_str(&needline(p1, p2, needle, false, 0.18));
        if !name.is_empty() {
            let wdt = text_width(name, 10.5) + 14.0;
            let c = curve(p1, p2, 0.18, false);
            let mut bb = (0.0, 0.0, wdt, 18.0);
            for t in [0.5, 0.4, 0.6, 0.3, 0.7, 0.25, 0.75] {
                let qx = (1.0 - t) * (1.0 - t) * p1.0 + 2.0 * t * (1.0 - t) * c.0 + t * t * p2.0;
                let qy = (1.0 - t) * (1.0 - t) * p1.1 + 2.0 * t * (1.0 - t) * c.1 + t * t * p2.1;
                bb = (qx - wdt / 2.0, qy - 10.0, wdt, 18.0);
                if free(bb, &boxes) {
                    break;
                }
            }
            boxes.push(bb);
            late.push(format!(
                r##"<rect x="{}" y="{}" width="{}" height="18" rx="9" fill="#FFFBEB" stroke="#B45309" stroke-width="1.2"/>{}"##,
                r(bb.0),
                r(bb.1),
                r(wdt),
                text(bb.0 + wdt / 2.0, bb.1 + 13.5, std::slice::from_ref(name), 10.5, 700, "#7C2D12", "middle", 1.25, "")
            ));
        }
    }
    let mut all_late = badges;
    all_late.append(&mut late);
    let mut late = all_late;

    // Each drawn thing labelled in place with the view's names for it.
    let by_id: HashMap<&ObjectId, &El> = els.iter().map(|e| (&e.id, e)).collect();
    let mut bound_names: BTreeMap<&str, Vec<&El>> = BTreeMap::new();
    for (e, p) in &placed {
        if let Some(obj) = p.obj.as_deref().filter(|o| shown_ids.contains(o)) {
            if let Some(el) = by_id.get(e) {
                if !BEHAVIOUR.contains(&el.ty.as_str()) {
                    bound_names.entry(obj).or_default().push(el);
                }
            }
        }
    }
    for it in &shown {
        let oid = s(it, "id");
        if oid.is_empty() {
            continue;
        }
        let mut names: Vec<&El> = bound_names.get(oid).cloned().unwrap_or_default();
        if names.is_empty() {
            continue;
        }
        names.sort_by_key(|e| (e.name.len(), e.name.clone()));
        let mut lines: Vec<String> = vec![];
        let mut whose: Vec<(&El, usize)> = vec![];
        for e in names.iter().take(2) {
            let ls: Vec<String> = wrap(&e.name, 168.0, 11.5).into_iter().take(2).collect();
            whose.push((e, ls.len()));
            lines.extend(ls);
        }
        if names.len() > 2 {
            lines.push(format!("and {} more", names.len() - 2));
        }
        let bw = (lines
            .iter()
            .map(|l| text_width(l, 11.5) * 1.06)
            .fold(0.0, f64::max)
            + 16.0)
            .min(196.0);
        let bh = 8.0 + 14.0 * lines.len() as f64;
        let (ax, ay) = pt(it, "point").unwrap_or_else(|| port(images, it));
        let pref = pt(it, "callout").unwrap_or((ax - bw / 2.0, ay - bh - 26.0));
        let mut cands = vec![pref];
        for (dx, dy) in [
            (0.0, -bh - 30.0),
            (0.0, 30.0),
            (-bw / 2.0 - 30.0, -bh / 2.0),
            (bw / 2.0 + 30.0, -bh / 2.0),
            (0.0, -bh - 70.0),
            (0.0, 70.0),
            (-bw / 2.0 - 70.0, -bh - 20.0),
            (bw / 2.0 + 70.0, -bh - 20.0),
        ] {
            cands.push((ax + dx - bw / 2.0, ay + dy));
        }
        let clampx = |x: f64| x.max(6.0).min(W - bw - 6.0);
        let clampy = |y: f64| y.max(top + 6.0).min(bottom - bh - 8.0);
        let mut bb = None;
        for (cx, cy) in &cands {
            let cand = (clampx(*cx), clampy(*cy), bw, bh);
            if free(cand, &boxes) {
                bb = Some(cand);
                break;
            }
        }
        let bb = bb.unwrap_or_else(|| {
            let (bx, mut by) = (clampx(pref.0), clampy(pref.1));
            for _ in 0..80 {
                let Some(hit) = boxes.iter().find(|q| overlap((bx, by, bw, bh), **q, 4.0)) else {
                    break;
                };
                by = if hit.1 - bh - 6.0 > top + 4.0 {
                    hit.1 - bh - 6.0
                } else {
                    hit.1 + hit.3 + 6.0
                };
            }
            (bx, by, bw, bh)
        });
        boxes.push(bb);
        // A spot for each named element, over its lines.
        let mut y0 = bb.1 + 4.0;
        for (e, nl) in &whose {
            let h = 14.0 * *nl as f64;
            spots.push((e.id.clone(), to_scene((bb.0, y0, bb.2, h))));
            y0 += h;
        }
        let col = match s(it, "role") {
            "hostile" => "#B42318",
            "civil" => "#2F7D4F",
            "partner" => "#0F7C80",
            _ => NAVY,
        };
        let (bx, by) = (bb.0, bb.1);
        let ex = ax.max(bx + 8.0).min(bx + bw - 8.0);
        let mut ey = if ay > by + bh {
            by + bh
        } else if ay < by {
            by
        } else {
            by + bh / 2.0
        };
        let mut ex = ex;
        if by <= ay && ay <= by + bh {
            ex = if ax < bx { bx } else { bx + bw };
            ey = by + bh / 2.0;
        }
        late.push(format!(
            r##"<line x1="{ex}" y1="{ey}" x2="{ax}" y2="{ay}" stroke="#FFFFFF" stroke-width="4" opacity=".8"/><line x1="{ex}" y1="{ey}" x2="{ax}" y2="{ay}" stroke="{col}" stroke-width="1.8"/><circle cx="{ax}" cy="{ay}" r="3.2" fill="{col}" stroke="#FFFFFF" stroke-width="1.2"/><rect x="{}" y="{}" width="{}" height="{bh}" rx="5" fill="{col}" stroke="#FFFFFF" stroke-width="1.4"/>{}"##,
            r(bx),
            r(by),
            r(bw),
            text(bx + 8.0, by + 16.0, &lines, 11.5, 700, "#FFFFFF", "start", 1.22, ""),
            ex = r(ex),
            ey = r(ey),
            ax = r(ax),
            ay = r(ay),
        ));
    }
    for l in late {
        o.push_str(&l);
    }
    o.push_str("</g></g>");

    // Title band.
    let setting = back.as_ref().map(|b| b.1.clone()).unwrap_or_default();
    let head = format!(
        r##"<rect x="0" y="0" width="{W}" height="{TITLE_H}" fill="#0F2A44"/>{}{}"##,
        text(
            20.0,
            30.0,
            std::slice::from_ref(&v.name),
            22.0,
            800,
            "#FFFFFF",
            "start",
            1.25,
            ""
        ),
        text(
            20.0,
            52.0,
            &[format!(
                "Operational concept (OV-1){}",
                if setting.is_empty() {
                    String::new()
                } else {
                    format!("  |  {setting}")
                }
            )],
            12.5,
            500,
            "#C9D6E3",
            "start",
            1.25,
            ""
        )
    );

    // Key: the activities in order, and what the marks mean.
    let ky = TITLE_H + sh + 18.0;
    let mut key = text(
        20.0,
        ky + 4.0,
        &["OPERATIONAL ACTIVITIES".into()],
        10.5,
        800,
        MUTED,
        "start",
        1.25,
        r#" letter-spacing=".08em""#,
    );
    let per = chain.len().div_ceil(4).max(1);
    let (colw, rowh) = (300.0, 34.0);
    for (k, id) in chain.iter().enumerate() {
        let Some(e) = by_id.get(id) else { continue };
        let cx = 20.0 + (k / per) as f64 * colw;
        let cy = ky + 26.0 + (k % per) as f64 * rowh;
        let on = placed.get(id).is_some_and(|p| p.station.is_some());
        let lines: Vec<String> = wrap(&e.name, colw - 40.0, 11.5)
            .into_iter()
            .take(2)
            .collect();
        spots.push((
            id.clone(),
            Rect {
                x: cx,
                y: cy - 14.0,
                w: colw - 20.0,
                h: rowh - 6.0,
            },
        ));
        let _ = write!(
            key,
            r##"<circle cx="{}" cy="{}" r="10" fill="{}"/>{}{}"##,
            r(cx + 10.0),
            r(cy - 4.0),
            if on { NAVY } else { "#9AA6B2" },
            text(
                cx + 10.0,
                cy,
                &[(k + 1).to_string()],
                10.5,
                800,
                "#FFFFFF",
                "middle",
                1.25,
                ""
            ),
            text(cx + 26.0, cy, &lines, 11.5, 500, INK, "start", 1.2, "")
        );
    }
    let lx = (20.0 + (chain.len().div_ceil(per)).clamp(1, 4) as f64 * colw).max(1240.0);
    let mut leg = text(
        lx,
        ky + 4.0,
        &["KEY".into()],
        10.5,
        800,
        MUTED,
        "start",
        1.25,
        r#" letter-spacing=".08em""#,
    );
    let rows = [
        (NAVY, "box", "Element of the model, by its name"),
        ("#B42318", "box", "Threat or contact"),
        ("#2F7D4F", "box", "Civil or partner"),
        ("#B45309", "line", "Information exchange (flow)"),
    ];
    for (k, (col, kind, lab)) in rows.iter().enumerate() {
        let yy = ky + 26.0 + k as f64 * 20.0;
        if *kind == "box" {
            let _ = write!(
                leg,
                r#"<rect x="{}" y="{}" width="22" height="13" rx="3" fill="{col}"/>"#,
                r(lx),
                r(yy - 11.0)
            );
        } else {
            let _ = write!(
                leg,
                r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{col}" stroke-width="2.6" stroke-dasharray="6 4"/>"#,
                r(lx),
                r(yy - 4.0),
                r(lx + 22.0),
                r(yy - 4.0)
            );
        }
        leg.push_str(&text(
            lx + 30.0,
            yy,
            &[lab.to_string()],
            11.5,
            500,
            INK,
            "start",
            1.25,
            "",
        ));
    }
    // What the view holds that the picture has no place for.
    let drawn: HashSet<&ObjectId> = placed
        .iter()
        .filter(|(_, p)| {
            p.station.is_some() || p.obj.as_deref().is_some_and(|o| shown_ids.contains(o))
        })
        .map(|(e, _)| e)
        .collect();
    let left_out: Vec<ObjectId> = els
        .iter()
        .filter(|e| !e.near && !drawn.contains(&e.id) && !chain.contains(&e.id))
        .filter(|e| placeable(&e.ty) || BEHAVIOUR.contains(&e.ty.as_str()))
        .map(|e| e.id.clone())
        .collect();
    let mut key_h = 30.0 + (per as f64 * rowh).max(rows.len() as f64 * 20.0);
    let mut extra = String::new();
    if !left_out.is_empty() {
        let mut names: Vec<&str> = left_out
            .iter()
            .filter_map(|i| by_id.get(i).map(|e| e.name.as_str()))
            .collect();
        names.sort();
        let ln: Vec<String> = wrap(
            &format!("Also in the view, not drawn: {}", names.join("; ")),
            W - 40.0,
            11.0,
        )
        .into_iter()
        .take(3)
        .collect();
        extra = text(
            20.0,
            ky + key_h + 6.0,
            &ln,
            11.0,
            400,
            MUTED,
            "start",
            1.3,
            "",
        );
        key_h += 8.0 + 15.0 * ln.len() as f64;
    }
    let height = ky + key_h + 10.0;
    let defs = match &halo {
        Some(h) => format!(
            r#"<defs><filter id="halo" x="-5%" y="-5%" width="110%" height="110%"><feMorphology in="SourceAlpha" operator="dilate" radius="1.6" result="d"/><feFlood flood-color="{}" flood-opacity=".8"/><feComposite in2="d" operator="in" result="h"/><feMerge><feMergeNode in="h"/><feMergeNode in="SourceGraphic"/></feMerge></filter></defs>"#,
            esc(h)
        ),
        None => String::new(),
    };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {h}" width="{W}" height="{h}" font-family="{FONT}">{defs}<rect width="{W}" height="{h}" fill="#FFFFFF"/>{head}{o}{key}{leg}{extra}</svg>
"##,
        h = r(height),
    );
    Some(Drawn {
        svg,
        width: W,
        height,
        kit: (pack, kit_name),
        why,
        spots,
        left_out,
    })
}

/// Whole sentences that fit in `max` lines.
fn sentences(t: &str, width: f64, size: f64, max: usize) -> Vec<String> {
    let mut out = String::new();
    let mut rest = t;
    while !rest.is_empty() {
        let end = rest
            .char_indices()
            .find(|(i, c)| {
                matches!(c, '.' | '!' | '?') && rest[i + 1..].starts_with(char::is_whitespace)
            })
            .map(|(i, _)| i + 1)
            .unwrap_or(rest.len());
        let next = format!("{out} {}", rest[..end].trim()).trim().to_string();
        if wrap(&next, width, size).len() > max {
            break;
        }
        out = next;
        rest = rest[end..].trim_start();
    }
    if !out.is_empty() {
        return wrap(&out, width, size).into_iter().take(max).collect();
    }
    let mut ln: Vec<String> = wrap(t, width, size);
    if ln.len() > max {
        ln.truncate(max);
        if let Some(l) = ln.last_mut() {
            l.push_str(" \u{2026}");
        }
    }
    ln
}

/// The view property that chooses the scene: `off` keeps plain pictures,
/// `pack/kit` names a kit; missing, the best kit that fits is used.
pub const SCENE_KEY: &str = "motif:scene";

/// What the view asks for: `None` for no scene, `Some(None)` for the best
/// kit that fits, `Some(Some((pack, kit)))` for that kit.
pub fn wanted(view: &motif_model::view::View) -> Option<Option<(String, String)>> {
    match view.properties.iter().find(|p| p.key == SCENE_KEY) {
        None => Some(None),
        Some(p) if p.value.trim().eq_ignore_ascii_case("off") || p.value.trim().is_empty() => None,
        Some(p) => Some(
            p.value
                .trim()
                .split_once('/')
                .map(|(a, b)| (a.to_string(), b.to_string())),
        ),
    }
}

/// The view drawn as its scene, as the view asks (see [`SCENE_KEY`]).
pub fn for_view(model: &Model, actor: &Actor, view: &ObjectId, images: &Images) -> Option<Drawn> {
    let v = model.view(actor, view).ok()?;
    let kit = wanted(v)?;
    draw(
        model,
        actor,
        view,
        images,
        kit.as_ref().map(|(p, k)| (p.as_str(), k.as_str())),
    )
}

/// Motif's own drawings a kit can place by name, beside the pictures in
/// packs: ArchiSense's house primitives that need no Python.
pub const DRAWINGS: &[&str] = &["needline", "beam", "label", "cloud", "tree", "person"];

/// What is wrong with a scene kit, in words for its author; empty when it
/// can be drawn. The same rules as ArchiSense's `validate`, except that
/// each item's `p` must be a picture in a loaded pack or one of
/// [`DRAWINGS`]: Motif never runs a pack's Python drawing code.
pub fn check(kit: &Value, images: &Images) -> Vec<String> {
    let mut p = vec![];
    for key in [
        "kit", "title", "canvas", "zones", "stations", "paths", "items",
    ] {
        if kit.get(key).is_none() {
            p.push(format!("missing \"{key}\""));
        }
    }
    if !p.is_empty() {
        return p;
    }
    let canvas = &kit["canvas"];
    let (w, h) = (
        f(canvas, "width").unwrap_or(1600.0),
        f(canvas, "height").unwrap_or(600.0),
    );
    let drawable = |name: &str| images.asset(name).is_some() || DRAWINGS.contains(&name);
    let mut zones = HashSet::new();
    for z in arr(kit, "zones") {
        let id = s(z, "id");
        if !zones.insert(id.to_string()) {
            p.push(format!("duplicate zone id {id}"));
        }
        let row = s(z, "row");
        if !["surface", "below", "core"].contains(&row) {
            p.push(format!("zone {id}: row must be surface, below or core"));
        }
        if row != "core" {
            let (x1, x2) = (f(z, "x1").unwrap_or(-1.0), f(z, "x2").unwrap_or(-1.0));
            if !(0.0 <= x1 && x1 < x2 && x2 <= w) {
                p.push(format!("zone {id}: x1 and x2 must lie within the canvas"));
            }
        }
        if words(z, "keywords").is_empty() {
            p.push(format!("zone {id}: needs keywords for mapping"));
        }
    }
    let paths: HashSet<&str> = arr(kit, "paths").iter().map(|x| s(x, "id")).collect();
    for x in arr(kit, "paths") {
        if arr(x, "points").len() < 2 {
            p.push(format!("path {}: needs at least two points", s(x, "id")));
        }
    }
    for st in arr(kit, "stations") {
        let id = s(st, "id");
        if !zones.contains(s(st, "zone")) {
            p.push(format!("station {id}: unknown zone {}", s(st, "zone")));
        }
        let path = s(st, "path");
        if !paths.contains(path) && path != "aircraft" {
            p.push(format!("station {id}: unknown path {path}"));
        }
        match pt(st, "at") {
            Some((x, y)) if (0.0..=w).contains(&x) && (0.0..=h).contains(&y) => {}
            _ => p.push(format!(
                "station {id}: \"at\" must be a point on the canvas"
            )),
        }
    }
    for b in arr(kit, "backdrops") {
        let pic = s(b, "picture");
        if !drawable(pic) {
            p.push(format!(
                "backdrop {pic}: no picture with this name is installed"
            ));
        }
        if s(b, "title").is_empty() {
            p.push(format!("backdrop {pic}: needs a title"));
        }
    }
    for (i, it) in arr(kit, "items").iter().enumerate() {
        let name = s(it, "p");
        if !drawable(name) {
            p.push(format!("item {i}: unknown picture \"{name}\""));
            continue;
        }
        let id = s(it, "id");
        if !id.is_empty() {
            if !zones.contains(s(it, "zone")) {
                p.push(format!("item {id}: unknown zone {}", s(it, "zone")));
            }
            if words(it, "keywords").is_empty() {
                p.push(format!("item {id}: bindable objects need keywords"));
            }
        }
    }
    p
}

/// Domains a model or a picture can be mostly about, with their words
/// (ArchiSense's `focus`).
const DOMAINS: &[(&str, &[&str])] = &[
    (
        "maritime",
        &[
            "maritime",
            "sea",
            "naval",
            "navy",
            "royal navy",
            "ship",
            "ships",
            "submarine",
            "submarines",
            "frigate",
            "destroyer",
            "carrier",
            "sonar",
            "sonobuoy",
            "sonobuoys",
            "anti-submarine",
            "asw",
            "ocean",
            "atlantic",
            "littoral",
            "fleet",
            "torpedo",
            "harbour",
            "vessel",
            "vessels",
            "underwater",
            "seabed",
            "undersea",
            "mine countermeasures",
            "task group",
            "towed array",
            "amphibious",
            "marines",
            "commando",
            "boat",
            "boats",
        ],
    ),
    (
        "land",
        &[
            "army",
            "land",
            "armour",
            "armoured",
            "tank",
            "tanks",
            "artillery",
            "infantry",
            "brigade",
            "battlegroup",
            "division",
            "manoeuvre",
            "ground forces",
            "dismounted",
            "mechanised",
            "engineers",
            "bridging",
            "forward operating base",
        ],
    ),
    (
        "air",
        &[
            "air",
            "aircraft",
            "fighter",
            "sortie",
            "squadron",
            "helicopter",
            "raf",
            "air force",
            "airbase",
            "air base",
            "tanker",
            "airspace",
            "flight",
            "aviation",
            "airborne",
            "uav",
            "drone",
            "combat air",
            "air defence",
            "runway",
            "airfield",
        ],
    ),
    (
        "space",
        &[
            "space",
            "satellite",
            "satellites",
            "orbit",
            "orbital",
            "ground station",
            "constellation",
            "space domain awareness",
            "launch vehicle",
            "space command",
        ],
    ),
    (
        "cyber",
        &[
            "cyber",
            "network",
            "networks",
            "cloud",
            "data centre",
            "information",
            "electromagnetic",
            "electronic warfare",
            "spectrum",
            "software",
            "digital",
        ],
    ),
    (
        "civil",
        &[
            "humanitarian",
            "civilian",
            "civilians",
            "evacuation",
            "evacuees",
            "refugee",
            "refugees",
            "aid",
            "ngo",
            "disaster",
            "relief",
            "population",
            "embassy",
            "police",
            "local authority",
            "patient",
            "patients",
            "hospital",
            "hospitals",
            "ambulance",
            "ambulances",
            "health",
            "clinical",
            "clinician",
            "clinicians",
            "paramedic",
            "care",
            "nhs",
            "gp",
            "emergency department",
            "shipment",
            "shipments",
            "parcel",
            "parcels",
            "freight",
            "logistics",
            "warehouse",
            "delivery",
            "deliver",
            "customs",
            "courier",
            "shipper",
            "shippers",
            "hub",
            "hubs",
            "cargo",
            "consignee",
            "e-commerce",
        ],
    ),
];

fn domain_hits(text: &str, words: &[&str]) -> f64 {
    words.iter().map(|w| hits(text, w) as f64).sum()
}

/// Share of the domain words by domain; names count twice.
fn model_profile(names: &str, docs: &str) -> HashMap<&'static str, f64> {
    let raw: Vec<(&str, f64)> = DOMAINS
        .iter()
        .map(|(d, w)| (*d, 2.0 * domain_hits(names, w) + domain_hits(docs, w)))
        .collect();
    let tot: f64 = raw.iter().map(|r| r.1).sum();
    if tot == 0.0 {
        return HashMap::new();
    }
    raw.into_iter().map(|(d, v)| (d, v / tot)).collect()
}

/// Share of a kit's picture each domain gets: its `focus`, else its
/// surface zones by width, else its words.
fn kit_profile(kit: &Value) -> HashMap<String, f64> {
    let norm = |m: HashMap<String, f64>| {
        let tot: f64 = m.values().sum();
        if tot == 0.0 {
            HashMap::new()
        } else {
            m.into_iter().map(|(d, v)| (d, v / tot)).collect()
        }
    };
    if let Some(Value::Object(f)) = kit.get("focus") {
        return norm(
            f.iter()
                .filter_map(|(d, v)| Some((d.clone(), v.as_f64()?)))
                .collect(),
        );
    }
    let w = kit.get("canvas").and_then(|c| f(c, "width")).unwrap_or(W);
    let mut out: HashMap<String, f64> = HashMap::new();
    for z in arr(kit, "zones")
        .iter()
        .filter(|z| s(z, "row") == "surface")
    {
        let text = format!("{} {}", s(z, "label"), words(z, "keywords").join(" "));
        let best = DOMAINS
            .iter()
            .map(|(d, ws)| (*d, domain_hits(&text, ws)))
            .fold(("", 0.0), |a, b| if b.1 > a.1 { b } else { a });
        if best.1 > 0.0 {
            *out.entry(best.0.to_string()).or_default() +=
                (f(z, "x2").unwrap_or(0.0) - f(z, "x1").unwrap_or(0.0)) / w;
        }
    }
    if out.values().sum::<f64>() == 0.0 {
        let mut text = format!("{} {}", s(kit, "title"), s(kit, "description"));
        for z in arr(kit, "zones") {
            text.push_str(&format!(
                " {} {}",
                s(z, "label"),
                words(z, "keywords").join(" ")
            ));
        }
        out = DOMAINS
            .iter()
            .map(|(d, ws)| (d.to_string(), domain_hits(&text, ws)))
            .filter(|(_, v)| *v > 0.0)
            .collect();
    }
    norm(out)
}

/// How well a picture's balance matches the view's: 1 a perfect match.
fn fit(view: &HashMap<&'static str, f64>, kit: &HashMap<String, f64>) -> f64 {
    if view.is_empty() || kit.is_empty() {
        return 0.5;
    }
    let mut keys: HashSet<&str> = view.keys().copied().collect();
    keys.extend(kit.keys().map(String::as_str));
    keys.iter()
        .map(|d| {
            view.get(d)
                .copied()
                .unwrap_or(0.0)
                .min(kit.get(*d).copied().unwrap_or(0.0))
        })
        .sum()
}
