//! What two elements may be joined by.
//!
//! When either end is of a domain kind, the domain decides: its joins that
//! fit the two kinds and are legal in the language, read as plain verbs in
//! the order the person drew (or reversed, when the join only runs the
//! other way). When none fits, the answer says why and what to do instead.
//! When neither end is of a domain kind, the language's own rules apply.

use crate::{kind_key, kind_of, Domain, Join};
use motif_meta::TypeRef;
use motif_model::{Concept, Model, Property};

/// One join on offer.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub domain: &'static Domain,
    pub join: &'static Join,
    /// The language relationship.
    pub relationship: TypeRef,
    /// The join runs from the second end to the first.
    pub reversed: bool,
}

impl Offer {
    /// "AS1 uplinks to CS1", in the join's own direction.
    pub fn sentence(&self, first: &str, second: &str) -> String {
        let (s, t) = if self.reversed {
            (second, first)
        } else {
            (first, second)
        };
        format!("{s} {} {t}", self.join.verb)
    }

    /// The relationship to create between `first` and `second` (the ends as
    /// drawn), with its kind kept when the join names one.
    pub fn relationship(&self, first: &Concept, second: &Concept) -> Concept {
        let (s, t) = if self.reversed {
            (second, first)
        } else {
            (first, second)
        };
        let mut r = Concept::relationship(self.relationship.clone(), s.id.clone(), t.id.clone());
        // The verb names the line, so the view reads as the domain speaks
        // ("uplinks to"), in Archi too.
        r.name = self.join.verb.clone();
        if let Some(k) = &self.join.kind {
            r.properties.push(Property {
                key: kind_key(&self.domain.id),
                value: k.clone(),
            });
        }
        r
    }
}

/// The domain's answer for two ends.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// Neither end is of a domain kind: the language decides.
    Language,
    /// The joins on offer, forward ones first.
    Joins(Vec<Offer>),
    /// Nothing fits.
    Refused {
        why: String,
        instead: String,
        /// What the language alone would allow, for Pro.
        language_allows: Vec<TypeRef>,
    },
}

fn matches(model: &Model, d: &Domain, c: &Concept, specs: &[String]) -> bool {
    let kind = kind_of(c).filter(|(dd, _)| dd.id == d.id).map(|(_, k)| k);
    specs.iter().any(|s| match s.split_once(':') {
        // Another domain's kind, such as `vmw:VirtualMachine`.
        Some((other, k)) if crate::domain(other).is_some() => {
            kind_of(c).is_some_and(|(dd, kk)| dd.id == other && dd.is_a(&kk.id, k))
        }
        Some(_) => TypeRef::parse(s).is_ok_and(|t| c.ty == t || model.registry().is_a(&c.ty, &t)),
        None => kind.is_some_and(|k| d.is_a(&k.id, s)),
    })
}

fn article(name: &str) -> &'static str {
    match name.chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('a' | 'e' | 'i' | 'o' | 'u') => "an",
        _ => "a",
    }
}

