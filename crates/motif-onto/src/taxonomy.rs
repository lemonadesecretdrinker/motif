//! Taxonomies: the model's kind-of and part-of relationships read as trees.
//!
//! A child sits under the parent it specialises (kind of) or the whole that
//! composes or aggregates it (part of). Kind of comes first when a child has
//! both. The checks find what makes a taxonomy unsound: cycles, a part
//! composed by two wholes, names used twice, terms with no definition, and
//! (as a note) a kind with several parents.

use crate::{normal, Family, Finding, Lexicon, Severity};
use motif_model::security::Actor;
use motif_model::{Concept, Model, ObjectId};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Which relationships make the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hierarchy {
    KindOf,
    PartOf,
    Both,
}

impl Hierarchy {
    fn takes(self, f: Family) -> bool {
        match self {
            Hierarchy::KindOf => f == Family::KindOf,
            Hierarchy::PartOf => f.is_part(),
            Hierarchy::Both => f == Family::KindOf || f.is_part(),
        }
    }
}

/// One element in the tree.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeNode {
    pub id: ObjectId,
    pub name: String,
    /// Its kind: framework concept or type (`Capability Group`).
    pub kind: String,
    /// How it hangs off its parent; none at a root.
    pub via: Option<Family>,
    pub defined: bool,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(TreeNode::count).sum::<usize>()
    }

    pub fn depth(&self) -> usize {
        1 + self.children.iter().map(TreeNode::depth).max().unwrap_or(0)
    }
}

/// A taxonomy and what its checks found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Taxonomy {
    pub roots: Vec<TreeNode>,
    pub findings: Vec<Finding>,
    /// The relationships drawn as tree edges: (child, parent, family, relationship).
    pub edges: Vec<(ObjectId, ObjectId, Family, ObjectId)>,
}

