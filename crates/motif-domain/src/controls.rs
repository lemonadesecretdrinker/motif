//! Control catalogues: the controls of a framework (NIST SP 800-53, ISO/IEC
//! 27001 Annex A, CIS Controls, Cyber Essentials), each with the domain
//! kinds that can implement it. The design frame names the catalogues a
//! design is held to (`motif:controls`); the model tests then report, for
//! every control, whether something in the design implements it, what
//! could, or that nothing does.
//!
//! A control is mapped into the model as a Compliance domain `Control`
//! (an ArchiMate requirement) whose `comply:control` property names it
//! (`cis-v8:CIS.3`). Whatever realises it implements it; a risk
//! acceptance joined to it waives it.

use crate::{kind_of, Domain};
use motif_meta::TypeRef;
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model, ObjectId, Property};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// The property naming the catalogue control a `Control` element stands
/// for, as `<catalogue>:<control id>`.
pub const CONTROL: &str = "comply:control";
/// The property naming the catalogue a `ControlFramework` element stands
/// for.
pub const FRAMEWORK: &str = "comply:framework";

/// One framework's controls.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Catalogue {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub licence: String,
    #[serde(default)]
    pub description: String,
    pub controls: Vec<ControlSpec>,
}

/// One control and the kinds that can implement it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub family: String,
    /// What it asks, in Motif's own words.
    #[serde(default)]
    pub meaning: String,
    /// Domain kinds (`netsec:Firewall`) whose elements can implement it;
    /// narrower kinds count. Empty when a model cannot show it (training).
    #[serde(default)]
    pub covered_by: Vec<String>,
}

impl ControlSpec {
    /// `<catalogue>:<id>`, as kept in `comply:control`.
    pub fn key(&self, catalogue: &str) -> String {
        format!("{catalogue}:{}", self.id)
    }

    /// The control's element name: id then name (`CIS.3 Data protection`).
    pub fn title(&self) -> String {
        format!("{} {}", self.id, self.name)
    }
}

/// The built-in catalogues.
pub fn catalogues() -> &'static [Catalogue] {
    static ALL: OnceLock<Vec<Catalogue>> = OnceLock::new();
    ALL.get_or_init(|| {
        [
            include_str!("../controls/cyber-essentials.json"),
            include_str!("../controls/cis-v8.json"),
            include_str!("../controls/nist-800-53.json"),
            include_str!("../controls/iso-27001.json"),
        ]
        .iter()
        .map(|t| serde_json::from_str(t).expect("built-in control catalogues are valid"))
        .collect()
    })
}

pub fn catalogue(id: &str) -> Option<&'static Catalogue> {
    catalogues().iter().find(|c| c.id == id)
}

/// Whether `c` is of the kind `spec` names (`netsec:Firewall`), or a
/// narrower one.
pub fn is_kind(c: &Concept, spec: &str) -> bool {
    let Some((dom, k)) = spec.split_once(':') else {
        return false;
    };
    kind_of(c).is_some_and(|(d, kk)| d.id == dom && d.is_a(&kk.id, k))
}

fn comply() -> &'static Domain {
    crate::domain("comply").expect("the compliance domain is built in")
}

fn is_comply(c: &Concept) -> bool {
    kind_of(c).is_some_and(|(d, _)| d.id == "comply")
}

fn prop<'a>(c: &'a Concept, key: &str) -> Option<&'a str> {
    c.properties
        .iter()
        .find(|p| p.key == key)
        .map(|p| p.value.trim())
}

/// How far the design covers one control.
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Mapped, and these elements implement it.
    Implemented(Vec<ObjectId>),
    /// Mapped, and a risk acceptance waives it.
    Waived(ObjectId),
    /// Mapped, but nothing implements it yet.
    Unimplemented(ObjectId),
    /// Not mapped, but these elements are of kinds that could implement
    /// it.
    Candidates(Vec<ObjectId>),
    /// Nothing in the design could implement it.
    Uncovered,
}

/// One control's coverage.
#[derive(Clone, Debug, PartialEq)]
pub struct Coverage {
    pub catalogue: &'static Catalogue,
    pub control: &'static ControlSpec,
    pub status: Status,
}