/// What `first` and `second`, in the order drawn, may be joined by.
pub fn between(model: &Model, first: &Concept, second: &Concept) -> Answer {
    let mut domains: Vec<&'static Domain> = vec![];
    for (d, _) in [kind_of(first), kind_of(second)].into_iter().flatten() {
        if !domains.iter().any(|x| x.id == d.id) {
            domains.push(d);
        }
    }
    let Some(&d) = domains.first() else {
        return Answer::Language;
    };
    // The design frame's other domains are heard too: lineage between two
    // data engineering tables is the data governance domain's word.
    for f in crate::frame::Frame::read(model).domains() {
        if !domains.iter().any(|x| x.id == f.id) {
            domains.push(f);
        }
    }
    // A refusal is a statement about the pair, whichever way it is drawn,
    // and wins over broader joins (a device connects to a device, but an
    // access point does not join a router).
    let language_allows = model.registry().allowed_relations(&first.ty, &second.ty);
    // Each end's domain has its say: a Kubernetes node on a VMware virtual
    // machine is joined by the Kubernetes domain's words.
    for (d, (s, t)) in domains
        .iter()
        .flat_map(|d| [(*d, (first, second)), (*d, (second, first))])
    {
        if let Some(r) = d
            .refuse
            .iter()
            .find(|r| matches(model, d, s, &r.from) && matches(model, d, t, &r.to))
        {
            return Answer::Refused {
                why: r.why.clone(),
                instead: r.instead.clone(),
                language_allows: language_allows.clone(),
            };
        }
    }
    let mut offers = vec![];
    for (d, reversed) in domains.iter().flat_map(|d| [(*d, false), (*d, true)]) {
        let (s, t) = if reversed {
            (second, first)
        } else {
            (first, second)
        };
        for j in &d.joins {
            if !matches(model, d, s, &j.from) || !matches(model, d, t, &j.to) {
                continue;
            }
            let rel = TypeRef::new("archimate", &format!("{}Relationship", j.relationship));
            if model
                .registry()
                .check_relationship(&rel, &s.ty, &t.ty)
                .is_err()
            {
                continue;
            }
            offers.push(Offer {
                domain: d,
                join: j,
                relationship: rel,
                reversed,
            });
        }
    }
    if !offers.is_empty() {
        return Answer::Joins(offers);
    }
    let name = |c: &Concept| -> String {
        kind_of(c)
            .map(|(_, k)| k.name.to_lowercase())
            .unwrap_or_else(|| c.ty.local_name().to_lowercase())
    };
    let (a, b) = (name(first), name(second));
    Answer::Refused {
        why: format!(
            "The {} domain has no join between {} {a} and {} {b}.",
            d.name,
            article(&a),
            article(&b)
        ),
        instead: String::new(),
        language_allows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_model::security::Actor;
    use motif_model::Command;
    use std::sync::Arc;

    fn make(m: &mut Model, kind: &str, name: &str) -> Concept {
        let d = crate::domain("net").unwrap();
        let (cmds, id) = crate::create(m, d, d.kind(kind).unwrap(), name);
        m.apply(&Actor::person("t"), cmds).unwrap();
        m.get(&Actor::person("t"), &id).unwrap().clone()
    }

    #[test]
    fn joins_read_as_the_domain_says() {
        let mut m = Model::new(Arc::new(motif_archimate::registry()));
        let access = make(&mut m, "AccessSwitch", "AS1");
        let core = make(&mut m, "CoreSwitch", "CS1");
        let site = make(&mut m, "Site", "Site A");
        let ap = make(&mut m, "AccessPoint", "AP1");
        let router = make(&mut m, "Router", "R1");
        let Answer::Joins(o) = between(&m, &access, &core) else {
            panic!()
        };
        let said: Vec<String> = o.iter().map(|x| x.sentence("AS1", "CS1")).collect();
        assert!(said.contains(&"AS1 uplinks to CS1".to_string()), "{said:?}");
        assert!(
            said.contains(&"AS1 connects to over a link CS1".to_string())
                || said.iter().any(|s| s.contains("connects"))
        );
        // Drawn from the device to the site, the join is reversed.
        let Answer::Joins(o) = between(&m, &access, &site) else {
            panic!()
        };
        assert!(o.iter().all(|x| x.reversed));
        assert_eq!(o[0].sentence("AS1", "Site A"), "Site A holds AS1");
        let rel = o[0].relationship(&access, &site);
        assert_eq!(rel.endpoints.as_ref().unwrap().source, site.id);
        m.apply(&Actor::person("t"), vec![Command::Create(Box::new(rel))])
            .unwrap();
        // Refused with advice.
        let Answer::Refused {
            why,
            instead,
            language_allows,
        } = between(&m, &ap, &router)
        else {
            panic!()
        };
        assert!(why.contains("access point"));
        assert!(instead.contains("access switch"));
        assert!(
            !language_allows.is_empty(),
            "ArchiMate alone would allow it"
        );
        // Plain ArchiMate on both ends: the language decides.
        let a = Concept::element(TypeRef::new("archimate", "Node"), "n");
        let b = Concept::element(TypeRef::new("archimate", "Node"), "m");
        assert_eq!(between(&m, &a, &b), Answer::Language);
        // The uplink keeps its kind.
        let Answer::Joins(o) = between(&m, &access, &core) else {
            panic!()
        };
        let up = o.iter().find(|x| x.join.verb == "uplinks to").unwrap();
        let r = up.relationship(&access, &core);
        assert!(r
            .properties
            .iter()
            .any(|p| p.key == "net:type" && p.value == "Uplink"));
        // The verb names the line.
        assert_eq!(r.name, "uplinks to");
    }

    fn make_in(m: &mut Model, domain: &str, kind: &str, name: &str) -> Concept {
        let d = crate::domain(domain).unwrap();
        let (cmds, id) = crate::create(m, d, d.kind(kind).unwrap(), name);
        m.apply(&Actor::person("t"), cmds).unwrap();
        m.get(&Actor::person("t"), &id).unwrap().clone()
    }

    #[test]
    fn the_frame_s_domains_have_their_say() {
        let a = Actor::person("t");
        let mut m = Model::new(Arc::new(motif_archimate::registry()));
        let data = crate::domain("data").unwrap();
        let mut table = |name: &str| {
            let (cmds, id) = crate::create(&m, data, data.kind("Table").unwrap(), name);
            m.apply(&a, cmds).unwrap();
            m.get(&a, &id).unwrap().clone()
        };
        let (gold, bronze) = (table("gold"), table("bronze"));
        let verbs = |m: &Model| match between(m, &gold, &bronze) {
            Answer::Joins(o) => o.iter().map(|o| o.join.verb.clone()).collect(),
            _ => vec![],
        };
        assert!(!verbs(&m).contains(&"is derived from".to_string()));
        let mut f = crate::frame::Frame::read(&m);
        f.toggle_domain("dgov");
        m.apply(&a, vec![Command::SetMeta(Box::new(f.write(m.meta())))])
            .unwrap();
        assert!(verbs(&m).contains(&"is derived from".to_string()));
    }

    #[test]
    fn each_end_s_domain_has_its_say() {
        let mut m = Model::new(Arc::new(motif_archimate::registry()));
        let vm = make_in(&mut m, "vmw", "VirtualMachine", "vm01");
        let node = make_in(&mut m, "kube", "Node", "worker-1");
        // Drawn from the VMware machine: the Kubernetes words still apply.
        let Answer::Joins(o) = between(&m, &vm, &node) else {
            panic!("{:?}", between(&m, &vm, &node))
        };
        assert!(o.iter().any(|x| x.join.verb == "runs on" && x.reversed));
        // Kubernetes refusals: an ingress does not route straight to a pod.
        let ing = make_in(&mut m, "kube", "Ingress", "web");
        let pod = make_in(&mut m, "kube", "Pod", "web-1");
        assert!(matches!(between(&m, &ing, &pod), Answer::Refused { .. }));
    }
}
