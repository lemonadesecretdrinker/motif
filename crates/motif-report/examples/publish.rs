//! Write a model's report: `cargo run -p motif-report --example publish -- in.archimate out.html`
use motif_model::security::Actor;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("read model");
    let actor = Actor::person("report");
    let model =
        motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &actor).expect("import");
    let report = motif_report::publish(&model, &actor, &Default::default());
    let figure = |v: &motif_model::ObjectId| {
        motif_render::scene(&model, &actor, v)
            .ok()
            .map(|s| motif_render::svg(&s))
    };
    std::fs::write(&args[2], report.to_html(&figure, "Sample")).expect("write");
    eprintln!(
        "{} views, {} matrices",
        report.views.len(),
        report.matrices.len()
    );
    for m in &report.matrices {
        eprintln!(
            "  {:?} {} ({}x{}, {} marks, {} findings)",
            m.family,
            m.title,
            m.rows.len(),
            m.cols.len(),
            m.cells.len(),
            m.findings.len()
        );
    }
}