/// The `Control` element mapped to a catalogue control: one whose
/// `comply:control` names it, else one named with its id first.
pub fn control_element<'a>(
    model: &'a Model,
    actor: &'a Actor,
    cat: &Catalogue,
    spec: &ControlSpec,
) -> Option<&'a Concept> {
    let key = spec.key(&cat.id);
    let controls = || {
        model
            .visible(actor)
            .filter(|c| c.endpoints.is_none() && is_kind(c, "comply:Control"))
    };
    controls()
        .find(|c| prop(c, CONTROL).is_some_and(|v| v.eq_ignore_ascii_case(&key)))
        .or_else(|| {
            controls().find(|c| {
                prop(c, CONTROL).is_none()
                    && c.name
                        .split_whitespace()
                        .next()
                        .is_some_and(|w| w.eq_ignore_ascii_case(&spec.id))
            })
        })
}

/// What implements a mapped control (whatever realises it, or is
/// associated with it, other than the compliance domain's own owners,
/// evidence and audits), and the risk acceptance that waives it.
pub fn implementers(
    model: &Model,
    actor: &Actor,
    control: &ObjectId,
) -> (Vec<ObjectId>, Option<ObjectId>) {
    let mut by = vec![];
    let mut waived = None;
    for r in model.relationships_of(control) {
        let Some(e) = &r.endpoints else { continue };
        if &e.target != control {
            continue;
        }
        let Ok(src) = model.get(actor, &e.source) else {
            continue;
        };
        if is_kind(src, "comply:RiskAcceptance") {
            waived = Some(src.id.clone());
        } else if !is_comply(src) {
            let local = r.ty.local_name();
            if local.starts_with("Realization") || local.starts_with("Association") {
                by.push(src.id.clone());
            }
        }
    }
    (by, waived)
}

/// The elements whose kinds could implement `spec`.
pub fn candidates(model: &Model, actor: &Actor, spec: &ControlSpec) -> Vec<ObjectId> {
    model
        .visible(actor)
        .filter(|c| c.endpoints.is_none())
        .filter(|c| spec.covered_by.iter().any(|k| is_kind(c, k)))
        .map(|c| c.id.clone())
        .collect()
}

/// The coverage of every control in `cat`.
pub fn coverage(model: &Model, actor: &Actor, cat: &'static Catalogue) -> Vec<Coverage> {
    cat.controls
        .iter()
        .map(|spec| {
            let status = match control_element(model, actor, cat, spec) {
                Some(el) => match implementers(model, actor, &el.id) {
                    (by, _) if !by.is_empty() => Status::Implemented(by),
                    (_, Some(w)) => Status::Waived(w),
                    _ => Status::Unimplemented(el.id.clone()),
                },
                None => {
                    let c = candidates(model, actor, spec);
                    if c.is_empty() {
                        Status::Uncovered
                    } else {
                        Status::Candidates(c)
                    }
                }
            };
            Coverage {
                catalogue: cat,
                control: spec,
                status,
            }
        })
        .collect()
}

