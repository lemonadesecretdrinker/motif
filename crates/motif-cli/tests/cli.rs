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
