//! Structurizr DSL, for C4 diagrams. The model goes through the baseline
//! core into the C4 language (`motif-translate`), so the same graded
//! mapping serves this export, C4 import and C4 views in the app. Nested
//! application components become software systems, containers and
//! components by grain; nodes become deployment nodes; what C4 has no
//! place for (motivation, strategy, business behaviour) is reported, never
//! dropped silently.

use crate::Report;
use motif_meta::Registry;
use motif_model::security::Actor;
use motif_model::Model;
use motif_translate::{StepKind, Translator};
use std::sync::Arc;

/// A registry with the core, C4 and infrastructure languages beside
/// whatever the model's own registry holds.
pub(crate) fn registry(model: &Model) -> Arc<Registry> {
    let mut r = Registry::new();
    for p in model.registry().packages() {
        let _ = r.register(p.clone());
    }
    for p in [
        motif_core::package(),
        motif_c4::package(),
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

pub(crate) fn translator(registry: Arc<Registry>) -> Translator {
    Translator::new(
        registry,
        [
            motif_archimate::mapping(),
            motif_c4::mapping(),
            motif_infra::mapping(),
            motif_infra::vcf::mapping(),
            motif_infra::k8s::mapping(),
            motif_infra::ai::mapping(),
        ],
    )
}

pub(crate) fn write(model: &Model, actor: &Actor) -> (String, Report) {
    let mut r = Report::default();
    let reg = registry(model);
    let tr = translator(reg.clone());
    let out = tr.translate(model, actor, motif_c4::PREFIX);
    for s in &out.report.steps {
        let what = if s.name.is_empty() {
            s.from.local_name().to_string()
        } else {
            s.name.clone()
        };
        let to =
            s.to.as_ref()
                .map(|t| t.local_name().to_string())
                .unwrap_or_default();
        match &s.kind {
            StepKind::Exact | StepKind::HintUsed { .. } => r.exact(),
            StepKind::NeedsHint { default, .. } => r.near(
                format!("written as C4 {to}: the type could be several, {default} used"),
                what,
            ),
            StepKind::StandIn { core, .. } => {
                r.near(format!("written as C4 {to}, the nearest to a {core}"), what)
            }
            StepKind::Residue { .. } => r.near("details C4 has no place for are left out", what),
            StepKind::NotShown { reason } => r.lose(reason.clone(), what),
        }
    }
    let name = model.meta().name.clone();
    let text = match out.into_model(reg, actor) {
        Ok(c4) => motif_c4::to_dsl_named(&c4, actor, &name),
        Err(e) => {
            r.lose(format!("the C4 model did not validate: {e}"), name.clone());
            String::new()
        }
    };
    for v in model.visible_views(actor) {
        r.lose(
            "C4 draws its own views from the model, so Motif's are not written",
            v.name.clone(),
        );
    }
    (text, r)
}
