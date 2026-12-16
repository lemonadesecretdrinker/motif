//! Model tests: one engine that checks a model for legality, domain rules,
//! consistency, completeness and fit, and reports every finding the same
//! way to the app, the command line and CI.
//!
//! Findings come from five layers:
//!
//! - **Legal**: the language. Every relationship is allowed between its
//!   ends, and every view keeps to its viewpoint.
//! - **Domain**: rules from domain packs ([`RulePack`]): relationships an
//!   element kind needs, properties it must state, and the technology
//!   catalogue.
//! - **Consistency**: one model, no contradictions. Nesting rests on a
//!   relationship, no two elements of one type share a name, nothing is
//!   left unnamed or orphaned, and whole-part relationships form no loop.
//! - **Completeness**: gaps against what the design owes: the guided
//!   design's sections and items, and good-practice traceability.
//! - **Fit**: numbers, such as cluster sizing against demand.
//!
//! Views drawn in BPMN also get BPMN's own rules in the first four layers
//! (see `bpmn.rs`): flows into start events, flows across pools, steps no
//! start reaches, dead ends, gateways that do not split, and decisions
//! whose ways out do not say when.
//!
//! Rules are data where they can be: a [`RulePack`] is JSON, so domains,
//! outputs and frameworks carry their own rules and they can be reviewed
//! and changed by merge request like any other pack.

mod bpmn;
mod builtin;
mod report;
pub mod rules;

pub use report::{html, junit, text};
pub use rules::{Need, RulePack, RuleSpec, Selector};

use motif_model::security::Actor;
use motif_model::{Model, ObjectId};
use serde::{Deserialize, Serialize};

/// The layer a rule tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    Legal,
    Domain,
    Consistency,
    Completeness,
    Fit,
}

impl Layer {
    pub const ALL: [Layer; 5] = [
        Layer::Legal,
        Layer::Domain,
        Layer::Consistency,
        Layer::Completeness,
        Layer::Fit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Layer::Legal => "Legal",
            Layer::Domain => "Domain",
            Layer::Consistency => "Consistency",
            Layer::Completeness => "Completeness",
            Layer::Fit => "Fit",
        }
    }

    pub fn parse(s: &str) -> Option<Layer> {
        Layer::ALL
            .into_iter()
            .find(|l| l.label().eq_ignore_ascii_case(s.trim()))
    }
}

/// How much a finding matters. Errors stop a gate; gaps stop a gate that
/// asks for a complete design; warnings and notes never stop one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Gap,
    Warning,
    Note,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "Error",
            Severity::Gap => "Gap",
            Severity::Warning => "Warning",
            Severity::Note => "Note",
        }
    }

    pub fn parse(s: &str) -> Option<Severity> {
        [
            Severity::Error,
            Severity::Gap,
            Severity::Warning,
            Severity::Note,
        ]
        .into_iter()
        .find(|v| v.label().eq_ignore_ascii_case(s.trim()))
    }
}

/// One thing a test found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// The rule's id, such as `consistency.nesting`.
    pub rule: String,
    pub layer: Layer,
    pub severity: Severity,
    /// One line on what is wrong, naming the elements.
    pub title: String,
    /// Why it matters, in plain words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// The element it is about, if one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<ObjectId>,
    /// The view it is about, if one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<ObjectId>,
    /// What to do about it, when there is a clear move.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fix: String,
}

/// A rule that ran, and how many findings it made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleRun {
    pub id: String,
    pub layer: Layer,
    /// Where the rule comes from: `core`, a language, a pack's id.
    pub source: String,
    pub title: String,
    pub findings: usize,
}

/// Everything one test run found.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub rules: Vec<RuleRun>,
    pub findings: Vec<Finding>,
}

impl Report {
    pub fn count(&self, severity: Severity) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == severity)
            .count()
    }

    /// Rules that ran and found nothing.
    pub fn passed(&self) -> usize {
        self.rules.iter().filter(|r| r.findings == 0).count()
    }

    /// Whether the model passes a gate: no findings at or above `worst`.
    /// `Severity::Error` lets gaps through; `Severity::Gap` does not.
    pub fn passes(&self, worst: Severity) -> bool {
        self.findings.iter().all(|f| f.severity > worst)
    }

    /// The findings of one rule.
    pub fn of_rule<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Finding> + 'a {
        self.findings.iter().filter(move |f| f.rule == id)
    }
}

/// What a run tests.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Only these layers; empty means all.
    pub layers: Vec<Layer>,
    /// Rule packs beyond the built-in ones.
    pub packs: Vec<RulePack>,
    /// Leave out the built-in rule packs (the core rules still run).
    pub no_builtin_packs: bool,
}

impl Options {
    fn wants(&self, layer: Layer) -> bool {
        self.layers.is_empty() || self.layers.contains(&layer)
    }
}

/// Collects findings rule by rule.
pub(crate) struct Run<'a> {
    pub model: &'a Model,
    pub actor: &'a Actor,
    options: &'a Options,
    report: Report,
}

impl<'a> Run<'a> {
    /// Run one rule: `body` pushes its findings. Skipped when its layer is
    /// not wanted.
    pub fn rule(
        &mut self,
        id: &str,
        layer: Layer,
        source: &str,
        title: &str,
        body: impl FnOnce(&Model, &Actor) -> Vec<Finding>,
    ) {
        if !self.options.wants(layer) {
            return;
        }
        let found = body(self.model, self.actor);
        self.report.rules.push(RuleRun {
            id: id.into(),
            layer,
            source: source.into(),
            title: title.into(),
            findings: found.len(),
        });
        self.report.findings.extend(found);
    }
}

/// Test `model` and return the report, findings ordered by layer, then
/// severity, then rule.
pub fn run(model: &Model, actor: &Actor, options: &Options) -> Report {
    let mut run = Run {
        model,
        actor,
        options,
        report: Report::default(),
    };
    builtin::legal(&mut run);
    builtin::consistency(&mut run);
    builtin::cardinality(&mut run);
    bpmn::rules(&mut run);
    let mut packs = if options.no_builtin_packs {
        vec![]
    } else {
        rules::builtin()
    };
    packs.extend(options.packs.iter().cloned());
    for p in &packs {
        rules::run_pack(&mut run, p);
    }
    builtin::domain(&mut run);
    builtin::completeness(&mut run);
    builtin::controls(&mut run);
    builtin::fit(&mut run);
    let mut report = run.report;
    report
        .findings
        .sort_by(|a, b| (a.layer, a.severity, &a.rule).cmp(&(b.layer, b.severity, &b.rule)));
    report
}

/// An element's name for messages: its name, or its type when unnamed.
pub(crate) fn name_of(model: &Model, actor: &Actor, id: &ObjectId) -> String {
    match model.get(actor, id) {
        Ok(c) if !c.name.trim().is_empty() => c.name.clone(),
        Ok(c) => format!("(unnamed {})", c.ty.local_name()),
        Err(_) => id.to_string(),
    }
}
