//! Reads a BPMN file into ArchiMate, draws its view in BPMN and in
//! ArchiMate, and writes it back out as BPMN.
//!
//! `cargo run -p motif-graffle --example bpmn_sample -- in.bpmn out-dir`
use motif_model::security::Actor;
use motif_render::notation::Notation;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let input = args.get(1).expect("a .bpmn file");
    let out = std::path::PathBuf::from(args.get(2).map(String::as_str).unwrap_or("."));
    std::fs::create_dir_all(&out).unwrap();
    let xml = std::fs::read_to_string(input).unwrap();
    let (m, r) = motif_graffle::bpmn::import(&xml, "Claims").unwrap();
    println!(
        "{} elements, {} relationships; skipped {:?}; stand-ins {:?}",
        r.elements, r.relationships, r.skipped, r.stand_ins
    );
    let a = Actor::person("t");
    for n in [Notation::Bpmn, Notation::Own, Notation::Uml] {
        let scene = motif_render::scene_in(&m, &a, &r.view, n).unwrap();
        let svg = motif_render::svg(&scene);
        std::fs::write(out.join(format!("view-{}.svg", n.label())), svg).unwrap();
    }
    let (back, left) = motif_graffle::bpmn::export(&m, &a, &r.view).unwrap();
    println!("left out of export: {left:?}");
    std::fs::write(out.join("exported.bpmn"), back).unwrap();
    let mut c: Vec<_> = m
        .visible(&a)
        .map(|c| format!("{} : {}", c.name, c.ty.local_name()))
        .collect();
    c.sort();
    std::fs::write(out.join("archimate-types.txt"), c.join("\n")).unwrap();
    // Every palette choice on one sheet, as the app would draw it.
    let sheet = palette_sheet(&a);
    let v = sheet.visible_views(&a).next().unwrap().id.clone();
    let scene = motif_render::scene_in(&sheet, &a, &v, Notation::Bpmn).unwrap();
    std::fs::write(out.join("palette-BPMN.svg"), motif_render::svg(&scene)).unwrap();
    // And an existing ArchiMate view, drawn in BPMN.
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../motif-archi/tests/data/Archisurance.archimate"),
    )
    .unwrap();
    let am =
        motif_archi::import(&bytes, std::sync::Arc::new(motif_archimate::registry()), &a).unwrap();
    for v in am.visible_views(&a) {
        if v.name.contains("Business Process") {
            let scene = motif_render::scene_in(&am, &a, &v.id, Notation::Bpmn).unwrap();
            std::fs::write(
                out.join(format!("{} - BPMN.svg", v.name)),
                motif_render::svg(&scene),
            )
            .unwrap();
            let (x, left) = motif_graffle::bpmn::export(&am, &a, &v.id).unwrap();
            println!("{}: left out {left:?}", v.name);
            std::fs::write(out.join(format!("{}.bpmn", v.name)), x).unwrap();
        }
    }
}

fn palette_sheet(a: &Actor) -> motif_model::Model {
    use motif_model::view::{Bounds, View, ViewObject};
    use motif_model::{Command, Model, ObjectId};
    use std::collections::BTreeMap;
    let mut m = Model::new(std::sync::Arc::new(motif_archimate::registry()));
    let groups = motif_graffle::native::element_choices(Notation::Bpmn, &m, a).unwrap();
    let mut cmds = vec![];
    let mut v = View::new(
        ObjectId::new(),
        motif_archimate::t("ArchimateDiagramModel"),
        "BPMN palette",
    );
    v.set_notation(Notation::Bpmn.key());
    let mut y = 0;
    for g in &groups {
        let mut x = 0;
        for c in &g.choices {
            let mut e = c.made.clone();
            e.name = c.label.clone();
            let id = e.id.clone();
            cmds.push(Command::Create(Box::new(e)));
            let small = matches!(
                c.native.local_name(),
                "StartEvent"
                    | "IntermediateEvent"
                    | "EndEvent"
                    | "Gateway"
                    | "DataObject"
                    | "DataStore"
                    | "Message"
            );
            let (w, h) = match c.native.local_name() {
                "Participant" | "Lane" => (200, 90),
                _ if small => (130, 90),
                _ => (130, 70),
            };
            v.children.push(ViewObject {
                id: ObjectId::new(),
                ty: motif_archimate::t("DiagramObject"),
                name: String::new(),
                bounds: Some(Bounds {
                    x: Some(x),
                    y: Some(y),
                    width: Some(w),
                    height: Some(h),
                }),
                concept: Some(id),
                view_ref: None,
                style: BTreeMap::new(),
                picture: None,
                texts: BTreeMap::new(),
                properties: vec![],
                features: vec![],
                children: vec![],
                connections: vec![],
            });
            x += w + 20;
            if x > 900 {
                x = 0;
                y += 110;
            }
        }
        if x > 0 {
            y += 110;
        }
        y += 20;
    }
    cmds.push(Command::CreateView(Box::new(v)));
    m.apply(a, cmds).unwrap();
    m
}
