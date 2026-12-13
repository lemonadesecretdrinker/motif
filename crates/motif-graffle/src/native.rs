//! Modelling in a view's own notation.
//!
//! A view drawn in C4, SysML v2, UML, BPMN or OmniGraffle offers that notation's
//! own element and relationship types to add, not the model's. Each choice
//! is made into the model's language (ArchiMate for an Archi model) by
//! translating it through the core, so it is typed and linked to the core
//! from the start. Where the model's type would read back as a different
//! native type, the translation keeps the native one (`uml:type`), so the
//! element is drawn as what was chosen in that notation and every other.
//! OmniGraffle has no types: its choices are shapes and line styles, typed
//! by the same drawing rules an import uses, and the shape keeps its look.

use crate::drawing::{Line, Shape};
use crate::rules::{Rules, ShapeFacts, Style};
use motif_meta::{ConceptKind, Registry, TypeRef};
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model, ObjectId, Property};
use motif_render::notation::{keys as look, Notation};
use std::sync::Arc;

/// Something that can be added in a notation.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// As the notation names it: "Component", "Cylinder".
    pub label: String,
    /// The type in the notation's language (`uml:Component`), or the type
    /// the OmniGraffle rules give the shape.
    pub native: TypeRef,
    /// What goes into the model: typed in the model's language, with any
    /// hint that keeps the native type. A relationship's endpoints are the
    /// two elements it joins, in the direction the model's type runs.
    pub made: Concept,
    /// Features for the new shape or line (an OmniGraffle look).
    pub look: Vec<Property>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub choices: Vec<Choice>,
}

/// The language a model is kept in.
pub fn model_language(model: &Model) -> &'static str {
    if model.registry().package(motif_archimate::PREFIX).is_some() {
        motif_archimate::PREFIX
    } else {
        motif_core::PREFIX
    }
}

fn mini(model: &Model) -> (Arc<Registry>, Model) {
    let reg = crate::registry_with(model.registry());
    (reg.clone(), Model::new(reg))
}

/// `c` made into the model's language, or `None` when that language has
/// nothing for it.
fn into_model(
    model: &Model,
    actor: &Actor,
    concepts: Vec<Concept>,
    id: &ObjectId,
) -> Option<Concept> {
    let (reg, mut m) = mini(model);
    m.apply(
        actor,
        concepts
            .into_iter()
            .map(|c| Command::Create(Box::new(c)))
            .collect(),
    )
    .ok()?;
    let lang = model_language(model);
    let out = crate::translator(reg)
        .translate(&m, actor, lang)
        .concepts
        .into_iter()
        .find(|c| &c.id == id)?;
    (out.ty.package() == lang).then_some(out)
}

fn words(ty: &TypeRef) -> String {
    motif_render::type_words(ty)
}

fn new_id() -> ObjectId {
    ObjectId::new()
}

