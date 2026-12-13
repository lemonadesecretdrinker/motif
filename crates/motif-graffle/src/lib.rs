//! OmniGraffle documents in and out of Motif, with every shape and line
//! typed against the baseline metamodel.
//!
//! OmniGraffle draws; it has no idea what a shape means. Motif gives every
//! shape and line a type on the way in and writes the type back on the way
//! out, so a drawing can move between ArchiMate, C4, the infrastructure
//! language, SysML v2 and the core, and come back:
//!
//! - **Out** ([`export`]): one canvas per view, drawn as Motif draws it
//!   (ArchiMate or C4 notation), with each shape and line carrying its
//!   element's id, type, core concept, level, properties and documentation
//!   in OmniGraffle's own key/value data and notes. Elements and
//!   relationships on no view go on a last canvas, so nothing is lost.
//! - **In** ([`import`]): each shape is typed, in order, by the type Motif
//!   wrote on it, a `type` the author gave it in OmniGraffle's data, words
//!   on it (`[Container: Java]`, `«Application Component»`), then the
//!   drawing rules (`packs/rules.json`: colours, shapes, arrow heads, words
//!   on lines). Everything is placed on the core first, relationships are
//!   checked against the core's rules, and then the whole is translated into
//!   the language asked for, through `motif-translate`. A shape inside
//!   another means a real relationship, never just a picture. The report
//!   says how each shape and line got its type, so guesses can be reviewed.
//! - **Stencils** ([`stencil`]): one OmniGraffle stencil per language with
//!   every element type drawn and already typed, so people drawing in
//!   OmniGraffle make typed shapes from the start.

pub mod bpmn;
pub mod drawing;
pub mod export;
pub mod file;
pub mod import;
pub mod native;
pub mod plist;
pub mod rtf;
pub mod rules;
pub mod stencil;

pub use export::{export, ExportOptions, ExportReport};
pub use file::{Container, FileError, Stored};
pub use import::{import, How, ImportError, ImportOptions, ImportReport, Imported, Typed};
pub use rules::Rules;

use motif_meta::Registry;
use motif_translate::Translator;
use std::sync::Arc;

/// Keys Motif writes in OmniGraffle's key/value data.
pub mod keys {
    /// The element, relationship or view id.
    pub const ID: &str = "motif:id";
    /// The type, with its language: `archimate:ApplicationComponent`.
    pub const TYPE: &str = "motif:type";
    /// The shape or line id on its view.
    pub const SHAPE: &str = "motif:shape";
    /// The relationship a shape's nesting inside its parent shows:
    /// `<relationship id> <type>`.
    pub const NESTING: &str = "motif:nesting";
    /// A relationship's type before a trip through a language that could
    /// not hold it between those ends, so the way back restores it.
    pub const WAS: &str = "motif:was";
    /// The nesting value for a model that nests with no relationship.
    pub const NO_RELATIONSHIP: &str = "none";
    /// A typed attribute: `motif:attr:technology`.
    pub const ATTR: &str = "motif:attr:";
    /// The specialisation's name.
    pub const SPECIALISATION: &str = "motif:specialisation";
    /// A view's viewpoint.
    pub const VIEWPOINT: &str = "motif:viewpoint";
    /// A view's notation (`c4`).
    pub const NOTATION: &str = "motif:notation";
    /// The model's name, on the document.
    pub const MODEL: &str = "motif:model";
    /// What the type means in the baseline core, for people reading the
    /// drawing in OmniGraffle: `core:Component (logical)`. Not read back.
    pub const MEANING: &str = "motif:meaning";
    /// Keys an author may type in OmniGraffle to say what a shape is.
    pub const DECLARED: [&str; 4] = ["type", "Type", "TYPE", "kind"];
}

/// The languages a drawing can be read into or written from, with the
/// baseline core, so any of them can be translated into any other.
pub fn registry() -> Arc<Registry> {
    let mut r = motif_archimate::registry();
    for p in [
        motif_core::package(),
        motif_c4::package(),
        motif_infra::package(),
        motif_infra::vcf::package(),
        motif_infra::k8s::package(),
        motif_infra::ai::package(),
        motif_sysml::package(),
        motif_uml::package(),
        motif_bpmn::package(),
    ] {
        if r.package(&p.prefix).is_none() {
            let _ = r.register(p);
        }
    }
    Arc::new(r)
}

/// A registry with the languages above beside those `base` already holds.
pub fn registry_with(base: &Registry) -> Arc<Registry> {
    let mut r = Registry::new();
    for p in base.packages() {
        let _ = r.register(p.clone());
    }
    for p in registry().packages() {
        if r.package(&p.prefix).is_none() {
            let _ = r.register(p.clone());
        }
    }
    Arc::new(r)
}

pub fn translator(registry: Arc<Registry>) -> Translator {
    Translator::new(registry, tables())
}

pub(crate) fn tables() -> Vec<motif_meta::mapping::MappingTable> {
    vec![
        motif_archimate::mapping(),
        motif_c4::mapping(),
        motif_infra::mapping(),
        motif_infra::vcf::mapping(),
        motif_infra::k8s::mapping(),
        motif_infra::ai::mapping(),
        motif_sysml::mapping(),
        motif_uml::mapping(),
        motif_bpmn::mapping(),
    ]
}

/// The languages a drawing can be imported into, for menus and help.
pub const LANGUAGES: [(&str, &str); 8] = [
    ("archimate", "ArchiMate 3.2"),
    ("c4", "C4 model"),
    ("infra", "Infrastructure"),
    ("sysml", "SysML v2"),
    ("uml", "UML 2.5"),
    ("bpmn", "BPMN 2.0"),
    ("vcf", "VMware Cloud Foundation"),
    ("core", "Core"),
];

/// Read an OmniGraffle file (flat, package folder or zipped) into a typed
/// model in `language`.
pub fn import_path(
    path: &std::path::Path,
    options: &ImportOptions,
) -> Result<Imported, ImportError> {
    let stored = file::from_path(path)?;
    let mut options = options.clone();
    if options.name.is_none() {
        options.name = path.file_stem().map(|s| s.to_string_lossy().into_owned());
    }
    import(&drawing::read(&stored.plist), &options)
}
