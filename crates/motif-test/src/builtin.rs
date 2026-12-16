//! The rules every model gets, whatever its domain: legality against the
//! language, consistency, the guided design's completeness, the technology
//! catalogue and sizing.

use crate::{name_of, Finding, Layer, Run, Severity};
use motif_meta::{ConceptKind, TypeRef};
use motif_model::security::Actor;
use motif_model::{Concept, Model, ObjectId};
use std::collections::{BTreeMap, BTreeSet, HashMap};

fn is_element(model: &Model, c: &Concept) -> bool {
    c.endpoints.is_none()
        && model
            .registry()
            .concept(&c.ty)
            .is_ok_and(|t| t.kind == ConceptKind::Element)
}

/// Junctions and groupings are structure, not things: they need no name.
fn is_structure(c: &Concept) -> bool {
    matches!(c.ty.local_name(), "Junction" | "Grouping")
}

fn finding(rule: &str, layer: Layer, severity: Severity, title: String) -> Finding {
    Finding {
        rule: rule.into(),
        layer,
        severity,
        title,
        why: String::new(),
        element: None,
        view: None,
        fix: String::new(),
    }
}

pub(crate) fn legal(run: &mut Run) {
    run.rule(
        "legal.relationship",
        Layer::Legal,
        "language",
        "Every relationship is allowed between its ends",
        |m, a| {
            let mut out = vec![];
            for c in m.visible(a) {
                let Some(e) = &c.endpoints else { continue };
                let (Ok(s), Ok(t)) = (m.get(a, &e.source), m.get(a, &e.target)) else {
                    let mut f = finding(
                        "legal.relationship",
                        Layer::Legal,
                        Severity::Error,
                        format!(
                            "A {} has an end that is not in the model",
                            c.ty.local_name()
                        ),
                    );
                    f.element = Some(c.id.clone());
                    out.push(f);
                    continue;
                };
                if let Err(err) = m.registry().check_relationship(&c.ty, &s.ty, &t.ty) {
                    let mut f = finding(
                        "legal.relationship",
                        Layer::Legal,
                        Severity::Error,
                        format!(
                            "{} → {}: a {} is not allowed here",
                            name_of(m, a, &s.id),
                            name_of(m, a, &t.id),
                            c.ty.local_name()
                        ),
                    );
                    f.why = err.to_string();
                    f.element = Some(c.id.clone());
                    out.push(f);
                }
            }
            out
        },
    );
    run.rule(
        "legal.viewpoint",
        Layer::Legal,
        "language",
        "Each view shows only what its viewpoint allows",
        |m, a| {
            let mut out = vec![];
            for v in m.visible_views(a) {
                let Some(vp_id) = &v.viewpoint else { continue };
                let Some(vp) = m.registry().view_viewpoint(v.ty.package(), vp_id) else {
                    continue;
                };
                let mut seen = BTreeSet::new();
                let shown = v
                    .objects()
                    .into_iter()
                    .filter_map(|o| o.concept.clone())
                    .chain(v.connections().into_iter().filter_map(|l| l.relationship.clone()));
                for id in shown {
                    if !seen.insert(id.clone()) {
                        continue;
                    }
                    let Ok(c) = m.get(a, &id) else { continue };
                    if m.registry().viewpoint_allows(vp, &c.ty) {
                        continue;
                    }
                    let mut f = finding(
                        "legal.viewpoint",
                        Layer::Legal,
                        Severity::Error,
                        format!(
                            "{}: {} ({}) is not part of the {} viewpoint",
                            v.name,
                            name_of(m, a, &id),
                            c.ty.local_name(),
                            vp.name
                        ),
                    );
                    f.why = "A viewpoint says which concerns a view answers; things outside it belong on another view.".into();
                    f.fix = "Move it to a view whose viewpoint takes it, or change this view's viewpoint.".into();
                    f.element = Some(id.clone());
                    f.view = Some(v.id.clone());
                    out.push(f);
                }
            }
            out
        },
    );
}

