//! Compiles the built-in packs (the `packs/` folder) into the library, so
//! every Motif build can draw pictures with no setup, and ArchiSense's
//! scene packs (the `scenes/` folder) so every build can draw scenes.

use std::fmt::Write;
use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .expect("packs folder")
        .map(|e| e.expect("entry").path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// Rust source listing every file under `root` as (pack, path, bytes).
fn listing(root: &Path) -> String {
    println!("cargo:rerun-if-changed={}", root.display());
    let mut all = vec![];
    files(root, &mut all);
    let mut src = String::from("&[\n");
    for p in &all {
        println!("cargo:rerun-if-changed={}", p.display());
        let rel = p.strip_prefix(root).expect("inside packs");
        if rel.components().count() < 2 {
            continue; // a note beside the packs, not in one
        }
        let mut parts = rel.components();
        let pack = parts
            .next()
            .expect("pack folder")
            .as_os_str()
            .to_string_lossy();
        let file = parts.as_path().to_string_lossy().replace('\\', "/");
        writeln!(
            src,
            "    ({pack:?}, {file:?}, include_bytes!({:?}) as &[u8]),",
            p.display().to_string()
        )
        .unwrap();
    }
    src.push(']');
    src
}

fn main() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("builtin.rs"), listing(&here.join("packs"))).unwrap();
    // ArchiSense's scene packs, for OV-1 style scenes.
    std::fs::write(out.join("scenes.rs"), listing(&here.join("scenes"))).unwrap();
}
