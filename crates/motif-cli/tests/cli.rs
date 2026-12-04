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
    let drawn = || {
        let file = std::fs::read_dir(&svg)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        std::fs::read_to_string(file).unwrap()
    };
    // Saved in notation, so no pictures unless asked.
    assert!(!drawn().contains("data:image/svg+xml;base64,"));
    let (ok, out) = motif(&[
        "svg",
        f,
        svg.to_str().unwrap(),
        "--view",
        "Layered View",
        "--pack",
        pack.to_str().unwrap(),
        "--pictures",
    ]);
    assert!(ok, "{out}");
    // The given pack comes last, so its person wins over Everyday's.
    let person =
        "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=";
    assert!(drawn().contains(person));

    // Saving a view as pictures, from the built-in packs only.
    let (ok, out) = motif(&[
        "pictures",
        f,
        "on",
        "--view",
        "Layered View",
        "--packs",
        "everyday",
    ]);
    assert!(ok, "{out}");
    assert!(out.contains("1 views now show pictures"), "{out}");
    assert!(motif(&["validate", f]).0);
    let (ok, out) = motif(&["svg", f, svg.to_str().unwrap(), "--view", "Layered View"]);
    assert!(ok, "{out}");
    assert!(drawn().contains("data:image/svg+xml;base64,"));
    assert!(!drawn().contains(person));
    let (ok, out) = motif(&["pictures", f, "on", "--packs", "nope"]);
    assert!(!ok && out.contains("no pack `nope`"), "{out}");
    let (ok, out) = motif(&["pictures", f, "off"]);
    assert!(ok && out.contains("1 views now show ArchiMate"), "{out}");
    // ArchiSense packs are shared through MOTIF_PACKS.
    let shared = Path::new(env!("CARGO_MANIFEST_DIR")).join("../motif-pack/tests/data");
    let out = Command::new(env!("CARGO_BIN_EXE_motif"))
        .args(["packs", f, "--all"])
        .env("MOTIF_PACKS", &shared)
        .env("HOME", dir.path())
        .env("XDG_DATA_HOME", dir.path())
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.contains("app6  APP-6 military symbols")
            && out.contains("Equipment · Tank · Affiliation = Hostile: Tank (hostile)")
            && out.contains("Any element · SIDC = 10061500001202000000"),
        "{out}"
    );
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

/// Serve one canned OpenAI-style chat reply; returns the server's URL and
/// the request it received.
fn serve_reply(content: &str) -> (String, std::thread::JoinHandle<String>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let body = serde_json::json!({
        "model": "local-artist",
        "choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": content}}]
    })
    .to_string();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let (mut len, mut seen) = (0usize, String::new());
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap();
            }
            if line == "\r\n" {
                break;
            }
        }
        let mut req = vec![0; len];
        reader.read_exact(&mut req).unwrap();
        seen.push_str(&String::from_utf8_lossy(&req));
        write!(
            stream,
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        seen
    });
    (url, handle)
}

#[test]
fn art_is_drawn_by_a_model_and_joins_your_pack() {
    let dir = tempfile::tempdir().unwrap();
    let (url, server) = serve_reply(
        "```svg\n<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\"><rect x=\"10\" y=\"30\" width=\"44\" height=\"14\" rx=\"4\" fill=\"#6b7d4a\"/><script>x()</script></svg>\n```",
    );
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_motif"))
            .args(args)
            .env("MOTIF_AI_CONFIG", dir.path().join("ai.json"))
            .env("HOME", dir.path())
            .env("XDG_DATA_HOME", dir.path())
            .env_remove("MOTIF_PACKS")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.success(), text)
    };
    let (ok, out) = run(&[
        "ai",
        "add",
        "ollama",
        "--url",
        &url,
        "--model",
        "local-artist",
        "--default",
    ]);
    assert!(ok, "{out}");
    let pack = dir.path().join("mine");
    let preview = dir.path().join("p.svg");
    let (ok, out) = run(&[
        "art",
        "an armoured bridge-laying vehicle",
        "--type",
        "Equipment",
        "--specialisation",
        "Bridge layer",
        "--out",
        preview.to_str().unwrap(),
        "--save",
        "--pack",
        pack.to_str().unwrap(),
    ]);
    assert!(ok, "{out}");
    assert!(
        out.contains("added to") && out.contains("assets/bridge-layer.svg"),
        "{out}"
    );
    let asked = server.join().unwrap();
    assert!(
        asked.contains("ArchiMate Equipment specialised as"),
        "{asked}"
    );
    let svg = std::fs::read_to_string(&preview).unwrap();
    assert!(svg.contains("<rect") && !svg.contains("script"));
    // The pack is shared like any other, and lists its new rule.
    let out = Command::new(env!("CARGO_BIN_EXE_motif"))
        .args(["packs", "--all"])
        .env("MOTIF_PACKS", pack.parent().unwrap())
        .env("HOME", dir.path())
        .env("XDG_DATA_HOME", dir.path())
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.contains("my-pictures  My pictures")
            && out.contains("Equipment · Bridge layer: Bridge layer"),
        "{out}"
    );
    // A type the metamodel does not have is refused before anything is sent.
    let (ok, out) = run(&["art", "x", "--type", "Tent"]);
    assert!(!ok && out.contains("--type"), "{out}");
}
