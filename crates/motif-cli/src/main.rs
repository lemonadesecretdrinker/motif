//! `motif`: work with Motif models from the command line.
//!
//! A model is either a Motif folder (the Git-friendly format) or an Archi
//! `.archimate` file; every command accepts both.

mod ai;
mod icons;
mod icons_sheet;
mod naf;

use clap::{Parser, Subcommand};
use motif_model::security::Actor;
use motif_model::view::Representation;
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
    /// Set up language models: Claude (the default), models on this Mac,
    /// on your network, or other frontier providers.
    Ai {
        #[command(subcommand)]
        command: ai::AiCommand,
    },
    /// NATO Architecture Framework v4: the viewpoint grid and its
    /// coverage, NAF views built from the model, matrices and a sample.
    Naf {
        #[command(subcommand)]
        command: naf::NafCommand,
    },
    /// Show the model's kinds (specialisation) and parts (composition,
    /// aggregation) as a tree, with checks.
    Taxonomy {
        model: PathBuf,
        /// The taxonomy of a NAF viewpoint: C1, S1, L1, P1 or A8.
        #[arg(long)]
        viewpoint: Option<String>,
        /// Only elements of this type, core concept or NAF concept.
        #[arg(long = "type")]
        ty: Option<String>,
        /// Only part-of (composition and aggregation).
        #[arg(long)]
        parts: bool,
        /// Only kind-of (specialisation).
        #[arg(long)]
        kinds: bool,
    },
    /// Write the model as an OWL 2 ontology with a SKOS vocabulary, every
    /// class under its core concept; or read OWL or SKOS into the model as
    /// typed elements (--import).
    Ontology {
        model: PathBuf,
        /// Only a NAF viewpoint's elements: L7 information model, P7 data model.
        #[arg(long)]
        viewpoint: Option<String>,
        /// The Turtle file to write (printed if not given).
        #[arg(long)]
        out: Option<PathBuf>,
        /// A Turtle file of OWL classes or SKOS concepts to add to the model.
        #[arg(long)]
        import: Option<PathBuf>,
        /// Where to save after --import (the model folder if not given).
        #[arg(long)]
        save: Option<PathBuf>,
    },
    /// The model's dictionary (NAF A1): every element with its definition,
    /// other names, kind, core concept and views, with checks.
    Dictionary {
        model: PathBuf,
        #[arg(long)]
        html: Option<PathBuf>,
        #[arg(long)]
        markdown: Option<PathBuf>,
        /// Check definitions as Simplified Technical English at this
        /// strength (0 to 100; the model's own, or 80, if not given).
        #[arg(long)]
        ste: Option<u8>,
    },
    /// Check a model against its metamodels and report what it holds.
    Validate { model: PathBuf },
    /// Test a model: legality, domain rules, consistency, completeness and
    /// fit. Exits with failure when a finding is as bad as --fail-on.
    Test {
        model: PathBuf,
        /// text, json, junit or html.
        #[arg(long, default_value = "text")]
        format: String,
        /// The least bad finding that fails the run: error, gap, warning
        /// or note.
        #[arg(long, default_value = "error")]
        fail_on: String,
        /// Only these layers (legal, domain, consistency, completeness,
        /// fit); repeat for more.
        #[arg(long = "layer")]
        layers: Vec<String>,
        /// Extra rule packs (JSON); repeat for more.
        #[arg(long = "rules")]
        rules: Vec<PathBuf>,
        /// Leave out the built-in rule packs.
        #[arg(long)]
        no_builtin_rules: bool,
        /// Write the report here instead of standard output.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Control catalogues (NIST SP 800-53, ISO/IEC 27001, CIS Controls,
    /// Cyber Essentials): list them, show a model's coverage, or map one
    /// into a model so the model tests check every control.
    Controls {
        /// list, coverage or map.
        action: String,
        /// The model (coverage, map).
        model: Option<PathBuf>,
        /// The catalogue id (map; coverage defaults to the frame's).
        catalogue: Option<String>,
        /// map: also hold the design to it in the design frame.
        #[arg(long)]
        hold: bool,
    },
    /// Fit a model made without a design to one: say where each element
    /// belongs among the output's section views, and (--apply) put it
    /// there. With no scope, the model's own design is used.
    Fit {
        model: PathBuf,
        /// The output (scope pack id, such as hld or sec-design) to fit to.
        scope: Option<String>,
        /// Start the design (if the model has none) and place and move
        /// the shapes; the file is written back.
        #[arg(long)]
        apply: bool,
    },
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
    /// Publish the model as one HTML report: every view drawn, with words
    /// that say what it shows, and every matrix the model can give
    /// (relationship, derived, coverage and property matrices).
    Publish {
        model: PathBuf,
        /// The page to write; standard output when left out.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Title in place of the model's name.
        #[arg(long)]
        title: Option<String>,
        /// More image packs to draw with (repeatable).
        #[arg(long = "pack")]
        packs: Vec<PathBuf>,
        /// Leave out the derived matrices.
        #[arg(long)]
        no_derived: bool,
        /// Leave out every matrix.
        #[arg(long)]
        no_matrices: bool,
    },
    /// Draw views as SVG files, one per view.
    Svg {
        model: PathBuf,
        out: PathBuf,
        /// Only views with this name or id (repeatable).
        #[arg(long = "view")]
        views: Vec<String>,
        /// More image packs to draw with (folders holding pack.json;
        /// repeatable). The built-in packs and those in the model folder's
        /// `packs/` are always available.
        #[arg(long = "pack")]
        packs: Vec<PathBuf>,
        /// Draw every view as pictures, whatever it is saved as.
        #[arg(long, conflicts_with = "notation")]
        pictures: bool,
        /// Older word for `--pictures`: symbols are pictures. With
        /// `--symbols`, the views' specialised packs become those sets.
        #[arg(long, conflicts_with = "notation")]
        domain: bool,
        /// With `--pictures` or `--domain`: the specialised packs (vendor
        /// and domain symbol sets) to draw from, by id (comma-separated,
        /// such as `vmware,cisco`). The views' general packs stay.
        #[arg(long)]
        symbols: Option<String>,
        /// Draw every view in ArchiMate notation, whatever it is saved as.
        #[arg(long)]
        notation: bool,
        /// Draw every view's lines Manhattan style (across and down, round
        /// the shapes), whatever it is saved as.
        #[arg(long, conflicts_with = "straight")]
        manhattan: bool,
        /// Draw every view's lines straight, with their saved bends.
        #[arg(long)]
        straight: bool,
        /// Print how tidy each view's lines are: crossings, lines through
        /// shapes, bends.
        #[arg(long)]
        tidiness: bool,
    },
    /// Draw views as an OV-1 style scene (backdrop, pictures, numbered
    /// activities, labelled flows) from ArchiSense scene kits in the packs.
    Scene {
        model: PathBuf,
        out: PathBuf,
        /// Only views with this name or id (repeatable).
        #[arg(long = "view")]
        views: Vec<String>,
        /// More image packs (folders holding pack.json; repeatable).
        #[arg(long = "pack")]
        packs: Vec<PathBuf>,
        /// Use this kit (pack/kit) instead of the best match.
        #[arg(long)]
        kit: Option<String>,
    },
    /// Show views as pictures from image packs, as domain symbols (VMware,
    /// Cisco...), or back as ArchiMate, and save the model folder. Elements
    /// keep their types every way.
    Pictures {
        folder: PathBuf,
        /// `pictures` (or `on`), `domain` for domain symbols, `notation`
        /// (or `off`) for ArchiMate notation.
        show: String,
        /// Views to change, by name or id (repeatable; every view if none).
        #[arg(long = "view")]
        views: Vec<String>,
        /// Packs to draw from, by id, in order: later packs win
        /// (comma-separated; every available pack if not given).
        #[arg(long)]
        packs: Option<String>,
    },
    /// List the image packs a model can use and the pictures they hold.
    Packs {
        /// A model folder, to include the packs in its `packs/` folder.
        model: Option<PathBuf>,
        /// Also list every picture rule.
        #[arg(long)]
        all: bool,
    },
    /// List the scene kits (OV-1 and other scenes) in the packs, and check
    /// each against the kit format. Exits with an error if any kit has
    /// problems, so kit authors can use it in their own checks.
    Kits {
        /// A model folder, to include the packs in its `packs/` folder.
        model: Option<PathBuf>,
        /// More packs to include (folders holding pack.json; repeatable).
        #[arg(long = "pack")]
        packs: Vec<PathBuf>,
    },
    /// Install a pack of pictures and scene kits (a folder holding
    /// pack.json, in ArchiSense's format or Motif's) into Motif's packs
    /// folder, after checking it, so every model can use it.
    PackInstall {
        folder: PathBuf,
        /// Replace an installed pack with the same id.
        #[arg(long)]
        replace: bool,
    },
    /// Draft a new scene kit for a domain with a language model, from the
    /// pictures in the packs. Each draft is checked against the kit format
    /// and sent back with its problems until it passes (three tries). With
    /// --save, adds it to your own pack, where every model can use it.
    KitDraft {
        /// The domain or place, in your words ("a car insurance claim").
        domain: String,
        /// A model whose view the kit is first for: its element names guide
        /// the kit's keywords, and the scene is drawn as a preview.
        #[arg(long)]
        model: Option<PathBuf>,
        #[arg(long)]
        view: Option<String>,
        /// More packs to draw with (folders holding pack.json; repeatable).
        #[arg(long = "pack")]
        packs: Vec<PathBuf>,
        /// The provider to use, by id; the default one otherwise.
        #[arg(long)]
        provider: Option<String>,
        /// Where to write the draft kit.
        #[arg(long, default_value = "kit.json")]
        out: PathBuf,
        /// Add the kit to your own pack (or to the pack folder given).
        #[arg(long)]
        save: bool,
        #[arg(long = "into")]
        into: Option<PathBuf>,
    },
    /// Draw a new picture with the default language model, in the house
    /// style, for an element type (and specialisation). Shows where the
    /// preview went; with --save, adds it to your own pack.
    Art {
        /// What it should show, in your words.
        description: String,
        /// The ArchiMate element type it stands for, such as Equipment.
        #[arg(long = "type")]
        ty: String,
        /// Only for elements with this specialisation, such as "Tank".
        #[arg(long)]
        specialisation: Option<String>,
        /// Hostile, Neutral or Unknown: chosen by an `Affiliation` property.
        #[arg(long)]
        affiliation: Option<String>,
        /// The provider to use, by id; the default one otherwise.
        #[arg(long)]
        provider: Option<String>,
        /// Where to write the preview SVG.
        #[arg(long, default_value = "picture.svg")]
        out: PathBuf,
        /// Add the picture to your own pack (or to the pack folder given).
        #[arg(long)]
        save: bool,
        #[arg(long)]
        pack: Option<PathBuf>,
    },
    /// Vendors' own diagram symbols (Cisco, VMware, Azure, AWS, Kubernetes,
    /// Red Hat, HashiCorp, Linux and technology logos, agentic AI): what
    /// each means in the metamodel, which ArchiMate, NAF and TOGAF
    /// viewpoints it can appear in, a page of them all, and rebuilding a
    /// set from the vendor's copy.
    Icons {
        #[command(subcommand)]
        command: icons::IconsCommand,
    },
    /// Rebuild the VMware icon pack from a copy of VMware's stencils (the
    /// stencil repository or its `svg` folder): each icon is cleaned and
    /// typed (ArchiMate, core, infrastructure and VCF). The pack is built
    /// in; use this when VMware publishes new icons.
    VmwareIcons {
        /// The stencil repository, or its `svg` folder.
        source: PathBuf,
        /// The packs folder to write the `vmware` pack into (Motif's own
        /// packs folder if not given).
        #[arg(long)]
        into: Option<PathBuf>,
    },
    /// Lay out views automatically and save the model folder.
    Layout {
        folder: PathBuf,
        /// Views to lay out, by name or id (repeatable).
        #[arg(long = "view", required = true)]
        views: Vec<String>,
        /// Direction of flow: RIGHT, LEFT, DOWN or UP.
        #[arg(long, default_value = "RIGHT")]
        direction: String,
    },
    /// Draw "made of", "groups" and "assigned to" lines as nesting instead,
    /// and save the model folder.
    Contain {
        folder: PathBuf,
        /// Views to change, by name or id (repeatable).
        #[arg(long = "view", required = true)]
        views: Vec<String>,
    },
    /// List relationships with their cardinality (one to many, many to
    /// many...), or set one's. Setting saves the model folder; Archi keeps
    /// the values as properties.
    Cardinality {
        model: PathBuf,
        /// The relationship: its id, its name, or "Source -> Target" by the
        /// names of its ends. Left out, every relationship is listed.
        relationship: Option<String>,
        /// The source end: 1, 0..1, 1..*, 0..* (or *), or "none" to clear.
        #[arg(long)]
        source: Option<String>,
        /// The target end, as for --source.
        #[arg(long)]
        target: Option<String>,
        /// Both ends at once: one-to-one, one-to-many, many-to-one or
        /// many-to-many.
        #[arg(long, conflicts_with_all = ["source", "target"])]
        kind: Option<String>,
    },
    /// Write a view's many-to-many relationships as matrices (SVG), one
    /// file per relationship type, in place of their tangled lines.
    Matrix {
        model: PathBuf,
        /// The view, by name or id.
        view: String,
        /// Folder to write the SVG files into.
        #[arg(long, default_value = ".")]
        out: PathBuf,
    },
    /// Show what is connected to an element, step by step, as Lens does.
    Explore {
        model: PathBuf,
        /// The element, by id or name.
        element: String,
        /// How many steps out to grow.
        #[arg(long, default_value_t = 1)]
        depth: usize,
        /// Relationship groups to follow: dependency, structure, behaviour,
        /// association or all (comma-separated).
        #[arg(long, default_value = "all")]
        lens: String,
        /// Grow both ways, or by meaning: needs (what it relies on) or
        /// needed-by (what relies on it).
        #[arg(long, default_value = "both")]
        grow: String,
        /// Layers to hide (repeatable); links through them are named.
        #[arg(long = "hide")]
        hide: Vec<String>,
        /// Also draw the picture Lens shows, as an SVG file.
        #[arg(long)]
        svg: Option<PathBuf>,
        /// Picture layout: orbit, layers, flow or 3d; add +nest to draw
        /// made-of, groups and assigned-to as nesting, +manhattan for
        /// square lines (e.g. layers+nest+manhattan).
        #[arg(long, default_value = "orbit")]
        layout: String,
    },
    /// Show what breaks if an element fails, or with --upstream what it relies on.
    Impact {
        model: PathBuf,
        element: String,
        #[arg(long)]
        upstream: bool,
        #[arg(long, default_value = "all")]
        lens: String,
        #[arg(long = "max-steps", default_value_t = 6)]
        max_steps: usize,
        /// Also draw the picture Lens shows, as an SVG file.
        #[arg(long)]
        svg: Option<PathBuf>,
        /// Picture layout: orbit, layers, flow or 3d; add +nest to draw
        /// made-of, groups and assigned-to as nesting, +manhattan for
        /// square lines (e.g. layers+nest+manhattan).
        #[arg(long, default_value = "layers")]
        layout: String,
    },
    /// Show the shortest routes between two elements and what they imply.
    Path {
        model: PathBuf,
        from: String,
        to: String,
        #[arg(long, default_value = "all")]
        lens: String,
        /// Most routes to list.
        #[arg(long, default_value_t = 5)]
        limit: usize,
        /// Also draw the picture Lens shows, as an SVG file.
        #[arg(long)]
        svg: Option<PathBuf>,
    },
    /// Describe a change in words; Claude (or the configured provider)
    /// drafts typed elements and relationships, checked against ArchiMate.
    /// Needs ANTHROPIC_API_KEY for Claude.
    Draft {
        model: PathBuf,
        /// The change, e.g. "add a claims triage service used by the call centre".
        request: String,
        /// The view to add it to, by name or id (the first view otherwise).
        #[arg(long)]
        view: Option<String>,
        /// Add the draft and save the model to this folder.
        #[arg(long)]
        save: Option<PathBuf>,
    },
    /// Read a document (Markdown, Word, PDF or text) into typed model
    /// content: tables, lists and sentences by rule, and with --ai the
    /// prose by the configured language model too. Prints the proposal
    /// with each item's confidence and source.
    Ingest {
        /// The document.
        document: PathBuf,
        /// The model to propose against (an empty one when left out).
        model: Option<PathBuf>,
        /// Let the language model read the prose (needs ANTHROPIC_API_KEY
        /// for Claude).
        #[arg(long)]
        ai: bool,
        /// Leave out anything less confident than this (0 to 1).
        #[arg(long, default_value_t = 0.0)]
        min: f32,
        /// Table mappings to use instead of the detected ones (a JSON list,
        /// as --show-tables prints).
        #[arg(long)]
        tables: Option<PathBuf>,
        /// Print how each table was mapped, as JSON.
        #[arg(long)]
        show_tables: bool,
        /// Add the proposal, with starter views, and save the model to this
        /// folder.
        #[arg(long)]
        save: Option<PathBuf>,
    },
    /// OmniGraffle: read a drawing into a typed model, write a model as a
    /// drawing, or make stencils of typed shapes.
    Graffle {
        #[command(subcommand)]
        command: GraffleCommand,
    },
    /// BPMN 2.0 XML (Camunda Modeler, bpmn.io, Signavio...): read a process
    /// into a typed model, or write a view as a process with its drawing.
    Bpmn {
        #[command(subcommand)]
        command: BpmnCommand,
    },
}

