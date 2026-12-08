//! Archi's CSV format: `elements.csv`, `relations.csv` and `properties.csv`.
//! Archi's CSV import reads these back.

use crate::{elements, file_stem, has_detail, label, motif_only, relationships, File, Report};
use motif_model::security::Actor;
use motif_model::{Model, ObjectId};
use std::collections::HashSet;

fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn row(cells: &[&str]) -> String {
    let mut s = cells.iter().map(|c| q(c)).collect::<Vec<_>>().join(",");
    s.push_str("\r\n");
    s
}

pub(crate) fn write(model: &Model, actor: &Actor) -> (Vec<File>, Report) {
    let mut r = Report::default();
    let meta = model.meta();
    let model_id = if meta.id.is_empty() {
        "model"
    } else {
        meta.id.as_str()
    };
    let mut els = row(&["ID", "Type", "Name", "Documentation", "Specialization"]);
    els.push_str(&row(&[
        model_id,
        "ArchimateModel",
        &meta.name,
        &meta.purpose,
        "",
    ]));
    let mut rels = row(&[
        "ID",
        "Type",
        "Name",
        "Documentation",
        "Source",
        "Target",
        "Specialization",
    ]);
    let mut props = row(&["ID", "Key", "Value"]);
    for p in &meta.properties {
        props.push_str(&row(&[model_id, &p.key, &p.value]));
    }
    let mut written: HashSet<&ObjectId> = HashSet::new();
    for c in elements(model, actor) {
        if c.ty.package() != "archimate" {
            r.lose("not an ArchiMate element", label(model, actor, c));
            continue;
        }
        let spec = c.specialisation.as_deref().unwrap_or("");
        els.push_str(&row(&[
            &c.id.0,
            c.ty.local_name(),
            &c.name,
            &c.documentation,
            spec,
        ]));
        for p in &c.properties {
            props.push_str(&row(&[&c.id.0, &p.key, &p.value]));
        }
        if c.ty.local_name() == "Junction" && c.attributes.contains_key("type") {
            r.near(
                "CSV does not say whether a junction is And or Or",
                label(model, actor, c),
            );
        } else {
            r.exact();
        }
        motif_only(&mut r, model, actor, c);
        written.insert(&c.id);
    }
    written.extend(relationships(model, actor).map(|c| &c.id));
    for c in relationships(model, actor) {
        let e = c.endpoints.as_ref().expect("relationship");
        if !written.contains(&e.source) || !written.contains(&e.target) {
            r.lose("one end was left out", label(model, actor, c));
            continue;
        }
        let spec = c.specialisation.as_deref().unwrap_or("");
        rels.push_str(&row(&[
            &c.id.0,
            c.ty.local_name(),
            &c.name,
            &c.documentation,
            &e.source.0,
            &e.target.0,
            spec,
        ]));
        for p in &c.properties {
            props.push_str(&row(&[&c.id.0, &p.key, &p.value]));
        }
        if !has_detail(c) {
            r.exact();
        } else {
            r.near(
                "CSV has no column for access type, strength or direction",
                label(model, actor, c),
            );
        }
        motif_only(&mut r, model, actor, c);
    }
    let views: Vec<String> = model.visible_views(actor).map(|v| v.name.clone()).collect();
    for v in views {
        r.lose("CSV holds no views", v);
    }
    let stem = file_stem(&meta.name);
    let file = |what: &str, text: String| File {
        name: format!("{stem}-{what}.csv"),
        bytes: text.into_bytes(),
    };
    (
        vec![
            file("elements", els),
            file("relations", rels),
            file("properties", props),
        ],
        r,
    )
}
