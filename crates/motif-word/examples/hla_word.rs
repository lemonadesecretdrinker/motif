//! Write the ArchiSurance HLA sample as a Word document, optionally in a
//! template: `cargo run -p motif-word --example hla_word -- out.docx [template.dotx]`.
//! Figures are drawn from their SVG with resvg (the app draws them with
//! its own painter instead).

use motif_guide::design::Design;
use motif_guide::{document, sample::sample, scope_pack};
use motif_model::security::Actor;
use std::sync::Arc;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "hla.docx".into());
    let template = args
        .next()
        .map(|p| std::fs::read(p).expect("the template reads"));
    let a = Actor::person("example");
    let m = sample(Arc::new(motif_archimate::registry()), &a).expect("sample builds");
    let pack = scope_pack("hld").unwrap();
    let d = Design::read(&m).unwrap();
    let doc = document(&m, &a, &pack, &d, Some("4f2c9e1"));
    let mut fonts = resvg::usvg::fontdb::Database::new();
    fonts.load_system_fonts();
    let opt = resvg::usvg::Options {
        fontdb: Arc::new(fonts),
        ..Default::default()
    };
    let figure = |view: &motif_model::ObjectId| {
        let scene = motif_render::scene(&m, &a, view).ok()?;
        let svg = motif_render::svg(&scene);
        let tree = resvg::usvg::Tree::from_str(&svg, &opt).ok()?;
        let size = tree.size();
        let mut pix = resvg::tiny_skia::Pixmap::new(
            (size.width() * 2.0) as u32,
            (size.height() * 2.0) as u32,
        )?;
        pix.fill(resvg::tiny_skia::Color::WHITE);
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(2.0, 2.0),
            &mut pix.as_mut(),
        );
        Some(motif_word::Figure {
            png: pix.encode_png().ok()?,
            svg: Some(svg),
            width_pt: size.width() as f64 * 0.75,
            height_pt: size.height() as f64 * 0.75,
        })
    };
    let written = motif_word::write(
        &doc,
        template.as_deref(),
        &figure,
        &motif_word::Options {
            date: "16 December 2026".into(),
            ..Default::default()
        },
    )
    .expect("the document writes");
    std::fs::write(&out, &written.bytes).expect("the file writes");
    for n in written.notes {
        println!("{n}");
    }
    println!("wrote {out}");
}
