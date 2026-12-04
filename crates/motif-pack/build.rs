//! Compiles the built-in packs (the `packs/` folder) into the library, so
//! every Motif build can draw pictures with no setup.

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

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("packs");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut all = vec![];
    files(&root, &mut all);
    let mut src = String::from("&[\n");
    for p in &all {
        println!("cargo:rerun-if-changed={}", p.display());
        let rel = p.strip_prefix(&root).expect("inside packs");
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
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("builtin.rs");
    std::fs::write(out, src).unwrap();
}
