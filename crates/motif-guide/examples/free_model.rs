//! A model drawn with no design, saved as an Archi model, for trying
//! Design > Fit Model to Design in the app (or `motif fit`).
//! `cargo run -p motif-guide --example free_model -- <file.archimate>`

use motif_model::security::Actor;
use motif_model::{Command, Model};
use std::sync::Arc;

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "free-model.archimate".into());
    let a = Actor::person("example");
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    let mut meta = m.meta().clone();
    meta.name = "Billing sketch".into();
    m.apply(&a, vec![Command::SetMeta(Box::new(meta))]).unwrap();
    let (cmd, view) = motif_edit::view::new_view("Sketch", None);
    m.apply(&a, vec![cmd]).unwrap();
    let mut ids = vec![];
    let items = [
        ("Stakeholder", "Finance director"),
        ("Driver", "Late invoices"),
        ("Goal", "Bill on time"),
        ("Principle", "Buy before build"),
        ("BusinessProcess", "Raise invoice"),
        ("ApplicationComponent", "Billing"),
        ("ApplicationComponent", "Ledger"),
        ("ApplicationService", "Invoicing"),
        ("DataObject", "Invoice"),
        ("Node", "Billing server"),
        ("WorkPackage", "Move to cloud billing"),
    ];
    for (i, (ty, name)) in items.iter().enumerate() {
        let p = motif_edit::view::add_element(
            &m,
            &a,
            &view,
            &motif_archimate::t(ty),
            name,
            motif_edit::view::Point {
                x: 40.0 + 170.0 * (i % 4) as f64,
                y: 40.0 + 110.0 * (i / 4) as f64,
            },
            None,
        )
        .unwrap();
        m.apply(&a, p.commands).unwrap();
        ids.push(p.shape);
    }
    // A few relationships, drawn on the sketch: the first kind
    // ArchiMate allows between each pair.
    for (s, t) in [(6, 5), (5, 8), (7, 4), (9, 5)] {
        let (src, tgt) = (&ids[s], &ids[t]);
        let made = [
            "Serving",
            "Access",
            "Realization",
            "Assignment",
            "Association",
        ]
        .iter()
        .find_map(|ty| {
            motif_edit::view::connect(
                &m,
                &a,
                &view,
                src,
                tgt,
                &motif_archimate::t(&format!("{ty}Relationship")),
            )
            .ok()
        })
        .expect("a legal relationship");
        m.apply(&a, made.commands).unwrap();
    }
    std::fs::write(&out, motif_archi::export(&m, &a).unwrap()).unwrap();
    println!("{out}");
}
