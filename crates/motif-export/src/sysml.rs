//! SysML v2 textual notation. ArchiMate's structure becomes parts, its
//! behaviour actions, its passive objects items, requirements and
//! constraints requirements, and motivation concerns. Relationships become
//! dependencies that name their ArchiMate type. Every element gets a short
//! name (`<e1>`) so that names that repeat stay unambiguous.

use crate::{elements, label, motif_only, relationships, short, Report};
use motif_model::security::Actor;
use motif_model::{Model, ObjectId};
use std::collections::HashMap;
use std::fmt::Write;

/// The SysML v2 keyword for an ArchiMate element type, and whether the
/// meaning is the same (true) or only the nearest (false). None: no place.
pub(crate) fn keyword(local: &str) -> Option<(&'static str, bool)> {
    Some(match local {
        "ApplicationComponent"
        | "Node"
        | "Device"
        | "SystemSoftware"
        | "Equipment"
        | "Facility" => ("part", true),
        "BusinessActor"
        | "BusinessRole"
        | "BusinessCollaboration"
        | "ApplicationCollaboration"
        | "TechnologyCollaboration"
        | "BusinessInterface"
        | "ApplicationInterface"
        | "TechnologyInterface"
        | "Path"
        | "CommunicationNetwork"
        | "DistributionNetwork"
        | "Location"
        | "Resource"
        | "Stakeholder" => ("part", false),
        "BusinessProcess"
        | "BusinessFunction"
        | "ApplicationProcess"
        | "ApplicationFunction"
        | "TechnologyProcess"
        | "TechnologyFunction" => ("action", true),
        "BusinessInteraction"
        | "ApplicationInteraction"
        | "TechnologyInteraction"
        | "BusinessEvent"
        | "ApplicationEvent"
        | "TechnologyEvent"
        | "BusinessService"
        | "ApplicationService"
        | "TechnologyService"
        | "ValueStream"
        | "Capability"
        | "CourseOfAction"
        | "WorkPackage"
        | "ImplementationEvent" => ("action", false),
        "BusinessObject" | "DataObject" | "Artifact" | "Material" => ("item", true),
        "Contract" | "Representation" | "Product" | "Deliverable" => ("item", false),
        "Requirement" | "Constraint" => ("requirement", true),
        "Goal" | "Outcome" | "Driver" | "Assessment" | "Principle" | "Meaning" | "Value" => {
            ("concern", false)
        }
        "Plateau" => ("occurrence", false),
        _ => return None,
    })
}

fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn doc(s: &str) -> String {
    s.replace("*/", "* /")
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
    let _ = writeln!(s, "package {} {{", quoted(name));
    if !meta.purpose.is_empty() {
        let _ = writeln!(s, "    doc /* {} */", doc(&meta.purpose));
    }
    let mut short_names: HashMap<ObjectId, String> = HashMap::new();
    for c in elements(model, actor) {
        let what = label(model, actor, c);
        let Some((kw, same)) = (c.ty.package() == "archimate")
            .then(|| keyword(c.ty.local_name()))
            .flatten()
        else {
            r.lose(
                "SysML v2 has nothing like it (junctions, groupings, gaps)",
                what,
            );
            continue;
        };
        let id = format!("e{}", short_names.len() + 1);
        let _ = write!(s, "\n    {kw} <{id}> {}", quoted(&c.name));
        let mut body = vec![format!("doc /* ArchiMate {} */", c.ty.local_name())];
        if !c.documentation.is_empty() {
            body.push(format!("doc /* {} */", doc(&c.documentation)));
        }
        let _ = writeln!(s, " {{");
        for b in body {
            let _ = writeln!(s, "        {b}");
        }
        let _ = writeln!(s, "    }}");
        if same {
            r.exact();
        } else {
            r.near(
                format!("written as the nearest SysML kind ({kw})"),
                what.clone(),
            );
        }
        if !c.properties.is_empty() {
            r.lose("properties are not written", what);
        }
        motif_only(&mut r, model, actor, c);
        short_names.insert(c.id.clone(), id);
    }
    let mut n = 0;
    for c in relationships(model, actor) {
        let e = c.endpoints.as_ref().expect("relationship");
        let (Some(a), Some(b)) = (short_names.get(&e.source), short_names.get(&e.target)) else {
            r.lose("one end has no place in SysML v2", label(model, actor, c));
            continue;
        };
        n += 1;
        let ty = short(c.ty.local_name());
        let _ = writeln!(s, "\n    dependency <r{n}> from {a} to {b} {{");
        let _ = writeln!(
            s,
            "        doc /* ArchiMate {ty}{} */",
            if c.name.is_empty() {
                String::new()
            } else {
                format!(": {}", doc(&c.name))
            }
        );
        let _ = writeln!(s, "    }}");
        r.near(
            "relationships are written as dependencies that name their ArchiMate type",
            label(model, actor, c),
        );
    }
    s.push_str("}\n");
    for v in model.visible_views(actor) {
        r.lose("diagrams are not written", v.name.clone());
    }
    (s, r)
}
