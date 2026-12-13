//! Architecture framework packs: a framework's viewpoint grid and its own
//! concepts, held as data so frameworks plug in the same way as scopes,
//! languages and picture packs.
//!
//! A framework pack names, for one modelling language (ArchiMate for NAF):
//! - its **concepts**, each a language type (or several) with an optional
//!   specialisation, and the core concept it means, graded like any other
//!   mapping. NAF's Node is an ArchiMate business actor, application
//!   component, node, equipment or grouping specialised "Node", meaning a
//!   logical performer in the core. So every framework element is typed
//!   against the language and the baseline metamodel at once;
//! - its **viewpoints**, each on a grid row and column, saying which
//!   framework concepts and which relationships it shows and in what form
//!   (diagram, taxonomy, ontology, dictionary, matrix, roadmap or scene).
//!
//! [`Framework::package`] turns the viewpoints into a metamodel package, so a
//! view can be governed by `naf:C1` and checked like an ArchiMate viewpoint.
//! [`builtin`] holds NAF v4 and TOGAF 10 (its catalogs, matrices and
//! diagrams by ADM phase, Motif's own reading); [`Framework::load`] reads
//! another pack (MODAF, DoDAF, UAF...) from a folder in the same format.

pub mod sample;

use motif_meta::mapping::{Grade, Level};
use motif_meta::{MetamodelPackage, Registry, TypeRef, Viewpoint};
use motif_model::view::{ModelMeta, Specialisation};
use motif_model::Concept;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

/// The NAF v4 pack, built in.
pub const NAF_V4: &str = include_str!("../packs/naf-v4.json");

/// The TOGAF 10 pack, built in: Motif's reading of the TOGAF artefacts.
pub const TOGAF_10: &str = include_str!("../packs/togaf-10.json");

/// Property that records which framework concept an element is, when the
/// specialisation alone does not say (a plain ArchiMate capability is a NAF
/// capability). Written as `naf:Capability`.
pub const CONCEPT_KEY: &str = "motif:framework-concept";

#[derive(Debug, thiserror::Error)]
pub enum FrameworkError {
    #[error("{0}: {1}")]
    Io(String, std::io::Error),
    #[error("framework pack {0}: {1}")]
    Parse(String, serde_json::Error),
    #[error("framework pack {pack}: {problems:?}")]
    Invalid { pack: String, problems: Vec<String> },
}

/// A grid row: what the viewpoints in it are about, at which level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub level: Option<Level>,
    #[serde(default)]
    pub stakeholders: String,
}

/// A grid column: the aspect looked at, and the question it answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub concern: String,
}

/// One framework concept on the language and the core.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameworkConcept {
    pub id: String,
    /// Display name; the id when not given.
    #[serde(default)]
    pub name: Option<String>,
    /// Language types (local names) the concept may be drawn as. The first
    /// is the one Motif creates.
    pub types: Vec<String>,
    /// The specialisation that marks the concept on those types. None: the
    /// plain language type is this concept.
    #[serde(default)]
    pub specialisation: Option<String>,
    /// The core concept it means.
    pub core: String,
    pub grade: Grade,
    #[serde(default)]
    pub level: Option<Level>,
    #[serde(default)]
    pub relationship: bool,
    #[serde(default)]
    pub meaning: String,
    #[serde(default)]
    pub note: String,
}

impl FrameworkConcept {
    pub fn name(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.id)
    }
}

/// How a viewpoint is best shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// A diagram of the elements and their relationships.
    Diagram,
    /// A tree of kinds (specialisation) and parts (composition, aggregation).
    Taxonomy,
    /// Classes, their kinds, parts, links and attributes, as OWL.
    Ontology,
    /// Terms with definitions, other names and where they are used.
    Dictionary,
    /// A list of one kind of building block with its attributes (a TOGAF
    /// catalog).
    Catalogue,
    /// Rows against columns, a mark where a relationship joins them.
    Matrix,
    /// Elements laid out along phases and milestones.
    Roadmap,
    /// One picture of the operational concept, from a scene kit (an OV-1).
    Scene,
    /// Which elements in different views stand for each other.
    Correspondence,
}