#[derive(Subcommand)]
enum BpmnCommand {
    /// Read a .bpmn file. Every pool, lane, task, event, gateway and flow is
    /// typed in BPMN and translated through the core into ArchiMate; the
    /// diagram becomes a view drawn in BPMN. Writes an Archi file (when
    /// `out` ends in .archimate) or a Motif folder.
    Import { bpmn: PathBuf, out: PathBuf },
    /// Write one view of a model as BPMN 2.0 XML with its drawing.
    Export {
        model: PathBuf,
        bpmn: PathBuf,
        /// The view's name or id; the first view drawn in BPMN if left out.
        #[arg(long)]
        view: Option<String>,
    },
}

#[derive(Subcommand)]
enum GraffleCommand {
    /// Read an OmniGraffle document (flat, package or zipped) into a Motif
    /// folder. Every shape and line is typed, through the baseline core,
    /// and the report lists the ones typed by reading the drawing.
    Import {
        graffle: PathBuf,
        folder: PathBuf,
        /// The language to model in: archimate, c4, infra, sysml, bpmn,
        /// vcf or core.
        #[arg(long, default_value = "archimate")]
        language: String,
        /// Drawing rules to use instead of the built-in ones (JSON, as
        /// `motif graffle rules` prints).
        #[arg(long)]
        rules: Option<PathBuf>,
    },
    /// Write a model as an OmniGraffle document: one canvas per view, every
    /// shape and line carrying its type and meaning in its data.
    Export {
        model: PathBuf,
        graffle: PathBuf,
        /// Only views with this name or id (repeatable).
        #[arg(long = "view")]
        views: Vec<String>,
        /// Draw every view in C4 notation.
        #[arg(long)]
        c4: bool,
        /// Write OmniGraffle 7.16's zipped form instead of the flat file
        /// every version opens.
        #[arg(long)]
        zipped: bool,
        /// Leave out the last canvas of elements no view shows.
        #[arg(long)]
        views_only: bool,
    },
    /// Write OmniGraffle stencils of typed shapes, one per language.
    Stencils {
        folder: PathBuf,
        /// Languages (repeatable; every one if none).
        #[arg(long = "language")]
        languages: Vec<String>,
    },
    /// Print the built-in drawing rules, to copy and change.
    Rules,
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

pub(crate) fn actor() -> Actor {
    Actor::person(std::env::var("USER").unwrap_or_else(|_| "motif".into()))
}

/// ArchiMate and Archi's notations, with the core and the other languages
/// a model may be in (C4, infrastructure, SysML v2, BPMN).
pub(crate) fn registry() -> Arc<motif_meta::Registry> {
    motif_graffle::registry()
}

fn is_graffle(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("graffle") || e.eq_ignore_ascii_case("gstencil"))
}