/// Cardinality (one to many, many to many...) on relationships: each end
/// reads, fits its type, and the model keeps to it.
pub(crate) fn cardinality(run: &mut Run) {
    use motif_model::cardinality;
    run.rule(
        "legal.cardinality",
        Layer::Legal,
        "language",
        "Each relationship's cardinality reads and fits its type",
        |m, a| {
            let mut out = vec![];
            for c in m.visible(a) {
                let Some(e) = &c.endpoints else { continue };
                for problem in cardinality::check(c) {
                    let mut f = finding(
                        "legal.cardinality",
                        Layer::Legal,
                        Severity::Error,
                        format!(
                            "{} → {}: {}",
                            name_of(m, a, &e.source),
                            name_of(m, a, &e.target),
                            problem
                        ),
                    );
                    f.why =
                        "Cardinality says how many things go at each end of a relationship.".into();
                    f.element = Some(c.id.clone());
                    out.push(f);
                }
            }
            out
        },
    );
    run.rule(
        "consistency.cardinality",
        Layer::Consistency,
        "core",
        "The model has no more relationships than their cardinality allows",
        |m, a| {
            // Relationships of one type arriving at, and leaving, each element.
            let mut into: HashMap<(&ObjectId, &str), BTreeSet<&ObjectId>> = HashMap::new();
            let mut from: HashMap<(&ObjectId, &str), BTreeSet<&ObjectId>> = HashMap::new();
            let rels: Vec<&Concept> = m.visible(a).filter(|c| c.endpoints.is_some()).collect();
            for c in &rels {
                let e = c.endpoints.as_ref().expect("relationship");
                let ty = c.ty.local_name();
                into.entry((&e.target, ty)).or_default().insert(&e.source);
                from.entry((&e.source, ty)).or_default().insert(&e.target);
            }
            let mut out = vec![];
            let mut seen = BTreeSet::new();
            for c in rels {
                let e = c.endpoints.as_ref().expect("relationship");
                let ty = c.ty.local_name();
                let ends = cardinality::of(c);
                let checks = [
                    (ends.source, &e.target, into.get(&(&e.target, ty)), "comes from"),
                    (ends.target, &e.source, from.get(&(&e.source, ty)), "goes to"),
                ];
                for (end, at, others, verb) in checks {
                    let (Some(end), Some(others)) = (end, others) else { continue };
                    let Some(max) = end.max else { continue };
                    if others.len() as u32 <= max || !seen.insert((at.clone(), ty, verb)) {
                        continue;
                    }
                    let mut f = finding(
                        "consistency.cardinality",
                        Layer::Consistency,
                        Severity::Warning,
                        format!(
                            "{}: a {} {} {} things, but its cardinality allows {}",
                            name_of(m, a, at),
                            ty.trim_end_matches("Relationship").to_lowercase(),
                            verb,
                            others.len(),
                            end.words()
                        ),
                    );
                    f.why = "A relationship's cardinality says how many things may sit at each end.".into();
                    f.fix = "Remove the extra relationships, or loosen the cardinality (for example to 0..*).".into();
                    f.element = Some(at.clone());
                    out.push(f);
                }
            }
            out
        },
    );
}

