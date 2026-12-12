//! Ontologies as OWL 2 and SKOS, in Turtle, out of the model and back in.
//!
//! **Out**: every element chosen becomes an OWL class placed under its core
//! concept (`rdfs:subClassOf core:Information`), with its label, definition,
//! language type, specialisation and framework concept. Terms (anything that
//! means `core:Term`) become SKOS concepts in one scheme instead. Kind-of
//! relationships become `rdfs:subClassOf` (or `skos:broader` between terms),
//! part-of becomes an existential restriction on `motif:hasPart` or
//! `motif:groups`, named associations become object properties with domain
//! and range, and `attr:` properties become datatype properties. The core
//! itself is imported (`urn:motif:core`), so a reasoner sees the whole stack.
//!
//! **In**: OWL classes and SKOS concepts become typed elements. The type is
//! the saved `motif:type` if there is one, else the ArchiMate type that best
//! carries the core concept the class is placed under, else an information
//! element (classes) or a term (SKOS concepts). Relationships the
//! metamodel does not allow are left out and reported, never forced.

use crate::{aliases, attributes, Family, Lexicon, ALIAS_KEY, ATTR_PREFIX};
use motif_meta::TypeRef;
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model, ObjectId, Property};
use oxrdf::{Subject, Term};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;

pub const OWL: &str = "http://www.w3.org/2002/07/owl#";
pub const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
pub const SKOS: &str = "http://www.w3.org/2004/02/skos/core#";
pub const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
pub const CORE: &str = "urn:motif:core#";
pub const MOTIF: &str = "urn:motif:vocab#";

/// The namespace of one model's classes.
pub fn model_namespace(model: &Model) -> String {
    let id = if model.meta().id.is_empty() {
        "model"
    } else {
        model.meta().id.as_str()
    };
    format!("urn:motif:model:{id}#")
}