impl Form {
    pub fn label(self) -> &'static str {
        match self {
            Form::Diagram => "diagram",
            Form::Taxonomy => "taxonomy",
            Form::Ontology => "ontology",
            Form::Dictionary => "dictionary",
            Form::Catalogue => "catalogue",
            Form::Matrix => "matrix",
            Form::Roadmap => "roadmap",
            Form::Scene => "scene",
            Form::Correspondence => "correspondence",
        }
    }
}

/// A framework viewpoint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameworkViewpoint {
    pub code: String,
    pub name: String,
    pub row: String,
    /// The grid column; none for a mapping viewpoint between rows.
    #[serde(default)]
    pub column: Option<String>,
    /// A mapping viewpoint's second row.
    #[serde(default)]
    pub to_row: Option<String>,
    pub form: Form,
    /// For a taxonomy, the concept at the top of the tree.
    #[serde(default)]
    pub root: Option<String>,
    /// `guide` when it follows the framework's own published guidance,
    /// `motif` when it is Motif's own reading.
    #[serde(default)]
    pub source: String,
    /// Framework concept ids. Empty means any element.
    pub concepts: Vec<String>,
    /// Relationship families, by the language's name without "Relationship".
    pub relations: Vec<String>,
    #[serde(default)]
    pub purpose: String,
}

/// A framework pack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Framework {
    /// The prefix its viewpoints are named under (`naf` gives `naf:C1`).
    pub id: String,
    pub name: String,
    pub version: String,
    /// The language prefix its concepts are drawn in.
    pub language: String,
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub verification: String,
    pub rows: Vec<Row>,
    pub columns: Vec<Column>,
    pub concepts: Vec<FrameworkConcept>,
    pub viewpoints: Vec<FrameworkViewpoint>,
}

/// The built-in framework packs.
pub fn builtin() -> Vec<Framework> {
    vec![naf(), togaf()]
}

/// TOGAF 10.
pub fn togaf() -> Framework {
    static TOGAF: std::sync::OnceLock<Framework> = std::sync::OnceLock::new();
    TOGAF
        .get_or_init(|| Framework::parse("togaf-10", TOGAF_10).expect("built-in TOGAF pack parses"))
        .clone()
}

/// NAF v4.
pub fn naf() -> Framework {
    static NAF: std::sync::OnceLock<Framework> = std::sync::OnceLock::new();
    NAF.get_or_init(|| Framework::parse("naf-v4", NAF_V4).expect("built-in NAF pack parses"))
        .clone()
}

/// Every built-in framework as a viewpoint package, for a registry.
pub fn packages() -> Vec<Arc<MetamodelPackage>> {
    builtin().iter().map(Framework::package).collect()
}

/// Register the built-in frameworks' viewpoint packages, skipping any
/// prefix already taken.
pub fn register(registry: &mut Registry) {
    for p in packages() {
        if registry.package(&p.prefix).is_none() {
            let _ = registry.register(p);
        }
    }
}

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

impl Framework {
    pub fn parse(name: &str, json: &str) -> Result<Framework, FrameworkError> {
        serde_json::from_str(json).map_err(|e| FrameworkError::Parse(name.into(), e))
    }

    /// Read `framework.json` from a pack folder (or a JSON file directly).
    pub fn load(path: &Path) -> Result<Framework, FrameworkError> {
        let file = if path.is_dir() {
            path.join("framework.json")
        } else {
            path.to_path_buf()
        };
        let text = std::fs::read_to_string(&file)
            .map_err(|e| FrameworkError::Io(file.display().to_string(), e))?;
        Framework::parse(&file.display().to_string(), &text)
    }

    pub fn ty(&self, local: &str) -> TypeRef {
        TypeRef::new(&self.language, local)
    }

    pub fn concept(&self, id: &str) -> Option<&FrameworkConcept> {
        self.concepts.iter().find(|c| c.id == id)
    }

