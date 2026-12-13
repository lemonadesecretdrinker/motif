//! Rule packs: tests as data. A domain, an output or a framework carries
//! its rules as JSON, so they can be read, reviewed and changed by merge
//! request like the rest of Motif's packs.
//!
//! ```json
//! { "id": "infra", "name": "Infrastructure", "rules": [
//!   { "id": "infra.vm-hosted", "layer": "domain", "severity": "gap",
//!     "title": "{name} runs on nothing",
//!     "for": { "kind": ["infra:VirtualMachine"] },
//!     "need": { "to": { "kind": ["infra:Host", "infra:Cluster"] } },
//!     "why": "...", "fix": "..." } ] }
//! ```
//!
//! A rule picks elements with `for`, then asks for relationships (`need`)
//! or stated properties (`properties`). `{name}` in the title is the
//! element's name.

use crate::{name_of, Finding, Layer, Run, Severity};
use motif_meta::{Registry, TypeRef};
use motif_model::security::Actor;
use motif_model::{Concept, Model};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// A set of rules from one domain, output or framework.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RulePack {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub rules: Vec<RuleSpec>,
}

/// One rule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleSpec {
    pub id: String,
    pub layer: Layer,
    pub severity: Severity,
    /// What the rule asks, in a few words, for lists of rules.
    pub summary: String,
    /// What is wrong, with `{name}` for the element's name.
    pub title: String,
    #[serde(rename = "for")]
    pub selects: Selector,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub need: Option<Need>,
    /// Properties (or typed attributes) each selected element must state.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fix: String,
}

/// Which elements a rule is about. Every field given must match; within a
/// field, any listed value matches.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Selector {
    /// Types, such as `ApplicationComponent` (an ArchiMate type) or
    /// `core:Equipment`. Subtypes match.
    #[serde(default, rename = "type", skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
    /// Specialisation names, such as `Router`. Case does not matter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub specialisation: Vec<String>,
    /// Types the element stands for in another language, kept as a
    /// `<language>:type` property, such as `infra:Host`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kind: Vec<String>,
}

/// Relationships a selected element needs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Need {
    /// Relationship types, such as `Realization` or `Assignment`; empty
    /// means any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relationship: Vec<String>,
    /// `out` (the element is the source), `in`, or `any`.
    #[serde(default)]
    pub direction: Direction,
    /// What is at the other end; empty means anything.
    #[serde(default)]
    pub to: Selector,
    #[serde(default = "one")]
    pub min: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<usize>,
    /// A property or attribute that states the count where the parts are
    /// not drawn (`vcf:hosts = 8` on a cluster): the larger of it and the
    /// related elements counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<String>,
}

fn one() -> usize {
    1
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Out,
    In,
    #[default]
    Any,
}

#[derive(Debug, thiserror::Error)]
pub enum RuleError {
    #[error("rule pack: {0}")]
    Json(#[from] serde_json::Error),
    #[error("rule pack {pack}: rule `{rule}` has neither `need` nor `properties`")]
    Empty { pack: String, rule: String },
}

impl RulePack {
    pub fn from_json(text: &str) -> Result<RulePack, RuleError> {
        let p: RulePack = serde_json::from_str(text)?;
        if let Some(r) = p
            .rules
            .iter()
            .find(|r| r.need.is_none() && r.properties.is_empty())
        {
            return Err(RuleError::Empty {
                pack: p.id.clone(),
                rule: r.id.clone(),
            });
        }
        Ok(p)
    }
}

/// The rule packs built in to Motif: good practice, infrastructure, and
/// each built-in domain's rules. A domain's rules only ever select
/// elements of its kinds, so they cost nothing in a model without them.
pub fn builtin() -> Vec<RulePack> {
    let mut packs: Vec<RulePack> = [
        include_str!("../rules/practice.json"),
        include_str!("../rules/infra.json"),
    ]
    .into_iter()
    .map(|t| RulePack::from_json(t).expect("built-in rule packs are valid"))
    .collect();
    for d in motif_domain::builtin() {
        if d.rules.is_null() {
            continue;
        }
        packs.push(
            serde_json::from_value(d.rules.clone()).expect("built-in domain rules are valid"),
        );
    }
    packs
}

fn type_ref(name: &str) -> TypeRef {
    TypeRef::parse(name).unwrap_or_else(|_| TypeRef::new("archimate", name))
}

impl Selector {
    pub fn is_empty(&self) -> bool {
        self.types.is_empty() && self.specialisation.is_empty() && self.kind.is_empty()
    }

