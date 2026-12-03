use std::path::Path;
use std::process::Command;

fn motif(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_motif"))
        .args(args)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

fn data(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../motif-archi/tests/data")
        .join(name)
        .display()
        .to_string()
}

#[test]
fn import_validate_export_and_draw() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("archisurance");
    let f = folder.to_str().unwrap();
    let (ok, out) = motif(&["import", &data("Archisurance.archimate"), f]);
    assert!(ok, "{out}");
    let (ok, out) = motif(&["validate", f]);
    assert!(ok && out.contains("17 views"), "{out}");
    let back = dir.path().join("back.archimate");
    let (ok, out) = motif(&["export", f, back.to_str().unwrap()]);
    assert!(ok, "{out}");
    let svg = dir.path().join("svg");
    let (ok, out) = motif(&["svg", f, svg.to_str().unwrap(), "--view", "Layered View"]);
    assert!(ok, "{out}");
    assert_eq!(std::fs::read_dir(&svg).unwrap().count(), 1);
}

#[test]
fn broken_models_fail_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("m");
    let (ok, out) = motif(&[
        "import",
        &data("testDeleteHandler.archimate"),
        f.to_str().unwrap(),
    ]);
    assert!(
        !ok && out.contains("AccessRelationship from Artifact to Contract"),
        "{out}"
    );
    let (ok, out) = motif(&["validate", &data("compatibility_test2.archimate")]);
    assert!(!ok && out.contains("not an Archi model"), "{out}");
}

#[test]
fn layout_rewrites_a_view_and_packs_change_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("m");
    let f = folder.to_str().unwrap();
    assert!(motif(&["import", &data("Archisurance.archimate"), f]).0);
    let before = std::fs::read_dir(folder.join("views")).unwrap().count();
    let (ok, out) = motif(&["layout", f, "--view", "Layered View", "--direction", "DOWN"]);
    assert!(ok, "{out}");
    assert_eq!(
        std::fs::read_dir(folder.join("views")).unwrap().count(),
        before
    );
    assert!(motif(&["validate", f]).0);

    // A pack that draws every business actor as a picture.
    let pack = dir.path().join("pack");
    std::fs::create_dir_all(pack.join("images")).unwrap();
    std::fs::write(
        pack.join("images/person.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    )
    .unwrap();
    std::fs::write(
        pack.join("pack.json"),
        r#"{"format":1,"id":"people","name":"People","version":"1","provides":[
            {"kind":"image","applies_to":"archimate:BusinessActor","file":"images/person.svg"}]}"#,
    )
    .unwrap();
    let svg = dir.path().join("svg");
    let (ok, out) = motif(&[
        "svg",
        f,
        svg.to_str().unwrap(),
        "--view",
        "Layered View",
        "--pack",
        pack.to_str().unwrap(),
    ]);
    assert!(ok, "{out}");
    let file = std::fs::read_dir(&svg)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(std::fs::read_to_string(file)
        .unwrap()
        .contains("data:image/svg+xml;base64,"));
}

#[test]
fn explore_impact_and_path() {
    let m = data("Archisurance.archimate");
    let (ok, out) = motif(&["explore", &m, "Policy Data Management"]);
    assert!(ok && out.contains("8 elements shown"), "{out}");
    let (ok, out) = motif(&[
        "explore",
        &m,
        "Policy Data Management",
        "--hide",
        "technology",
    ]);
    assert!(
        ok && out.contains("is linked through hidden Claim Files Service to"),
        "{out}"
    );
    let (ok, out) = motif(&["impact", &m, "Mainframe"]);
    assert!(ok && out.contains("is relied on by 31 elements"), "{out}");
    let (ok, out) = motif(&["path", &m, "Insurant", "Mainframe"]);
    assert!(
        ok && out.contains("derived: Mainframe serves Insurant (potential"),
        "{out}"
    );
    let (ok, out) = motif(&["explore", &m, "Customer"]);
    assert!(!ok && out.contains("names 2 elements"), "{out}");
}