    pub fn viewpoint(&self, code: &str) -> Option<&FrameworkViewpoint> {
        let code = code.strip_prefix(&format!("{}:", self.id)).unwrap_or(code);
        self.viewpoints
            .iter()
            .find(|v| v.code.eq_ignore_ascii_case(code))
    }

    pub fn row(&self, code: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.code == code)
    }

    pub fn column(&self, code: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.code == code)
    }

    /// The viewpoint id views store: `naf:C1`.
    pub fn viewpoint_id(&self, code: &str) -> String {
        format!("{}:{code}", self.id)
    }

    /// The relationship type for a family name (`Flow` → `archimate:FlowRelationship`).
    pub fn relation_type(&self, family: &str) -> TypeRef {
        self.ty(&format!("{family}Relationship"))
    }

    /// The specialisation id Motif gives a concept on one type, stable so
    /// two models that install the framework agree.
    pub fn specialisation_id(&self, concept: &FrameworkConcept, ty: &str) -> Option<String> {
        concept
            .specialisation
            .as_ref()
            .map(|s| format!("{}-{}-{}", self.id, slug(ty), slug(s)))
    }

    /// The specialisations (Archi profiles) the framework's concepts need.
    pub fn specialisations(&self) -> Vec<Specialisation> {
        let mut out: Vec<Specialisation> = vec![];
        for c in &self.concepts {
            let Some(name) = &c.specialisation else {
                continue;
            };
            for t in &c.types {
                let id = self.specialisation_id(c, t).unwrap();
                if out.iter().any(|s| s.id == id) {
                    continue;
                }
                out.push(Specialisation {
                    id,
                    name: name.clone(),
                    concept_type: self.ty(t),
                    image_path: None,
                    features: vec![],
                });
            }
        }
        out
    }

    /// Add the framework's specialisations a model does not have yet (by
    /// name and type, so Archi's own profiles of the same name are reused).
    /// Returns how many were added.
    pub fn install(&self, meta: &mut ModelMeta) -> usize {
        let mut added = 0;
        for s in self.specialisations() {
            let have = meta
                .specialisations
                .iter()
                .any(|m| m.name == s.name && m.concept_type == s.concept_type);
            if !have {
                meta.specialisations.push(s);
                added += 1;
            }
        }
        added
    }

    /// Which framework concept an element is. The specialisation decides
    /// first (by name, through the model's specialisations); a stamped
    /// [`CONCEPT_KEY`] property next; otherwise the plain type, if one
    /// concept claims it without a specialisation.
    pub fn concept_of<'a>(&'a self, meta: &ModelMeta, c: &Concept) -> Option<&'a FrameworkConcept> {
        if c.ty.package() != self.language {
            return None;
        }
        let local = c.ty.local_name();
        let spec_name = c.specialisation.as_ref().map(|id| {
            meta.specialisations
                .iter()
                .find(|s| &s.id == id)
                .map(|s| s.name.as_str())
                .unwrap_or(id.as_str())
        });
        if let Some(name) = spec_name {
            if let Some(fc) = self.concepts.iter().find(|fc| {
                fc.specialisation.as_deref() == Some(name) && fc.types.iter().any(|t| t == local)
            }) {
                return Some(fc);
            }
        }
        if let Some(p) = c.properties.iter().find(|p| p.key == CONCEPT_KEY) {
            let id = p
                .value
                .strip_prefix(&format!("{}:", self.id))
                .unwrap_or(&p.value);
            if let Some(fc) = self.concept(id) {
                if fc.types.iter().any(|t| t == local) {
                    return Some(fc);
                }
            }
        }
        if spec_name.is_some() {
            // Specialised as something the framework does not define.
            return None;
        }
        self.concepts
            .iter()
            .find(|fc| fc.specialisation.is_none() && fc.types.iter().any(|t| t == local))
    }

    /// The language types a viewpoint may hold (all types of its concepts).
    pub fn viewpoint_types(&self, vp: &FrameworkViewpoint) -> BTreeSet<TypeRef> {
        vp.concepts
            .iter()
            .filter_map(|id| self.concept(id))
            .filter(|c| !c.relationship)
            .flat_map(|c| c.types.iter().map(|t| self.ty(t)))
            .collect()
    }

    /// The viewpoints as a metamodel package named by the framework id, so
    /// a view governed by `naf:L2` is checked against L2's types.
    pub fn package(&self) -> Arc<MetamodelPackage> {
        let viewpoints = self
            .viewpoints
            .iter()
            .map(|vp| {
                let row = self.row(&vp.row);
                let col = vp.column.as_deref().and_then(|c| self.column(c));
                let mut concerns = vec![];
                if let Some(c) = col {
                    concerns.push(c.concern.clone());
                }
                if !vp.purpose.is_empty() {
                    concerns.push(vp.purpose.clone());
                }
                let mut stakeholders: Vec<String> =
                    row.map(|r| r.stakeholders.clone()).into_iter().collect();
                if let Some(r) = vp.to_row.as_deref().and_then(|r| self.row(r)) {
                    stakeholders.push(r.stakeholders.clone());
                }
                let elements = self.viewpoint_types(vp);
                let relationships = vp.relations.iter().map(|r| self.relation_type(r)).collect();
                Viewpoint {
                    id: vp.code.clone(),
                    name: format!("{} {}", vp.code, vp.name),
                    elements,
                    relationships,
                    always: [self.ty("Junction")].into_iter().collect(),
                    stakeholders,
                    concerns,
                    focus: None,
                    fill: vec![],
                }
            })
            .collect();
        Arc::new(MetamodelPackage {
            prefix: self.id.clone(),
            name: format!("{} {} viewpoints", self.name, self.version),
            version: self.version.clone(),
            concepts: Default::default(),
            relationships: Default::default(),
            viewpoints,
        })
    }

    /// Check the pack against a registry that holds its language and the
    /// core: every type, relationship and core concept must exist, and no
    /// two concepts may claim the same type and specialisation.
    pub fn check(&self, registry: &Registry) -> Vec<String> {
        let mut problems = vec![];
        let mut claimed: HashMap<(String, Option<String>), &str> = HashMap::new();
        for c in &self.concepts {
            if c.types.is_empty() {
                problems.push(format!("concept {} has no type", c.id));
            }
            for t in &c.types {
                if registry.concept(&self.ty(t)).is_err() {
                    problems.push(format!("concept {}: no type {t}", c.id));
                }
                let key = (t.clone(), c.specialisation.clone());
                if let Some(other) = claimed.insert(key, &c.id) {
                    problems.push(format!(
                        "concepts {other} and {} both claim {t} {:?}",
                        c.id, c.specialisation
                    ));
                }
            }
            if registry.concept(&TypeRef::new("core", &c.core)).is_err() {
                problems.push(format!("concept {}: no core concept {}", c.id, c.core));
            }
        }
        let mut codes = BTreeSet::new();
        for vp in &self.viewpoints {
            if !codes.insert(vp.code.clone()) {
                problems.push(format!("viewpoint {} twice", vp.code));
            }
            if self.row(&vp.row).is_none() {
                problems.push(format!("viewpoint {}: no row {}", vp.code, vp.row));
            }
            if let Some(c) = &vp.column {
                if self.column(c).is_none() {
                    problems.push(format!("viewpoint {}: no column {c}", vp.code));
                }
            }
            for id in vp.concepts.iter().chain(vp.root.iter()) {
                if self.concept(id).is_none() {
                    problems.push(format!("viewpoint {}: no concept {id}", vp.code));
                }
            }
            for r in &vp.relations {
                if registry.concept(&self.relation_type(r)).is_err() {
                    problems.push(format!("viewpoint {}: no relationship {r}", vp.code));
                }
            }
        }
        problems
    }

    /// The core concept an element means through this framework, and the
    /// level its row puts it at, when the framework says something the
    /// language type alone does not.
    pub fn core_hint(&self, meta: &ModelMeta, c: &Concept) -> Option<(TypeRef, Option<Level>)> {
        let fc = self.concept_of(meta, c)?;
        Some((TypeRef::new("core", &fc.core), fc.level))
    }
}