pub(crate) fn consistency(run: &mut Run) {
    run.rule(
        "consistency.nesting",
        Layer::Consistency,
        "core",
        "Nesting on a view rests on a relationship",
        |m, a| {
            let mut out = vec![];
            for v in m.visible_views(a) {
                for (n, t) in motif_edit::nesting::unrelated(m, a, v) {
                    let rel = t.local_name().trim_end_matches("Relationship").to_lowercase();
                    let mut f = finding(
                        "consistency.nesting",
                        Layer::Consistency,
                        Severity::Warning,
                        format!(
                            "{}: {} is drawn inside {} but nothing in the model relates them",
                            v.name,
                            name_of(m, a, &n.child),
                            name_of(m, a, &n.parent)
                        ),
                    );
                    f.why = "Nesting must mean a real relationship, or other views and exports lose it.".into();
                    let article = if rel.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
                    f.fix = format!(
                        "Add {article} {rel} from {} to {}",
                        name_of(m, a, &n.parent),
                        name_of(m, a, &n.child)
                    );
                    f.element = Some(n.child.clone());
                    f.view = Some(v.id.clone());
                    out.push(f);
                }
            }
            out
        },
    );
    run.rule(
        "consistency.duplicate",
        Layer::Consistency,
        "core",
        "No two elements of one type share a name",
        |m, a| {
            let mut by: BTreeMap<(TypeRef, String), Vec<&Concept>> = BTreeMap::new();
            for c in m.visible(a).filter(|c| is_element(m, c) && !is_structure(c)) {
                let name = c.name.trim().to_lowercase();
                if !name.is_empty() {
                    by.entry((c.ty.clone(), name)).or_default().push(c);
                }
            }
            by.into_values()
                .filter(|cs| cs.len() > 1)
                .map(|cs| {
                    let mut f = finding(
                        "consistency.duplicate",
                        Layer::Consistency,
                        Severity::Warning,
                        format!(
                            "{} {}s are called \"{}\"",
                            cs.len(),
                            cs[0].ty.local_name(),
                            cs[0].name.trim()
                        ),
                    );
                    f.why = "Two of the same name are either one thing entered twice, or two things that need names that tell them apart.".into();
                    f.fix = "Merge them if they are one thing; otherwise rename one.".into();
                    f.element = Some(cs[1].id.clone());
                    f
                })
                .collect()
        },
    );
    run.rule(
        "consistency.unnamed",
        Layer::Consistency,
        "core",
        "Every element has a name",
        |m, a| {
            m.visible(a)
                .filter(|c| is_element(m, c) && !is_structure(c) && c.name.trim().is_empty())
                .map(|c| {
                    let mut f = finding(
                        "consistency.unnamed",
                        Layer::Consistency,
                        Severity::Warning,
                        format!("A {} has no name", c.ty.local_name()),
                    );
                    f.element = Some(c.id.clone());
                    f.fix = "Name it.".into();
                    f
                })
                .collect()
        },
    );
    run.rule(
        "consistency.orphan",
        Layer::Consistency,
        "core",
        "Every element is on a view or related to something",
        |m, a| {
            let mut shown: BTreeSet<ObjectId> = BTreeSet::new();
            for v in m.visible_views(a) {
                shown.extend(v.objects().into_iter().filter_map(|o| o.concept.clone()));
            }
            let mut related: BTreeSet<ObjectId> = BTreeSet::new();
            for c in m.visible(a) {
                if let Some(e) = &c.endpoints {
                    related.insert(e.source.clone());
                    related.insert(e.target.clone());
                }
            }
            m.visible(a)
                .filter(|c| is_element(m, c) && !shown.contains(&c.id) && !related.contains(&c.id))
                .map(|c| {
                    let mut f = finding(
                        "consistency.orphan",
                        Layer::Consistency,
                        Severity::Note,
                        format!(
                            "{} is on no view and related to nothing",
                            name_of(m, a, &c.id)
                        ),
                    );
                    f.why = "Nobody will see it, and no test can say what it is for.".into();
                    f.fix = "Relate it to what it serves or belongs to, or delete it.".into();
                    f.element = Some(c.id.clone());
                    f
                })
                .collect()
        },
    );
    run.rule(
        "consistency.whole-part-loop",
        Layer::Consistency,
        "core",
        "Whole-part relationships form no loop",
        whole_part_loops,
    );
    run.rule(
        "consistency.empty-view",
        Layer::Consistency,
        "core",
        "Every view shows something",
        |m, a| {
            m.visible_views(a)
                .filter(|v| v.objects().iter().all(|o| o.concept.is_none()))
                .map(|v| {
                    let mut f = finding(
                        "consistency.empty-view",
                        Layer::Consistency,
                        Severity::Note,
                        format!("{} shows no elements", v.name),
                    );
                    f.view = Some(v.id.clone());
                    f
                })
                .collect()
        },
    );
}

