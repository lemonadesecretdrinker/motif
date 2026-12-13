//! Prints what each notation offers to add, and what it becomes in ArchiMate.
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model};
use motif_render::notation::Notation;
use std::sync::Arc;
fn main() {
    let a = Actor::person("t");
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    m.apply(
        &a,
        vec![
            Command::Create(Box::new(
                Concept::element(motif_archimate::t("ApplicationComponent"), "Web").with_id("web"),
            )),
            Command::Create(Box::new(
                Concept::element(motif_archimate::t("Node"), "Server").with_id("srv"),
            )),
        ],
    )
    .unwrap();
    for n in [
        Notation::C4,
        Notation::SysML,
        Notation::Uml,
        Notation::Bpmn,
        Notation::Graffle,
    ] {
        println!("== {}", n.label());
        for g in motif_graffle::native::element_choices(n, &m, &a).unwrap() {
            let items: Vec<String> = g
                .choices
                .iter()
                .map(|c| format!("{}={}", c.label, c.made.ty.local_name()))
                .collect();
            println!("  {}: {}", g.name, items.join(", "));
        }
        let r =
            motif_graffle::native::relationship_choices(n, &m, &a, &"web".into(), &"srv".into())
                .unwrap();
        let items: Vec<String> = r
            .iter()
            .map(|c| {
                format!(
                    "{}={} {:?}",
                    c.label,
                    c.made.ty.local_name(),
                    c.made
                        .properties
                        .iter()
                        .map(|p| format!("{}={}", p.key, p.value))
                        .collect::<Vec<_>>()
                )
            })
            .collect();
        println!("  lines web->server: {}", items.join(", "));
    }
}
