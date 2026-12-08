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
        ],
    );
    let out = tr.translate(&infra, actor, motif_archimate::PREFIX);
    let (els, rels): (Vec<_>, Vec<_>) = out
        .concepts
        .into_iter()
        .partition(|c| c.endpoints.is_none());
    Ok(els
        .into_iter()
        .chain(rels)
        .map(|c| Command::Create(Box::new(c)))
        .collect())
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
        let mut meta = model.meta().clone();
        meta.properties = crate::design::with_prop(&meta.properties, crate::design::DEPTH, "D2");
        commands.push(Command::SetMeta(Box::new(meta)));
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
            out.extend(crate::design::place_fed(model, actor, &s));
        }
    }
    out
}
