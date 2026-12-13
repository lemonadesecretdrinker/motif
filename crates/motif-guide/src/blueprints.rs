//! Design patterns that build part of the model: the VMware Cloud
//! Foundation 9 design blueprints, for the infrastructure design scope.
//!
//! A blueprint is built as a typed infrastructure model (fleet, instances,
//! domains, clusters, hosts, with its decisions and requirements) and
//! translated through the core into the design's own language, ArchiMate.
//! What ArchiMate has no type for keeps its infrastructure type as a
//! property, so the design translates back without loss. The new elements
//! then feed the scope's sections like anything else in the model.

use motif_infra::vcf::{blueprint, Blueprint};
use motif_meta::Registry;
use motif_model::security::Actor;
use motif_model::{Command, Model, ModelError, ObjectId};
use motif_translate::Translator;
use std::sync::Arc;

/// A pattern the partner and the scope can offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub id: &'static str,
    pub name: &'static str,
    /// What it costs, in a sentence.
    pub trade_off: &'static str,
}

/// The VCF blueprints, smallest first.
pub fn patterns() -> Vec<Pattern> {
    Blueprint::ALL
        .iter()
        .map(|b| Pattern {
            id: b.id(),
            name: b.name(),
            trade_off: b.trade_off(),
        })
        .collect()
}

