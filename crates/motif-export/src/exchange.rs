//! The Open Group ArchiMate Model Exchange File Format (3.1).

use crate::{
    attr_bool, attr_str, elements, label, motif_only, relationships, short, xml_escape, Report,
};
use motif_model::security::Actor;
use motif_model::view::{Bounds, ViewConnection, ViewObject};
use motif_model::{Model, ObjectId, Property};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

const NS: &str = "http://www.opengroup.org/xsd/archimate/3.0/";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const SCHEMA: &str = "http://www.opengroup.org/xsd/archimate/3.0/ http://www.opengroup.org/xsd/archimate/3.1/archimate3_Diagram.xsd";

/// An identifier the format accepts (an XML NCName).
pub(crate) fn xid(id: &str) -> String {
    let ok_start = id
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    let clean: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if ok_start && clean == id {
        clean
    } else {
        format!("id-{clean}")
    }
}

struct Out {
    s: String,
    depth: usize,
}

impl Out {
    fn line(&mut self, text: &str) {
        for _ in 0..self.depth {
            self.s.push_str("  ");
        }
        self.s.push_str(text);
        self.s.push('\n');
    }

    fn open(&mut self, text: &str) {
        self.line(text);
        self.depth += 1;
    }

    fn close(&mut self, text: &str) {
        self.depth -= 1;
        self.line(text);
    }
}

fn props(o: &mut Out, ps: &[Property], defs: &BTreeMap<String, String>) {
    if ps.is_empty() {
        return;
    }
    o.open("<properties>");
    for p in ps {
        o.open(&format!(
            "<property propertyDefinitionRef=\"{}\">",
            defs[&p.key]
        ));
        o.line(&format!(
            "<value xml:lang=\"en\">{}</value>",
            xml_escape(&p.value)
        ));
        o.close("</property>");
    }
    o.close("</properties>");
}

fn named(o: &mut Out, name: &str, doc: &str) {
    o.line(&format!(
        "<name xml:lang=\"en\">{}</name>",
        xml_escape(name)
    ));
    if !doc.is_empty() {
        o.line(&format!(
            "<documentation xml:lang=\"en\">{}</documentation>",
            xml_escape(doc)
        ));
    }
}

fn size(b: Option<&Bounds>) -> (i32, i32, i32, i32) {
    let b = b.cloned().unwrap_or_default();
    let w = b.width.filter(|w| *w > 0).unwrap_or(120);
    let h = b.height.filter(|h| *h > 0).unwrap_or(55);
    (b.x.unwrap_or(0), b.y.unwrap_or(0), w, h)
}

