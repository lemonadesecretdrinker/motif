//! OWL and RDF in Turtle. Each type the model uses is an OWL class under
//! its supertypes from the metamodel, so the taxonomy goes across too. Each
//! element is an individual; each relationship is both a direct triple
//! (source, relation, target) and a resource of its own, so its name,
//! documentation and properties are kept.

use crate::{elements, motif_only, relationships, short, Report};
use motif_meta::TypeRef;
use motif_model::security::Actor;
use motif_model::Model;
use std::collections::BTreeSet;
use std::fmt::Write;

fn lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A local name Turtle accepts after a prefix.
fn local(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if !out
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
    {
        out.insert(0, '_');
    }
    out
}

fn class(t: &TypeRef) -> String {
    format!("{}:{}", local(t.package()), local(t.local_name()))
}

pub(crate) fn write(model: &Model, actor: &Actor) -> (String, Report) {
    let mut r = Report::default();
    let meta = model.meta();
    let mid = local(if meta.id.is_empty() {
        "model"
    } else {
        &meta.id
    });
    let mut s = String::new();
    let packages: BTreeSet<String> = model
        .registry()
        .packages()
        .map(|p| local(&p.prefix))
        .collect();
    s.push_str("@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .\n");
    s.push_str("@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n");
    s.push_str("@prefix owl: <http://www.w3.org/2002/07/owl#> .\n");
    s.push_str("@prefix dcterms: <http://purl.org/dc/terms/> .\n");
    s.push_str("@prefix motif: <urn:motif:vocabulary#> .\n");
    for p in &packages {
        let _ = writeln!(s, "@prefix {p}: <urn:motif:type:{p}#> .");
    }
    let _ = writeln!(s, "@prefix m: <urn:motif:model:{mid}#> .\n");

    let _ = writeln!(
        s,
        "<urn:motif:model:{mid}> a owl:Ontology ;\n  rdfs:label {} ;\n  dcterms:description {} .\n",
        lit(&meta.name),
        lit(&meta.purpose)
    );
    s.push_str("motif:source a owl:ObjectProperty .\nmotif:target a owl:ObjectProperty .\n");
    s.push_str("motif:property a owl:AnnotationProperty .\nmotif:key a owl:AnnotationProperty .\nmotif:value a owl:AnnotationProperty .\n\n");

    // Classes: every type used, and its supertypes.
    let used: BTreeSet<TypeRef> = model.visible(actor).map(|c| c.ty.clone()).collect();
    let mut classes: BTreeSet<TypeRef> = BTreeSet::new();
    for t in &used {
        classes.extend(model.registry().ancestry(t));
        classes.insert(t.clone());
    }
    let rel_types: BTreeSet<TypeRef> = relationships(model, actor).map(|c| c.ty.clone()).collect();
    for t in &classes {
        let is_rel = rel_types.contains(t);
        let _ = write!(s, "{} a owl:Class", class(t));
        if let Ok(ct) = model.registry().concept(t) {
            for parent in &ct.supertypes {
                let _ = write!(s, " ;\n  rdfs:subClassOf {}", class(parent));
            }
        }
        let _ = writeln!(s, " ;\n  rdfs:label {} .", lit(t.local_name()));
        if is_rel {
            let _ = writeln!(
                s,
                "{}_relation a owl:ObjectProperty ;\n  rdfs:label {} .",
                class(t),
                lit(short(t.local_name()))
            );
        }
    }
    s.push('\n');

    let props = |s: &mut String, ps: &[motif_model::Property]| {
        for p in ps {
            let _ = write!(
                s,
                " ;\n  motif:property [ motif:key {} ; motif:value {} ]",
                lit(&p.key),
                lit(&p.value)
            );
        }
    };

    for c in elements(model, actor) {
        let _ = write!(
            s,
            "m:{} a {} ;\n  rdfs:label {}",
            local(&c.id.0),
            class(&c.ty),
            lit(&c.name)
        );
        if !c.documentation.is_empty() {
            let _ = write!(s, " ;\n  dcterms:description {}", lit(&c.documentation));
        }
        attributes(&mut s, c);
        props(&mut s, &c.properties);
        s.push_str(" .\n");
        r.exact();
        motif_only(&mut r, model, actor, c);
    }
    s.push('\n');
    for c in relationships(model, actor) {
        let e = c.endpoints.as_ref().expect("relationship");
        let (src, tgt) = (local(&e.source.0), local(&e.target.0));
        let _ = writeln!(s, "m:{src} {}_relation m:{tgt} .", class(&c.ty));
        let _ = write!(
            s,
            "m:{} a {} ;\n  motif:source m:{src} ;\n  motif:target m:{tgt}",
            local(&c.id.0),
            class(&c.ty)
        );
        if !c.name.is_empty() {
            let _ = write!(s, " ;\n  rdfs:label {}", lit(&c.name));
        }
        if !c.documentation.is_empty() {
            let _ = write!(s, " ;\n  dcterms:description {}", lit(&c.documentation));
        }
        attributes(&mut s, c);
        props(&mut s, &c.properties);
        s.push_str(" .\n");
        r.exact();
        motif_only(&mut r, model, actor, c);
    }
    for v in model.visible_views(actor) {
        r.lose("RDF holds the meaning, not the diagrams", v.name.clone());
    }
    (s, r)
}

fn attributes(s: &mut String, c: &motif_model::Concept) {
    for (k, v) in &c.attributes {
        let v = match v {
            motif_meta::Value::String(x) => lit(x),
            motif_meta::Value::Integer(i) => i.to_string(),
            motif_meta::Value::Boolean(b) => b.to_string(),
        };
        let _ = write!(s, " ;\n  motif:{} {v}", local(k));
    }
}
