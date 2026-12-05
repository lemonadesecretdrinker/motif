//! Structurizr DSL, for C4 diagrams. C4 knows people and software
//! systems; actors and roles become people, applications and platforms
//! become software systems, tagged with their ArchiMate type. Relationships
//! between those are kept, labelled with their ArchiMate type or name.

use crate::{elements, label, motif_only, relationships, short, Report};
use motif_model::security::Actor;
use motif_model::{Model, ObjectId};
use std::collections::HashMap;
use std::fmt::Write;

fn kind(local: &str) -> Option<(&'static str, bool)> {
    Some(match local {
        "BusinessActor" => ("person", true),
        "BusinessRole" | "Stakeholder" => ("person", false),
        "ApplicationComponent" => ("softwareSystem", true),
        "ApplicationCollaboration" | "SystemSoftware" | "Node" | "Device" => {
            ("softwareSystem", false)
        }
        _ => return None,
    })
}

fn q(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', " ")
    )
}

pub(crate) fn write(model: &Model, actor: &Actor) -> (String, Report) {
    let mut r = Report::default();
    let meta = model.meta();
    let mut s = String::new();
    let name = if meta.name.is_empty() {
        "Model"
    } else {
        &meta.name
    };
    let _ = writeln!(s, "workspace {} {} {{", q(name), q(&meta.purpose));
    s.push_str("    model {\n");
    let mut ids: HashMap<ObjectId, String> = HashMap::new();
    for c in elements(model, actor) {
        let what = label(model, actor, c);
        let Some((kw, same)) = (c.ty.package() == "archimate")
            .then(|| kind(c.ty.local_name()))
            .flatten()
        else {
            r.lose("C4 holds only people and software systems", what);
            continue;
        };
        let id = format!("e{}", ids.len() + 1);
        let _ = writeln!(
            s,
            "        {id} = {kw} {} {} {{\n            tags {}\n        }}",
            q(&c.name),
            q(&c.documentation),
            q(c.ty.local_name())
        );
        if same {
            r.exact();
        } else {
            r.near(format!("written as a {kw}"), what);
        }
        motif_only(&mut r, model, actor, c);
        ids.insert(c.id.clone(), id);
    }
    for c in relationships(model, actor) {
        let e = c.endpoints.as_ref().expect("relationship");
        let (Some(a), Some(b)) = (ids.get(&e.source), ids.get(&e.target)) else {
            r.lose("one end has no place in C4", label(model, actor, c));
            continue;
        };
        let ty = short(c.ty.local_name());
        let words = if c.name.is_empty() {
            ty.to_string()
        } else {
            c.name.clone()
        };
        let _ = writeln!(
            s,
            "        {a} -> {b} {} {{\n            tags {}\n        }}",
            q(&words),
            q(ty)
        );
        r.near(
            "relationships become C4 \"uses\" lines, tagged with their ArchiMate type",
            label(model, actor, c),
        );
    }
    s.push_str("    }\n\n    views {\n        systemLandscape \"Landscape\" {\n            include *\n            autoLayout\n        }\n    }\n}\n");
    for v in model.visible_views(actor) {
        r.lose(
            "C4 draws its own views, so Motif's are not written",
            v.name.clone(),
        );
    }
    (s, r)
}
