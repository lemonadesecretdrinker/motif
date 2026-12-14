//! Print a model in SysML v2 textual notation.
//!
//! Ownership (`OwnedMember`) gives nesting; everything else is printed as a
//! statement in the owner of its source. The output is meant to be read and
//! diffed, and to load into SysML v2 tools for the subset we cover.

use crate::{keyword, BEHAVIOUR_KEY, LAYER_KEY, PREFIX};
use motif_model::{security::Actor, Concept, Model, ObjectId};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

fn quote(name: &str, id: &ObjectId) -> String {
    let n = if name.is_empty() { id.0.as_str() } else { name };
    let plain = n
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if plain {
        n.to_string()
    } else {
        format!("'{}'", n.replace('\'', "\\'"))
    }
}

fn prop<'a>(c: &'a Concept, key: &str) -> Option<&'a str> {
    c.properties
        .iter()
        .find(|p| p.key == key)
        .map(|p| p.value.as_str())
}

struct Printer<'a> {
    elements: BTreeMap<&'a ObjectId, &'a Concept>,
    order: Vec<&'a ObjectId>,
    children: BTreeMap<&'a ObjectId, Vec<&'a ObjectId>>,
    owned: HashSet<&'a ObjectId>,
    /// Relationships other than ownership, grouped by the source element.
    statements: BTreeMap<&'a ObjectId, Vec<&'a Concept>>,
    typing: BTreeMap<&'a ObjectId, &'a ObjectId>,
    supers: BTreeMap<&'a ObjectId, Vec<&'a ObjectId>>,
    out: String,
}

impl<'a> Printer<'a> {
    fn name(&self, id: &ObjectId) -> String {
        match self.elements.get(id) {
            Some(c) => quote(&c.name, id),
            None => quote("", id),
        }
    }

    fn element(&mut self, id: &'a ObjectId, depth: usize) {
        let c = self.elements[id];
        let pad = "    ".repeat(depth);
        let kw = keyword(&c.ty).unwrap_or("part");
        let kw = if c.ty.local_name() == "AcceptActionUsage" {
            "accept"
        } else {
            kw
        };
        let mut head = format!("{pad}{kw} {}", self.name(id));
        if let Some(t) = self.typing.get(id) {
            let _ = write!(head, " : {}", self.name(t));
        }
        if let Some(s) = self.supers.get(id) {
            let names: Vec<_> = s.iter().map(|s| self.name(s)).collect();
            let _ = write!(head, " :> {}", names.join(", "));
        }
        let kids = self.children.get(id).cloned().unwrap_or_default();
        let stmts = self.statements.get(id).cloned().unwrap_or_default();
        let layer = prop(c, LAYER_KEY);
        let behaviour = prop(c, BEHAVIOUR_KEY);
        let saved: Vec<String> = c
            .properties
            .iter()
            .filter_map(|p| {
                p.key
                    .strip_prefix("motif:")
                    .map(|k| format!("{k} = \"{}\";", p.value))
            })
            .collect();
        let empty = kids.is_empty()
            && saved.is_empty()
            && stmts.is_empty()
            && layer.is_none()
            && behaviour.is_none()
            && c.documentation.is_empty();
        if empty {
            let _ = writeln!(self.out, "{head};");
            return;
        }
        let _ = writeln!(self.out, "{head} {{");
        let inner = "    ".repeat(depth + 1);
        if !c.documentation.is_empty() {
            let _ = writeln!(
                self.out,
                "{inner}doc /* {} */",
                c.documentation.replace("*/", "* /")
            );
        }
        if let Some(l) = layer {
            let _ = writeln!(self.out, "{inner}@Layer {{ kind = \"{l}\"; }}");
        }
        if let Some(b) = behaviour {
            let _ = writeln!(self.out, "{inner}@Behaviour {{ kind = \"{b}\"; }}");
        }
        if !saved.is_empty() {
            let _ = writeln!(self.out, "{inner}@Motif {{ {} }}", saved.join(" "));
        }
        for k in kids {
            self.element(k, depth + 1);
        }
        for r in stmts {
            self.statement(r, depth + 1);
        }
        let _ = writeln!(self.out, "{pad}}}");
    }

    fn statement(&mut self, r: &Concept, depth: usize) {
        let pad = "    ".repeat(depth);
        let Some(e) = &r.endpoints else { return };
        let (s, t) = (self.name(&e.source), self.name(&e.target));
        // Cardinality as SysML multiplicity, `[1]`, `[0..*]`.
        let ends = motif_model::cardinality::of(r);
        let mult = |c: Option<motif_model::cardinality::Cardinality>| {
            c.map(|c| format!("[{c}]")).unwrap_or_default()
        };
        let (ms, mt) = (mult(ends.source), mult(ends.target));
        let line = match r.ty.local_name() {
            "ReferenceMember" => format!("ref {t}{mt};"),
            "Perform" => format!("perform {t};"),
            "Exhibit" => format!("exhibit {t};"),
            "Succession" => format!("first {s} then {t};"),
            "FlowConnection" => format!("flow from {s} to {t};"),
            "Satisfy" => format!("satisfy {t} by {s};"),
            "Verify" => format!("verify {t};"),
            "Allocation" => format!("allocate {s} to {t};"),
            "ConnectionUsage" if ends.is_empty() => format!("connect {s} to {t};"),
            "ConnectionUsage" => {
                let end = |m: &str| {
                    if m.is_empty() {
                        String::new()
                    } else {
                        format!("{m} ")
                    }
                };
                format!("connect {}{s} to {}{t};", end(&ms), end(&mt))
            }
            _ => format!("dependency from {s} to {t};"),
        };
        let _ = writeln!(self.out, "{pad}{line}");
    }
}

