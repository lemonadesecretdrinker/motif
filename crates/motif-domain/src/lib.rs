//! Domains and the design frame.
//!
//! A design answers four questions once: what it produces (its outputs,
//! from the design set), what language holds the meaning (ArchiMate by
//! default), which domains' words it uses, and how each view looks. This
//! crate holds the third answer and what follows from it.
//!
//! A [`Domain`] is a typed vocabulary on a modelling language. Each
//! [`Kind`] is a language type plus a specialisation plus a core concept:
//! a Network domain router is an ArchiMate Device «Router», a core
//! Equipment. An element of a kind keeps it as a `<domain>:type` property
//! (`net:type = Router`), the same convention translation uses, so tests
//! and other tools can read it in any language. A domain also says which
//! joins between its kinds are allowed, in plain verbs over the language's
//! relationships ([`Join`]), which are refused and why ([`Refusal`]), which
//! kinds each of its viewpoints shows, and which rules test it.
//!
//! - [`frame`]: the design's language, domains and vendors, kept in the
//!   model's details.
//! - [`palette`]: what a view's palette offers: its viewpoint's kinds in
//!   the frame's domains, or plain language types.
//! - [`connect`]: what two elements may be joined by, in the domain's
//!   verbs, with the reason when nothing is allowed.
//! - [`symbols`]: vendor symbols typed to domain kinds.

pub mod connect;
pub mod controls;
pub mod frame;
pub mod palette;
pub mod symbols;

use indexmap::IndexMap;
use motif_meta::{ConceptKind, ConceptType, MetamodelPackage, RelationshipTable, TypeRef};
use motif_model::view::{ModelMeta, Specialisation};
use motif_model::{Command, Concept, Model, ObjectId, Property};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

/// A domain: kinds, joins, refusals, viewpoints and rules.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Domain {
    /// The prefix of its kinds, such as `net`.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    /// The language its kinds are typed in.
    pub language: String,
    #[serde(default)]
    pub description: String,
    pub kinds: Vec<Kind>,
    #[serde(default)]
    pub joins: Vec<Join>,
    #[serde(default)]
    pub refuse: Vec<Refusal>,
    #[serde(default)]
    pub viewpoints: Vec<DomainViewpoint>,
    /// A rule pack in `motif-test`'s format.
    #[serde(default)]
    pub rules: serde_json::Value,
}

/// One kind of thing in a domain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kind {
    pub id: String,
    pub name: String,
    /// The kind it is a narrower form of (an access switch is a switch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// The palette group: "Devices", "Networks"...
    #[serde(default)]
    pub group: String,
    /// The language type, such as `Device`.
    pub archimate: String,
    /// The specialisation name, such as `Router`.
    pub specialisation: String,
    /// The core concept, such as `core:Equipment`.
    pub core: String,
    /// One plain line on what it is.
    pub meaning: String,
    /// Words in a symbol's caption or an element's name that mean it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// Language types it also is (`vcf:EsxiHost`, `infra:Host`), so the
    /// rules and translations of those languages apply to it, and an
    /// element of one of them (from a blueprint or an import) is read as
    /// this kind.
    #[serde(default, rename = "is", skip_serializing_if = "Vec::is_empty")]
    pub is: Vec<String>,
    /// Only a parent of narrower kinds; not offered on its own.
    #[serde(default, rename = "abstract")]
    pub is_abstract: bool,
}

/// A join the domain allows: from a kind, a verb, to a kind, drawn as a
/// relationship of the language.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Join {
    /// Kinds (narrower kinds match), or `archimate:Type` for plain
    /// language types.
    pub from: Vec<String>,
    pub to: Vec<String>,
    pub verb: String,
    /// The language relationship, such as `Association`.
    pub relationship: String,
    /// A kind for the relationship itself (`Uplink`), kept as its
    /// `<domain>:type`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default)]
    pub why: String,
}

/// A join the domain refuses, with what to do instead.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Refusal {
    pub from: Vec<String>,
    pub to: Vec<String>,
    pub why: String,
    #[serde(default)]
    pub instead: String,
}

/// A view a domain knows how to draw, and the kinds it shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DomainViewpoint {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub concern: String,
    pub kinds: Vec<String>,
}