/// Map `cat` into the model: its framework, a `Control` for each control
/// not yet mapped, and a join to it from every element of a kind that can
/// implement it (a realisation where the language allows one, else an
/// association). Returns the commands; nothing when all is mapped.
pub fn map(model: &Model, actor: &Actor, cat: &Catalogue) -> Vec<Command> {
    let d = comply();
    let mut meta = model.meta().clone();
    let mut meta_changed = false;
    let mut cmds = vec![];
    let mut new =
        |meta: &mut motif_model::view::ModelMeta, kind: &str, name: &str, prop: (&str, String)| {
            let k = d.kind(kind).expect("compliance kinds are built in");
            let ty = k.ty();
            let (spec, m) = crate::specialisation(meta, &ty, &k.specialisation);
            if let Some(m) = m {
                *meta = m;
                meta_changed = true;
            }
            let mut c = Concept::element(ty, name);
            c.specialisation = Some(spec);
            c.properties.push(Property {
                key: crate::kind_key(&d.id),
                value: k.id.clone(),
            });
            c.properties.push(Property {
                key: prop.0.into(),
                value: prop.1,
            });
            c
        };
    let framework = model
        .visible(actor)
        .find(|c| {
            is_kind(c, "comply:ControlFramework") && prop(c, FRAMEWORK) == Some(cat.id.as_str())
        })
        .map(|c| c.id.clone());
    let framework = match framework {
        Some(id) => id,
        None => {
            let name = if cat.version.is_empty() {
                cat.name.clone()
            } else {
                format!("{} ({})", cat.name, cat.version)
            };
            let f = new(
                &mut meta,
                "ControlFramework",
                &name,
                (FRAMEWORK, cat.id.clone()),
            );
            let id = f.id.clone();
            cmds.push(Command::Create(Box::new(f)));
            id
        }
    };
    let reg = model.registry();
    let realization = TypeRef::new("archimate", "RealizationRelationship");
    let association = TypeRef::new("archimate", "AssociationRelationship");
    for spec in &cat.controls {
        let (control, ty, done) = match control_element(model, actor, cat, spec) {
            Some(c) => (
                c.id.clone(),
                c.ty.clone(),
                implementers(model, actor, &c.id).0,
            ),
            None => {
                let c = new(
                    &mut meta,
                    "Control",
                    &spec.title(),
                    (CONTROL, spec.key(&cat.id)),
                );
                let (id, ty) = (c.id.clone(), c.ty.clone());
                let mut part = Concept::relationship(
                    TypeRef::new("archimate", "AggregationRelationship"),
                    framework.clone(),
                    id.clone(),
                );
                part.name = "includes".into();
                cmds.push(Command::Create(Box::new(c)));
                cmds.push(Command::Create(Box::new(part)));
                (id, ty, vec![])
            }
        };
        for cand in candidates(model, actor, spec) {
            if done.contains(&cand) {
                continue;
            }
            let Ok(src) = model.get(actor, &cand) else {
                continue;
            };
            let rel = if reg.check_relationship(&realization, &src.ty, &ty).is_ok() {
                realization.clone()
            } else {
                association.clone()
            };
            let mut r = Concept::relationship(rel, cand, control.clone());
            r.name = "implements".into();
            cmds.push(Command::Create(Box::new(r)));
        }
    }
    if meta_changed {
        cmds.insert(0, Command::SetMeta(Box::new(meta)));
    }
    cmds
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn make(m: &mut Model, dom: &str, kind: &str, name: &str) -> ObjectId {
        let d = crate::domain(dom).unwrap();
        let (cmds, id) = crate::create(m, d, d.kind(kind).unwrap(), name);
        m.apply(&Actor::person("t"), cmds).unwrap();
        id
    }

    #[test]
    fn every_catalogue_names_known_kinds() {
        assert_eq!(catalogues().len(), 4);
        for cat in catalogues() {
            assert!(!cat.controls.is_empty(), "{}", cat.id);
            for c in &cat.controls {
                for k in &c.covered_by {
                    let (dom, kind) = k.split_once(':').unwrap();
                    let d = crate::domain(dom).unwrap_or_else(|| panic!("{}: {k}", c.id));
                    assert!(d.kind(kind).is_some(), "{} {}: {k}", cat.id, c.id);
                }
            }
        }
    }

    #[test]
    fn controls_are_covered_mapped_and_implemented() {
        let a = Actor::person("t");
        let mut m = Model::new(Arc::new(motif_archimate::registry()));
        let ce = catalogue("cyber-essentials").unwrap();
        let fw = make(&mut m, "netsec", "Firewall", "Edge firewall");
        make(&mut m, "sec", "IdentityProvider", "Entra ID");
        let before = coverage(&m, &a, ce);
        assert_eq!(before[0].status, Status::Candidates(vec![fw.clone()]));
        assert_eq!(before[4].status, Status::Uncovered, "no malware protection");
        let cmds = map(&m, &a, ce);
        m.apply(&a, cmds).unwrap();
        let after = coverage(&m, &a, ce);
        assert_eq!(after[0].status, Status::Implemented(vec![fw]));
        assert!(matches!(after[3].status, Status::Implemented(_)));
        assert!(matches!(after[4].status, Status::Unimplemented(_)));
        // Mapping again adds nothing.
        assert!(map(&m, &a, ce).is_empty());
        let firewalls = m
            .visible(&a)
            .filter(|c| is_kind(c, "comply:Control"))
            .count();
        assert_eq!(firewalls, 5);
    }
}
