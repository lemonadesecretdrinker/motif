//! Guided design: scopes drive the questions, every answer is a typed model
//! element, every section is a view, and the design partner checks the
//! work as it goes. The design lives in the model (see [`design`]), so it
//! travels through Git and Archi with nothing kept on the side.
//!
//! - [`pack`]: scope packs (sections, triggers, depths) and the gallery
//!   catalogue of every scope.
//! - [`design`]: reading and starting a design; status, owner and evidence.
//! - [`prose`]: element chips in prose, and the L2 guard rule.
//! - [`checks`]: the partner's rule-based checks with one-click fixes.
//! - [`publish`]: the document rendered from the model.
//! - [`partner`]: the front door (what is being designed) and drafting a
//!   section's words, on any provider from Settings.
//! - [`surface`]: the MoSCoW board, RACI grid and goal cards a section
//!   works with on the page.
//! - [`ste`]: Simplified Technical English rules for assured writing.
//! - [`set`]: the design set: many outputs (HLA, LLD per part...) of one
//!   design about a whole system, chosen as TARS chooses them.
//! - [`sample`]: a worked sample design.

pub mod blueprints;
pub mod checks;
pub mod design;
pub mod fit;
pub mod handoff;
pub mod library;
pub mod pack;
pub mod partner;
pub mod prose;
pub mod publish;
pub mod sample;
pub mod set;
pub mod ste;
pub mod surface;

pub use checks::{checks, Card, CardKind, Fix};
pub use design::{Design, Output, Section, Status};
pub use pack::{catalogue, scope_pack, Catalogue, ScopeCard, ScopePack, Surface};
pub use publish::{document, Doc};