/// `motif controls`.
fn controls(action: &str, model: Option<&Path>, catalogue: Option<&str>, hold: bool) -> Result<()> {
    use motif_domain::controls::{self, Status};
    let pick = |id: &str| {
        controls::catalogue(id).ok_or_else(|| {
            let ids: Vec<&str> = controls::catalogues()
                .iter()
                .map(|c| c.id.as_str())
                .collect();
            format!("no control catalogue `{id}` (there are {})", ids.join(", "))
        })
    };
    if action == "list" {
        match catalogue.or(model.and_then(|m| m.to_str())) {
            Some(id) => {
                let cat = pick(id)?;
                println!("{} ({})\n{}\n", cat.name, cat.version, cat.licence);
                for c in &cat.controls {
                    println!("{:8} {:45} {}", c.id, c.name, c.covered_by.join(" "));
                }
            }
            None => {
                for c in controls::catalogues() {
                    println!(
                        "{:18} {:4} controls  {} ({})",
                        c.id,
                        c.controls.len(),
                        c.name,
                        c.version
                    );
                }
            }
        }
        return Ok(());
    }
    let path = model.ok_or("give the model")?;
    let mut m = load(path, false)?;
    let a = actor();
    let frame = motif_domain::frame::Frame::read(&m);
    let cats: Vec<&controls::Catalogue> = match catalogue {
        Some(id) => vec![pick(id)?],
        None => frame.catalogues(),
    };
    if cats.is_empty() {
        return Err("the design frame names no control catalogue: give one".into());
    }
    match action {
        "coverage" => {
            for cat in cats {
                let cov = controls::coverage(&m, &a, cat);
                let done = cov
                    .iter()
                    .filter(|c| matches!(c.status, Status::Implemented(_) | Status::Waived(_)))
                    .count();
                println!("{}: {done} of {} controls met", cat.name, cov.len());
                for c in cov {
                    let says = match &c.status {
                        Status::Implemented(by) => format!("met by {} element(s)", by.len()),
                        Status::Waived(_) => "waived".into(),
                        Status::Unimplemented(_) => "mapped, nothing implements it".into(),
                        Status::Candidates(by) => {
                            format!("not mapped; {} element(s) could", by.len())
                        }
                        Status::Uncovered => "nothing covers it".into(),
                    };
                    println!("  {:8} {:45} {says}", c.control.id, c.control.name);
                }
            }
        }
        "map" => {
            for cat in cats {
                let cmds = controls::map(&m, &a, cat);
                let n = cmds.len();
                m.apply(&a, cmds).map_err(|e| e.to_string())?;
                println!("{}: {n} change(s)", cat.name);
                if hold {
                    let mut f = motif_domain::frame::Frame::read(&m);
                    if !f.has_controls(&cat.id) {
                        f.toggle_controls(&cat.id);
                        let meta = f.write(m.meta());
                        m.apply(&a, vec![motif_model::Command::SetMeta(Box::new(meta))])
                            .map_err(|e| e.to_string())?;
                    }
                }
            }
            if path.is_dir() {
                motif_format::Store::default()
                    .save(&m, &a, path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
            } else {
                let bytes = motif_archi::export(&m, &a).map_err(|e| e.to_string())?;
                std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        other => return Err(format!("`{other}`: say list, coverage or map")),
    }
    Ok(())
}

/// `motif fit`: where a model's elements belong in a design's output.
fn fit(path: &Path, scope: Option<&str>, apply: bool) -> Result<()> {
    use motif_guide::{design, fit, Design};
    let mut m = load(path, false)?;
    let a = actor();
    let id = match (scope, Design::read(&m)) {
        (Some(s), _) => s.to_string(),
        (None, Some(d)) => d.scope.clone(),
        (None, None) => {
            println!("The model has no design yet. Outputs that take most of it:");
            for (id, name, n) in fit::rank(&m, &a).into_iter().take(6) {
                println!("  {id:18} {name} (takes {n} element(s))");
            }
            return Ok(());
        }
    };
    let pack = motif_guide::scope_pack(&id).ok_or_else(|| format!("no output `{id}`"))?;
    let started = Design::read(&m).is_some_and(|d| d.scopes().contains(&pack.id));
    if !started {
        if !apply {
            println!(
                "(the model is not fitted to {} yet: --apply starts it)",
                pack.name
            );
        }
        let t: Vec<String> = vec![];
        let cmds = design::start(&m, &a, &pack, "", "", &t);
        m.apply(&a, cmds).map_err(|e| e.to_string())?;
    }
    let d = Design::read(&m).ok_or("no design")?;
    let advice = fit::advise(&m, &a, &pack, &d);
    for l in advice.lines() {
        println!("{l}");
    }
    if !apply {
        return Ok(());
    }
    let cmds = fit::apply(&m, &a, &advice);
    m.apply(&a, cmds).map_err(|e| e.to_string())?;
    println!("Placed or moved {} element(s)", advice.actions());
    if path.is_dir() {
        motif_format::Store::default()
            .save(&m, &a, path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    } else {
        let bytes = motif_archi::export(&m, &a).map_err(|e| e.to_string())?;
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// `motif test`: run the model tests and report.
fn test(
    model: &Path,
    format: &str,
    fail_on: &str,
    layers: &[String],
    rules: &[PathBuf],
    no_builtin_rules: bool,
    out: Option<&Path>,
) -> Result<()> {
    let m = load(model, false)?;
    let fail = motif_test::Severity::parse(fail_on)
        .ok_or_else(|| format!("--fail-on: `{fail_on}` is not error, gap, warning or note"))?;
    let mut options = motif_test::Options {
        no_builtin_packs: no_builtin_rules,
        ..Default::default()
    };
    for l in layers {
        options.layers.push(
            motif_test::Layer::parse(l).ok_or_else(|| format!("--layer: `{l}` is not a layer"))?,
        );
    }
    for p in rules {
        let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
        options.packs.push(
            motif_test::RulePack::from_json(&text).map_err(|e| format!("{}: {e}", p.display()))?,
        );
    }
    let a = actor();
    let report = motif_test::run(&m, &a, &options);
    let name = if m.meta().name.is_empty() {
        model.display().to_string()
    } else {
        m.meta().name.clone()
    };
    let body = match format {
        "text" => motif_test::text(&report),
        "json" => serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?,
        "junit" => motif_test::junit(&report, &name, fail),
        "html" => motif_test::html(&report, &name),
        other => {
            return Err(format!(
                "--format: `{other}` is not text, json, junit or html"
            ))
        }
    };
    match out {
        Some(p) => std::fs::write(p, body).map_err(|e| format!("{}: {e}", p.display()))?,
        None => print!("{body}"),
    }
    if report.passes(fail) {
        Ok(())
    } else {
        Err(format!(
            "the model fails: findings at or above {}",
            fail.label().to_lowercase()
        ))
    }
}

fn load(path: &Path, repair: bool) -> Result<Model> {
    let at = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    if path.is_dir() && !is_graffle(path) {
        let mut m = Model::new(registry());
        motif_format::Store::default()
            .load(&mut m, &actor(), path)
            .map_err(|e| at(&e))?;
        Ok(m)
    } else if is_graffle(path) {
        let got = motif_graffle::import_path(path, &Default::default()).map_err(|e| at(&e))?;
        Ok(got.model)
    } else if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bpmn"))
    {
        let xml = std::fs::read_to_string(path).map_err(|e| at(&e))?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        Ok(motif_graffle::bpmn::import(&xml, &name)
            .map_err(|e| at(&e))?
            .0)
    } else {
        let bytes = std::fs::read(path).map_err(|e| at(&e))?;
        let options = motif_archi::ImportOptions { repair };
        motif_archi::import_with(&bytes, registry(), &actor(), options).map_err(|e| at(&e))
    }
}

/// The packs a model can draw with: the built-in ones, then the shared
/// ones (such as ArchiSense's, through `MOTIF_PACKS`), then those in the
/// model folder's `packs/`, then any given on the command line. Later packs
/// win when a view does not choose. A shared pack that fails to load is
/// reported and skipped.
fn images_for(
    model: &Path,
    extra: &[PathBuf],
    registry: &motif_meta::Registry,
) -> Result<motif_pack::Images> {
    let mut packs = motif_pack::builtin(registry);
    for p in motif_pack::shared(registry) {
        match p {
            Ok(p) => packs.push(p),
            Err(e) => eprintln!("motif: shared pack not loaded: {e}"),
        }
    }
    if model.is_dir() {
        for p in motif_pack::discover(&model.join("packs"), registry) {
            packs.push(p.map_err(|e| e.to_string())?);
        }
    }
    for p in extra {
        match motif_pack::Pack::load(p, registry) {
            Ok(p) => packs.push(p),
            // ArchiSense packs of drawing code only: nothing to draw with here.
            Err(e @ motif_pack::PackError::NoPictures(_)) => eprintln!("motif: skipped: {e}"),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(motif_pack::Images::new(packs))
}

fn clear_picture_choices(objs: &mut [motif_model::view::ViewObject]) {
    for o in objs {
        o.picture = None;
        clear_picture_choices(&mut o.children);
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
        Command::Ai { command } => ai::run(command)?,
        Command::Naf { command } => naf::run(command)?,
        Command::Icons { command } => icons::run(command)?,
        Command::Taxonomy {
            model,
            viewpoint,
            ty,
            parts,
            kinds,
        } => naf::taxonomy(model, viewpoint, ty, parts, kinds)?,
        Command::Ontology {
            model,
            viewpoint,
            out,
            import,
            save,
        } => naf::ontology(model, viewpoint, out, import, save)?,
        Command::Dictionary {
            model,
            html,
            markdown,
            ste,
        } => naf::dictionary(model, html, markdown, ste)?,
        Command::Graffle { command } => graffle(command)?,
        Command::Bpmn { command } => bpmn(command)?,
        Command::Publish {
            model,
            out,
            title,
            packs,
            no_derived,
            no_matrices,
        } => {
            let m = load(&model, false)?;
            let a = actor();
            let images = images_for(&model, &packs, m.registry())?;
            let report = motif_report::publish(
                &m,
                &a,
                &motif_report::Options {
                    title,
                    derived: !no_derived,
                    matrices: !no_matrices,
                },
            );
            let figure = |v: &motif_model::ObjectId| {
                motif_render::scene_with(&m, &a, v, &images)
                    .ok()
                    .map(|s| motif_render::svg(&s))
            };
            let source = model
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
            let html = report.to_html(&figure, &format!("Published by Motif from {source}"));
            match &out {
                Some(p) => {
                    std::fs::write(p, html).map_err(|e| format!("{}: {e}", p.display()))?;
                    eprintln!(
                        "wrote {} views and {} matrices to {}",
                        report.views.len(),
                        report.matrices.len(),
                        p.display()
                    );
                }
                None => print!("{html}"),
            }
        }
        Command::Test {
            model,
            format,
            fail_on,
            layers,
            rules,
            no_builtin_rules,
            out,
        } => test(
            &model,
            &format,
            &fail_on,
            &layers,
            &rules,
            no_builtin_rules,
            out.as_deref(),
        )?,
        Command::Validate { model } => {
            let m = load(&model, false)?;
            println!("{}: valid; {}", model.display(), summary(&m));
            // Nesting should stand for a relationship, as in Archi.
            let a = actor();
            let mut loose = vec![];
            for v in m.visible_views(&a) {
                for (n, t) in motif_edit::nesting::unrelated(&m, &a, v) {
                    let name = |id| m.get(&a, id).map(|c| c.name.clone()).unwrap_or_default();
                    loose.push(format!(
                        "  {}: {} holds {} (suggest {})",
                        v.name,
                        name(&n.parent),
                        name(&n.child),
                        t.local_name()
                            .trim_end_matches("Relationship")
                            .to_lowercase()
                    ));
                }
            }
            if !loose.is_empty() {
                println!(
                    "{} nested element(s) with no relationship to what holds them:",
                    loose.len()
                );
                for l in &loose {
                    println!("{l}");
                }
            }
            if let Some(p) = motif_format::provenance(&model) {
                println!(
                    "in Git at {} on {} ({})",
                    if p.path.is_empty() {
                        "the repository root"
                    } else {
                        &p.path
                    },
                    p.branch.as_deref().unwrap_or("a detached HEAD"),
                    p.commit
                        .as_deref()
                        .map(|c| &c[..c.len().min(12)])
                        .unwrap_or("no commits yet")
                );
            }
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
        Command::Scene {
            model,
            out,
            views,
            packs,
            kit,
        } => {
            let m = load(&model, false)?;
            let a = actor();
            let images = images_for(&model, &packs, m.registry())?;
            let kit = kit.as_deref().map(|k| k.split_once('/').unwrap_or(("", k)));
            std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            let mut written = 0;
            for v in m.visible_views(&a) {
                if !views.is_empty() && !views.iter().any(|s| *s == v.name || *s == v.id.0) {
                    continue;
                }
                let Some(d) = motif_render::ov1::draw(&m, &a, &v.id, &images, kit) else {
                    match motif_render::ov1::rank(&m, &a, &v.id, &images).first() {
                        Some((p, k, sc, found)) => println!(
                            "{}: no scene kit fits (nearest {p}/{k}, score {sc}, words: {})",
                            v.name,
                            found.join(", ")
                        ),
                        None => println!("{}: no scene kit fits", v.name),
                    }
                    continue;
                };
                let path = out.join(format!("{}.svg", file_name(&v.name, &v.id.0)));
                std::fs::write(&path, &d.svg).map_err(|e| format!("{}: {e}", path.display()))?;
                println!(
                    "{}: {}/{} ({}), {} drawn, {} not drawn -> {}",
                    v.name,
                    d.kit.0,
                    d.kit.1,
                    d.why,
                    d.spots.len(),
                    d.left_out.len(),
                    path.display()
                );
                written += 1;
            }
            if written == 0 && !views.is_empty() {
                return Err(format!("no scene drawn for {}", views.join(", ")));
            }
        }
        Command::Svg {
            model,
            out,
            views,
            packs,
            pictures,
            domain,
            symbols,
            notation,
            manhattan,
            straight,
            tidiness,
        } => {
            let mut m = load(&model, false)?;
            let a = actor();
            let images = images_for(&model, &packs, m.registry())?;
            let symbols: Vec<String> = symbols
                .as_deref()
                .unwrap_or("")
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            if pictures || domain || notation || manhattan || straight {
                // Drawn that way only: the model is not saved.
                let commands = m
                    .visible_views(&a)
                    .map(|v| {
                        let mut v = v.clone();
                        if pictures || domain {
                            // Symbols are pictures: `--domain` is the
                            // older word for the same look.
                            v.representation = Representation::Pictures;
                            if !symbols.is_empty() {
                                // The view's general packs stay; its
                                // specialised packs become these.
                                if v.packs.is_empty() {
                                    v.packs = images
                                        .chosen(&[])
                                        .iter()
                                        .filter(|p| !p.manifest.specialised)
                                        .map(|p| p.id().to_string())
                                        .collect();
                                }
                                v.packs.retain(|p| !images.is_specialised(p));
                                v.packs.extend(symbols.iter().cloned());
                            }
                        } else if notation {
                            v.representation = Representation::Notation;
                            clear_picture_choices(&mut v.children);
                        }
                        if manhattan || straight {
                            v.set_manhattan(manhattan);
                        }
                        motif_model::Command::ReplaceView(Box::new(v))
                    })
                    .collect();
                m.apply(&a, commands).map_err(|e| e.to_string())?;
            }
            std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            let mut written = 0;
            for v in m.visible_views(&a) {
                if !views.is_empty() && !views.iter().any(|s| *s == v.name || *s == v.id.0) {
                    continue;
                }
                let scene =
                    motif_render::scene_with(&m, &a, &v.id, &images).map_err(|e| e.to_string())?;
                if tidiness {
                    let q = motif_render::route::view_quality(&scene, v);
                    println!(
                        "{}: {} crossings, {} through shapes, {} bends, {} overlapping",
                        v.name, q.crossings, q.through_shapes, q.bends, q.overlaps
                    );
                }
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
        Command::Pictures {
            folder,
            show,
            views,
            packs,
        } => {
            if !folder.is_dir() {
                return Err(format!(
                    "{}: pictures works on Motif folders",
                    folder.display()
                ));
            }
            let Some(show) = Representation::parse(&show) else {
                return Err(format!(
                    "{show:?}: use pictures, domain or notation (on or off)"
                ));
            };
            let mut m = load(&folder, false)?;
            let a = actor();
            let packs: Option<Vec<String>> = packs.map(|p| {
                p.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            });
            if let Some(ids) = &packs {
                let images = images_for(&folder, &[], m.registry())?;
                for id in ids {
                    if images.pack(id).is_none() {
                        let known: Vec<&str> = images.packs().iter().map(|p| p.id()).collect();
                        return Err(format!("no pack `{id}`; available: {}", known.join(", ")));
                    }
                }
            }
            let mut commands = vec![];
            let mut names = vec![];
            for v in m.visible_views(&a) {
                if views.is_empty() || views.iter().any(|s| *s == v.name || *s == v.id.0) {
                    let mut new = v.clone();
                    new.representation = show;
                    if let Some(p) = &packs {
                        new.packs = p.clone();
                    }
                    if new != *v {
                        names.push(v.name.clone());
                        commands.push(motif_model::Command::ReplaceView(Box::new(new)));
                    }
                }
            }
            let named =
                |v: &motif_model::view::View| views.iter().any(|s| *s == v.name || *s == v.id.0);
            if !views.is_empty() && !m.visible_views(&a).any(named) {
                return Err(format!("no view named {}", views.join(", ")));
            }
            m.apply(&a, commands).map_err(|e| e.to_string())?;
            motif_format::Store::default()
                .save(&m, &a, &folder)
                .map_err(|e| format!("{}: {e}", folder.display()))?;
            let how = match show {
                Representation::Pictures => "pictures",
                Representation::Notation => "ArchiMate",
            };
            if names.is_empty() {
                println!("no views changed");
            } else {
                println!("{} views now show {how}: {}", names.len(), names.join(", "));
            }
        }
        Command::PackInstall { folder, replace } => {
            let r = registry();
            let pack = motif_pack::Pack::load(&folder, &r).map_err(|e| e.to_string())?;
            let id = pack.id().to_string();
            if id.is_empty()
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
            {
                return Err(format!("pack id `{id}` must be letters, digits, - or _"));
            }
            let images = {
                let mut packs = motif_pack::builtin(&r);
                packs.extend(motif_pack::shared(&r).into_iter().flatten());
                packs.push(pack);
                motif_pack::Images::new(packs)
            };
            let mut bad = vec![];
            for (p, kit, k) in images.kits() {
                if p != id {
                    continue;
                }
                for problem in motif_render::ov1::check(k, &images) {
                    bad.push(format!("{kit}: {problem}"));
                }
            }
            if !bad.is_empty() {
                return Err(format!(
                    "not installed; its kits have problems:\n  {}",
                    bad.join("\n  ")
                ));
            }
            let root = motif_pack::own_packs_dir().ok_or("cannot find Motif's packs folder")?;
            let to = root.join(&id);
            if to.exists() {
                if !replace {
                    return Err(format!(
                        "{} is installed already; add --replace",
                        to.display()
                    ));
                }
                std::fs::remove_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
            }
            copy_dir(&folder, &to)?;
            println!("installed {id} into {}", to.display());
        }
        Command::KitDraft {
            domain,
            model,
            view,
            packs,
            provider,
            out,
            save,
            into,
        } => kit_draft(
            &domain,
            model.as_deref(),
            view.as_deref(),
            &packs,
            provider.as_deref(),
            &out,
            save.then(|| into.or_else(motif_pack::art::own_pack_dir)),
        )?,
        Command::Kits { model, packs } => {
            let r = registry();
            let images = images_for(model.as_deref().unwrap_or(Path::new("")), &packs, &r)?;
            let mut bad = 0;
            let kits = images.kits();
            for (pack, kit, k) in &kits {
                let problems = motif_render::ov1::check(k, &images);
                let title = k.get("title").and_then(|t| t.as_str()).unwrap_or("");
                let mark = if problems.is_empty() { "ok " } else { "BAD" };
                println!("{mark} {pack}/{kit}  {title}");
                for p in problems.iter().take(12) {
                    println!("      {p}");
                }
                if problems.len() > 12 {
                    println!("      … and {} more", problems.len() - 12);
                }
                bad += usize::from(!problems.is_empty());
            }
            println!("{} kits, {bad} with problems", kits.len());
            if bad > 0 {
                return Err(format!("{bad} kit(s) cannot be drawn"));
            }
        }
        Command::Packs { model, all } => {
            let r = registry();
            let images = match &model {
                Some(m) => images_for(m, &[], &r)?,
                None => images_for(Path::new(""), &[], &r)?,
            };
            for p in images.packs() {
                let where_ = p
                    .dir
                    .as_ref()
                    .map(|d| d.display().to_string())
                    .unwrap_or_else(|| "built in".into());
                println!(
                    "{}  {} {}  ({} pictures, {} rules, {where_})",
                    p.id(),
                    p.manifest.name,
                    p.manifest.version,
                    p.pictures().count(),
                    p.images().count()
                );
                if !p.manifest.description.is_empty() {
                    println!("    {}", p.manifest.description);
                }
                if all {
                    for rule in p.images() {
                        let mut when = String::new();
                        if let Some(s) = rule.specialisation {
                            when.push_str(&format!(" · {s}"));
                        }
                        if let Some(w) = rule.when {
                            when.push_str(&format!(" · {} = {}", w.property, w.equals));
                        }
                        println!(
                            "    {}{when}: {} ({})",
                            rule.applies_to.map_or("Any element", |t| t.local_name()),
                            rule.caption.unwrap_or("-"),
                            rule.file
                        );
                    }
                }
            }
        }
        Command::VmwareIcons { source, into } => {
            let into = into
                .or_else(motif_pack::own_packs_dir)
                .ok_or("no packs folder: give --into")?;
            let done = motif_infra::icons::install(&source, &into).map_err(|e| e.to_string())?;
            println!(
                "{} VMware icons typed and installed in {}",
                done.icons.len(),
                done.dir.display()
            );
            if !done.missing.is_empty() {
                println!("not in the copy: {}", done.missing.join(", "));
            }
            if !done.untyped.is_empty() {
                println!(
                    "left out, no typing for them yet: {}",
                    done.untyped.join(", ")
                );
            }
            for (f, why) in &done.refused {
                println!("refused {f}: {why}");
            }
        }
        Command::Art {
            description,
            ty,
            specialisation,
            affiliation,
            provider,
            out,
            save,
            pack,
        } => art(
            &description,
            &ty,
            specialisation.as_deref(),
            affiliation.as_deref(),
            provider.as_deref(),
            &out,
            save.then(|| pack.or_else(motif_pack::art::own_pack_dir)),
        )?,
        Command::Layout {
            folder,
            views,
            direction,
        } => {
            use motif_layout::LayoutEngine;
            if !folder.is_dir() {
                return Err(format!(
                    "{}: layout works on Motif folders",
                    folder.display()
                ));
            }
            let mut m = load(&folder, false)?;
            let a = actor();
            let mut options = motif_layout::LayoutOptions::new();
            options.insert(motif_layout::options::DIRECTION.into(), direction);
            let mut commands = vec![];
            for v in m.visible_views(&a) {
                if views.iter().any(|s| *s == v.name || *s == v.id.0) {
                    let placement = motif_layout::Layered
                        .layout(&motif_layout::graph_of(v), &options)
                        .map_err(|e| e.to_string())?;
                    let mut new = motif_layout::apply(v, &placement);
                    motif_layout::keep_stack(v, &mut new);
                    commands.push(motif_model::Command::ReplaceView(Box::new(new)));
                }
            }
            if commands.is_empty() {
                return Err(format!("no view named {}", views.join(", ")));
            }
            let n = commands.len();
            m.apply(&a, commands).map_err(|e| e.to_string())?;
            motif_format::Store::default()
                .save(&m, &a, &folder)
                .map_err(|e| format!("{}: {e}", folder.display()))?;
            println!("laid out {n} views in {}", folder.display());
        }
        Command::Matrix { model, view, out } => {
            let m = load(&model, false)?;
            let a = actor();
            let v = m
                .visible_views(&a)
                .find(|v| v.name == view || v.id.0 == view)
                .ok_or_else(|| format!("no view named {view}"))?;
            let all = motif_render::matrix::many_to_many(&m, &a, v);
            if all.is_empty() {
                println!("{}: no relationship type joins many to many", v.name);
            }
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            for mx in &all {
                let file = out.join(format!(
                    "{}-{}.svg",
                    slug(&v.name),
                    slug(mx.ty.local_name())
                ));
                std::fs::write(&file, motif_render::matrix::svg(mx))
                    .map_err(|e| format!("{}: {e}", file.display()))?;
                println!(
                    "{}: {} lines, {} x {} -> {}",
                    mx.ty.local_name(),
                    mx.lines.len(),
                    mx.rows.len(),
                    mx.cols.len(),
                    file.display()
                );
            }
        }
        Command::Controls {
            action,
            model,
            catalogue,
            hold,
        } => controls(&action, model.as_deref(), catalogue.as_deref(), hold)?,
        Command::Fit {
            model,
            scope,
            apply,
        } => fit(&model, scope.as_deref(), apply)?,
        Command::Contain { folder, views } => {
            if !folder.is_dir() {
                return Err(format!(
                    "{}: contain works on Motif folders",
                    folder.display()
                ));
            }
            let mut m = load(&folder, false)?;
            let a = actor();
            let ids: Vec<(motif_model::ObjectId, String)> = m
                .visible_views(&a)
                .filter(|v| views.iter().any(|s| *s == v.name || *s == v.id.0))
                .map(|v| (v.id.clone(), v.name.clone()))
                .collect();
            if ids.is_empty() {
                return Err(format!("no view named {}", views.join(", ")));
            }
            for (id, name) in ids {
                let v = m.view(&a, &id).map_err(|e| e.to_string())?;
                let chosen = motif_edit::contain::candidates(&m, &a, v);
                let plan =
                    motif_edit::contain::contain(&m, &a, &id, chosen).map_err(|e| e.to_string())?;
                let n = plan.nested.len();
                for c in &plan.nested {
                    let nm = |x| m.get(&a, x).map(|c| c.name.clone()).unwrap_or_default();
                    println!("  {name}: {} now holds {}", nm(&c.parent), nm(&c.child));
                }
                m.apply(&a, plan.commands).map_err(|e| e.to_string())?;
                println!(
                    "{name}: {n} line(s) drawn as nesting{}",
                    if plan.emptied > 0 {
                        format!(", {} empty group(s) taken away", plan.emptied)
                    } else {
                        String::new()
                    }
                );
            }
            motif_format::Store::default()
                .save(&m, &a, &folder)
                .map_err(|e| format!("{}: {e}", folder.display()))?;
        }
        Command::Cardinality {
            model,
            relationship,
            source,
            target,
            kind,
        } => cardinality_cmd(&model, relationship, source, target, kind)?,
        Command::Explore {
            model,
            element,
            depth,
            lens,
            grow,
            hide,
            svg,
            layout,
        } => {
            let m = load(&model, false)?;
            let a = actor();
            let g = motif_explore::Graph::new(&m.query(&a), m.registry());
            let lens = motif_explore::Lens::parse(&lens)?;
            let dir = match grow.as_str() {
                "both" => motif_explore::Grow::Both,
                "needs" => motif_explore::Grow::Needs,
                "needed-by" => motif_explore::Grow::NeededBy,
                other => return Err(format!("--grow {other:?}: use both, needs or needed-by")),
            };
            let hidden = hide
                .iter()
                .map(|h| motif_explore::Layer::parse(h).ok_or(format!("unknown layer {h:?}")))
                .collect::<Result<std::collections::HashSet<_>>>()?;
            let start = find(&g, &element)?;
            println!("{}", label(&g, start));
            let mut shown = std::collections::HashSet::from([start]);
            let mut frontier = vec![start];
            for step in 1..=depth.max(1) {
                let mut next = vec![];
                for &n in &frontier {
                    for r in g.grow(n, lens, dir, &hidden) {
                        if !shown.insert(r.node) {
                            continue;
                        }
                        next.push(r.node);
                        let how = if r.via.is_empty() {
                            g.touching(n)
                                .iter()
                                .map(|&x| g.rel(x))
                                .filter(|x| x.other(n) == r.node && lens.follows(x.kind))
                                .map(|x| x.verb_from(n))
                                .collect::<Vec<_>>()
                                .join(", ")
                        } else {
                            format!(
                                "is linked through hidden {} to",
                                r.via
                                    .iter()
                                    .map(|v| g.node(*v).name.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        };
                        let indent = "  ".repeat(step);
                        let from = if step > 1 {
                            format!("{} ", g.node(n).name)
                        } else {
                            String::new()
                        };
                        println!("{indent}{from}{how} {}", label(&g, r.node));
                    }
                }
                frontier = next;
            }
            let more: usize = frontier
                .iter()
                .map(|&n| g.more(n, &shown, lens, dir, &hidden))
                .sum();
            println!(
                "{} elements shown; {more} more one step further",
                shown.len()
            );
            if let Some(out) = svg {
                let mut sess = motif_explore::Session::new(&g, start);
                sess.lens = lens;
                sess.grow = dir;
                sess.hidden = hidden;
                sess.shown = shown.into_iter().collect();
                draw_lens(&g, &sess, &layout, &out, m.registry())?;
            }
        }
        Command::Impact {
            model,
            element,
            upstream,
            lens,
            max_steps,
            svg,
            layout,
        } => {
            let m = load(&model, false)?;
            let a = actor();
            let g = motif_explore::Graph::new(&m.query(&a), m.registry());
            let lens = motif_explore::Lens::parse(&lens)?;
            let start = find(&g, &element)?;
            let flow = if upstream {
                motif_explore::Flow::Upstream
            } else {
                motif_explore::Flow::Downstream
            };
            let imp = g.impact(start, lens, flow, max_steps);
            let hit = imp.affected(&g);
            println!(
                "{} {} {} elements:",
                label(&g, start),
                if upstream {
                    "relies on"
                } else {
                    "is relied on by"
                },
                hit.len()
            );
            for n in hit {
                println!(
                    "  {} step{}  {}",
                    imp.steps[&n],
                    if imp.steps[&n] == 1 { " " } else { "s" },
                    label(&g, n)
                );
                println!("           {}", g.describe(&imp.route_to(&g, n)));
            }
            if let Some(out) = svg {
                let mut sess = motif_explore::Session::new(&g, start);
                sess.lens = lens;
                sess.impact(&g, start, flow);
                draw_lens(&g, &sess, &layout, &out, m.registry())?;
            }
        }
        Command::Path {
            model,
            from,
            to,
            lens,
            limit,
            svg,
        } => {
            let m = load(&model, false)?;
            let a = actor();
            let g = motif_explore::Graph::new(&m.query(&a), m.registry());
            let lens = motif_explore::Lens::parse(&lens)?;
            let (x, y) = (find(&g, &from)?, find(&g, &to)?);
            let routes = g.routes(x, y, lens, 10, limit);
            if routes.is_empty() {
                return Err(format!(
                    "no route from {} to {}",
                    label(&g, x),
                    label(&g, y)
                ));
            }
            println!(
                "{} shortest route{} of {} steps:",
                routes.len(),
                if routes.len() == 1 { "" } else { "s" },
                routes[0].len()
            );
            for (i, r) in routes.iter().enumerate() {
                println!("{}. {}", i + 1, g.describe(r));
                match motif_explore::derive(&g, m.registry(), r) {
                    Some(d) => println!(
                        "   derived: {} {} {} ({}{})",
                        g.node(d.source).name,
                        d.kind.verb().0,
                        g.node(d.target).name,
                        match d.certainty {
                            motif_explore::Certainty::Valid => "valid",
                            motif_explore::Certainty::Potential => "potential",
                        },
                        if d.rules.is_empty() {
                            String::new()
                        } else {
                            format!(", by {}", d.rules.join(", "))
                        }
                    ),
                    None => {
                        println!("   derived: nothing; the route only shows they are connected")
                    }
                }
            }
            if let Some(out) = svg {
                let mut sess = motif_explore::Session::new(&g, x);
                sess.lens = lens;
                sess.route(&g, x, y);
                draw_lens(&g, &sess, "orbit", &out, m.registry())?;
            }
        }
        Command::Draft {
            model,
            request,
            view,
            save,
        } => draft(&model, &request, view.as_deref(), save.as_deref())?,
        Command::Ingest {
            document,
            model,
            ai,
            min,
            tables,
            show_tables,
            save,
        } => ingest(
            &document,
            model.as_deref(),
            ai,
            min,
            tables.as_deref(),
            show_tables,
            save.as_deref(),
        )?,
    }
    Ok(())
}

/// Draw a picture with a language model, write a preview, and add it to a
/// pack if asked.
/// Copy a pack folder, files and subfolders, leaving out hidden files and
/// Python caches.
fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for e in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let e = e.map_err(|e| e.to_string())?;
        let name = e.file_name();
        let n = name.to_string_lossy();
        if n.starts_with('.') || n == "__pycache__" {
            continue;
        }
        let (src, dst) = (e.path(), to.join(&name));
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else if src.is_file() {
            std::fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn kit_draft(
    domain: &str,
    model: Option<&Path>,
    view: Option<&str>,
    packs: &[PathBuf],
    provider: Option<&str>,
    out: &Path,
    save: Option<Option<PathBuf>>,
) -> Result<()> {
    let r = registry();
    let loaded = match model {
        Some(m) => Some(load(m, false)?),
        None => None,
    };
    let images = images_for(model.unwrap_or(Path::new("")), packs, &r)?;
    let a = actor();
    // The view's element names, so the kit's words match them.
    let target = match (&loaded, view) {
        (Some(m), Some(name)) => Some(
            m.visible_views(&a)
                .find(|v| v.name == name || v.id.0 == name)
                .ok_or(format!("no view named {name}"))?
                .id
                .clone(),
        ),
        _ => None,
    };
    let names: Vec<String> = match (&loaded, &target) {
        (Some(m), Some(id)) => {
            let v = m.view(&a, id).map_err(|e| e.to_string())?;
            let mut seen = std::collections::BTreeSet::new();
            v.objects()
                .into_iter()
                .filter_map(|o| o.concept.clone())
                .filter_map(|c| m.get(&a, &c).ok())
                .filter(|c| c.endpoints.is_none() && seen.insert(c.name.clone()))
                .map(|c| format!("{} ({})", c.name, c.ty.local_name()))
                .collect()
        }
        _ => vec![],
    };
    let mut pictures: Vec<String> = images
        .scene_assets()
        .into_iter()
        .map(|(n, _, s)| {
            format!(
                "{n}: {} ({})",
                s.description.as_deref().unwrap_or(n),
                s.width.map(|w| w.to_string()).unwrap_or_else(|| "?".into())
            )
        })
        .collect();
    for d in motif_render::ov1::DRAWINGS {
        pictures.push(format!("{d}: Motif's own drawing"));
    }
    // A kit that draws in full, to copy the shape of.
    let example = images
        .kits()
        .into_iter()
        .find(|(_, _, k)| motif_render::ov1::check(k, &images).is_empty())
        .map(|(.., k)| k.clone())
        .ok_or("no working kit to show the model; add a pack with one")?;
    let (system, user) = motif_pack::art::kit_prompt(domain, &pictures, &example, &names);
    let config = motif_ai::store::load().config;
    let cfg = match provider {
        Some(id) => config.provider(id).ok_or(format!("no provider `{id}`"))?,
        None => config
            .default_provider()
            .ok_or("no default AI provider is configured")?,
    };
    let p = motif_ai::connect(cfg, &motif_ai::SystemSecrets).map_err(|e| e.to_string())?;
    let mut messages = vec![motif_ai::Message::user(user)];
    let mut kit = None;
    for attempt in 1..=3 {
        let reply = p
            .send(&motif_ai::ChatRequest {
                system: system.clone(),
                messages: messages.clone(),
                tools: vec![],
                max_tokens: 16000,
            })
            .map_err(|e| e.to_string())?;
        let text = reply.text();
        let problems = match motif_pack::art::extract_kit(&text) {
            Ok(k) => {
                let problems = motif_render::ov1::check(&k, &images);
                if problems.is_empty() {
                    println!(
                        "try {attempt}: the kit passes ({}, {})",
                        cfg.id, reply.model
                    );
                    kit = Some(k);
                    break;
                }
                problems
            }
            Err(e) => vec![e],
        };
        println!(
            "try {attempt}: {} problem(s), such as {}",
            problems.len(),
            problems[0]
        );
        messages.push(motif_ai::Message::assistant_text(text));
        messages.push(motif_ai::Message::user(format!(
            "Fix these problems and reply with the whole kit again, JSON only:\n- {}",
            problems
                .into_iter()
                .take(20)
                .collect::<Vec<_>>()
                .join("\n- ")
        )));
    }
    let kit = kit.ok_or("no draft passed the kit checks in three tries")?;
    let text = serde_json::to_string_pretty(&kit).map_err(|e| e.to_string())?;
    std::fs::write(out, text + "\n").map_err(|e| format!("{}: {e}", out.display()))?;
    println!("wrote {}", out.display());
    if let (Some(m), Some(id)) = (&loaded, &target) {
        let name = kit.get("kit").and_then(|k| k.as_str()).unwrap_or("draft");
        let mut with = images.clone();
        let pack = with.add_kit(name, kit.clone()).unwrap_or_default();
        if let Some(d) = motif_render::ov1::draw(m, &a, id, &with, Some((&pack, name))) {
            let svg = out.with_extension("svg");
            std::fs::write(&svg, &d.svg).map_err(|e| format!("{}: {e}", svg.display()))?;
            println!("preview of the view as this scene: {}", svg.display());
        }
    }
    if let Some(dir) = save {
        let dir = dir.ok_or("cannot find Motif's packs folder; give --into")?;
        let file = motif_pack::art::add_kit(&dir, &kit).map_err(|e| e.to_string())?;
        println!("added to {}: {file}", dir.display());
    }
    Ok(())
}

fn art(
    description: &str,
    ty: &str,
    specialisation: Option<&str>,
    affiliation: Option<&str>,
    provider: Option<&str>,
    out: &Path,
    save: Option<Option<PathBuf>>,
) -> Result<()> {
    let r = registry();
    let applies_to = motif_archimate::t(ty.trim_start_matches("archimate:"));
    r.instantiable(&applies_to, motif_meta::ConceptKind::Element)
        .map_err(|e| format!("--type: {e}"))?;
    let brief = motif_pack::art::Brief {
        applies_to: applies_to.clone(),
        specialisation: specialisation.map(str::to_string),
        description: description.to_string(),
    };
    let images = images_for(Path::new(""), &[], &r)?;
    let example = images
        .picture(
            &["everyday".into()],
            &motif_pack::Query {
                ty: &applies_to,
                specialisation: None,
                properties: &[],
                name: "",
            },
        )
        .and_then(|rule| images.file(rule.pack, rule.file))
        .map(|b| String::from_utf8_lossy(b).to_string());
    let (system, user) = motif_pack::art::prompt(&brief, &r, example.as_deref());
    let config = motif_ai::store::load().config;
    let cfg = match provider {
        Some(id) => config.provider(id).ok_or(format!("no provider `{id}`"))?,
        None => config
            .default_provider()
            .ok_or("no default AI provider is configured")?,
    };
    let p = motif_ai::connect(cfg, &motif_ai::SystemSecrets).map_err(|e| e.to_string())?;
    let reply = p
        .send(&motif_ai::ChatRequest {
            system,
            messages: vec![motif_ai::Message::user(user)],
            tools: vec![],
            max_tokens: 4000,
        })
        .map_err(|e| e.to_string())?;
    let svg = motif_pack::art::extract(&reply.text()).map_err(|e| e.to_string())?;
    std::fs::write(out, &svg).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "drew {} with {} ({}): {}",
        description,
        cfg.id,
        reply.model,
        out.display()
    );
    if let Some(dir) = save {
        let dir = dir.ok_or("cannot find Motif's packs folder; give --pack")?;
        let caption = specialisation.unwrap_or(description);
        let file = motif_pack::art::add_picture(
            &dir,
            &motif_pack::art::NewPicture {
                caption,
                svg: svg.as_bytes(),
                applies_to: &applies_to,
                specialisation,
                affiliation,
                prompt: Some(description),
            },
            &r,
        )
        .map_err(|e| e.to_string())?;
        println!("added to {}: {file}", dir.display());
    }
    Ok(())
}

/// Draft a described change, print it, and save it if asked.
fn draft(model: &Path, request: &str, view: Option<&str>, save: Option<&Path>) -> Result<()> {
    let a = actor();
    let mut doc = motif_edit::Document::open(model, registry(), &a)
        .map_err(|e| format!("{}: {e}", model.display()))?;
    let v = {
        let m = doc.model();
        let mut views = m.visible_views(&a);
        match view {
            Some(want) => views.find(|v| v.name == want || v.id.0 == want),
            None => views.next(),
        }
        .map(|v| v.id.clone())
        .ok_or_else(|| format!("no view {:?}", view.unwrap_or("at all")))?
    };
    let config = motif_ai::store::load().config;
    let provider_cfg = config
        .default_provider()
        .ok_or("no default AI provider is configured")?;
    let provider =
        motif_ai::connect(provider_cfg, &motif_ai::SystemSecrets).map_err(|e| e.to_string())?;
    let d = motif_draft::draft(
        provider.as_ref(),
        provider_cfg,
        doc.model(),
        &a,
        &v,
        request,
    )
    .map_err(|e| e.to_string())?;
    let name_of = |r: &motif_draft::Ref| match r {
        motif_draft::Ref::New(k) => d
            .elements
            .iter()
            .find(|e| &e.key == k)
            .map(|e| e.name.clone())
            .unwrap_or_default(),
        motif_draft::Ref::Existing(id) => doc
            .model()
            .get(&a, id)
            .map(|c| format!("{} (existing)", c.name))
            .unwrap_or_default(),
    };
    println!("{}", d.summary);
    for e in &d.elements {
        println!("  + {} [{}]", e.name, e.ty.local_name());
    }
    for (key, id) in &d.reused {
        let name = doc
            .model()
            .get(&a, id)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        println!("  = {key}: reuses {name}");
    }
    for r in &d.relationships {
        println!(
            "  + {} --{}--> {}",
            name_of(&r.source),
            r.ty.local_name().trim_end_matches("Relationship"),
            name_of(&r.target)
        );
    }
    for p in &d.dropped {
        println!("  left out: {p}");
    }
    if let Some(dir) = save {
        let p = motif_draft::preview(doc.model(), &a, &v, &d).map_err(|e| e.to_string())?;
        doc.apply(&a, p.commands).map_err(|e| e.to_string())?;
        doc.save_as(&a, dir).map_err(|e| e.to_string())?;
        println!("saved to {}", dir.display());
    }
    Ok(())
}

/// Draw a Lens picture as SVG.
/// Read a document into a proposal, print it, and save it if asked.
fn ingest(
    document: &Path,
    model: Option<&Path>,
    ai: bool,
    min: f32,
    tables: Option<&Path>,
    show_tables: bool,
    save: Option<&Path>,
) -> Result<()> {
    let a = actor();
    let mut doc = match model {
        Some(m) => motif_edit::Document::open(m, registry(), &a)
            .map_err(|e| format!("{}: {e}", m.display()))?,
        None => motif_edit::Document::new(registry(), &a, "Imported").map_err(|e| e.to_string())?,
    };
    let source = motif_ingest::source::read(document).map_err(|e| e.to_string())?;
    let mappings: std::collections::HashMap<usize, motif_ingest::TableMapping> = match tables {
        Some(t) => {
            let text = std::fs::read_to_string(t).map_err(|e| format!("{}: {e}", t.display()))?;
            let list: Vec<motif_ingest::TableMapping> =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", t.display()))?;
            list.into_iter().map(|m| (m.table, m)).collect()
        }
        None => Default::default(),
    };
    let config = motif_ai::store::load().config;
    let (provider_cfg, provider) = if ai {
        let cfg = config
            .default_provider()
            .ok_or("no default AI provider is configured")?;
        let p = motif_ai::connect(cfg, &motif_ai::SystemSecrets).map_err(|e| e.to_string())?;
        (Some(cfg), Some(p))
    } else {
        (None, None)
    };
    let job = motif_ingest::prepare(source, doc.model(), &a, mappings, provider_cfg)
        .map_err(|e| e.to_string())?;
    let mut p = job
        .run(provider.as_deref(), &mut |s| eprintln!("{s}\u{2026}"))
        .map_err(|e| e.to_string())?;
    if min > 0.0 {
        let n = p.keep_confident(min);
        eprintln!("left out {n} below {:.0}%", min * 100.0);
    }
    if show_tables {
        println!(
            "{}",
            serde_json::to_string_pretty(&p.tables).map_err(|e| e.to_string())?
        );
    }
    let name_of = |r: &motif_draft::Ref| match r {
        motif_draft::Ref::New(k) => p
            .draft
            .elements
            .iter()
            .find(|e| &e.key == k)
            .map(|e| e.name.clone())
            .unwrap_or_default(),
        motif_draft::Ref::Existing(id) => doc
            .model()
            .get(&a, id)
            .map(|c| format!("{} (existing)", c.name))
            .unwrap_or_default(),
    };
    let first = |i: &motif_ingest::Info| {
        i.cites
            .first()
            .map(|c| format!("{}: \u{201c}{}\u{201d}", c.loc, c.quote))
            .unwrap_or_default()
    };
    println!(
        "{}: {} elements, {} relationships{}",
        p.source,
        p.draft.elements.len(),
        p.draft.relationships.len(),
        p.marking
            .as_deref()
            .map(|m| format!(" (marked {m})"))
            .unwrap_or_default()
    );
    for e in &p.draft.elements {
        let info = &p.elements[&e.key];
        println!("  + {} [{}] {}", e.name, e.ty.local_name(), info.summary());
        println!("      {}", first(info));
    }
    for (r, info) in p.draft.relationships.iter().zip(&p.relationships) {
        println!(
            "  + {} --{}--> {} {}",
            name_of(&r.source),
            r.ty.local_name().trim_end_matches("Relationship"),
            name_of(&r.target),
            info.summary()
        );
        println!("      {}", first(info));
    }
    for m in &p.matched {
        println!(
            "  = {} is the existing {} ({})",
            m.name, m.existing_name, m.how
        );
    }
    for n in &p.notes {
        println!("  note: {n}");
    }
    let applied = motif_ingest::apply::preview(doc.model(), &a, &p).map_err(|e| e.to_string())?;
    for g in &applied.gaps {
        println!("  gap: {}", g.text);
    }
    if let Some(folder) = save {
        doc.apply(&a, applied.commands).map_err(|e| e.to_string())?;
        doc.save_as(&a, folder).map_err(|e| e.to_string())?;
        println!("saved to {}: {}", folder.display(), summary(doc.model()));
    }
    Ok(())
}

fn draw_lens(
    g: &motif_explore::Graph,
    s: &motif_explore::Session,
    layout: &str,
    out: &Path,
    registry: &motif_meta::Registry,
) -> Result<()> {
    let mut parts = layout.split('+');
    let arrangement = match parts.next().unwrap_or_default() {
        "orbit" => motif_explore::Arrangement::Orbit,
        "layers" => motif_explore::Arrangement::Layers,
        "flow" => motif_explore::Arrangement::Flow,
        "3d" | "depth" => motif_explore::Arrangement::Depth,
        other => return Err(format!("--layout {other:?}: use orbit, layers, flow or 3d")),
    };
    let mut s = s.clone();
    for p in parts {
        match p {
            "nest" => s.nest = true,
            "manhattan" => s.manhattan = true,
            other => return Err(format!("--layout +{other}: use +nest or +manhattan")),
        }
    }
    let s = &s;
    let (w, h) = motif_render::lens::SIZE;
    let placement = motif_explore::place(g, s, arrangement, motif_explore::BoxSize { w, h });
    let ls = if arrangement == motif_explore::Arrangement::Depth {
        let mut ls = motif_render::lens::scene_3d(
            g,
            s,
            &placement,
            &Default::default(),
            (w, h),
            registry,
            motif_render::lens::Camera::TILTED,
        );
        ls.fit_bounds();
        ls
    } else {
        motif_render::lens::scene(g, s, &placement, &Default::default(), (w, h), registry)
    };
    std::fs::write(out, motif_render::lens::svg(&ls))
        .map_err(|e| format!("{}: {e}", out.display()))?;
    println!("drew {}", out.display());
    Ok(())
}

/// An element by id, or by name when the name is unique.
fn find(g: &motif_explore::Graph, s: &str) -> Result<motif_explore::Node> {
    if let Some(n) = g.lookup(&motif_model::ObjectId::from(s)) {
        return Ok(n);
    }
    match g.named(s).as_slice() {
        [n] => Ok(*n),
        [] => Err(format!("no element named {s:?}")),
        many => Err(format!(
            "{s:?} names {} elements; use an id: {}",
            many.len(),
            many.iter()
                .map(|&n| format!("{} ({})", g.node(n).id, g.node(n).ty.local_name()))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn label(g: &motif_explore::Graph, n: motif_explore::Node) -> String {
    let i = g.node(n);
    format!("{} [{}]", i.name, i.ty.local_name())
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

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn bpmn(command: BpmnCommand) -> Result<()> {
    let a = actor();
    match command {
        BpmnCommand::Import { bpmn, out } => {
            let xml =
                std::fs::read_to_string(&bpmn).map_err(|e| format!("{}: {e}", bpmn.display()))?;
            let name = bpmn.file_stem().unwrap_or_default().to_string_lossy();
            let (m, r) = motif_graffle::bpmn::import(&xml, &name)
                .map_err(|e| format!("{}: {e}", bpmn.display()))?;
            println!(
                "{} elements and {} relationships, typed in ArchiMate",
                r.elements, r.relationships
            );
            for s in &r.stand_ins {
                println!("stand-in: {s}");
            }
            for s in &r.skipped {
                println!("not read: {s}");
            }
            if out
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("archimate"))
            {
                let bytes = motif_archi::export(&m, &a).map_err(|e| e.to_string())?;
                std::fs::write(&out, bytes).map_err(|e| format!("{}: {e}", out.display()))?;
            } else {
                motif_format::Store::default()
                    .save(&m, &a, &out)
                    .map_err(|e| format!("{}: {e}", out.display()))?;
            }
            println!("imported {} into {}", summary(&m), out.display());
        }
        BpmnCommand::Export { model, bpmn, view } => {
            let m = load(&model, false)?;
            let v = match &view {
                Some(name) => m
                    .visible_views(&a)
                    .find(|v| &v.name == name || v.id.0 == *name)
                    .ok_or_else(|| format!("no view named `{name}`"))?,
                None => m
                    .visible_views(&a)
                    .find(|v| {
                        motif_render::notation::Notation::of(v)
                            == motif_render::notation::Notation::Bpmn
                    })
                    .ok_or("no view is drawn in BPMN; name one with --view")?,
            };
            let (xml, left) = motif_graffle::bpmn::export(&m, &a, &v.id)?;
            std::fs::write(&bpmn, xml).map_err(|e| format!("{}: {e}", bpmn.display()))?;
            for l in &left {
                println!("not in BPMN: {l}");
            }
            println!("exported view `{}` to {}", v.name, bpmn.display());
        }
    }
    Ok(())
}

fn graffle(command: GraffleCommand) -> Result<()> {
    match command {
        GraffleCommand::Import {
            graffle,
            folder,
            language,
            rules,
        } => {
            let mut options = motif_graffle::ImportOptions::language(&language);
            if let Some(r) = rules {
                let text =
                    std::fs::read_to_string(&r).map_err(|e| format!("{}: {e}", r.display()))?;
                options.rules = motif_graffle::Rules::from_json(&text)
                    .map_err(|e| format!("{}: {e}", r.display()))?;
            }
            let got = motif_graffle::import_path(&graffle, &options)
                .map_err(|e| format!("{}: {e}", graffle.display()))?;
            print!("{}", got.report);
            motif_format::Store::default()
                .save(&got.model, &actor(), &folder)
                .map_err(|e| format!("{}: {e}", folder.display()))?;
            println!("imported {} into {}", summary(&got.model), folder.display());
        }
        GraffleCommand::Export {
            model,
            graffle,
            views,
            c4,
            zipped,
            views_only,
        } => {
            let m = load(&model, false)?;
            let a = actor();
            let mut ids = vec![];
            for name in &views {
                let v = m
                    .visible_views(&a)
                    .find(|v| &v.name == name || v.id.0 == *name)
                    .ok_or_else(|| format!("no view named `{name}`"))?;
                ids.push(v.id.clone());
            }
            let options = motif_graffle::ExportOptions {
                views: ids,
                everything: !views_only,
                c4,
                zipped,
            };
            let (bytes, report) = motif_graffle::export(&m, &a, &options);
            std::fs::write(&graffle, bytes).map_err(|e| format!("{}: {e}", graffle.display()))?;
            println!(
                "{} canvases, {} elements and relationships typed",
                report.sheets, report.exact
            );
            for (why, what) in report.approximate.iter().chain(&report.lost) {
                println!("{why}: {}", what.join(", "));
            }
            println!("exported {} to {}", summary(&m), graffle.display());
        }
        GraffleCommand::Stencils { folder, languages } => {
            std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            let all: Vec<String> = if languages.is_empty() {
                motif_graffle::LANGUAGES
                    .iter()
                    .map(|(l, _)| l.to_string())
                    .collect()
            } else {
                languages
            };
            for l in all {
                let bytes = motif_graffle::stencil::stencil(&l)
                    .ok_or_else(|| format!("`{l}` is not a language Motif knows"))?;
                let name = motif_graffle::LANGUAGES
                    .iter()
                    .find(|(x, _)| *x == l)
                    .map(|(_, n)| format!("Motif {n}"))
                    .unwrap_or_else(|| format!("Motif {l}"));
                let path = folder.join(format!("{name}.gstencil"));
                std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
                println!("{}", path.display());
            }
        }
        GraffleCommand::Rules => {
            print!("{}", motif_graffle::rules::BUILTIN);
        }
    }
    Ok(())
}

/// `motif cardinality`: list relationships' cardinality, or set one's.
fn cardinality_cmd(
    path: &Path,
    relationship: Option<String>,
    source: Option<String>,
    target: Option<String>,
    kind: Option<String>,
) -> Result<()> {
    use motif_model::cardinality::{self, Cardinality, Ends, Kind};
    let mut m = load(path, false)?;
    let a = actor();
    let name = |m: &Model, id: &motif_model::ObjectId| {
        m.get(&a, id).map(|c| c.name.clone()).unwrap_or_default()
    };
    let line = |m: &Model, c: &motif_model::Concept| {
        let e = c.endpoints.as_ref().expect("relationship");
        let ends = cardinality::of(c);
        let show = |x: Option<Cardinality>| x.map_or("-".to_string(), |c| c.to_string());
        format!(
            "{}  {} [{}] --{}--> [{}] {}{}",
            c.id.0,
            name(m, &e.source),
            show(ends.source),
            motif_render::verb(c),
            show(ends.target),
            name(m, &e.target),
            ends.kind()
                .map(|k| format!("  ({})", k.words()))
                .unwrap_or_default()
        )
    };
    let Some(wanted) = relationship else {
        if source.is_some() || target.is_some() || kind.is_some() {
            return Err("name the relationship to set its cardinality".into());
        }
        for c in m.visible(&a).filter(|c| c.endpoints.is_some()) {
            println!("{}", line(&m, c));
            for p in cardinality::check(c) {
                println!("    ! {p}");
            }
        }
        return Ok(());
    };
    let matches: Vec<motif_model::ObjectId> = m
        .visible(&a)
        .filter(|c| {
            let Some(e) = &c.endpoints else { return false };
            if c.id.0 == wanted || (!c.name.is_empty() && c.name == wanted) {
                return true;
            }
            wanted.split_once("->").is_some_and(|(s, t)| {
                name(&m, &e.source) == s.trim() && name(&m, &e.target) == t.trim()
            })
        })
        .map(|c| c.id.clone())
        .collect();
    let id = match matches.as_slice() {
        [one] => one.clone(),
        [] => return Err(format!("no relationship {wanted}")),
        more => {
            let list: Vec<String> = more
                .iter()
                .filter_map(|id| m.get(&a, id).ok())
                .map(|c| format!("  {}", line(&m, c)))
                .collect();
            return Err(format!(
                "{wanted} names {} relationships; give an id:\n{}",
                more.len(),
                list.join("\n")
            ));
        }
    };
    let c = m.get(&a, &id).map_err(|e| e.to_string())?.clone();
    if source.is_none() && target.is_none() && kind.is_none() {
        println!("{}", line(&m, &c));
        return Ok(());
    }
    let end = |v: &str| -> Result<Option<Cardinality>> {
        if matches!(v, "none" | "-" | "") {
            return Ok(None);
        }
        Cardinality::parse(v)
            .map(Some)
            .ok_or_else(|| format!("{v} is not a cardinality: use 1, 0..1, 1..* or 0..*"))
    };
    let mut ends = cardinality::declared(&c);
    if let Some(k) = kind {
        let k = match k.replace(['_', ' '], "-").to_lowercase().as_str() {
            "one-to-one" | "1:1" => Kind::OneToOne,
            "one-to-many" | "1:n" => Kind::OneToMany,
            "many-to-one" | "n:1" => Kind::ManyToOne,
            "many-to-many" | "m:n" | "n:m" => Kind::ManyToMany,
            other => {
                return Err(format!(
                    "{other} is not one-to-one, one-to-many, many-to-one or many-to-many"
                ))
            }
        };
        ends = Ends::of_kind(k);
    }
    if let Some(s) = &source {
        ends.source = end(s)?;
    }
    if let Some(t) = &target {
        ends.target = end(t)?;
    }
    if !ends.is_empty() && !cardinality::applies_to(c.ty.local_name()) {
        return Err(
            "a specialisation relates two types, not things, so it has no cardinality".into(),
        );
    }
    let properties = cardinality::with_ends(&c.properties, ends);
    m.apply(
        &a,
        vec![motif_model::Command::SetProperties {
            id: id.clone(),
            properties,
        }],
    )
    .map_err(|e| e.to_string())?;
    let c = m.get(&a, &id).map_err(|e| e.to_string())?;
    for p in cardinality::check(c) {
        println!("! {p}");
    }
    println!("{}", line(&m, c));
    if !path.is_dir() {
        return Err(format!(
            "{}: setting cardinality saves Motif folders; import the file first",
            path.display()
        ));
    }
    motif_format::Store::default()
        .save(&m, &a, path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}