fn lit(s: &str) -> String {
    let mut o = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn local_ok(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn iri(prefix: &str, ns: &str, local: &str) -> String {
    if local_ok(local) {
        format!("{prefix}:{local}")
    } else {
        format!("<{ns}{}>", local.replace(['<', '>', ' ', '"'], "_"))
    }
}

fn camel(s: &str) -> String {
    let mut out = String::new();
    for (i, w) in s
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .enumerate()
    {
        let w = w.to_lowercase();
        if i == 0 {
            out.push_str(&w);
        } else {
            let mut cs = w.chars();
            if let Some(f) = cs.next() {
                out.extend(f.to_uppercase());
                out.push_str(cs.as_str());
            }
        }
    }
    if out.is_empty() {
        "relatedTo".into()
    } else {
        out
    }
}

/// What [`write`] wrote, for a report.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    pub classes: usize,
    pub terms: usize,
    pub object_properties: usize,
    pub datatype_properties: usize,
}

/// Write the elements `select` picks as an OWL 2 ontology with a SKOS
/// vocabulary, in Turtle.
pub fn write(
    model: &Model,
    actor: &Actor,
    lexicon: &Lexicon,
    select: impl Fn(&Concept) -> bool,
) -> (String, Written) {
    let ns = model_namespace(model);
    let m = |id: &ObjectId| iri("m", &ns, &id.0);
    let mut o = String::new();
    let mut w = Written::default();
    let _ = writeln!(
        o,
        "# Written by Motif from the model \u{201c}{}\u{201d}. Every class sits under its Motif core concept.",
        model.meta().name
    );
    for (p, n) in [
        ("m", ns.as_str()),
        ("core", CORE),
        ("motif", MOTIF),
        ("owl", OWL),
        ("rdf", RDF),
        ("rdfs", RDFS),
        ("skos", SKOS),
        ("xsd", XSD),
    ] {
        let _ = writeln!(o, "@prefix {p}: <{n}> .");
    }
    let onto = ns.trim_end_matches('#');
    let _ = writeln!(
        o,
        "\n<{onto}> a owl:Ontology ;\n    rdfs:label {} ;\n    owl:imports <urn:motif:core> .",
        lit(&model.meta().name)
    );
    let _ = writeln!(
        o,
        "\nmotif:hasPart a owl:ObjectProperty ; rdfs:label \"has part\" ; rdfs:comment \"Composition: the part has one whole\" .\n\
motif:groups a owl:ObjectProperty ; rdfs:label \"groups\" ; rdfs:comment \"Aggregation: the member may be in several groups\" .\n\
motif:realises a owl:AnnotationProperty ; rdfs:label \"realises\" .\n\
motif:classifiedBy a owl:AnnotationProperty ; rdfs:label \"classified by\" .\n\
motif:type a owl:AnnotationProperty ; rdfs:label \"language type\" .\n\
motif:specialisation a owl:AnnotationProperty ; rdfs:label \"specialisation\" .\n\
motif:framework a owl:AnnotationProperty ; rdfs:label \"framework concept\" .\n\
motif:level a owl:AnnotationProperty ; rdfs:label \"level\" .\n\
m:vocabulary a skos:ConceptScheme ; rdfs:label {} .",
        lit(&format!("{} vocabulary", model.meta().name))
    );
    let chosen: Vec<&Concept> = model
        .visible(actor)
        .filter(|c| c.endpoints.is_none() && select(c))
        .collect();
    let ids: HashSet<&ObjectId> = chosen.iter().map(|c| &c.id).collect();
    let terms: HashSet<&ObjectId> = chosen
        .iter()
        .filter(|c| lexicon.is_term(model, c))
        .map(|c| &c.id)
        .collect();
    let spec_name = |c: &Concept| {
        c.specialisation.as_ref().map(|id| {
            model
                .meta()
                .specialisations
                .iter()
                .find(|s| &s.id == id)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| id.clone())
        })
    };
    // Statements gathered per subject, so each subject is written once.
    let mut extra: BTreeMap<ObjectId, Vec<String>> = BTreeMap::new();
    let mut props = String::new();
    for r in model.visible(actor) {
        let Some(e) = &r.endpoints else { continue };
        let (s, t) = (&e.source, &e.target);
        let s_in = ids.contains(s);
        let t_in = ids.contains(t);
        let both_terms = terms.contains(s) && terms.contains(t);
        match Family::of(&r.ty) {
            Family::KindOf if s_in && t_in => {
                let p = if both_terms {
                    "skos:broader"
                } else {
                    "rdfs:subClassOf"
                };
                extra
                    .entry(s.clone())
                    .or_default()
                    .push(format!("{p} {}", m(t)));
            }
            f @ (Family::Composition | Family::Aggregation) if s_in && t_in => {
                if both_terms {
                    extra
                        .entry(t.clone())
                        .or_default()
                        .push(format!("skos:broader {}", m(s)));
                } else {
                    let p = if f == Family::Composition {
                        "motif:hasPart"
                    } else {
                        "motif:groups"
                    };
                    extra.entry(s.clone()).or_default().push(format!(
                        "rdfs:subClassOf [ a owl:Restriction ; owl:onProperty {p} ; owl:someValuesFrom {} ]",
                        m(t)
                    ));
                }
            }
            Family::Realisation if s_in && t_in => {
                extra
                    .entry(s.clone())
                    .or_default()
                    .push(format!("motif:realises {}", m(t)));
            }
            Family::Association if s_in && t_in => {
                if both_terms {
                    extra
                        .entry(s.clone())
                        .or_default()
                        .push(format!("skos:related {}", m(t)));
                } else if terms.contains(s) {
                    extra
                        .entry(t.clone())
                        .or_default()
                        .push(format!("motif:classifiedBy {}", m(s)));
                } else if terms.contains(t) {
                    extra
                        .entry(s.clone())
                        .or_default()
                        .push(format!("motif:classifiedBy {}", m(t)));
                } else {
                    let label = if r.name.trim().is_empty() {
                        "related to".to_string()
                    } else {
                        r.name.trim().to_string()
                    };
                    let p = iri("m", &ns, &format!("{}-{}", s.0, camel(&label)));
                    let _ = writeln!(
                        props,
                        "\n{p} a owl:ObjectProperty ;\n    rdfs:label {} ;\n    rdfs:domain {} ;\n    rdfs:range {} ;\n    motif:type {} .",
                        lit(&label),
                        m(s),
                        m(t),
                        lit(r.ty.as_str())
                    );
                    w.object_properties += 1;
                }
            }
            _ => {}
        }
    }
    for c in &chosen {
        let placing = lexicon.place(model, c);
        let is_term = terms.contains(&c.id);
        let mut st: Vec<String> = vec![];
        if is_term {
            st.push("a skos:Concept".into());
            st.push("skos:inScheme m:vocabulary".into());
            st.push(format!("skos:prefLabel {}", lit(&c.name)));
            for a in aliases(c) {
                st.push(format!("skos:altLabel {}", lit(&a)));
            }
            if !c.documentation.trim().is_empty() {
                st.push(format!("skos:definition {}", lit(c.documentation.trim())));
            }
            w.terms += 1;
        } else {
            st.push("a owl:Class".into());
            st.push(format!("rdfs:label {}", lit(&c.name)));
            if let Some(core) = &placing.core {
                st.push(format!(
                    "rdfs:subClassOf {}",
                    iri("core", CORE, core.local_name())
                ));
            }
            for a in aliases(c) {
                st.push(format!("skos:altLabel {}", lit(&a)));
            }
            if !c.documentation.trim().is_empty() {
                st.push(format!("skos:definition {}", lit(c.documentation.trim())));
            }
            w.classes += 1;
        }
        st.push(format!("motif:type {}", lit(c.ty.as_str())));
        if let Some(s) = spec_name(c) {
            st.push(format!("motif:specialisation {}", lit(&s)));
        }
        if let Some(f) = &placing.framework {
            st.push(format!("motif:framework {}", lit(f)));
        }
        if let Some(l) = placing.level {
            st.push(format!("motif:level {}", lit(l.as_str())));
        }
        st.extend(extra.remove(&c.id).unwrap_or_default());
        let _ = writeln!(o, "\n{} {} .", m(&c.id), st.join(" ;\n    "));
        for (name, dt) in attributes(c) {
            let p = format!("{}-{}", c.id.0, camel(&name));
            let range = if dt.contains(':') {
                dt.clone()
            } else {
                format!("xsd:{dt}")
            };
            let _ = writeln!(
                props,
                "\n{} a owl:DatatypeProperty ;\n    rdfs:label {} ;\n    rdfs:domain {} ;\n    rdfs:range {range} .",
                iri("m", &ns, &p),
                lit(&name),
                m(&c.id)
            );
            w.datatype_properties += 1;
        }
    }
    o.push_str(&props);
    (o, w)
}