/// The element types a view in `notation` offers, grouped. `None` for the
/// model's own notation, whose palette is the model's.
pub fn element_choices(notation: Notation, model: &Model, actor: &Actor) -> Option<Vec<Group>> {
    let groups: Vec<(String, Vec<Item>)> = match notation {
        Notation::Own => return None,
        Notation::C4 => vec![(
            "C4".into(),
            motif_c4::ELEMENTS
                .iter()
                .map(|e| e.0)
                .filter(|n| !n.ends_with("Instance"))
                .map(|n| (n.to_string(), motif_c4::t(n), vec![]))
                .collect(),
        )],
        Notation::Uml => {
            let mut g: Vec<(String, Vec<_>)> = vec![];
            for (n, sup, ..) in motif_uml::ELEMENTS {
                let group = match *sup {
                    "Classifier" if matches!(*n, "Actor" | "UseCase") => "Use Cases",
                    "Classifier" => "Structure",
                    "DeploymentTarget" => "Deployment",
                    "Behavior" | "ActivityNode" => "Behaviour",
                    _ => "Other",
                };
                push(&mut g, group, (n.to_string(), motif_uml::t(n), vec![]));
            }
            g
        }
        Notation::Bpmn => {
            let mut g: Vec<(String, Vec<_>)> = vec![];
            for (group, label, n, k, v) in motif_bpmn::PALETTE {
                let look = if k.is_empty() {
                    vec![]
                } else {
                    vec![prop(&format!("{BPMN_ATTR}{k}"), v)]
                };
                push(&mut g, group, (label.to_string(), motif_bpmn::t(n), look));
            }
            g
        }
        Notation::SysML => {
            let mut g: Vec<(String, Vec<_>)> = vec![];
            for (n, keyword, family, _) in motif_sysml::ELEMENTS {
                push(
                    &mut g,
                    family,
                    (keyword.to_string(), motif_sysml::t(n), vec![]),
                );
            }
            g
        }
        Notation::Graffle => {
            let rules = Rules::builtin();
            let reg = crate::registry_with(model.registry());
            let shapes = [
                ("Rectangle", "Rectangle", false),
                ("Rounded Rectangle", "Rectangle", true),
                ("Circle", "Circle", false),
                ("Diamond", "Diamond", false),
                ("Cylinder", "Cylinder", false),
                ("Cloud", "Cloud", false),
            ];
            let mut items = vec![];
            for (label, shape, rounded) in shapes {
                let s = Shape {
                    shape: shape.into(),
                    rounded,
                    text: "New".into(),
                    stroke: true,
                    bounds: crate::drawing::Rect {
                        w: 120.0,
                        h: 55.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let Some(rule) = rules.shape(&ShapeFacts {
                    shape: &s,
                    holds: false,
                    style: crate::rules::Style::Plain,
                }) else {
                    continue;
                };
                let Some(ty) = crate::import::resolve(
                    &reg,
                    &rule.ty,
                    motif_core::PREFIX,
                    ConceptKind::Element,
                ) else {
                    continue;
                };
                let mut feats = vec![prop(look::SHAPE, shape)];
                if rounded {
                    feats.push(prop(look::ROUNDED, "true"));
                }
                items.push((label.to_string(), ty, feats));
            }
            vec![("Shapes".into(), items)]
        }
    };
    let mut out = vec![];
    for (name, items) in groups {
        let mut choices = vec![];
        for (label, native, mut look) in items {
            let id = new_id();
            let mut c = Concept::element(native.clone(), "").with_id(id.clone());
            // A BPMN kind (a user task, a timer event) is an attribute of
            // the native type, not a look.
            look.retain(|p| match p.key.strip_prefix(BPMN_ATTR) {
                Some(k) => {
                    c.attributes
                        .insert(k.into(), motif_meta::Value::String(p.value.clone()));
                    false
                }
                None => true,
            });
            let Some(mut made) = into_model(model, actor, vec![c], &id) else {
                continue;
            };
            made.name.clear();
            let label = if notation == Notation::Graffle {
                format!("{label} \u{00b7} {}", words(&made.ty))
            } else if notation == Notation::Bpmn {
                label
            } else {
                words(&native)
            };
            choices.push(Choice {
                label,
                native,
                made,
                look,
            });
        }
        if !choices.is_empty() {
            out.push(Group { name, choices });
        }
    }
    Some(out)
}

/// Marks a palette item's BPMN attribute until it is set on the element.
const BPMN_ATTR: &str = "\u{0}bpmn-attr:";

/// A choice before it is made: label, native type, look.
type Item = (String, TypeRef, Vec<Property>);

fn push<T>(g: &mut Vec<(String, Vec<T>)>, group: &str, item: T) {
    match g.iter_mut().find(|(n, _)| n == group) {
        Some((_, v)) => v.push(item),
        None => g.push((group.to_string(), vec![item])),
    }
}

fn prop(k: &str, v: &str) -> Property {
    Property {
        key: k.into(),
        value: v.into(),
    }
}

/// The relationships a view in `notation` offers from `source` to `target`
/// (two elements of the model), each made into a relationship the model's
/// language allows between them. `None` for the model's own notation.
pub fn relationship_choices(
    notation: Notation,
    model: &Model,
    actor: &Actor,
    source: &ObjectId,
    target: &ObjectId,
) -> Option<Vec<Choice>> {
    let lang = match notation {
        Notation::Own => return None,
        Notation::C4 => motif_c4::PREFIX,
        Notation::Uml => motif_uml::PREFIX,
        Notation::SysML => motif_sysml::PREFIX,
        Notation::Bpmn => motif_bpmn::PREFIX,
        Notation::Graffle => motif_core::PREFIX,
    };
    let s = model.get(actor, source).ok()?.clone();
    let t = model.get(actor, target).ok()?.clone();
    // The two ends as the notation types them.
    let (reg, mut m) = mini(model);
    m.apply(
        actor,
        vec![
            Command::Create(Box::new(s.clone())),
            Command::Create(Box::new(t.clone())),
        ],
    )
    .ok()?;
    let tr = crate::translator(reg.clone());
    let ends = tr.translate(&m, actor, lang).concepts;
    let end = |id: &ObjectId| {
        ends.iter()
            .find(|c| &c.id == id && c.ty.package() == lang)
            .cloned()
    };
    let (ns, nt) = (end(source)?, end(target)?);
    let mut out: Vec<Choice> = vec![];
    let mut offer = |label: String, native: TypeRef, rel: Concept, look: Vec<Property>| {
        let id = rel.id.clone();
        let Some(mut made) = into_model(model, actor, vec![ns.clone(), nt.clone(), rel], &id)
        else {
            return;
        };
        let Some(e) = made.endpoints.as_ref() else {
            return;
        };
        let (a, b) = (model.get(actor, &e.source), model.get(actor, &e.target));
        let (Ok(a), Ok(b)) = (a, b) else { return };
        if !model
            .registry()
            .allowed_relations(&a.ty, &b.ty)
            .contains(&made.ty)
        {
            return;
        }
        // A stand-in is not what was asked for: a flow that the model's
        // language can only hold as an association is not offered as one.
        let assoc = |t: &TypeRef| t.local_name().starts_with("Association");
        if assoc(&made.ty) && !assoc(&native) {
            return;
        }
        made.id = new_id();
        if out.iter().any(|c| c.label == label) {
            return;
        }
        out.push(Choice {
            label,
            native,
            made,
            look,
        });
    };
    if notation == Notation::Graffle {
        let rules = Rules::builtin();
        let lines = [
            ("Arrow", "FilledArrow", "", 0),
            ("Open Arrow", "StickArrow", "", 0),
            ("Dashed Arrow", "FilledArrow", "", 1),
            ("Hollow Triangle", "UMLInheritance", "", 0),
            ("Diamond", "", "FilledDiamond", 0),
            ("Hollow Diamond", "", "Diamond", 0),
            ("Line", "", "", 0),
        ];
        for (label, head, tail, pattern) in lines {
            let l = Line {
                head_arrow: head.into(),
                tail_arrow: tail.into(),
                pattern,
                ..Default::default()
            };
            let Some(rule) = rules.line(&l, Style::ArchiMate) else {
                continue;
            };
            let family = TypeRef::parse(&rule.family)
                .ok()
                .filter(|_| rule.family.contains(':'))
                .unwrap_or_else(|| motif_core::t(&rule.family));
            let (a, b) = if rule.reversed {
                (target.clone(), source.clone())
            } else {
                (source.clone(), target.clone())
            };
            if !reg
                .allowed_relations(&ns_or(&ends, &a), &ns_or(&ends, &b))
                .contains(&family)
            {
                continue;
            }
            let rel = Concept::relationship(family.clone(), a, b).with_id(new_id());
            let feats = vec![
                prop(look::HEAD, head),
                prop(look::TAIL, tail),
                prop(look::PATTERN, &pattern.to_string()),
            ];
            let made_label = label.to_string();
            offer(made_label, family, rel, feats);
        }
        // Say what each line style means.
        for c in &mut out {
            c.label = format!("{} \u{00b7} {}", c.label, words(&c.made.ty));
        }
    } else {
        for ty in reg.allowed_relations(&ns.ty, &nt.ty) {
            if ty.package() != lang {
                continue;
            }
            if lang == motif_bpmn::PREFIX
                && motif_bpmn::refused(ty.local_name(), ns.ty.local_name(), nt.ty.local_name())
                    .is_some()
            {
                continue;
            }
            let rel =
                Concept::relationship(ty.clone(), source.clone(), target.clone()).with_id(new_id());
            let label = if lang == motif_bpmn::PREFIX {
                motif_bpmn::line_label(ty.local_name()).to_string()
            } else {
                words(&ty)
            };
            offer(label, ty, rel, vec![]);
        }
    }
    Some(out)
}

/// What an element or relationship of the model is in `notation`'s
/// language (`uml:Actor`), for showing beside its own type. `None` for
/// the model's own notation and OmniGraffle, which has no types.
pub fn native_type(
    notation: Notation,
    model: &Model,
    actor: &Actor,
    c: &Concept,
) -> Option<TypeRef> {
    let lang = match notation {
        Notation::C4 => motif_c4::PREFIX,
        Notation::Uml => motif_uml::PREFIX,
        Notation::SysML => motif_sysml::PREFIX,
        Notation::Bpmn => motif_bpmn::PREFIX,
        _ => return None,
    };
    if c.ty.package() == lang {
        return Some(c.ty.clone());
    }
    let mut concepts = vec![];
    if let Some(e) = &c.endpoints {
        for id in [&e.source, &e.target] {
            concepts.push(model.get(actor, id).ok()?.clone());
        }
    }
    concepts.push(c.clone());
    let (reg, mut m) = mini(model);
    m.apply(
        actor,
        concepts
            .into_iter()
            .map(|c| Command::Create(Box::new(c)))
            .collect(),
    )
    .ok()?;
    crate::translator(reg)
        .translate(&m, actor, lang)
        .concepts
        .into_iter()
        .find(|x| x.id == c.id && x.ty.package() == lang)
        .map(|x| x.ty)
}

/// Something a notation shows that an element does not say yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Need {
    /// The property to set, e.g. `sysml:layer` or `Technology`.
    pub key: String,
    /// In words: "Layer", "Technology".
    pub label: String,
    /// What it is taken as meanwhile, if anything.
    pub default: String,
    /// Values to pick from, each with what it makes the element; empty
    /// for free text.
    pub options: Vec<(String, String)>,
}

/// What `notation` needs to know about `c` that the model does not say,
/// so switching to it loses nothing and guesses nothing: hints the
/// translation had to take a default for (from the metamodel's mappings),
/// and what the notation prints on the shape (a C4 technology, a
/// description). Empty when nothing is missing.
pub fn needs(notation: Notation, model: &Model, actor: &Actor, c: &Concept) -> Vec<Need> {
    let lang = match notation {
        Notation::C4 => motif_c4::PREFIX,
        Notation::Uml => motif_uml::PREFIX,
        Notation::SysML => motif_sysml::PREFIX,
        Notation::Bpmn => motif_bpmn::PREFIX,
        _ => return vec![],
    };
    let mut out = vec![];
    // Hints, both ways: into the core from the model's language, and out
    // of it into the notation's.
    let (reg, mut m) = mini(model);
    let mut concepts = vec![];
    if let Some(e) = &c.endpoints {
        for id in [&e.source, &e.target] {
            if let Ok(x) = model.get(actor, id) {
                concepts.push(x.clone());
            }
        }
    }
    concepts.push(c.clone());
    if m.apply(
        actor,
        concepts
            .into_iter()
            .map(|c| Command::Create(Box::new(c)))
            .collect(),
    )
    .is_ok()
    {
        let report = crate::translator(reg).translate(&m, actor, lang).report;
        for step in report.steps.iter().filter(|s| s.id == c.id) {
            if let motif_translate::StepKind::NeedsHint { default, options } = &step.kind {
                let mut parsed = vec![];
                let mut key = String::new();
                for o in options {
                    // "sysml:layer = logical (LogicalComponent)"
                    let Some((k, rest)) = o.split_once(" = ") else {
                        continue;
                    };
                    let (value, makes) = match rest.split_once(" (") {
                        Some((v, m)) => (v.trim(), m.trim_end_matches(')')),
                        None => (rest.trim(), ""),
                    };
                    key = k.trim().to_string();
                    parsed.push((
                        value.to_string(),
                        motif_render::type_words(&motif_core::t(makes)),
                    ));
                }
                if !key.is_empty() && !out.iter().any(|n: &Need| n.key == key) {
                    out.push(Need {
                        label: words_of_key(&key),
                        key,
                        default: motif_render::type_words(&motif_core::t(default)),
                        options: parsed,
                    });
                }
            }
        }
    }
    // What the notation prints that the element lacks.
    if notation == Notation::C4 && c.endpoints.is_none() {
        let native = native_type(notation, model, actor, c);
        let tech = native.as_ref().is_some_and(|t| {
            motif_c4::ELEMENTS
                .iter()
                .any(|e| e.0 == t.local_name() && e.4)
        });
        let has = |k: &str| {
            c.properties
                .iter()
                .any(|p| p.key.eq_ignore_ascii_case(k) && !p.value.trim().is_empty())
        };
        if tech && !has("technology") {
            out.push(Need {
                key: "Technology".into(),
                label: "Technology".into(),
                default: String::new(),
                options: vec![],
            });
        }
    }
    if matches!(notation, Notation::C4)
        && c.endpoints.is_none()
        && c.documentation.trim().is_empty()
    {
        out.push(Need {
            key: "documentation".into(),
            label: "Description".into(),
            default: String::new(),
            options: vec![],
        });
    }
    out
}

/// "sysml:layer" in words: "Layer".
fn words_of_key(key: &str) -> String {
    let local = key.rsplit(':').next().unwrap_or(key);
    let mut w = motif_render::type_words(&motif_core::t(local));
    if let Some(f) = w.get_mut(0..1) {
        f.make_ascii_uppercase();
    }
    w
}

fn ns_or(ends: &[Concept], id: &ObjectId) -> TypeRef {
    ends.iter()
        .find(|c| &c.id == id)
        .map(|c| c.ty.clone())
        .unwrap_or_else(|| motif_core::t("Element"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> (Model, Actor) {
        let a = Actor::person("t");
        let mut m = Model::new(Arc::new(motif_archimate::registry()));
        m.apply(
            &a,
            vec![
                Command::Create(Box::new(
                    Concept::element(motif_archimate::t("ApplicationComponent"), "Web")
                        .with_id("web"),
                )),
                Command::Create(Box::new(
                    Concept::element(motif_archimate::t("ApplicationComponent"), "Pay")
                        .with_id("pay"),
                )),
            ],
        )
        .unwrap();
        (m, a)
    }

    #[test]
    fn uml_palette_makes_archimate_that_reads_back_as_uml() {
        let (m, a) = model();
        let groups = element_choices(Notation::Uml, &m, &a).unwrap();
        let all: Vec<&Choice> = groups.iter().flat_map(|g| &g.choices).collect();
        assert!(all.len() > 10, "{}", all.len());
        let comp = all
            .iter()
            .find(|c| c.native == motif_uml::t("Component"))
            .unwrap();
        assert_eq!(comp.made.ty.package(), "archimate");
        // Every choice is typed in the model's language and allowed there.
        for c in &all {
            assert_eq!(c.made.ty.package(), "archimate", "{}", c.label);
        }
        // An actor made in UML is drawn as a UML actor again.
        let actor_choice = all
            .iter()
            .find(|c| c.native == motif_uml::t("Actor"))
            .unwrap();
        let (mut m2, _) = model();
        let mut made = actor_choice.made.clone();
        made.name = "Clerk".into();
        let id = made.id.clone();
        m2.apply(&a, vec![Command::Create(Box::new(made))]).unwrap();
        let reg = crate::registry_with(m2.registry());
        let back = crate::translator(reg).translate(&m2, &a, "uml");
        let c = back.concepts.iter().find(|c| c.id == id).unwrap();
        assert_eq!(c.ty, motif_uml::t("Actor"));
    }

    #[test]
    fn c4_asks_for_technology_and_description() {
        let (m, a) = model();
        let web = m.get(&a, &"web".into()).unwrap().clone();
        let n = needs(Notation::C4, &m, &a, &web);
        assert!(n.iter().any(|n| n.key == "documentation"), "{n:?}");
        let node = Concept::element(motif_archimate::t("Node"), "Server").with_id("srv");
        let mut m2 = m;
        m2.apply(&a, vec![Command::Create(Box::new(node.clone()))])
            .unwrap();
        let n = needs(Notation::C4, &m2, &a, &node);
        assert!(n.iter().any(|n| n.key == "Technology"), "{n:?}");
    }

    #[test]
    fn every_notation_offers_its_own_types() {
        let (m, a) = model();
        assert!(element_choices(Notation::Own, &m, &a).is_none());
        for n in [
            Notation::C4,
            Notation::SysML,
            Notation::Uml,
            Notation::Bpmn,
            Notation::Graffle,
        ] {
            let g = element_choices(n, &m, &a).unwrap();
            assert!(!g.is_empty(), "{n:?}");
        }
        let g = element_choices(Notation::Graffle, &m, &a).unwrap();
        let cyl = g[0]
            .choices
            .iter()
            .find(|c| c.label.starts_with("Cylinder"))
            .unwrap();
        assert!(cyl.look.iter().any(|p| p.value == "Cylinder"));
    }

    #[test]
    fn relationships_in_a_notation_are_legal_in_the_model() {
        let (m, a) = model();
        for n in [
            Notation::C4,
            Notation::Uml,
            Notation::SysML,
            Notation::Graffle,
        ] {
            let cs = relationship_choices(n, &m, &a, &"web".into(), &"pay".into()).unwrap();
            assert!(!cs.is_empty(), "{n:?} offers something");
            for c in cs {
                let e = c.made.endpoints.as_ref().unwrap();
                let (s, t) = (m.get(&a, &e.source).unwrap(), m.get(&a, &e.target).unwrap());
                assert!(m
                    .registry()
                    .allowed_relations(&s.ty, &t.ty)
                    .contains(&c.made.ty));
            }
        }
    }

    #[test]
    fn bpmn_palette_is_archimate_that_reads_back_as_bpmn() {
        let (mut m, a) = model();
        let groups = element_choices(Notation::Bpmn, &m, &a).unwrap();
        let all: Vec<&Choice> = groups.iter().flat_map(|g| &g.choices).collect();
        assert_eq!(all.len(), motif_bpmn::PALETTE.len());
        let mut made = vec![];
        for c in &all {
            assert_eq!(c.made.ty.package(), "archimate", "{}", c.label);
            let mut x = c.made.clone();
            x.name = c.label.clone();
            made.push(x);
        }
        let ids: Vec<(String, ObjectId)> = made
            .iter()
            .map(|c| (c.name.clone(), c.id.clone()))
            .collect();
        m.apply(
            &a,
            made.into_iter()
                .map(|c| Command::Create(Box::new(c)))
                .collect(),
        )
        .unwrap();
        // Every choice is drawn as what was chosen: type and kind.
        let reg = crate::registry_with(m.registry());
        let back = crate::translator(reg).translate(&m, &a, "bpmn");
        for (label, ty, n, k, v) in motif_bpmn::PALETTE
            .iter()
            .map(|p| (p.1, p.2, p.2, p.3, p.4))
        {
            let id = &ids.iter().find(|x| x.0 == label).unwrap().1;
            let c = back.concepts.iter().find(|c| &c.id == id).unwrap();
            assert_eq!(c.ty, motif_bpmn::t(ty), "{label} ({n})");
            if !k.is_empty() {
                assert_eq!(
                    c.attributes.get(k),
                    Some(&motif_meta::Value::String(v.into())),
                    "{label}"
                );
            }
        }
        let id = |n: &str| ids.iter().find(|x| x.0 == n).unwrap().1.clone();
        let offers = |s: &str, t: &str| {
            relationship_choices(Notation::Bpmn, &m, &a, &id(s), &id(t))
                .unwrap()
                .into_iter()
                .map(|c| c.label)
                .collect::<Vec<_>>()
        };
        assert!(offers("Start Event", "User Task").contains(&"Sequence Flow".to_string()));
        // Nothing flows into a start event or out of an end event.
        assert!(!offers("User Task", "Start Event").contains(&"Sequence Flow".to_string()));
        assert!(!offers("End Event", "User Task").contains(&"Sequence Flow".to_string()));
        assert!(offers("Pool", "Lane").contains(&"Has Lane".to_string()));
        assert!(offers("Lane", "Service Task").contains(&"In Lane".to_string()));
        assert!(offers("User Task", "Data Object").contains(&"Data Output".to_string()));
        assert!(offers("Data Store", "User Task").contains(&"Data Input".to_string()));
    }
}
