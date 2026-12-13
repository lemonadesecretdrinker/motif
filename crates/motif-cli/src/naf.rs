//! `motif naf`, `motif taxonomy`, `motif ontology` and `motif dictionary`.

use crate::{actor, load, summary, Result};
use clap::Subcommand;
use motif_model::Model;
use std::path::{Path, PathBuf};

#[derive(Subcommand)]
pub enum NafCommand {
    /// Show the NAF v4 grid: what the model holds for each viewpoint and
    /// which views follow it.
    Grid {
        model: PathBuf,
        /// Also write the grid as a page.
        #[arg(long)]
        html: Option<PathBuf>,
    },
    /// List the NAF viewpoints, their concepts as ArchiMate types and
    /// specialisations, and the core concepts they mean.
    Viewpoints {
        /// Only this viewpoint, with every concept it shows.
        code: Option<String>,
    },
    /// Build NAF views from the model and save it (a Motif folder, or an
    /// .archimate file given with --out).
    Views {
        model: PathBuf,
        /// Viewpoint codes (repeatable): C1, L2-L3... Every viewpoint the
        /// model holds something for if none are given.
        #[arg(long = "viewpoint")]
        codes: Vec<String>,
        /// Where to save: a folder, or a .archimate file. The model itself
        /// if not given (folders only).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Add the NAF specialisations to a model, and save the core meaning
    /// NAF gives elements where the ArchiMate type says something else.
    Install {
        model: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Show a mapping viewpoint (C1-S1, L4-P4) or C7 as a matrix.
    Matrix {
        model: PathBuf,
        code: String,
        #[arg(long)]
        svg: Option<PathBuf>,
    },
    /// Write the maritime search and rescue sample: a NAF architecture in
    /// ArchiMate that touches every row (a folder, or an .archimate file).
    Sample { out: PathBuf },
}

/// Save a model to a folder, or to an .archimate file.
pub fn save(m: &Model, out: &Path) -> Result<()> {
    if out
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("archimate"))
    {
        let bytes = motif_archi::export(m, &actor()).map_err(|e| e.to_string())?;
        std::fs::write(out, bytes).map_err(|e| format!("{}: {e}", out.display()))
    } else {
        motif_format::Store::default()
            .save(m, &actor(), out)
            .map_err(|e| format!("{}: {e}", out.display()))
    }
}

fn target(model: &Path, out: Option<PathBuf>) -> Result<PathBuf> {
    match out {
        Some(o) => Ok(o),
        None if model.is_dir() => Ok(model.to_path_buf()),
        None => {
            Err("give --out to save an .archimate model (a folder or a new .archimate file)".into())
        }
    }
}

fn write(path: &Path, text: &str) -> Result<()> {
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn run(command: NafCommand) -> Result<()> {
    let f = motif_naf::framework();
    let a = actor();
    match command {
        NafCommand::Grid { model, html } => {
            let m = load(&model, false)?;
            let cells = motif_naf::coverage(&f, &m, &a);
            print!("{}", motif_naf::grid_text(&f, &cells));
            if let Some(h) = html {
                write(&h, &motif_naf::grid_html(&f, &cells, &m.meta().name))?;
                println!("wrote {}", h.display());
            }
        }
        NafCommand::Viewpoints { code } => match code {
            None => {
                println!(
                    "{} {} ({} viewpoints)",
                    f.name,
                    f.version,
                    f.viewpoints.len()
                );
                for vp in &f.viewpoints {
                    println!(
                        "  {:<6} {:<32} {:<14} {}",
                        vp.code,
                        vp.name,
                        vp.form.label(),
                        if vp.source == "guide" {
                            ""
                        } else {
                            "(Motif's reading)"
                        }
                    );
                }
                println!("\n{}", f.verification);
            }
            Some(code) => {
                let vp = f
                    .viewpoint(&code)
                    .ok_or_else(|| format!("NAF has no viewpoint {code}"))?;
                println!("{} {}: {}", vp.code, vp.name, vp.purpose);
                println!(
                    "shown as a {}; relationships: {}",
                    vp.form.label(),
                    vp.relations.join(", ")
                );
                for id in &vp.concepts {
                    let Some(c) = f.concept(id) else { continue };
                    println!(
                        "  {:<28} {:<46} core:{} ({:?}{})",
                        c.name(),
                        format!(
                            "{}{}",
                            c.types.join(" | "),
                            c.specialisation
                                .as_ref()
                                .map(|s| format!(" \u{ab}{s}\u{bb}"))
                                .unwrap_or_default()
                        ),
                        c.core,
                        c.grade,
                        c.level
                            .map(|l| format!(", {}", l.as_str()))
                            .unwrap_or_default()
                    );
                }
            }
        },
        NafCommand::Views { model, codes, out } => {
            let mut m = load(&model, false)?;
            let out = target(&model, out)?;
            let codes: Vec<String> = if codes.is_empty() {
                motif_naf::coverage(&f, &m, &a)
                    .into_iter()
                    .filter(|c| c.status == motif_naf::Status::Ready)
                    .map(|c| c.code)
                    .collect()
            } else {
                codes
            };
            let mut made = vec![];
            for code in &codes {
                match motif_naf::add_view(&f, &mut m, &a, code) {
                    Ok(_) => made.push(code.clone()),
                    Err(motif_naf::NafError::Empty(what)) => {
                        eprintln!("skipped {what}: the model holds nothing for it yet")
                    }
                    Err(e) => return Err(e.to_string()),
                }
            }
            save(&m, &out)?;
            println!(
                "added {} NAF views ({}); saved {} to {}",
                made.len(),
                made.join(", "),
                summary(&m),
                out.display()
            );
        }
        NafCommand::Install { model, out } => {
            let mut m = load(&model, false)?;
            let out = target(&model, out)?;
            let cmds = motif_naf::stamp(&f, &m, &a);
            let n = cmds.len();
            m.apply(&a, cmds).map_err(|e| e.to_string())?;
            save(&m, &out)?;
            println!("{n} changes; saved to {}", out.display());
        }
        NafCommand::Matrix { model, code, svg } => {
            let m = load(&model, false)?;
            let mx = motif_naf::matrix(&f, &m, &a, &code).map_err(|e| e.to_string())?;
            println!("{}", mx.title);
            let w = mx.rows.iter().map(|r| r.1.len()).max().unwrap_or(4).min(40);
            for (i, (_, name)) in mx.rows.iter().enumerate() {
                let marks: String = (0..mx.cols.len())
                    .map(|j| {
                        if mx.cells.contains(&(i, j)) {
                            " \u{25cf}"
                        } else {
                            " \u{b7}"
                        }
                    })
                    .collect();
                println!("  {name:<w$}{marks}");
            }
            for (j, (_, name)) in mx.cols.iter().enumerate() {
                println!("  {:>w$} {}: {name}", "", j + 1);
            }
            if let Some(path) = svg {
                let rm = motif_render::matrix::Matrix {
                    ty: motif_archimate::t("RealizationRelationship"),
                    rows: mx.rows.clone(),
                    cols: mx.cols.clone(),
                    cells: mx.cells.clone(),
                    lines: Default::default(),
                };
                write(&path, &motif_render::matrix::svg(&rm))?;
                println!("wrote {}", path.display());
            }
        }
        NafCommand::Sample { out } => {
            let m = motif_framework::sample::maritime(crate::registry(), &a)
                .map_err(|e| e.to_string())?;
            save(&m, &out)?;
            println!(
                "wrote the NAF sample ({}) to {}",
                summary(&m),
                out.display()
            );
        }
    }
    Ok(())
}

/// `motif taxonomy`.
pub fn taxonomy(
    model: PathBuf,
    viewpoint: Option<String>,
    ty: Option<String>,
    parts: bool,
    kinds: bool,
) -> Result<()> {
    let m = load(&model, false)?;
    let a = actor();
    let f = motif_naf::framework();
    let t = match (&viewpoint, &ty) {
        (Some(code), _) => motif_naf::taxonomy(&f, &m, &a, code).map_err(|e| e.to_string())?,
        (None, ty) => {
            let hierarchy = match (parts, kinds) {
                (true, false) => motif_onto::taxonomy::Hierarchy::PartOf,
                (false, true) => motif_onto::taxonomy::Hierarchy::KindOf,
                _ => motif_onto::taxonomy::Hierarchy::Both,
            };
            let lex = motif_onto::Lexicon::default();
            motif_onto::taxonomy::build(&m, &a, &lex, hierarchy, |c| match ty {
                None => true,
                Some(t) => {
                    c.ty.local_name().eq_ignore_ascii_case(t)
                        || lex
                            .place(&m, c)
                            .core
                            .is_some_and(|k| k.local_name().eq_ignore_ascii_case(t))
                        || f.concept_of(m.meta(), c).is_some_and(|fc| {
                            fc.id.eq_ignore_ascii_case(t) || fc.name().eq_ignore_ascii_case(t)
                        })
                }
            })
        }
    };
    print!("{}", t.outline());
    for x in &t.findings {
        println!("{}: {}", x.severity.label(), x.message);
    }
    Ok(())
}

/// `motif ontology`: write OWL and SKOS, or read them into the model.
pub fn ontology(
    model: PathBuf,
    viewpoint: Option<String>,
    out: Option<PathBuf>,
    import: Option<PathBuf>,
    save_to: Option<PathBuf>,
) -> Result<()> {
    let mut m = load(&model, false)?;
    let a = actor();
    let f = motif_naf::framework();
    let lex = motif_onto::Lexicon::default();
    if let Some(ttl) = import {
        let text = std::fs::read_to_string(&ttl).map_err(|e| format!("{}: {e}", ttl.display()))?;
        let got = motif_onto::owl::read(&m, &a, &lex, &text).map_err(|e| e.to_string())?;
        for line in &got.report {
            eprintln!("{line}");
        }
        let (e, r) = (got.elements, got.relationships);
        m.apply(&a, got.commands).map_err(|e| e.to_string())?;
        let out = target(&model, save_to)?;
        save(&m, &out)?;
        println!(
            "read {e} classes and terms and {r} links from {}; saved to {}",
            ttl.display(),
            out.display()
        );
        return Ok(());
    }
    let (text, w) = match &viewpoint {
        Some(code) => motif_naf::ontology(&f, &m, &a, code).map_err(|e| e.to_string())?,
        None => motif_onto::owl::write(&m, &a, &lex, |_| true),
    };
    match out {
        Some(p) => {
            write(&p, &text)?;
            println!(
                "wrote {} classes, {} terms, {} object and {} datatype properties to {}",
                w.classes,
                w.terms,
                w.object_properties,
                w.datatype_properties,
                p.display()
            );
        }
        None => print!("{text}"),
    }
    Ok(())
}

/// `motif dictionary`.
pub fn dictionary(
    model: PathBuf,
    html: Option<PathBuf>,
    markdown: Option<PathBuf>,
    ste: Option<u8>,
) -> Result<()> {
    let m = load(&model, false)?;
    let a = actor();
    let mut d = motif_naf::dictionary(&m, &a);
    motif_naf::check_definitions(&mut d, ste.unwrap_or_else(|| motif_naf::ste_strength(&m)));
    d.findings.sort_by_key(|f| f.severity);
    if let Some(p) = &html {
        write(p, &d.html())?;
        println!("wrote {}", p.display());
    }
    if let Some(p) = &markdown {
        write(p, &d.markdown())?;
        println!("wrote {}", p.display());
    }
    if html.is_none() && markdown.is_none() {
        print!("{}", d.markdown());
    } else {
        println!("{} entries, {} findings", d.entries.len(), d.findings.len());
    }
    Ok(())
}