/// Find the framework and viewpoint a qualified id names (`naf:L2`).
pub fn find_viewpoint(id: &str) -> Option<(Framework, FrameworkViewpoint)> {
    let (prefix, code) = id.split_once(':')?;
    builtin()
        .into_iter()
        .find(|f| f.id == prefix)
        .and_then(|f| {
            let vp = f.viewpoint(code)?.clone();
            Some((f, vp))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> Registry {
        let mut r = motif_archimate::registry();
        let _ = r.register(motif_core::package());
        r
    }

    #[test]
    fn naf_pack_is_sound() {
        let f = naf();
        let problems = f.check(&registry());
        assert!(problems.is_empty(), "{problems:#?}");
        // 44 grid viewpoints (C6 is not used) and 3 mapping viewpoints.
        assert_eq!(f.viewpoints.len(), 47);
        assert_eq!(
            f.viewpoints.iter().filter(|v| v.column.is_none()).count(),
            3
        );
    }

    #[test]
    fn togaf_pack_is_sound() {
        let f = togaf();
        let problems = f.check(&registry());
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(f.rows.len(), 8);
        // Every phase has at least one artefact, and Phase D draws the
        // infrastructure: servers, devices and networks.
        for r in &f.rows {
            assert!(f.viewpoints.iter().any(|v| v.row == r.code), "{}", r.code);
        }
        let d7 = f.viewpoint("D7").unwrap();
        let types = f.viewpoint_types(d7);
        for t in [
            "Device",
            "Node",
            "SystemSoftware",
            "CommunicationNetwork",
            "Equipment",
        ] {
            assert!(types.contains(&TypeRef::new("archimate", t)), "{t}");
        }
        assert!(find_viewpoint("togaf:D7").is_some());
    }

    #[test]
    fn viewpoints_register_under_naf() {
        let mut r = registry();
        register(&mut r);
        let vp = r.viewpoint("naf", "L2").unwrap();
        assert!(r.viewpoint_allows(vp, &TypeRef::new("archimate", "Equipment")));
        assert!(!r.viewpoint_allows(vp, &TypeRef::new("archimate", "DataObject")));
        assert!(r.viewpoint_allows(vp, &TypeRef::new("archimate", "FlowRelationship")));
    }

    #[test]
    fn concepts_are_found_by_specialisation_then_type() {
        let f = naf();
        let mut meta = ModelMeta::default();
        assert!(f.install(&mut meta) > 30);
        let again = f.install(&mut meta);
        assert_eq!(again, 0);
        let node_spec = meta
            .specialisations
            .iter()
            .find(|s| s.name == "Node" && s.concept_type.local_name() == "Equipment")
            .unwrap()
            .id
            .clone();
        let mut e = Concept::element(TypeRef::new("archimate", "Equipment"), "Frigate");
        assert_eq!(f.concept_of(&meta, &e).unwrap().id, "Equipment");
        e.specialisation = Some(node_spec);
        assert_eq!(f.concept_of(&meta, &e).unwrap().id, "Node");
        let cap = Concept::element(TypeRef::new("archimate", "Capability"), "Search");
        assert_eq!(f.concept_of(&meta, &cap).unwrap().id, "Capability");
    }
}

#[cfg(test)]
mod sample_tests {
    use super::*;
    use motif_model::security::Actor;

    #[test]
    fn the_sample_builds_and_every_element_is_a_naf_concept() {
        let mut r = motif_archimate::registry();
        let _ = r.register(motif_core::package());
        let a = Actor::person("t");
        let m = sample::maritime(Arc::new(r), &a).unwrap();
        let f = naf();
        let untyped: Vec<String> = m
            .visible(&a)
            .filter(|c| c.endpoints.is_none() && f.concept_of(m.meta(), c).is_none())
            .map(|c| format!("{} ({})", c.name, c.ty))
            .collect();
        assert!(untyped.is_empty(), "{untyped:?}");
    }
}