/// Loops in composition and aggregation: a thing that is part of itself.
fn whole_part_loops(m: &Model, a: &Actor) -> Vec<Finding> {
    let mut parts: HashMap<ObjectId, Vec<ObjectId>> = HashMap::new();
    for c in m.visible(a) {
        let Some(e) = &c.endpoints else { continue };
        if matches!(
            c.ty.local_name(),
            "CompositionRelationship" | "AggregationRelationship" | "Composition" | "Aggregation"
        ) {
            parts
                .entry(e.source.clone())
                .or_default()
                .push(e.target.clone());
        }
    }
    // Depth-first search with colours; report each loop once, at the
    // element where it closes.
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        Open,
        Done,
    }
    fn visit(
        n: &ObjectId,
        parts: &HashMap<ObjectId, Vec<ObjectId>>,
        mark: &mut HashMap<ObjectId, Mark>,
        path: &mut Vec<ObjectId>,
        loops: &mut Vec<Vec<ObjectId>>,
    ) {
        mark.insert(n.clone(), Mark::Open);
        path.push(n.clone());
        for p in parts.get(n).into_iter().flatten() {
            match mark.get(p) {
                Some(Mark::Open) => {
                    let start = path.iter().position(|x| x == p).unwrap_or(0);
                    loops.push(path[start..].to_vec());
                }
                Some(Mark::Done) => {}
                None => visit(p, parts, mark, path, loops),
            }
        }
        path.pop();
        mark.insert(n.clone(), Mark::Done);
    }
    let mut mark = HashMap::new();
    let mut loops = vec![];
    let mut roots: Vec<&ObjectId> = parts.keys().collect();
    roots.sort();
    for r in roots {
        if !mark.contains_key(r) {
            visit(r, &parts, &mut mark, &mut vec![], &mut loops);
        }
    }
    loops
        .into_iter()
        .map(|l| {
            let names: Vec<String> = l.iter().map(|id| name_of(m, a, id)).collect();
            let mut f = finding(
                "consistency.whole-part-loop",
                Layer::Consistency,
                Severity::Error,
                format!("{} → {} is part of itself", names.join(" → "), names[0]),
            );
            f.why = "A whole cannot be part of its own part.".into();
            f.fix = "Remove or reverse one of the composition or aggregation relationships.".into();
            f.element = l.first().cloned();
            f
        })
        .collect()
}

pub(crate) fn domain(run: &mut Run) {
    run.rule(
        "domain.technology-catalogue",
        Layer::Domain,
        "infra",
        "Technology values are catalogue entries",
        |m, a| {
            let catalogue = motif_infra::catalogue::Catalogue::builtin();
            motif_infra::catalogue::check(m, a, &catalogue)
                .into_iter()
                .map(|c| {
                    let mut f = finding(
                        "domain.technology-catalogue",
                        Layer::Domain,
                        if c.means.is_some() {
                            Severity::Warning
                        } else {
                            Severity::Error
                        },
                        c.message(),
                    );
                    f.element = Some(c.id.clone());
                    f.fix = match &c.means {
                        Some(k) => format!("Store the key `{k}`."),
                        None if !c.suggestions.is_empty() => {
                            format!("Did you mean {}?", c.suggestions.join(" or "))
                        }
                        None => "Add it to the technology catalogue, or pick an entry.".into(),
                    };
                    f
                })
                .collect()
        },
    );
}

pub(crate) fn completeness(run: &mut Run) {
    let Some(design) = motif_guide::design::Design::read(run.model) else {
        return;
    };
    for scope in design.scopes() {
        let Some(pack) = motif_guide::pack::scope_pack(&scope) else {
            continue;
        };
        let id = format!("completeness.{scope}");
        let title = format!("{} owes every section and item", pack.name);
        let rule_id = id.clone();
        let design = design.clone();
        run.rule(
            &id,
            Layer::Completeness,
            &scope.clone(),
            &title,
            move |m, a| {
                use motif_guide::checks::CardKind;
                motif_guide::checks::checks(m, a, &pack, &design, false)
                    .into_iter()
                    .map(|card| {
                        let severity = match card.kind {
                            CardKind::Gap | CardKind::Owner | CardKind::Depends => Severity::Gap,
                            CardKind::Check | CardKind::Guard => Severity::Warning,
                            CardKind::Writing => Severity::Note,
                        };
                        let mut f = finding(&rule_id, Layer::Completeness, severity, card.title);
                        f.why = card.body;
                        if let Some(a) = card.actions.first() {
                            f.fix = a.label.clone();
                        }
                        f
                    })
                    .collect()
            },
        );
    }
}

