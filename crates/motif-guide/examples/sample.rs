//! Print the sample design's checks and document.
use motif_guide::{checks, design::Design, document, sample::sample, scope_pack};
use motif_model::security::Actor;
use std::sync::Arc;

fn main() {
    let a = Actor::person("example");
    let m = sample(Arc::new(motif_archimate::registry()), &a).expect("sample");
    let d = Design::read(&m).expect("design");
    let hld = scope_pack("hld").expect("hld");
    for c in checks(&m, &a, &hld, &d, false) {
        println!("[{}] {}\n    {}", c.kind.label(), c.title, c.body);
    }
    println!("\n{}", document(&m, &a, &hld, &d, None).to_markdown());
}