pub(crate) fn write(model: &Model, actor: &Actor) -> (String, Report) {
    let mut r = Report::default();
    let meta = model.meta();

    // Property definitions: one per key used anywhere.
    let mut keys: Vec<&str> = meta.properties.iter().map(|p| p.key.as_str()).collect();
    for c in model.visible(actor) {
        keys.extend(c.properties.iter().map(|p| p.key.as_str()));
    }
    for v in model.visible_views(actor) {
        keys.extend(v.properties.iter().map(|p| p.key.as_str()));
    }
    let mut defs = BTreeMap::new();
    for k in keys {
        let n = defs.len() + 1;
        defs.entry(k.to_string())
            .or_insert_with(|| format!("propid-{n}"));
    }

    let mut o = Out {
        s: String::new(),
        depth: 0,
    };
    o.line("<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    o.open(&format!(
        "<model xmlns=\"{NS}\" xmlns:xsi=\"{XSI}\" xsi:schemaLocation=\"{SCHEMA}\" identifier=\"{}\">",
        xid(if meta.id.is_empty() { "model" } else { &meta.id })
    ));
    named(
        &mut o,
        if meta.name.is_empty() {
            "Model"
        } else {
            &meta.name
        },
        &meta.purpose,
    );
    props(&mut o, &meta.properties, &defs);

    // Elements.
    let mut written: HashSet<ObjectId> = HashSet::new();
    let mut body = Out {
        s: String::new(),
        depth: 2,
    };
    for c in elements(model, actor) {
        let name = label(model, actor, c);
        if c.ty.package() != "archimate" {
            r.lose("not an ArchiMate element", name);
            continue;
        }
        let ty = match c.ty.local_name() {
            "Junction" if attr_str(c, "type") == Some("or") => "OrJunction",
            "Junction" => "AndJunction",
            other => other,
        };
        body.open(&format!(
            "<element identifier=\"{}\" xsi:type=\"{ty}\">",
            xid(&c.id.0)
        ));
        named(&mut body, &c.name, &c.documentation);
        props(&mut body, &c.properties, &defs);
        body.close("</element>");
        if c.specialisation.is_some() {
            r.near(
                "specialisations are written as the plain ArchiMate type",
                name.clone(),
            );
        } else {
            r.exact();
        }
        motif_only(&mut r, model, actor, c);
        written.insert(c.id.clone());
    }
    if !body.s.is_empty() {
        o.open("<elements>");
        o.s.push_str(&body.s);
        o.close("</elements>");
    }

    // Relationships, in an order where each one's ends come first.
    let mut pending: Vec<_> = relationships(model, actor).collect();
    let mut body = Out {
        s: String::new(),
        depth: 2,
    };
    loop {
        let before = pending.len();
        pending.retain(|c| {
            let e = c.endpoints.as_ref().expect("relationship");
            if !(written.contains(&e.source) && written.contains(&e.target)) {
                return true;
            }
            let ty = short(c.ty.local_name());
            let mut extra = String::new();
            match ty {
                "Access" => {
                    let a = match attr_str(c, "accessType").unwrap_or("write") {
                        "read" => "Read",
                        "access" => "Access",
                        "readwrite" => "ReadWrite",
                        _ => "Write",
                    };
                    let _ = write!(extra, " accessType=\"{a}\"");
                }
                "Influence" => {
                    if let Some(s) = attr_str(c, "strength").filter(|s| !s.is_empty()) {
                        let _ = write!(extra, " modifier=\"{}\"", xml_escape(s));
                    }
                }
                "Association" if attr_bool(c, "directed") => extra.push_str(" isDirected=\"true\""),
                _ => {}
            }
            body.open(&format!(
                "<relationship identifier=\"{}\" source=\"{}\" target=\"{}\" xsi:type=\"{ty}\"{extra}>",
                xid(&c.id.0),
                xid(&e.source.0),
                xid(&e.target.0)
            ));
            if !c.name.is_empty() || !c.documentation.is_empty() {
                named(&mut body, &c.name, &c.documentation);
            }
            props(&mut body, &c.properties, &defs);
            body.close("</relationship>");
            r.exact();
            motif_only(&mut r, model, actor, c);
            written.insert(c.id.clone());
            false
        });
        if pending.len() == before {
            break;
        }
    }
    for c in pending {
        r.lose("one end was left out", label(model, actor, c));
    }
    if !body.s.is_empty() {
        o.open("<relationships>");
        o.s.push_str(&body.s);
        o.close("</relationships>");
    }

    if !defs.is_empty() {
        o.open("<propertyDefinitions>");
        for (k, id) in &defs {
            o.open(&format!(
                "<propertyDefinition identifier=\"{id}\" type=\"string\">"
            ));
            o.line(&format!("<name xml:lang=\"en\">{}</name>", xml_escape(k)));
            o.close("</propertyDefinition>");
        }
        o.close("</propertyDefinitions>");
    }

    // Views.
    let view_names: HashMap<ObjectId, String> = model
        .visible_views(actor)
        .map(|v| (v.id.clone(), v.name.clone()))
        .collect();
    let mut body = Out {
        s: String::new(),
        depth: 3,
    };
    for v in model.visible_views(actor) {
        if v.ty.package() != "archimate" {
            r.lose(
                "sketch and canvas views have no place in this format",
                v.name.clone(),
            );
            continue;
        }
        let vp = v
            .viewpoint
            .as_deref()
            // A framework viewpoint (naf:L2) is not one of ArchiMate's.
            .filter(|p| !p.contains(':'))
            .map(|p| format!(" viewpoint=\"{}\"", xml_escape(&viewpoint_name(p))))
            .unwrap_or_default();
        body.open(&format!(
            "<view identifier=\"{}\" xsi:type=\"Diagram\"{vp}>",
            xid(&v.id.0)
        ));
        named(&mut body, &v.name, &v.documentation);
        props(&mut body, &v.properties, &defs);
        // Shapes are nested with absolute positions; lines are listed after.
        let mut centres: HashMap<ObjectId, (i32, i32)> = HashMap::new();
        let mut lines: Vec<&ViewConnection> = vec![];
        for ch in &v.children {
            node(
                &mut body,
                &view_names,
                &mut r,
                ch,
                (0, 0),
                &written,
                &mut centres,
                &mut lines,
            );
        }
        let mut shown: HashSet<ObjectId> = centres.keys().cloned().collect();
        let mut i = 0;
        while i < lines.len() {
            let l = lines[i];
            i += 1;
            lines.extend(l.connections.iter());
            if !(shown.contains(&l.source) && shown.contains(&l.target)) {
                continue;
            }
            let rel = l
                .relationship
                .as_ref()
                .filter(|id| written.contains(id))
                .map(|id| format!(" relationshipRef=\"{}\"", xid(&id.0)));
            let ty = if rel.is_some() {
                "Relationship"
            } else {
                "Line"
            };
            body.open(&format!(
                "<connection identifier=\"{}\"{} xsi:type=\"{ty}\" source=\"{}\" target=\"{}\">",
                xid(&l.id.0),
                rel.unwrap_or_default(),
                xid(&l.source.0),
                xid(&l.target.0)
            ));
            if let Some((sx, sy)) = centres.get(&l.source).copied() {
                for b in &l.bendpoints {
                    body.line(&format!(
                        "<bendpoint x=\"{}\" y=\"{}\"/>",
                        sx + b.start_x.unwrap_or(0),
                        sy + b.start_y.unwrap_or(0)
                    ));
                }
            }
            body.close("</connection>");
            shown.insert(l.id.clone());
        }
        body.close("</view>");
    }
    if !body.s.is_empty() {
        o.open("<views>");
        o.open("<diagrams>");
        o.s.push_str(&body.s);
        o.close("</diagrams>");
        o.close("</views>");
    }
    o.close("</model>");
    (o.s, r)
}