/// The visible part of `model` as SysML v2 text. Elements of other languages
/// are skipped; translate the model first.
pub fn to_text(model: &Model, actor: &Actor) -> String {
    let mut p = Printer {
        elements: BTreeMap::new(),
        order: vec![],
        children: BTreeMap::new(),
        owned: HashSet::new(),
        statements: BTreeMap::new(),
        typing: BTreeMap::new(),
        supers: BTreeMap::new(),
        out: String::new(),
    };
    let all: Vec<&Concept> = model
        .visible(actor)
        .filter(|c| c.ty.package() == PREFIX)
        .collect();
    for c in &all {
        if c.endpoints.is_none() {
            p.elements.insert(&c.id, c);
            p.order.push(&c.id);
        }
    }
    for c in &all {
        let Some(e) = &c.endpoints else { continue };
        if !p.elements.contains_key(&e.source) || !p.elements.contains_key(&e.target) {
            continue;
        }
        match c.ty.local_name() {
            "OwnedMember" if !p.owned.contains(&e.target) => {
                p.children.entry(&e.source).or_default().push(&e.target);
                p.owned.insert(&e.target);
            }
            "FeatureTyping" if !p.typing.contains_key(&e.source) => {
                p.typing.insert(&e.source, &e.target);
            }
            "Specialization" => p.supers.entry(&e.source).or_default().push(&e.target),
            _ => p.statements.entry(&e.source).or_default().push(c),
        }
    }
    let uses_layer = all.iter().any(|c| prop(c, LAYER_KEY).is_some());
    let uses_behaviour = all.iter().any(|c| prop(c, BEHAVIOUR_KEY).is_some());
    if uses_layer {
        p.out
            .push_str("metadata def Layer { attribute kind : ScalarValues::String; }\n");
    }
    if uses_behaviour {
        p.out
            .push_str("metadata def Behaviour { attribute kind : ScalarValues::String; }\n");
    }
    let uses_motif = all
        .iter()
        .any(|c| c.endpoints.is_none() && c.properties.iter().any(|p| p.key.starts_with("motif:")));
    if uses_motif {
        p.out.push_str("metadata def Motif { attribute core : ScalarValues::String; attribute level : ScalarValues::String; attribute mode : ScalarValues::String; }\n");
    }
    if uses_layer || uses_behaviour || uses_motif {
        p.out.push('\n');
    }
    let roots: Vec<_> = p
        .order
        .iter()
        .copied()
        .filter(|id| !p.owned.contains(id))
        .collect();
    for id in roots {
        p.element(id, 0);
    }
    p.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{package, t};
    use motif_meta::Registry;
    use motif_model::{Command, Property};
    use std::sync::Arc;

    #[test]
    fn prints_cardinality_as_multiplicity() {
        let mut r = Registry::new();
        r.register(package()).unwrap();
        let mut m = Model::new(Arc::new(r));
        let a = Actor::person("t");
        let car = Concept::element(t("PartUsage"), "car").with_id("car");
        let wheel = Concept::element(t("PartUsage"), "wheel").with_id("wheel");
        let mut link = Concept::relationship(t("ConnectionUsage"), "car".into(), "wheel".into());
        link.properties = motif_model::cardinality::with_ends(
            &[],
            motif_model::cardinality::Ends::new(
                motif_model::cardinality::Cardinality::parse("1"),
                motif_model::cardinality::Cardinality::parse("4"),
            ),
        );
        let cmds = [car, wheel, link]
            .into_iter()
            .map(|c| Command::Create(Box::new(c)))
            .collect();
        m.apply(&a, cmds).unwrap();
        let s = to_text(&m, &a);
        assert!(s.contains("connect [1] car to [4] wheel;"), "{s}");
    }

    #[test]
    fn prints_nesting_typing_and_statements() {
        let mut r = Registry::new();
        r.register(package()).unwrap();
        let mut m = Model::new(Arc::new(r));
        let a = Actor::person("t");
        let mut sys = Concept::element(t("PartUsage"), "Claims System").with_id("sys");
        sys.properties.push(Property {
            key: LAYER_KEY.into(),
            value: "software".into(),
        });
        let def = Concept::element(t("PartDefinition"), "Service").with_id("def");
        let act = Concept::element(t("ActionUsage"), "assess").with_id("act");
        let pkg = Concept::element(t("Package"), "Claims").with_id("pkg");
        let rels = vec![
            Concept::relationship(t("OwnedMember"), "pkg".into(), "sys".into()),
            Concept::relationship(t("OwnedMember"), "pkg".into(), "def".into()),
            Concept::relationship(t("OwnedMember"), "pkg".into(), "act".into()),
            Concept::relationship(t("FeatureTyping"), "sys".into(), "def".into()),
            Concept::relationship(t("Perform"), "sys".into(), "act".into()),
        ];
        let mut cmds: Vec<_> = [pkg, sys, def, act]
            .into_iter()
            .map(|c| Command::Create(Box::new(c)))
            .collect();
        cmds.extend(rels.into_iter().map(|c| Command::Create(Box::new(c))));
        m.apply(&a, cmds).unwrap();
        let s = to_text(&m, &a);
        assert!(s.contains("metadata def Layer"), "{s}");
        assert!(s.contains("package Claims {"), "{s}");
        assert!(s.contains("    part 'Claims System' : Service {"), "{s}");
        assert!(s.contains("@Layer { kind = \"software\"; }"), "{s}");
        assert!(s.contains("perform assess;"), "{s}");
        assert!(s.contains("    part def Service;"), "{s}");
    }
}