/// Every control catalogue the design frame names: one rule per control,
/// failing when nothing in the design implements it.
pub(crate) fn controls(run: &mut Run) {
    use motif_domain::controls::{coverage, Status};
    run.rule(
        "comply.control-implemented",
        Layer::Domain,
        "comply",
        "Every control is implemented or waived",
        |m, a| {
            m.visible(a)
                .filter(|c| {
                    c.endpoints.is_none() && motif_domain::controls::is_kind(c, "comply:Control")
                })
                .filter(|c| {
                    let (by, waived) = motif_domain::controls::implementers(m, a, &c.id);
                    by.is_empty() && waived.is_none()
                })
                .map(|c| {
                    let mut f = finding(
                        "comply.control-implemented",
                        Layer::Domain,
                        Severity::Gap,
                        format!(
                            "Nothing implements the control \"{}\"",
                            name_of(m, a, &c.id)
                        ),
                    );
                    f.why = "A control is only met when something in the design does it.".into();
                    f.fix = "Relate what implements it, or record a risk acceptance.".into();
                    f.element = Some(c.id.clone());
                    f
                })
                .collect()
        },
    );
    let frame = motif_domain::frame::Frame::read(run.model);
    for cat in frame.catalogues() {
        let found = coverage(run.model, run.actor, cat);
        for cov in found {
            let spec = cov.control;
            let id = format!("controls.{}.{}", cat.id, spec.id);
            let summary = format!("{} {}: {}", cat.name, spec.id, spec.name);
            let rule = id.clone();
            run.rule(&id, Layer::Completeness, &cat.id, &summary, move |m, a| {
                let names = |ids: &[ObjectId]| -> String {
                    let mut n: Vec<String> = ids.iter().map(|i| name_of(m, a, i)).collect();
                    n.sort();
                    n.dedup();
                    if n.len() > 4 {
                        let more = n.len() - 3;
                        n.truncate(3);
                        n.push(format!("{more} more"));
                    }
                    n.join(", ")
                };
                let control = format!("{} {} ({})", spec.id, spec.name, cat.name);
                let (severity, title, fix, element) = match &cov.status {
                    Status::Implemented(_) => return vec![],
                    Status::Waived(w) => (
                        Severity::Note,
                        format!("{control} is waived by \"{}\"", name_of(m, a, w)),
                        "Look at it again before the acceptance ends.".to_string(),
                        Some(w.clone()),
                    ),
                    Status::Unimplemented(c) => (
                        Severity::Gap,
                        format!("{control} is mapped, but nothing implements it"),
                        "Relate what implements it, or record a risk acceptance.".to_string(),
                        Some(c.clone()),
                    ),
                    Status::Candidates(c) => (
                        Severity::Gap,
                        format!("{control} is not mapped; {} could implement it", names(c)),
                        "Map the catalogue (Design > Controls) to join them to it.".to_string(),
                        c.first().cloned(),
                    ),
                    Status::Uncovered => (
                        Severity::Gap,
                        format!("{control}: nothing in the design covers it"),
                        if spec.covered_by.is_empty() {
                            "A model cannot show this control: record how it is met, or accept the risk.".to_string()
                        } else {
                            let kinds: Vec<String> = spec
                                .covered_by
                                .iter()
                                .take(4)
                                .filter_map(|k| {
                                    let (d, k) = k.split_once(':')?;
                                    Some(motif_domain::domain(d)?.kind(k)?.name.to_lowercase())
                                })
                                .collect();
                            format!("Add a {} that implements it, or accept the risk.", kinds.join(", "))
                        },
                        None,
                    ),
                };
                let mut f = finding(&rule, Layer::Completeness, severity, title);
                f.why = spec.meaning.clone();
                f.fix = fix;
                f.element = element;
                vec![f]
            });
        }
    }
}

pub(crate) fn fit(run: &mut Run) {
    run.rule(
        "fit.cluster-sizing",
        Layer::Fit,
        "infra",
        "Clusters hold the demand placed on them",
        |m, a| {
            use motif_infra::sizing::Severity as S;
            let mut out = vec![];
            for c in motif_infra::sizing::check(m, a) {
                for l in &c.lines {
                    let severity = match l.severity {
                        S::Ok => continue,
                        S::Assumed => Severity::Note,
                        S::Warning => Severity::Warning,
                        S::Over => Severity::Error,
                    };
                    let mut f = finding(
                        "fit.cluster-sizing",
                        Layer::Fit,
                        severity,
                        format!("{}: {}", c.name, l.message),
                    );
                    f.element = Some(c.id.clone());
                    out.push(f);
                }
            }
            out
        },
    );
}