/// The Exchange Format's viewpoint name for a Motif viewpoint id
/// (`application_cooperation` → `Application Cooperation`).
fn viewpoint_name(id: &str) -> String {
    id.split(['_', '-'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[allow(clippy::too_many_arguments)]
fn node<'a>(
    o: &mut Out,
    views: &HashMap<ObjectId, String>,
    r: &mut Report,
    n: &'a ViewObject,
    at: (i32, i32),
    written: &HashSet<ObjectId>,
    centres: &mut HashMap<ObjectId, (i32, i32)>,
    lines: &mut Vec<&'a ViewConnection>,
) {
    let (x, y, w, h) = size(n.bounds.as_ref());
    let (ax, ay) = (at.0 + x, at.1 + y);
    let pos = format!("x=\"{ax}\" y=\"{ay}\" w=\"{w}\" h=\"{h}\"");
    let id = xid(&n.id.0);
    match &n.concept {
        Some(c) if written.contains(c) => {
            o.open(&format!(
                "<node identifier=\"{id}\" elementRef=\"{}\" xsi:type=\"Element\" {pos}>",
                xid(&c.0)
            ));
        }
        Some(_) => return,
        None => {
            let text = match n.ty.local_name() {
                "Group" => n.name.clone(),
                "Note" => n.texts.get("content").cloned().unwrap_or_default(),
                _ => {
                    let text = n
                        .view_ref
                        .as_ref()
                        .and_then(|v| views.get(v))
                        .cloned()
                        .unwrap_or_else(|| n.name.clone());
                    r.near(
                        "links to other views and images are written as labels",
                        text.clone(),
                    );
                    text
                }
            };
            let kind = if n.ty.local_name() == "Group" {
                "Container"
            } else {
                "Label"
            };
            o.open(&format!(
                "<node identifier=\"{id}\" xsi:type=\"{kind}\" {pos}>"
            ));
            o.line(&format!(
                "<label xml:lang=\"en\">{}</label>",
                xml_escape(&text)
            ));
        }
    }
    centres.insert(n.id.clone(), (ax + w / 2, ay + h / 2));
    lines.extend(n.connections.iter());
    for ch in &n.children {
        node(o, views, r, ch, (ax, ay), written, centres, lines);
    }
    o.close("</node>");
}
