//! `motif`: work with Motif models from the command line.
//!
//! A model is either a Motif folder (the Git-friendly format) or an Archi
//! `.archimate` file; every command accepts both.

use clap::{Parser, Subcommand};
use motif_model::security::Actor;
use motif_model::Model;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "motif", version, about = "Typed architecture models in Git")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check a model against its metamodels and report what it holds.
    Validate { model: PathBuf },
    /// Read an Archi .archimate file into a Motif folder.
    Import {
        archimate: PathBuf,
        folder: PathBuf,
        /// Turn relationships ArchiMate forbids into associations, noting
        /// the original type, instead of refusing the model.
        #[arg(long)]
        repair: bool,
    },
    /// Write a model as an Archi .archimate file (zipped if it has images).
    Export { model: PathBuf, archimate: PathBuf },
    /// Draw views as SVG files, one per view.
    Svg {
        model: PathBuf,
        out: PathBuf,
        /// Only views with this name or id (repeatable).
        #[arg(long = "view")]
        views: Vec<String>,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("motif: {e}");
            ExitCode::FAILURE
        }
    }
}

type Result<T> = std::result::Result<T, String>;

fn actor() -> Actor {
    Actor::person(std::env::var("USER").unwrap_or_else(|_| "motif".into()))
}

fn registry() -> Arc<motif_meta::Registry> {
    Arc::new(motif_archimate::registry())
}

fn load(path: &Path, repair: bool) -> Result<Model> {
    let at = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    if path.is_dir() {
        let mut m = Model::new(registry());
        motif_format::Store::default()
            .load(&mut m, &actor(), path)
            .map_err(|e| at(&e))?;
        Ok(m)
    } else {
        let bytes = std::fs::read(path).map_err(|e| at(&e))?;
        let options = motif_archi::ImportOptions { repair };
        motif_archi::import_with(&bytes, registry(), &actor(), options).map_err(|e| at(&e))
    }
}

fn summary(m: &Model) -> String {
    let a = actor();
    let rels = m.visible(&a).filter(|c| c.endpoints.is_some()).count();
    format!(
        "{} elements, {} relationships, {} views, {} images",
        m.len() - rels,
        rels,
        m.visible_views(&a).count(),
        m.images().len()
    )
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Validate { model } => {
            let m = load(&model, false)?;
            println!("{}: valid; {}", model.display(), summary(&m));
        }
        Command::Import {
            archimate,
            folder,
            repair,
        } => {
            let m = load(&archimate, repair)?;
            motif_format::Store::default()
                .save(&m, &actor(), &folder)
                .map_err(|e| format!("{}: {e}", folder.display()))?;
            println!("imported {} into {}", summary(&m), folder.display());
        }
        Command::Export { model, archimate } => {
            let m = load(&model, false)?;
            let bytes = motif_archi::export(&m, &actor()).map_err(|e| e.to_string())?;
            std::fs::write(&archimate, bytes)
                .map_err(|e| format!("{}: {e}", archimate.display()))?;
            println!("exported {} to {}", summary(&m), archimate.display());
        }
        Command::Svg { model, out, views } => {
            let m = load(&model, false)?;
            let a = actor();
            std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            let mut written = 0;
            for v in m.visible_views(&a) {
                if !views.is_empty() && !views.iter().any(|s| *s == v.name || *s == v.id.0) {
                    continue;
                }
                let scene = motif_render::scene(&m, &a, &v.id).map_err(|e| e.to_string())?;
                let path = out.join(format!("{}.svg", file_name(&v.name, &v.id.0)));
                std::fs::write(&path, motif_render::svg(&scene))
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                written += 1;
            }
            if written == 0 && !views.is_empty() {
                return Err(format!("no view named {}", views.join(", ")));
            }
            println!("wrote {written} views to {}", out.display());
        }
    }
    Ok(())
}

/// A readable, safe file name for a view, with its id to keep names unique.
fn file_name(name: &str, id: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>()
            .trim_matches('_')
            .to_string()
    };
    let n = clean(name);
    if n.is_empty() {
        clean(id)
    } else {
        format!("{n}-{}", clean(id))
    }
}
