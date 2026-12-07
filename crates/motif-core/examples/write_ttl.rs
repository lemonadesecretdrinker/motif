//! Regenerate `core.ttl` from the Rust definition.
fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/core.ttl");
    std::fs::write(path, motif_core::turtle()).expect("write core.ttl");
    println!("wrote {path}");
}