impl Taxonomy {
    pub fn len(&self) -> usize {
        self.roots.iter().map(TreeNode::count).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// An indented outline, one element per line.
    pub fn outline(&self) -> String {
        fn walk(n: &TreeNode, depth: usize, out: &mut String) {
            let via = match n.via {
                Some(Family::KindOf) | None => "",
                Some(Family::Composition) => " (part)",
                Some(Family::Aggregation) => " (in group)",
                Some(_) => "",
            };
            let undefined = if n.defined { "" } else { "  [no definition]" };
            out.push_str(&format!(
                "{}{} \u{2014} {}{via}{undefined}\n",
                "  ".repeat(depth),
                n.name,
                n.kind
            ));
            for c in &n.children {
                walk(c, depth + 1, out);
            }
        }
        let mut out = String::new();
        for r in &self.roots {
            walk(r, 0, &mut out);
        }
        out
    }
}

/// Build a taxonomy of the elements `select` picks, over `hierarchy`.
pub fn build(
    model: &Model,
    actor: &Actor,
    lexicon: &Lexicon,
    hierarchy: Hierarchy,
    select: impl Fn(&Concept) -> bool,
) -> Taxonomy {
    let elements: Vec<&Concept> = model
        .visible(actor)
        .filter(|c| c.endpoints.is_none() && select(c))
        .collect();
    let index: HashMap<&ObjectId, &Concept> = elements.iter().map(|c| (&c.id, *c)).collect();
    // child → [(parent, family, relationship)], in model order.
    let mut parents: BTreeMap<ObjectId, Vec<(ObjectId, Family, ObjectId)>> = BTreeMap::new();
    let mut tax = Taxonomy::default();
    for r in model.visible(actor) {
        let Some(e) = &r.endpoints else { continue };
        let f = Family::of(&r.ty);
        if !hierarchy.takes(f) || !index.contains_key(&e.source) || !index.contains_key(&e.target) {
            continue;
        }
        // Kind of runs child → parent; part of runs whole → part.
        let (child, parent) = if f == Family::KindOf {
            (e.source.clone(), e.target.clone())
        } else {
            (e.target.clone(), e.source.clone())
        };
        parents
            .entry(child)
            .or_default()
            .push((parent, f, r.id.clone()));
    }
    let name = |id: &ObjectId| index.get(id).map(|c| c.name.clone()).unwrap_or_default();
    // Checks on the edges.
    for (child, ps) in &parents {
        let wholes: Vec<&ObjectId> = ps
            .iter()
            .filter(|p| p.1 == Family::Composition)
            .map(|p| &p.0)
            .collect();
        if wholes.len() > 1 {
            tax.findings.push(Finding {
                severity: Severity::Error,
                message: format!(
                    "{} is part of {} wholes ({}); a part made by composition has one whole",
                    name(child),
                    wholes.len(),
                    wholes
                        .iter()
                        .map(|w| name(w))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                elements: std::iter::once(child.clone())
                    .chain(wholes.iter().map(|w| (*w).clone()))
                    .collect(),
            });
        }
        let kinds: Vec<&ObjectId> = ps
            .iter()
            .filter(|p| p.1 == Family::KindOf)
            .map(|p| &p.0)
            .collect();
        if kinds.len() > 1 {
            tax.findings.push(Finding {
                severity: Severity::Info,
                message: format!(
                    "{} is a kind of {} things ({}); it is shown under the first",
                    name(child),
                    kinds.len(),
                    kinds.iter().map(|w| name(w)).collect::<Vec<_>>().join(", ")
                ),
                elements: vec![child.clone()],
            });
        }
    }
    // The tree: each child under its first kind-of parent, else its first whole.
    let primary: HashMap<ObjectId, (ObjectId, Family, ObjectId)> = parents
        .iter()
        .map(|(c, ps)| {
            let p = ps
                .iter()
                .find(|p| p.1 == Family::KindOf)
                .unwrap_or(&ps[0])
                .clone();
            (c.clone(), p)
        })
        .collect();
    let mut children: HashMap<ObjectId, Vec<(ObjectId, Family)>> = HashMap::new();
    for c in &elements {
        if let Some((p, f, rid)) = primary.get(&c.id) {
            children
                .entry(p.clone())
                .or_default()
                .push((c.id.clone(), *f));
            tax.edges.push((c.id.clone(), p.clone(), *f, rid.clone()));
        }
    }
    let placed = |c: &Concept| crate::kind_label(&lexicon.place(model, c), c);
    fn grow(
        id: &ObjectId,
        via: Option<Family>,
        index: &HashMap<&ObjectId, &Concept>,
        children: &HashMap<ObjectId, Vec<(ObjectId, Family)>>,
        seen: &mut HashSet<ObjectId>,
        kind: &dyn Fn(&Concept) -> String,
    ) -> Option<TreeNode> {
        if !seen.insert(id.clone()) {
            return None;
        }
        let c = index.get(id)?;
        let mut node = TreeNode {
            id: id.clone(),
            name: c.name.clone(),
            kind: kind(c),
            via,
            defined: !c.documentation.trim().is_empty(),
            children: vec![],
        };
        for (k, f) in children.get(id).into_iter().flatten() {
            if let Some(n) = grow(k, Some(*f), index, children, seen, kind) {
                node.children.push(n);
            }
        }
        Some(node)
    }
    let mut seen = HashSet::new();
    for c in &elements {
        if !primary.contains_key(&c.id) {
            if let Some(n) = grow(&c.id, None, &index, &children, &mut seen, &placed) {
                tax.roots.push(n);
            }
        }
    }
    // Anything not reached hangs in a cycle.
    let mut cycle = vec![];
    for c in &elements {
        if !seen.contains(&c.id) {
            cycle.push(c.id.clone());
        }
    }
    if !cycle.is_empty() {
        tax.findings.push(Finding {
            severity: Severity::Error,
            message: format!(
                "{} form a loop: something is a kind or part of itself",
                cycle.iter().map(&name).collect::<Vec<_>>().join(", ")
            ),
            elements: cycle.clone(),
        });
        for id in &cycle {
            if let Some(n) = grow(id, None, &index, &children, &mut seen, &placed) {
                tax.roots.push(n);
            }
        }
    }
    // Names used twice, and terms with no definition.
    let mut by_name: BTreeMap<String, Vec<ObjectId>> = BTreeMap::new();
    for c in &elements {
        by_name
            .entry(normal(&c.name))
            .or_default()
            .push(c.id.clone());
    }
    for ids in by_name.values().filter(|v| v.len() > 1) {
        tax.findings.push(Finding {
            severity: Severity::Warning,
            message: format!(
                "\u{201c}{}\u{201d} is in the taxonomy {} times; merge them or name them apart",
                name(&ids[0]),
                ids.len()
            ),
            elements: ids.clone(),
        });
    }
    let undefined: Vec<ObjectId> = elements
        .iter()
        .filter(|c| c.documentation.trim().is_empty())
        .map(|c| c.id.clone())
        .collect();
    if !undefined.is_empty() {
        tax.findings.push(Finding {
            severity: Severity::Warning,
            message: format!(
                "{} of {} have no definition: {}",
                undefined.len(),
                elements.len(),
                undefined
                    .iter()
                    .take(8)
                    .map(&name)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            elements: undefined,
        });
    }
    tax
}

/// Pick elements by framework concept ids (`Capability`, `CapabilityGroup`)
/// through `framework`, for a framework viewpoint's taxonomy.
pub fn by_concepts<'a>(
    model: &'a Model,
    framework: &'a motif_framework::Framework,
    concepts: &'a [String],
) -> impl Fn(&Concept) -> bool + 'a {
    move |c| {
        framework
            .concept_of(model.meta(), c)
            .is_some_and(|fc| concepts.contains(&fc.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_model::sample;

    #[test]
    fn capability_taxonomy_nests_kinds_and_parts() {
        let (m, a) = sample();
        let naf = motif_framework::naf();
        let concepts = naf.viewpoint("C1").unwrap().concepts.clone();
        let t = build(
            &m,
            &a,
            &Lexicon::default(),
            Hierarchy::Both,
            by_concepts(&m, &naf, &concepts),
        );
        let out = t.outline();
        assert!(out.contains("Maritime security"), "{out}");
        assert!(out.contains("  Search and rescue"), "{out}");
        assert!(
            t.roots
                .iter()
                .any(|r| r.name == "Maritime security" && r.count() >= 8),
            "{out}"
        );
        assert!(out.contains("      Airborne search"), "{out}");
        assert!(t
            .findings
            .iter()
            .any(|f| f.message.contains("no definition")));
    }

    #[test]
    fn loops_and_two_wholes_are_errors() {
        let (mut m, a) = sample();
        let id = |n: &str| m.visible(&a).find(|c| c.name == n).unwrap().id.clone();
        let (sar, ms, surv) = (
            id("Search and rescue"),
            id("Maritime security"),
            id("Surveillance"),
        );
        m.apply(
            &a,
            vec![
                motif_model::Command::Create(Box::new(Concept::relationship(
                    motif_archimate::t("CompositionRelationship"),
                    sar.clone(),
                    ms.clone(),
                ))),
                motif_model::Command::Create(Box::new(Concept::relationship(
                    motif_archimate::t("CompositionRelationship"),
                    surv,
                    sar,
                ))),
            ],
        )
        .unwrap();
        let t = build(&m, &a, &Lexicon::default(), Hierarchy::PartOf, |c| {
            c.ty.local_name() == "Capability"
        });
        let errors: Vec<_> = t
            .findings
            .iter()
            .filter(|f| f.severity == Severity::Error)
            .collect();
        assert!(
            errors.iter().any(|f| f.message.contains("loop")),
            "{errors:?}"
        );
        assert!(
            errors.iter().any(|f| f.message.contains("wholes")),
            "{errors:?}"
        );
    }
}