    pub fn matches(&self, model: &Model, c: &Concept) -> bool {
        let reg = model.registry();
        if !self.types.is_empty()
            && !self.types.iter().any(|t| {
                let want = type_ref(t);
                c.ty == want || reg.is_a(&c.ty, &want)
            })
        {
            return false;
        }
        if !self.specialisation.is_empty() {
            let name = c.specialisation.as_ref().and_then(|id| {
                model
                    .meta()
                    .specialisations
                    .iter()
                    .find(|s| &s.id == id)
                    .map(|s| s.name.clone())
            });
            let Some(name) = name else { return false };
            if !self
                .specialisation
                .iter()
                .any(|s| s.eq_ignore_ascii_case(name.trim()))
            {
                return false;
            }
        }
        self.kind.is_empty() || self.kind.iter().any(|k| has_kind(model, c, k))
    }
}

/// The domain languages kinds are read against, so a vendor's type counts
/// as the domain type it specialises (`vcf:VsanDatastore` is an
/// `infra:Datastore`).
fn kinds() -> &'static Registry {
    static KINDS: OnceLock<Registry> = OnceLock::new();
    KINDS.get_or_init(|| {
        let mut r = Registry::new();
        let mut all = vec![motif_core::package()];
        all.extend(motif_infra::packages());
        all.extend(motif_domain::builtin().iter().map(|d| d.package()));
        for p in all {
            if r.package(&p.prefix).is_none() {
                let _ = r.register(p);
            }
        }
        r
    })
}

/// Whether `c` stands for `kind` (`infra:Host`): its own type, a
/// `<language>:type` property naming it, or one naming a subtype.
///
/// An element keeps its domain type as a property only where its own
/// language cannot say it (translation drops it when the mapping is
/// exact), so a kind rule sees only those elements until domain elements
/// always carry their kind.
fn has_kind(model: &Model, c: &Concept, kind: &str) -> bool {
    let want = type_ref(kind);
    if c.ty == want || model.registry().is_a(&c.ty, &want) {
        return true;
    }
    c.properties.iter().any(|p| {
        let Some(lang) = p.key.strip_suffix(":type") else {
            return false;
        };
        let have = TypeRef::new(lang, p.value.trim());
        have == want || model.registry().is_a(&have, &want) || kinds().is_a(&have, &want)
    })
}

fn rel_matches(names: &[String], ty: &TypeRef) -> bool {
    names.is_empty()
        || names.iter().any(|n| {
            let local = ty.local_name();
            ty.as_str() == n
                || local.eq_ignore_ascii_case(n)
                || local.eq_ignore_ascii_case(&format!("{n}Relationship"))
        })
}

fn count(model: &Model, actor: &Actor, c: &Concept, need: &Need) -> usize {
    model
        .relationships_of(&c.id)
        .filter(|r| rel_matches(&need.relationship, &r.ty))
        .filter_map(|r| {
            let e = r.endpoints.as_ref()?;
            let other = match need.direction {
                Direction::Out if e.source == c.id => &e.target,
                Direction::In if e.target == c.id => &e.source,
                Direction::Any if e.source == c.id => &e.target,
                Direction::Any => &e.source,
                _ => return None,
            };
            let o = model.get(actor, other).ok()?;
            (need.to.is_empty() || need.to.matches(model, o)).then_some(())
        })
        .count()
}

fn stated(c: &Concept, key: &str) -> bool {
    c.properties
        .iter()
        .any(|p| p.key.eq_ignore_ascii_case(key) && !p.value.trim().is_empty())
        || c.attributes.contains_key(key)
}

/// A count an element states as a property or attribute, or 0.
fn stated_count(c: &Concept, key: &str) -> usize {
    let from_prop = c
        .properties
        .iter()
        .find(|p| p.key == key)
        .and_then(|p| p.value.trim().parse::<usize>().ok());
    let local = key.split_once(':').map_or(key, |(_, k)| k);
    let from_attr = c
        .attributes
        .get(key)
        .or_else(|| c.attributes.get(local))
        .and_then(|v| match v {
            motif_meta::Value::Integer(i) => usize::try_from(*i).ok(),
            motif_meta::Value::String(s) => s.trim().parse().ok(),
            _ => None,
        });
    from_prop.or(from_attr).unwrap_or(0)
}

/// Run every rule of a pack.
pub(crate) fn run_pack(run: &mut Run, pack: &RulePack) {
    for r in &pack.rules {
        run.rule(&r.id, r.layer, &pack.id, &r.summary, |m, a| check(m, a, r));
    }
}

/// The findings of one rule on a model.
pub fn check(model: &Model, actor: &Actor, r: &RuleSpec) -> Vec<Finding> {
    let mut out = vec![];
    for c in model
        .visible(actor)
        .filter(|c| c.endpoints.is_none() && r.selects.matches(model, c))
    {
        let mut problem = None;
        if let Some(need) = &r.need {
            let mut n = count(model, actor, c, need);
            if let Some(key) = &need.count {
                n = n.max(stated_count(c, key));
            }
            if n < need.min {
                problem = Some(String::new());
            } else if need.max.is_some_and(|max| n > max) {
                problem = Some(format!(" (has {n}, at most {})", need.max.unwrap_or(0)));
            }
        }
        let missing: Vec<&str> = r
            .properties
            .iter()
            .filter(|k| !stated(c, k))
            .map(String::as_str)
            .collect();
        if problem.is_none() && !missing.is_empty() {
            problem = Some(format!(" (missing {})", missing.join(", ")));
        }
        if let Some(extra) = problem {
            out.push(Finding {
                rule: r.id.clone(),
                layer: r.layer,
                severity: r.severity,
                title: format!(
                    "{}{extra}",
                    r.title.replace("{name}", &name_of(model, actor, &c.id))
                ),
                why: r.why.clone(),
                element: Some(c.id.clone()),
                view: None,
                fix: r.fix.clone(),
            });
        }
    }
    out
}