/// What [`read`] made of a Turtle file.
#[derive(Debug, Default)]
pub struct Imported {
    /// Commands to apply to the model: new elements, then relationships.
    pub commands: Vec<Command>,
    /// One line per class, term or link that was left out, and why.
    pub report: Vec<String>,
    pub elements: usize,
    pub relationships: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum OwlError {
    #[error("Turtle: {0}")]
    Syntax(String),
}

fn subject_key(s: &Subject) -> Option<String> {
    match s {
        Subject::NamedNode(n) => Some(n.as_str().to_string()),
        Subject::BlankNode(b) => Some(format!("_:{}", b.as_str())),
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

fn term_key(t: &Term) -> Option<String> {
    match t {
        Term::NamedNode(n) => Some(n.as_str().to_string()),
        Term::BlankNode(b) => Some(format!("_:{}", b.as_str())),
        Term::Literal(l) => Some(l.value().to_string()),
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

fn local_of(iri: &str) -> &str {
    iri.rsplit(['#', '/', ':']).next().unwrap_or(iri)
}

/// Read OWL classes and SKOS concepts from Turtle into commands that add
/// them to `model` as typed elements. Elements already in the model with
/// the same id are left alone, so reading the same file twice adds nothing.
pub fn read(
    model: &Model,
    actor: &Actor,
    lexicon: &Lexicon,
    turtle: &str,
) -> Result<Imported, OwlError> {
    let mut by: HashMap<String, Vec<(String, String)>> = HashMap::new();
    let mut order: Vec<String> = vec![];
    for t in oxttl::TurtleParser::new().for_slice(turtle.as_bytes()) {
        let t = t.map_err(|e| OwlError::Syntax(e.to_string()))?;
        let (Some(s), Some(o)) = (subject_key(&t.subject), term_key(&t.object)) else {
            continue;
        };
        if !by.contains_key(&s) {
            order.push(s.clone());
        }
        by.entry(s)
            .or_default()
            .push((t.predicate.as_str().to_string(), o));
    }
    let get = |s: &str, p: &str| -> Vec<String> {
        by.get(s)
            .map(|v| {
                v.iter()
                    .filter(|(pp, _)| pp == p)
                    .map(|(_, o)| o.clone())
                    .collect()
            })
            .unwrap_or_default()
    };
    let one = |s: &str, p: &str| get(s, p).into_iter().next();
    let a = format!("{RDF}type");
    let is = |s: &str, class: &str| get(s, &a).iter().any(|o| o == class);
    let owl_class = format!("{OWL}Class");
    let skos_concept = format!("{SKOS}Concept");
    let registry = model.registry();
    let mut out = Imported::default();
    let naf = motif_framework::naf();
    let mut meta = model.meta().clone();
    let installed = naf.install(&mut meta) > 0;
    let spec_id = |ty: &TypeRef, name: &str| -> Option<String> {
        meta.specialisations
            .iter()
            .find(|s| s.name == name && &s.concept_type == ty)
            .map(|s| s.id.clone())
    };
    // The ArchiMate type that best carries a core concept.
    let carrier = |core: &str| -> Option<TypeRef> {
        let core = TypeRef::new("core", core);
        lexicon
            .tables()
            .iter()
            .filter(|t| t.language == "archimate")
            .flat_map(|t| t.inbound(&core))
            .map(|m| m.language_type.clone())
            .find(|t| {
                registry
                    .instantiable(t, motif_meta::ConceptKind::Element)
                    .is_ok()
            })
    };
    let mut iri_to_id: HashMap<String, ObjectId> = HashMap::new();
    let existing: HashSet<ObjectId> = model.visible(actor).map(|c| c.id.clone()).collect();
    let mut creates = vec![];
    for s in &order {
        let class = is(s, &owl_class);
        let concept = is(s, &skos_concept);
        if !(class || concept) || s.starts_with("_:") || s.starts_with(CORE) {
            continue;
        }
        let local = local_of(s).to_string();
        let id = if local.starts_with("id-") || s.contains("urn:motif:model:") {
            ObjectId(local.clone())
        } else {
            ObjectId(format!("onto-{}", crate::normal(&local).replace(' ', "-")))
        };
        iri_to_id.insert(s.clone(), id.clone());
        if existing.contains(&id) {
            continue;
        }
        let name = one(s, &format!("{SKOS}prefLabel"))
            .or_else(|| one(s, &format!("{RDFS}label")))
            .unwrap_or_else(|| crate::split_camel(&local));
        let saved = one(s, &format!("{MOTIF}type")).and_then(|t| TypeRef::parse(&t).ok());
        let core = get(s, &format!("{RDFS}subClassOf"))
            .into_iter()
            .find_map(|p| p.strip_prefix(CORE).map(str::to_string));
        let spec = one(s, &format!("{MOTIF}specialisation"));
        let (ty, spec) = match saved.filter(|t| {
            registry
                .instantiable(t, motif_meta::ConceptKind::Element)
                .is_ok()
        }) {
            Some(t) => (t, spec),
            None if concept => (
                TypeRef::new("archimate", "Meaning"),
                Some("Term".to_string()),
            ),
            None => match core.as_deref().and_then(carrier) {
                Some(t) => (t, None),
                None => (
                    TypeRef::new("archimate", "BusinessObject"),
                    Some("Information Element".to_string()),
                ),
            },
        };
        let mut c = Concept::element(ty.clone(), name).with_id(id.clone());
        c.documentation = one(s, &format!("{SKOS}definition"))
            .or_else(|| one(s, &format!("{RDFS}comment")))
            .unwrap_or_default();
        c.specialisation = spec.as_deref().and_then(|n| spec_id(&ty, n));
        let alts = get(s, &format!("{SKOS}altLabel"));
        if !alts.is_empty() {
            c.properties.push(Property {
                key: ALIAS_KEY.into(),
                value: alts.join(", "),
            });
        }
        // A core concept the type does not carry is kept as a hint.
        let placed = lexicon.place(model, &c).core;
        if let Some(core) = core
            .as_ref()
            .filter(|k| placed.as_ref().map(|t| t.local_name()) != Some(k.as_str()))
        {
            c.properties.push(Property {
                key: motif_core::CORE_KEY.into(),
                value: format!("core:{core}"),
            });
        }
        creates.push(c);
    }
    // Datatype properties become attributes on their domain.
    for s in &order {
        if !is(s, &format!("{OWL}DatatypeProperty")) {
            continue;
        }
        let (Some(domain), Some(label)) = (
            one(s, &format!("{RDFS}domain")),
            one(s, &format!("{RDFS}label")).or_else(|| Some(local_of(s).to_string())),
        ) else {
            continue;
        };
        let range = one(s, &format!("{RDFS}range"))
            .map(|r| r.strip_prefix(XSD).map(str::to_string).unwrap_or(r))
            .unwrap_or_else(|| "string".into());
        if let Some(c) = iri_to_id
            .get(&domain)
            .and_then(|id| creates.iter_mut().find(|c| &c.id == id))
        {
            c.properties.push(Property {
                key: format!("{ATTR_PREFIX}{label}"),
                value: range,
            });
        }
    }
    out.elements = creates.len();
    let types: HashMap<ObjectId, TypeRef> = model
        .visible(actor)
        .map(|c| (c.id.clone(), c.ty.clone()))
        .chain(creates.iter().map(|c| (c.id.clone(), c.ty.clone())))
        .collect();
    let mut rels: Vec<Concept> = vec![];
    let mut seen: HashSet<(ObjectId, String, ObjectId)> = model
        .visible(actor)
        .filter_map(|r| {
            r.endpoints.as_ref().map(|e| {
                (
                    e.source.clone(),
                    r.ty.local_name().to_string(),
                    e.target.clone(),
                )
            })
        })
        .collect();
    let mut relate = |rel: &str, s: &ObjectId, t: &ObjectId, name: &str, out: &mut Imported| {
        let ty = TypeRef::new("archimate", &format!("{rel}Relationship"));
        let (Some(st), Some(tt)) = (types.get(s), types.get(t)) else {
            return;
        };
        if !seen.insert((s.clone(), ty.local_name().to_string(), t.clone())) {
            return;
        }
        if registry.check_relationship(&ty, st, tt).is_err() {
            out.report.push(format!(
                "left out: {rel} from {} to {} (ArchiMate does not allow it between {} and {})",
                s.0,
                t.0,
                st.local_name(),
                tt.local_name()
            ));
            return;
        }
        let mut r = Concept::relationship(ty, s.clone(), t.clone()).with_id(format!(
            "{}--{}--{}",
            s.0,
            rel.to_lowercase(),
            t.0
        ));
        r.name = name.into();
        rels.push(r);
    };
    for s in &order {
        let Some(sid) = iri_to_id.get(s).cloned() else {
            continue;
        };
        for p in get(s, &format!("{RDFS}subClassOf")) {
            if let Some(t) = iri_to_id.get(&p) {
                relate("Specialization", &sid, t, "", &mut out);
            } else if p.starts_with("_:") {
                let on = one(&p, &format!("{OWL}onProperty")).unwrap_or_default();
                let Some(part) = one(&p, &format!("{OWL}someValuesFrom")) else {
                    continue;
                };
                let Some(t) = iri_to_id.get(&part) else {
                    continue;
                };
                let rel = if on.ends_with("groups") {
                    "Aggregation"
                } else {
                    "Composition"
                };
                relate(rel, &sid, t, "", &mut out);
            }
        }
        for p in get(s, &format!("{SKOS}broader")) {
            if let Some(t) = iri_to_id.get(&p) {
                relate("Specialization", &sid, t, "", &mut out);
            }
        }
        for p in get(s, &format!("{SKOS}narrower")) {
            if let Some(t) = iri_to_id.get(&p) {
                relate("Specialization", t, &sid, "", &mut out);
            }
        }
        for p in get(s, &format!("{SKOS}related")) {
            if let Some(t) = iri_to_id.get(&p) {
                relate("Association", &sid, t, "", &mut out);
            }
        }
        for p in get(s, &format!("{MOTIF}classifiedBy")) {
            if let Some(t) = iri_to_id.get(&p) {
                relate("Association", t, &sid, "classifies", &mut out);
            }
        }
        for p in get(s, &format!("{MOTIF}realises")) {
            if let Some(t) = iri_to_id.get(&p) {
                relate("Realization", &sid, t, "", &mut out);
            }
        }
    }
    for s in &order {
        if !is(s, &format!("{OWL}ObjectProperty")) {
            continue;
        }
        let (Some(d), Some(r)) = (
            one(s, &format!("{RDFS}domain")).and_then(|d| iri_to_id.get(&d).cloned()),
            one(s, &format!("{RDFS}range")).and_then(|r| iri_to_id.get(&r).cloned()),
        ) else {
            continue;
        };
        let label = one(s, &format!("{RDFS}label")).unwrap_or_else(|| local_of(s).to_string());
        relate("Association", &d, &r, &label, &mut out);
    }
    out.relationships = rels.len();
    if installed && out.elements > 0 {
        out.commands.push(Command::SetMeta(Box::new(meta.clone())));
    }
    out.commands
        .extend(creates.into_iter().map(|c| Command::Create(Box::new(c))));
    out.commands
        .extend(rels.into_iter().map(|c| Command::Create(Box::new(c))));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_model::{registry, sample};

    fn info(model: &Model, c: &Concept) -> bool {
        let naf = motif_framework::naf();
        matches!(
            naf.concept_of(model.meta(), c).map(|f| f.id.as_str()),
            Some("InformationElement" | "Term" | "DataEntity")
        )
    }

    #[test]
    fn information_model_writes_as_owl_and_skos() {
        let (m, a) = sample();
        let (ttl, w) = write(&m, &a, &Lexicon::default(), |c| info(&m, c));
        assert_eq!(w.terms, 4, "{ttl}");
        assert!(w.classes >= 7, "{ttl}");
        assert!(ttl.contains("rdfs:subClassOf core:Information"), "{ttl}");
        assert!(ttl.contains("skos:altLabel \"Survivor\""), "{ttl}");
        assert!(ttl.contains("motif:hasPart"), "{ttl}");
        assert!(ttl.contains("rdfs:label \"locates\""), "{ttl}");
        assert!(ttl.contains("rdfs:range xsd:integer"), "{ttl}");
        // It parses as Turtle.
        let n = oxttl::TurtleParser::new()
            .for_slice(ttl.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
            .len();
        assert!(n > 80);
    }

    #[test]
    fn owl_reads_back_into_an_empty_model_with_the_same_shape() {
        let (m, a) = sample();
        let lex = Lexicon::default();
        let (ttl, _) = write(&m, &a, &lex, |c| info(&m, c));
        let mut fresh = Model::new(registry());
        let got = read(&fresh, &a, &lex, &ttl).unwrap();
        assert!(got.report.is_empty(), "{:?}", got.report);
        fresh.apply(&a, got.commands).unwrap();
        let (again, _) = write(&fresh, &a, &lex, |c| info(&fresh, c));
        let lines = |s: &str| {
            let mut v: Vec<String> = s
                .lines()
                .filter(|l| {
                    !l.starts_with('@')
                        && !l.starts_with('#')
                        && !l.contains("owl:Ontology")
                        && !l.contains("rdfs:label \"Maritime")
                })
                .map(str::to_string)
                .collect();
            v.sort();
            v
        };
        let (a1, a2) = (lines(&ttl), lines(&again));
        let missing: Vec<_> = a1.iter().filter(|l| !a2.contains(l)).collect();
        assert!(missing.is_empty(), "lost on the way back: {missing:#?}");
    }

    #[test]
    fn plain_owl_lands_on_archimate_types_by_core_concept() {
        let a = Actor::person("t");
        let m = Model::new(registry());
        let ttl = r#"
@prefix ex: <http://example.org/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .
@prefix core: <urn:motif:core#> .
ex:Vessel a owl:Class ; rdfs:label "Vessel" ; rdfs:comment "Anything that floats and carries people." .
ex:Lifeboat a owl:Class ; rdfs:subClassOf ex:Vessel .
ex:Patrol a owl:Class ; rdfs:subClassOf core:Capability ; rdfs:label "Patrol" .
ex:Mayday a skos:Concept ; skos:prefLabel "Mayday" ; skos:broader ex:Distress .
ex:Distress a skos:Concept ; skos:prefLabel "Distress" .
"#;
        let got = read(&m, &a, &Lexicon::default(), ttl).unwrap();
        let mut m = m;
        m.apply(&a, got.commands).unwrap();
        let ty = |n: &str| {
            m.visible(&a)
                .find(|c| c.name == n)
                .map(|c| c.ty.local_name().to_string())
                .unwrap()
        };
        assert_eq!(ty("Vessel"), "BusinessObject");
        assert_eq!(ty("Lifeboat"), "BusinessObject");
        assert_eq!(ty("Patrol"), "Capability");
        assert_eq!(ty("Mayday"), "Meaning");
        assert_eq!(got.relationships, 2);
    }
}