#[derive(Debug, thiserror::Error)]
pub enum BlueprintError {
    #[error("there is no blueprint called `{0}`")]
    Unknown(String),
    #[error("the blueprint did not build: {0}")]
    Model(#[from] ModelError),
}

fn registry(model: &Model) -> Arc<Registry> {
    let mut r = Registry::new();
    for p in model.registry().packages() {
        let _ = r.register(p.clone());
    }
    for p in [
        motif_core::package(),
        motif_infra::package(),
        motif_infra::vcf::package(),
        motif_infra::k8s::package(),
        motif_infra::ai::package(),
    ] {
        if r.package(&p.prefix).is_none() {
            let _ = r.register(p);
        }
    }
    Arc::new(r)
}

/// The commands that add blueprint `id` to the model, in the model's own
/// language (ArchiMate). Ids are fresh, so a blueprint can be added twice.
pub fn add(model: &Model, actor: &Actor, id: &str) -> Result<Vec<Command>, BlueprintError> {
    let kind = Blueprint::ALL
        .into_iter()
        .find(|b| b.id() == id)
        .ok_or_else(|| BlueprintError::Unknown(id.into()))?;
    let reg = registry(model);
    let prefix = format!("{}-{}", kind.id(), &ObjectId::new().0[..8]);
    let concepts = blueprint(kind, &prefix);
    // What each element was in its own language, to read it as a domain
    // kind once it is ArchiMate.
    let source: std::collections::HashMap<ObjectId, String> = concepts
        .iter()
        .filter(|c| c.endpoints.is_none())
        .map(|c| (c.id.clone(), c.ty.as_str().to_string()))
        .collect();
    let mut infra = Model::new(reg.clone());
    let (els, rels): (Vec<_>, Vec<_>) = concepts.into_iter().partition(|c| c.endpoints.is_none());
    infra.apply(
        actor,
        els.into_iter()
            .chain(rels)
            .map(|c| Command::Create(Box::new(c)))
            .collect(),
    )?;
    let tr = Translator::new(
        reg,
        [
            motif_archimate::mapping(),
            motif_infra::mapping(),
            motif_infra::vcf::mapping(),
            motif_infra::k8s::mapping(),
            motif_infra::ai::mapping(),
        ],
    );
    let out = tr.translate(&infra, actor, motif_archimate::PREFIX);
    let (mut els, rels): (Vec<_>, Vec<_>) = out
        .concepts
        .into_iter()
        .partition(|c| c.endpoints.is_none());
    // Each element is also its VMware domain kind, so the palette, the
    // connect menu and the tests know it (an ESXi host, a vCenter).
    let mut meta = model.meta().clone();
    let mut grew = false;
    for c in &mut els {
        let Some((d, k)) = source.get(&c.id).and_then(|ty| motif_domain::kind_also(ty)) else {
            continue;
        };
        if k.ty() != c.ty {
            continue;
        }
        let (spec, added) = motif_domain::specialisation(&meta, &c.ty, &k.specialisation);
        if let Some(m) = added {
            meta = m;
            grew = true;
        }
        c.specialisation.get_or_insert(spec);
        let key = motif_domain::kind_key(&d.id);
        if !c.properties.iter().any(|p| p.key == key) {
            c.properties.push(motif_model::Property {
                key,
                value: k.id.clone(),
            });
        }
    }
    // Lines between two kinds read as the domain says ("pools", "has").
    let kinds: std::collections::HashMap<ObjectId, (&str, &str)> = els
        .iter()
        .filter_map(|c| {
            motif_domain::kind_of(c).map(|(d, k)| (c.id.clone(), (d.id.as_str(), k.id.as_str())))
        })
        .collect();
    let mut rels = rels;
    for r in &mut rels {
        let Some(e) = r.endpoints.as_ref() else {
            continue;
        };
        let (Some(&(ds, ks)), Some(&(dt, kt))) = (kinds.get(&e.source), kinds.get(&e.target))
        else {
            continue;
        };
        if ds != dt || !r.name.is_empty() {
            continue;
        }
        if let Some(j) =
            motif_domain::domain(ds).and_then(|d| d.join_for(ks, kt, r.ty.local_name()))
        {
            r.name = j.verb.clone();
        }
    }
    let mut commands = vec![];
    if grew {
        commands.push(Command::SetMeta(Box::new(meta)));
    }
    commands.extend(
        els.into_iter()
            .chain(rels)
            .map(|c| Command::Create(Box::new(c))),
    );
    Ok(commands)
}

/// Add blueprint `id` to a design. A blueprint brings a physical design,
/// so a design worked shallower than a standard design (depth 2) is raised
/// to it, else its physical sections would be struck out. Follow with
/// [`place_all`] on the changed model to put it on the section diagrams.
pub fn add_to_design(
    model: &Model,
    actor: &Actor,
    id: &str,
) -> Result<Vec<Command>, BlueprintError> {
    let mut commands = add(model, actor, id)?;
    if let Some(d) = crate::Design::read(model).filter(|d| d.depth < 2) {
        // On top of the details the blueprint already set, if any.
        let set = commands.iter_mut().find_map(|c| match c {
            Command::SetMeta(m) => Some(m),
            _ => None,
        });
        match set {
            Some(m) => {
                m.properties = crate::design::with_prop(&m.properties, crate::design::DEPTH, "D2");
            }
            None => {
                let mut meta = model.meta().clone();
                meta.properties =
                    crate::design::with_prop(&meta.properties, crate::design::DEPTH, "D2");
                commands.insert(0, Command::SetMeta(Box::new(meta)));
            }
        }
        // The sections owed from depth 2 get their views.
        if let Some(pack) = crate::scope_pack(&d.scope) {
            commands.extend(crate::design::missing_section_views(
                model,
                actor,
                &pack,
                2,
                &d.triggers,
                "",
            ));
        }
    }
    Ok(commands)
}

/// Put everything the model feeds each section onto that section's
/// diagram, in every scope of the design.
pub fn place_all(model: &Model, actor: &Actor) -> Vec<Command> {
    let Some(d) = crate::Design::read(model) else {
        return vec![];
    };
    let mut out = vec![];
    for scope in d.scopes() {
        let Some(pack) = crate::scope_pack(&scope) else {
            continue;
        };
        for s in crate::design::sections(model, actor, &pack, &d) {
            out.extend(place_nested(model, actor, &s));
        }
    }
    out
}

/// The view property naming relationship types the view shows as a
/// matrix when it opens (`Realization,Association`).
pub const MATRIX: &str = "motif:matrix";

/// The relationships that put one element inside another, best first:
/// "the source holds the target".
const HOLDS: [&str; 3] = [
    "CompositionRelationship",
    "AggregationRelationship",
    "AssignmentRelationship",
];

/// Put what the model feeds a section onto its diagram, nested: each
/// element sits inside the element that holds it (by composition, then
/// aggregation, then assignment), so a site sits in its region and a
/// cluster in its domain, and the lines left are the ones that say
/// something else. Laid out top to bottom with containers sized around
/// what they hold. Nesting always rests on a relationship in the model.
pub fn place_nested(model: &Model, actor: &Actor, s: &crate::design::Section<'_>) -> Vec<Command> {
    use motif_edit::view::{put_line, put_shape, Point};
    use motif_layout::LayoutEngine;
    use std::collections::{BTreeSet, HashMap};

    let Some(view) = s.view else { return vec![] };
    let mut placeable = s.placeable();
    if placeable.is_empty() {
        return vec![];
    }
    // Context: what the placed elements are joined to by the section's
    // context relationships, drawn here too unless already on the view.
    let context = &s.plan.def.context;
    if !context.is_empty() {
        let on: BTreeSet<ObjectId> = crate::design::elements_on(model, actor, view)
            .iter()
            .map(|c| c.id.clone())
            .collect();
        let mut extra = vec![];
        for id in &placeable {
            for r in model.relationships_of(id) {
                let Some(e) = &r.endpoints else { continue };
                if !context
                    .iter()
                    .any(|c| r.ty.local_name() == format!("{c}Relationship"))
                {
                    continue;
                }
                let other = if &e.source == id {
                    &e.target
                } else {
                    &e.source
                };
                if !on.contains(other) && !placeable.contains(other) && !extra.contains(other) {
                    extra.push(other.clone());
                }
            }
        }
        placeable.extend(extra);
    }
    let mut v = view.clone();
    let matrix = s.plan.def.matrix.join(",");
    if !matrix.is_empty() && !v.properties.iter().any(|p| p.key == MATRIX) {
        v.properties.push(motif_model::Property {
            key: MATRIX.into(),
            value: matrix,
        });
    }
    // Each element's one holder among those going on the view.
    let going: BTreeSet<&ObjectId> = placeable.iter().collect();
    let mut holder: HashMap<ObjectId, ObjectId> = HashMap::new();
    for kind in HOLDS {
        for id in &placeable {
            if holder.contains_key(id) {
                continue;
            }
            let found = model.relationships_of(id).into_iter().find_map(|r| {
                let e = r.endpoints.as_ref()?;
                (r.ty.local_name() == kind
                    && &e.target == id
                    && e.source != *id
                    && going.contains(&e.source))
                .then(|| e.source.clone())
            });
            if let Some(p) = found {
                // No loops: a holder may not sit inside its own child.
                let mut up = Some(&p);
                let mut looped = false;
                while let Some(u) = up {
                    if u == id {
                        looped = true;
                        break;
                    }
                    up = holder.get(u);
                }
                if !looped {
                    holder.insert(id.clone(), p);
                }
            }
        }
    }
    // A group that holds nothing here says nothing on the diagram.
    let holds_some: BTreeSet<&ObjectId> = holder.values().collect();
    let placeable: Vec<ObjectId> = placeable
        .iter()
        .filter(|id| {
            holds_some.contains(id)
                || !model
                    .get(actor, id)
                    .is_ok_and(|c| c.ty.local_name() == "Grouping")
        })
        .cloned()
        .collect();
    // Shapes, holders before what they hold.
    let mut shapes: HashMap<ObjectId, ObjectId> = v
        .objects()
        .iter()
        .filter_map(|o| Some((o.concept.clone()?, o.id.clone())))
        .collect();
    let at = Point { x: 0.0, y: 0.0 };
    let mut left: Vec<&ObjectId> = placeable.iter().collect();
    while !left.is_empty() {
        let before = left.len();
        left.retain(|id| {
            let parent = match holder.get(*id) {
                Some(p) => match shapes.get(p) {
                    Some(ps) => Some(ps.clone()),
                    None => return true, // its holder first
                },
                None => None,
            };
            if let Ok(shape) = put_shape(&mut v, id, at, (170, 60), parent.as_ref()) {
                shapes.insert((*id).clone(), shape);
            }
            false
        });
        if left.len() == before {
            break;
        }
    }
    // Lines for every relationship between shapes on the view; those
    // between a holder and what it holds are hidden by the nesting.
    let drawn: BTreeSet<ObjectId> = v
        .connections()
        .iter()
        .filter_map(|c| c.relationship.clone())
        .collect();
    let mut done = drawn;
    for id in &placeable {
        for r in model.relationships_of(id) {
            let Some(e) = r.endpoints.as_ref() else {
                continue;
            };
            if !done.insert(r.id.clone()) {
                continue;
            }
            if let (Some(a), Some(b)) = (shapes.get(&e.source), shapes.get(&e.target)) {
                let _ = put_line(&mut v, a, b, &r.id);
            }
        }
    }
    let mut opts = motif_layout::LayoutOptions::new();
    opts.insert(motif_layout::options::DIRECTION.into(), "DOWN".into());
    opts.insert(motif_layout::options::NODE_SPACING.into(), "30".into());
    opts.insert(motif_layout::options::LAYER_SPACING.into(), "50".into());
    if let Ok(p) = motif_layout::Layered.layout(&motif_layout::graph_of(&v), &opts) {
        v = motif_layout::apply(&v, &p);
    }
    // The layout moved the shapes: bow apart lines that share a path.
    motif_edit::view::spread_all(&mut v);
    let _ = actor;
    vec![Command::ReplaceView(Box::new(v))]
}