/// Every domain built in to Motif.
pub fn builtin() -> &'static [Domain] {
    static ALL: OnceLock<Vec<Domain>> = OnceLock::new();
    ALL.get_or_init(|| {
        [
            include_str!("../domains/net.json"),
            include_str!("../domains/vmw.json"),
            include_str!("../domains/kube.json"),
            include_str!("../domains/cloud.json"),
            include_str!("../domains/platform.json"),
            include_str!("../domains/agent.json"),
            include_str!("../domains/sec.json"),
            include_str!("../domains/netsec.json"),
            include_str!("../domains/data.json"),
            include_str!("../domains/dgov.json"),
            include_str!("../domains/bi.json"),
            include_str!("../domains/mlops.json"),
            include_str!("../domains/integ.json"),
            include_str!("../domains/devsec.json"),
            include_str!("../domains/obs.json"),
            include_str!("../domains/comply.json"),
            include_str!("../domains/euc.json"),
            include_str!("../domains/compute.json"),
            include_str!("../domains/hpc.json"),
        ]
        .into_iter()
        .map(|t| serde_json::from_str(t).expect("built-in domains are valid"))
        .collect()
    })
}

/// A built-in domain by id.
pub fn domain(id: &str) -> Option<&'static Domain> {
    builtin().iter().find(|d| d.id == id)
}

/// The property that keeps an element's kind in `domain`.
pub fn kind_key(domain: &str) -> String {
    format!("{domain}:type")
}

/// The domain and kind an element stands for, if any: its own
/// `<domain>:type`, else a language type it keeps (`vcf:type =
/// EsxiHost`) that a kind also is.
pub fn kind_of(c: &Concept) -> Option<(&'static Domain, &'static Kind)> {
    let own = c.properties.iter().find_map(|p| {
        let d = domain(p.key.strip_suffix(":type")?)?;
        Some((d, d.kind(p.value.trim())?))
    });
    own.or_else(|| {
        c.properties.iter().find_map(|p| {
            let lang = p.key.strip_suffix(":type")?;
            kind_also(&format!("{lang}:{}", p.value.trim()))
        })
    })
}

/// The technology domain an element belongs to, in core terms: the one
/// it is attributed to (`motif:domain`, kept in every language), else
/// its kind's domain.
pub fn domain_of(c: &Concept) -> Option<&'static motif_core::TechDomain> {
    c.properties
        .iter()
        .find(|p| p.key == motif_core::DOMAIN_KEY)
        .and_then(|p| motif_core::tech_domain(p.value.trim()))
        .or_else(|| kind_of(c).and_then(|(d, _)| motif_core::tech_domain(&d.id)))
}

/// Attribute an element to a technology domain (or clear it): one
/// property, in any language.
pub fn attribute(c: &Concept, domain: Option<&str>) -> Command {
    let mut properties = c.properties.clone();
    properties.retain(|p| p.key != motif_core::DOMAIN_KEY);
    if let Some(d) = domain {
        properties.push(Property {
            key: motif_core::DOMAIN_KEY.into(),
            value: d.to_string(),
        });
    }
    Command::SetProperties {
        id: c.id.clone(),
        properties,
    }
}

/// The kind that also is language type `ty` (`vcf:EsxiHost`), if any.
pub fn kind_also(ty: &str) -> Option<(&'static Domain, &'static Kind)> {
    builtin().iter().find_map(|d| {
        d.kinds
            .iter()
            .find(|k| k.is.iter().any(|i| i == ty))
            .map(|k| (d, k))
    })
}

fn archimate(n: &str) -> TypeRef {
    TypeRef::parse(n).unwrap_or_else(|_| TypeRef::new("archimate", n))
}

impl Domain {
    pub fn kind(&self, id: &str) -> Option<&Kind> {
        self.kinds.iter().find(|k| k.id == id)
    }

    /// Whether kind `id` is `ancestor` or narrower.
    pub fn is_a(&self, id: &str, ancestor: &str) -> bool {
        let mut at = Some(id);
        let mut steps = 0;
        while let Some(k) = at {
            if k == ancestor {
                return true;
            }
            at = self.kind(k).and_then(|k| k.parent.as_deref());
            steps += 1;
            if steps > 16 {
                break;
            }
        }
        false
    }

