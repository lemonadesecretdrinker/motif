use motif_export::{export, Format};
use motif_model::security::Actor;

fn archisurance() -> motif_model::Model {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../motif-archi/tests/data/Archisurance.archimate"
    ))
    .unwrap();
    motif_archi::import(
        &bytes,
        std::sync::Arc::new(motif_archimate::registry()),
        &actor(),
    )
    .unwrap()
}

fn actor() -> Actor {
    Actor::person("test")
}

#[test]
fn every_format_writes_and_reports() {
    let m = archisurance();
    let out = std::env::var("MOTIF_EXPORT_OUT").ok();
    for f in Format::ALL {
        let (files, report) = export(&m, &actor(), f).unwrap();
        assert!(!files.is_empty(), "{f:?}");
        assert!(report.exact > 0, "{f:?}: {report:?}");
        if let Some(dir) = &out {
            for file in &files {
                std::fs::write(format!("{dir}/{}", file.name), &file.bytes).unwrap();
            }
            eprintln!("{f:?}: {}", report.lines().join(" | "));
        }
    }
}

#[test]
fn exchange_is_well_formed_and_complete() {
    let m = archisurance();
    let (files, report) = export(&m, &actor(), Format::Exchange).unwrap();
    let tree = motif_archi::read_tree(&files[0].bytes).unwrap();
    assert_eq!(tree.name, "model");
    let count = |name: &str| {
        tree.children
            .iter()
            .find(|c| c.name == name)
            .map_or(0, |c| c.children.len())
    };
    let a = actor();
    let elements = m.visible(&a).filter(|c| c.endpoints.is_none()).count();
    let relationships = m.visible(&a).filter(|c| c.endpoints.is_some()).count();
    assert_eq!(count("elements"), elements);
    assert_eq!(count("relationships"), relationships);
    assert!(report.lost.is_empty(), "{:?}", report.lost);
}

#[test]
fn csv_has_archi_headers_and_one_row_each() {
    let m = archisurance();
    let (files, _) = export(&m, &actor(), Format::Csv).unwrap();
    let names: Vec<_> = files.iter().map(|f| f.name.as_str()).collect();
    assert!(names.iter().any(|n| n.ends_with("-elements.csv")));
    let elements = String::from_utf8(files[0].bytes.clone()).unwrap();
    assert!(elements.starts_with("\"ID\",\"Type\",\"Name\",\"Documentation\",\"Specialization\""));
    assert!(elements.contains("\"ArchimateModel\""));
}

#[test]
fn c4_keeps_people_and_systems_and_says_what_it_leaves_out() {
    let m = archisurance();
    let (files, report) = export(&m, &actor(), Format::Structurizr).unwrap();
    let text = String::from_utf8(files[0].bytes.clone()).unwrap();
    assert!(text.contains("= person \"Customer\""), "{text}");
    assert!(text.contains("= softwareSystem"));
    // Goals, processes and the like have no C4 type, and the report says so.
    assert!(
        report.lost.keys().any(|k| k.contains("c4 has nothing for")),
        "{:?}",
        report.lost.keys()
    );
    // Everything written is valid C4 that reads back in.
    let mut reg = motif_meta::Registry::new();
    reg.register(motif_c4::package()).unwrap();
    let back = motif_c4::from_dsl(&text, std::sync::Arc::new(reg), &actor()).unwrap();
    assert!(back.skipped.is_empty(), "{:?}", back.skipped);
}
