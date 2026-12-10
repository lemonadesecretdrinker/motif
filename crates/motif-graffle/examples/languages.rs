//! Read Archisurance into each language and say what each could hold.
fn main() {
    let path = std::env::args().nth(1).expect("an .archimate file");
    let bytes = std::fs::read(&path).unwrap();
    let actor = motif_model::security::Actor::person("example");
    let m = motif_archi::import(&bytes, motif_graffle::registry(), &actor).unwrap();
    let tr = motif_graffle::translator(motif_graffle::registry());
    for (l, name) in motif_graffle::LANGUAGES {
        let t = tr.translate(&m, &actor, l);
        let counts = t.report.counts();
        println!("{name}: {counts:?}");
        if std::env::var("SHOW").as_deref() == Ok(l) {
            for s in t.report.of_kind("not shown") {
                println!("  {} {} {:?}", s.name, s.from, s.kind);
            }
        }
    }
}