    /// The join that reads a relationship of type `relationship` (such as
    /// `Composition`) from kind `from` to kind `to`, if the domain has one:
    /// for naming lines that came from elsewhere (a blueprint) in the
    /// domain's words.
    pub fn join_for(&self, from: &str, to: &str, relationship: &str) -> Option<&Join> {
        let rel = relationship.trim_end_matches("Relationship");
        let fits = |names: &[String], k: &str| names.iter().any(|n| self.is_a(k, n));
        self.joins
            .iter()
            .find(|j| j.relationship == rel && fits(&j.from, from) && fits(&j.to, to))
    }

    pub fn viewpoint(&self, id: &str) -> Option<&DomainViewpoint> {
        self.viewpoints.iter().find(|v| v.id == id)
    }

    /// The kinds as a metamodel package, so a type registry can tell that
    /// `net:AccessSwitch` is a `net:Switch`, and both are core Equipment.
    pub fn package(&self) -> Arc<MetamodelPackage> {
        let mut concepts = IndexMap::new();
        for k in &self.kinds {
            let id = TypeRef::new(&self.id, &k.id);
            let mut supertypes = vec![match &k.parent {
                Some(p) => TypeRef::new(&self.id, p),
                None => archimate(&k.core),
            }];
            supertypes.extend(k.is.iter().filter_map(|i| TypeRef::parse(i).ok()));
            concepts.insert(
                id.clone(),
                ConceptType {
                    id,
                    name: k.name.clone(),
                    kind: ConceptKind::Element,
                    is_abstract: k.is_abstract,
                    supertypes,
                    properties: vec![],
                },
            );
        }
        Arc::new(MetamodelPackage {
            prefix: self.id.clone(),
            name: self.name.clone(),
            version: self.version.clone(),
            concepts,
            relationships: RelationshipTable::default(),
            viewpoints: vec![],
        })
    }
}

impl Kind {
    /// The language type.
    pub fn ty(&self) -> TypeRef {
        archimate(&self.archimate)
    }
}

/// The id of the model's specialisation `name` on `ty`, and the model
/// details with it added when the model lacks it.
pub fn specialisation(meta: &ModelMeta, ty: &TypeRef, name: &str) -> (String, Option<ModelMeta>) {
    if let Some(s) = meta
        .specialisations
        .iter()
        .find(|s| &s.concept_type == ty && s.name.eq_ignore_ascii_case(name))
    {
        return (s.id.clone(), None);
    }
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let id = format!("kind-{}-{slug}", ty.local_name().to_lowercase());
    let mut meta = meta.clone();
    meta.specialisations.push(Specialisation {
        id: id.clone(),
        name: name.into(),
        concept_type: ty.clone(),
        image_path: None,
        features: vec![],
    });
    (id, Some(meta))
}

/// A new element of `kind`: the language type, the specialisation and the
/// kind property. Returns the commands (the model details first when the
/// specialisation is new) and the element's id.
pub fn create(model: &Model, domain: &Domain, kind: &Kind, name: &str) -> (Vec<Command>, ObjectId) {
    let ty = kind.ty();
    let (spec, meta) = specialisation(model.meta(), &ty, &kind.specialisation);
    let mut c = Concept::element(ty, name);
    c.specialisation = Some(spec);
    c.properties.push(Property {
        key: kind_key(&domain.id),
        value: kind.id.clone(),
    });
    // The core's domain axis, which every language keeps.
    c.properties.push(Property {
        key: motif_core::DOMAIN_KEY.into(),
        value: domain.id.clone(),
    });
    let id = c.id.clone();
    let mut out = vec![];
    if let Some(m) = meta {
        out.push(Command::SetMeta(Box::new(m)));
    }
    out.push(Command::Create(Box::new(c)));
    (out, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every domain pack is one of the core metamodel's technology
    /// domains, and what it creates carries the core's domain axis.
    #[test]
    fn domain_packs_are_the_core_s_technology_domains() {
        for d in builtin() {
            let core = motif_core::tech_domain(&d.id)
                .unwrap_or_else(|| panic!("{} is not a core technology domain", d.id));
            assert!(!core.label.is_empty());
        }
        for c in &motif_core::DOMAINS {
            assert!(domain(c.id).is_some(), "core domain {} has no pack", c.id);
        }
        let m = Model::new(std::sync::Arc::new(motif_archimate::registry()));
        let net = domain("net").unwrap();
        let router = net.kinds.iter().find(|k| !k.is_abstract).unwrap();
        let (cmds, _) = create(&m, net, router, "R1");
        let c = cmds
            .iter()
            .find_map(|c| match c {
                Command::Create(c) => Some(c.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(domain_of(&c).unwrap().id, "net");
        // An element with no kind can be attributed by hand.
        let plain = Concept::element(motif_archimate::t("Node"), "Billing server");
        assert!(domain_of(&plain).is_none());
        let Command::SetProperties { properties, .. } = attribute(&plain, Some("vmw")) else {
            panic!()
        };
        let mut plain = plain;
        plain.properties = properties;
        assert_eq!(domain_of(&plain).unwrap().shelf, "Virtualisation");
    }

    /// Kinds are real types with known parents and `is` types; every join
    /// and refusal names kinds; every join is legal in ArchiMate for every
    /// pair of kinds it names; viewpoints show known kinds.
    fn check(d: &Domain, reg: &motif_meta::Registry, langs: &motif_meta::Registry) {
        for k in &d.kinds {
            assert!(reg.concept(&k.ty()).is_ok(), "{}: {}", k.id, k.archimate);
            if let Some(p) = &k.parent {
                assert!(d.kind(p).is_some(), "{}: parent {p}", k.id);
            }
            let core = TypeRef::parse(&k.core).unwrap();
            assert!(langs.concept(&core).is_ok(), "{}: core {}", k.id, k.core);
            for i in &k.is {
                let t = TypeRef::parse(i).unwrap();
                assert!(langs.concept(&t).is_ok(), "{}: is {i}", k.id);
            }
        }
        let types = |names: &[String]| -> Vec<TypeRef> {
            names
                .iter()
                .flat_map(|n| match n.split_once(':') {
                    Some((other, k)) if domain(other).is_some() => {
                        let o = domain(other).unwrap();
                        assert!(o.kind(k).is_some(), "{}: no kind {n}", d.id);
                        o.kinds
                            .iter()
                            .filter(|x| o.is_a(&x.id, k))
                            .map(|x| x.ty())
                            .collect()
                    }
                    Some(_) => vec![archimate(n)],
                    None => {
                        let all: Vec<TypeRef> = d
                            .kinds
                            .iter()
                            .filter(|k| d.is_a(&k.id, n))
                            .map(|k| k.ty())
                            .collect();
                        assert!(!all.is_empty(), "{}: no kind {n}", d.id);
                        all
                    }
                })
                .collect()
        };
        let mut illegal = vec![];
        for j in &d.joins {
            let rel = archimate(&format!("{}Relationship", j.relationship));
            for s in types(&j.from) {
                for t in types(&j.to) {
                    if reg.check_relationship(&rel, &s, &t).is_err() {
                        illegal.push(format!(
                            "{}: {} {} {}: {} {s} -> {t}",
                            d.id,
                            j.from.join("/"),
                            j.verb,
                            j.to.join("/"),
                            j.relationship
                        ));
                    }
                }
            }
        }
        assert!(illegal.is_empty(), "{}", illegal.join("\n"));
        for r in &d.refuse {
            types(&r.from);
            types(&r.to);
        }
        for v in &d.viewpoints {
            for k in &v.kinds {
                assert!(d.kind(k).is_some(), "{} {}: {k}", d.id, v.id);
            }
        }
    }

    #[test]
    fn every_domain_is_consistent() {
        let reg = motif_archimate::registry();
        let mut langs = motif_meta::Registry::new();
        langs.register(motif_core::package()).unwrap();
        for p in motif_infra::packages() {
            langs.register(p).unwrap();
        }
        for d in builtin() {
            check(d, &reg, &langs);
        }
        for d in builtin() {
            langs.register(d.package()).unwrap();
        }
        let net = domain("net").unwrap();
        assert!(net.is_a("AccessSwitch", "Device"));
        assert!(!net.is_a("Vlan", "Device"));
        // A blueprint's VCF host is read as the VMware domain's host.
        let mut host = Concept::element(TypeRef::new("archimate", "Node"), "esx01");
        host.properties.push(Property {
            key: "vcf:type".into(),
            value: "EsxiHost".into(),
        });
        let (d, k) = kind_of(&host).unwrap();
        assert_eq!((d.id.as_str(), k.id.as_str()), ("vmw", "EsxiHost"));
    }
}
