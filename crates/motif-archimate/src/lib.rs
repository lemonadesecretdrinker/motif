//! The ArchiMate 3.2 metamodel package, built from Archi's own MIT-licensed
//! data files (see `data/ARCHI-LICENSE.txt` and `data/ARCHI-COMMIT`):
//!
//! * `archimate.ecore` gives the concept types, their supertypes and attributes;
//! * `relationships.xml` + `relationships-keys.xml` give the allowed relationships;
//! * `viewpoints.xml` gives the 25 ArchiMate viewpoints.
//!
//! The files are read as data, so a new ArchiMate release from Archi drops in
//! by replacing them.

pub mod mapping;
pub use mapping::mapping;

use motif_meta::{
    ConceptKind, ConceptType, MetamodelPackage, PropertyDef, RelationRule, RelationshipTable,
    TypeRef, Value, ValueType, Viewpoint,
};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

pub const PREFIX: &str = "archimate";
pub const VERSION: &str = "3.2";

const ECORE: &str = include_str!("../data/archimate.ecore");
const RELATIONSHIPS: &str = include_str!("../data/relationships.xml");
const RELATIONSHIP_KEYS: &str = include_str!("../data/relationships-keys.xml");
const VIEWPOINTS: &str = include_str!("../data/viewpoints.xml");

/// Archi's abstract roots, renamed to neutral names in this package.
const ELEMENT_ROOT: &str = "ArchimateElement";
const RELATIONSHIP_ROOT: &str = "ArchimateRelationship";
/// `relationships.xml` uses this name for "any relationship" as an endpoint.
const ANY_RELATIONSHIP: &str = "Relationship";

/// Archi's access types, in the order of their stored integer values.
pub const ACCESS_TYPES: [&str; 4] = ["write", "read", "access", "readwrite"];

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

/// The type for Archi's element root, the supertype of every ArchiMate element.
pub fn element_root() -> TypeRef {
    t("Element")
}

/// The type for "any relationship", the supertype of every ArchiMate relationship.
pub fn relationship_root() -> TypeRef {
    t(ANY_RELATIONSHIP)
}

/// The ArchiMate package, parsed once.
pub fn package() -> Arc<MetamodelPackage> {
    static PKG: OnceLock<Arc<MetamodelPackage>> = OnceLock::new();
    PKG.get_or_init(|| Arc::new(build().expect("bundled ArchiMate data is valid")))
        .clone()
}

#[derive(Debug)]
struct EClass {
    name: String,
    is_abstract: bool,
    supertypes: Vec<String>,
    attributes: Vec<(String, String, Option<String>)>,
}

fn attr(e: &BytesStart, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key.as_bytes())
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

fn parse_ecore() -> Result<Vec<EClass>, String> {
    let mut r = Reader::from_str(ECORE);
    r.config_mut().trim_text(true);
    let mut out = Vec::new();
    let mut current: Option<EClass> = None;
    let mut depth_in_class = 0usize;
    loop {
        let ev = r.read_event().map_err(|e| e.to_string())?;
        match &ev {
            Event::Start(e) | Event::Empty(e) => {
                let empty = matches!(ev, Event::Empty(_));
                let tag = e.name().as_ref().to_vec();
                if tag == b"eClassifiers" && attr(e, "xsi:type").as_deref() == Some("ecore:EClass")
                {
                    let c = EClass {
                        name: attr(e, "name").ok_or("EClass without name")?,
                        is_abstract: attr(e, "abstract").as_deref() == Some("true"),
                        supertypes: attr(e, "eSuperTypes")
                            .unwrap_or_default()
                            .split_whitespace()
                            .filter_map(|s| s.strip_prefix("#//").map(str::to_string))
                            .collect(),
                        attributes: vec![],
                    };
                    if empty {
                        out.push(c);
                    } else {
                        current = Some(c);
                        depth_in_class = 1;
                    }
                } else if let Some(c) = current.as_mut() {
                    if !empty {
                        depth_in_class += 1;
                    }
                    if tag == b"eStructuralFeatures"
                        && attr(e, "xsi:type").as_deref() == Some("ecore:EAttribute")
                        && attr(e, "transient").as_deref() != Some("true")
                    {
                        c.attributes.push((
                            attr(e, "name").unwrap_or_default(),
                            attr(e, "eType").unwrap_or_default(),
                            attr(e, "defaultValueLiteral"),
                        ));
                    }
                }
            }
            Event::End(_) => {
                if current.is_some() {
                    depth_in_class -= 1;
                    if depth_in_class == 0 {
                        out.push(current.take().unwrap());
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

fn rename(archi_name: &str) -> &str {
    match archi_name {
        ELEMENT_ROOT => "Element",
        RELATIONSHIP_ROOT => ANY_RELATIONSHIP,
        other => other,
    }
}

fn property_def(class: &str, name: &str, etype: &str, default: Option<&str>) -> PropertyDef {
    // Archi stores some enumerations as ints or free strings; give them real types.
    let (value_type, default) = match (class, name) {
        ("AccessRelationship", "accessType") => (
            ValueType::Enum {
                literals: ACCESS_TYPES.iter().map(|s| s.to_string()).collect(),
            },
            Some(Value::String("write".into())),
        ),
        ("Junction", "type") => (
            ValueType::Enum {
                literals: vec!["and".into(), "or".into()],
            },
            Some(Value::String("and".into())),
        ),
        _ if etype.ends_with("EBoolean") => (
            ValueType::Boolean,
            Some(Value::Boolean(default == Some("true"))),
        ),
        _ if etype.ends_with("EInt") => (
            ValueType::Integer,
            default.and_then(|d| d.parse().ok()).map(Value::Integer),
        ),
        _ => (
            ValueType::String,
            default
                .filter(|d| !d.is_empty())
                .map(|d| Value::String(d.into())),
        ),
    };
    PropertyDef {
        name: name.to_string(),
        value_type,
        default,
    }
}

fn build() -> Result<MetamodelPackage, String> {
    let classes = parse_ecore()?;
    let by_name: HashMap<&str, &EClass> = classes.iter().map(|c| (c.name.as_str(), c)).collect();

    // Keep only classes descending from the element or relationship roots.
    fn root_of(by_name: &HashMap<&str, &EClass>, name: &str) -> Option<ConceptKind> {
        if name == ELEMENT_ROOT {
            return Some(ConceptKind::Element);
        }
        if name == RELATIONSHIP_ROOT {
            return Some(ConceptKind::Relationship);
        }
        let c = by_name.get(name)?;
        c.supertypes.iter().find_map(|s| root_of(by_name, s))
    }

    let mut concepts = indexmap::IndexMap::new();
    for c in &classes {
        let Some(kind) = root_of(&by_name, &c.name) else {
            continue;
        };
        let id = t(rename(&c.name));
        let supertypes = c
            .supertypes
            .iter()
            .filter(|s| root_of(&by_name, s).is_some())
            .map(|s| t(rename(s)))
            .collect();
        let properties = c
            .attributes
            .iter()
            .map(|(n, ty, d)| property_def(&c.name, n, ty, d.as_deref()))
            .collect();
        concepts.insert(
            id.clone(),
            ConceptType {
                id,
                name: rename(&c.name).to_string(),
                kind,
                is_abstract: c.is_abstract,
                supertypes,
                properties,
            },
        );
    }

    for (name, kind) in [
        ("ArchimateDiagramModel", ConceptKind::Diagram),
        ("DiagramObject", ConceptKind::DiagramObject),
        ("Group", ConceptKind::DiagramObject),
        ("Note", ConceptKind::DiagramObject),
        ("DiagramModelReference", ConceptKind::DiagramObject),
        ("DiagramModelImage", ConceptKind::DiagramObject),
        ("Connection", ConceptKind::DiagramConnection),
        ("DiagramModelConnection", ConceptKind::DiagramConnection),
    ] {
        concepts.insert(t(name), notation(t(name), kind));
    }

    let relationships = parse_relationships(&concepts)?;
    let viewpoints = parse_viewpoints(&concepts)?;

    Ok(MetamodelPackage {
        prefix: PREFIX.into(),
        name: "ArchiMate".into(),
        version: VERSION.into(),
        concepts,
        relationships,
        viewpoints,
    })
}

fn notation(id: TypeRef, kind: ConceptKind) -> ConceptType {
    ConceptType {
        name: id.local_name().to_string(),
        id,
        kind,
        is_abstract: false,
        supertypes: vec![],
        properties: vec![],
    }
}

fn notation_package(prefix: &str, name: &str, types: &[(&str, ConceptKind)]) -> MetamodelPackage {
    MetamodelPackage {
        prefix: prefix.into(),
        name: name.into(),
        version: "1".into(),
        concepts: types
            .iter()
            .map(|(n, k)| {
                let id = TypeRef::new(prefix, n);
                (id.clone(), notation(id, *k))
            })
            .collect(),
        relationships: RelationshipTable::default(),
        viewpoints: vec![],
    }
}

/// Archi's sketch views: stickies and actors for informal workshops, still typed.
pub fn sketch_package() -> Arc<MetamodelPackage> {
    static PKG: OnceLock<Arc<MetamodelPackage>> = OnceLock::new();
    PKG.get_or_init(|| {
        Arc::new(notation_package(
            "sketch",
            "Archi Sketch",
            &[
                ("SketchModel", ConceptKind::Diagram),
                ("Sticky", ConceptKind::DiagramObject),
                ("Actor", ConceptKind::DiagramObject),
            ],
        ))
    })
    .clone()
}

/// Archi's canvas views: blocks, stickies and images for canvas templates.
pub fn canvas_package() -> Arc<MetamodelPackage> {
    static PKG: OnceLock<Arc<MetamodelPackage>> = OnceLock::new();
    PKG.get_or_init(|| {
        Arc::new(notation_package(
            "canvas",
            "Archi Canvas",
            &[
                ("CanvasModel", ConceptKind::Diagram),
                ("Block", ConceptKind::DiagramObject),
                ("Sticky", ConceptKind::DiagramObject),
                ("Image", ConceptKind::DiagramObject),
                ("Connection", ConceptKind::DiagramConnection),
            ],
        ))
    })
    .clone()
}

/// A registry with ArchiMate and Archi's sketch and canvas packages loaded.
pub fn registry() -> motif_meta::Registry {
    let mut r = motif_meta::Registry::new();
    for p in [package(), sketch_package(), canvas_package()] {
        r.register(p).expect("distinct prefixes");
    }
    // Framework viewpoints drawn in ArchiMate (NAF v4), so an ArchiMate
    // view can be governed by `naf:L2` wherever a model is opened.
    motif_framework::register(&mut r);
    r
}

fn parse_relationships(
    concepts: &indexmap::IndexMap<TypeRef, ConceptType>,
) -> Result<RelationshipTable, String> {
    let mut keys: HashMap<char, TypeRef> = HashMap::new();
    let mut r = Reader::from_str(RELATIONSHIP_KEYS);
    loop {
        match r.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) | Event::Empty(e) if e.name().as_ref() == b"key" => {
                let ch = attr(&e, "char")
                    .and_then(|c| c.chars().next())
                    .ok_or("bad key")?;
                let rel = t(&attr(&e, "relationship").ok_or("bad key")?);
                if !concepts.contains_key(&rel) {
                    return Err(format!("unknown relationship {rel}"));
                }
                keys.insert(ch.to_ascii_lowercase(), rel);
            }
            Event::Eof => break,
            _ => {}
        }
    }

    let mut table = RelationshipTable::default();
    let mut source: Option<TypeRef> = None;
    let mut r = Reader::from_str(RELATIONSHIPS);
    loop {
        match r.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                b"source" => {
                    source = Some(t(&attr(&e, "concept").ok_or("source without concept")?))
                }
                b"target" => {
                    let s = source.clone().ok_or("target outside source")?;
                    let tg = t(&attr(&e, "concept").ok_or("target without concept")?);
                    for x in [&s, &tg] {
                        if !concepts.contains_key(x) {
                            return Err(format!("relationships.xml names unknown concept {x}"));
                        }
                    }
                    for ch in attr(&e, "relations").unwrap_or_default().chars() {
                        let rel = keys
                            .get(&ch.to_ascii_lowercase())
                            .ok_or(format!("unknown key {ch}"))?;
                        table.allow(
                            s.clone(),
                            tg.clone(),
                            RelationRule {
                                relation: rel.clone(),
                                derived: ch.is_ascii_lowercase(),
                            },
                        );
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(table)
}

fn parse_viewpoints(
    concepts: &indexmap::IndexMap<TypeRef, ConceptType>,
) -> Result<Vec<Viewpoint>, String> {
    // `$BusinessElements$` and friends name Archi's abstract layer types.
    let expand = |token: &str| -> Vec<TypeRef> {
        if let Some(group) = token.strip_prefix('$').and_then(|s| s.strip_suffix("s$")) {
            let layer = t(group);
            concepts
                .values()
                .filter(|c| !c.is_abstract && c.supertypes.contains(&layer))
                .map(|c| c.id.clone())
                .collect()
        } else {
            vec![t(token)]
        }
    };

    let always: BTreeSet<TypeRef> = [t("Junction"), t("Grouping")].into_iter().collect();
    let mut out = Vec::new();
    let mut r = Reader::from_str(VIEWPOINTS);
    r.config_mut().trim_text(true);
    let mut current: Option<Viewpoint> = None;
    let mut in_tag: Option<Vec<u8>> = None;
    loop {
        match r.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) => {
                let tag = e.name().as_ref().to_vec();
                if tag == b"viewpoint" {
                    current = Some(Viewpoint {
                        id: attr(&e, "id").ok_or("viewpoint without id")?,
                        name: String::new(),
                        elements: BTreeSet::new(),
                        relationships: BTreeSet::new(),
                        always: always.clone(),
                        stakeholders: vec![],
                        concerns: vec![],
                        focus: None,
                        fill: vec![],
                    });
                }
                in_tag = Some(tag);
            }
            Event::Text(text) => {
                let raw = text.decode().map_err(|e| e.to_string())?;
                let text = quick_xml::escape::unescape(&raw)
                    .map_err(|e| e.to_string())?
                    .into_owned();
                if let (Some(vp), Some(tag)) = (current.as_mut(), in_tag.as_deref()) {
                    match tag {
                        b"name" => vp.name = text,
                        b"concept" => {
                            for ty in expand(&text) {
                                match concepts.get(&ty).map(|c| c.kind) {
                                    Some(ConceptKind::Element) => {
                                        vp.elements.insert(ty);
                                    }
                                    Some(ConceptKind::Relationship) => {
                                        vp.relationships.insert(ty);
                                    }
                                    _ => {
                                        return Err(format!("viewpoint names unknown concept {ty}"))
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::End(e) => {
                if e.name().as_ref() == b"viewpoint" {
                    out.extend(current.take());
                }
                in_tag = None;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::Registry;

    fn registry() -> Registry {
        let mut r = Registry::new();
        r.register(package()).unwrap();
        r
    }

    #[test]
    fn package_matches_archi_data() {
        let p = package();
        let concrete_elements = p
            .concepts
            .values()
            .filter(|c| c.kind == ConceptKind::Element && !c.is_abstract)
            .count();
        let concrete_relations = p
            .concepts
            .values()
            .filter(|c| c.kind == ConceptKind::Relationship && !c.is_abstract)
            .count();
        // 60 ArchiMate 3.2 elements plus Junction; 11 relationship types.
        assert_eq!(concrete_elements, 61);
        assert_eq!(concrete_relations, 11);
        // relationships.xml lists 3,844 pairings; 3 of them allow nothing.
        assert_eq!(p.relationships.len(), 3841);
        assert_eq!(p.viewpoints.len(), 25);
    }

    #[test]
    fn relationship_rules_follow_the_table() {
        let r = registry();
        // Business actor is assigned to a business role (core relationship).
        assert!(r
            .check_relationship(
                &t("AssignmentRelationship"),
                &t("BusinessActor"),
                &t("BusinessRole")
            )
            .is_ok());
        // An application component cannot be composed of a business actor.
        assert!(r
            .check_relationship(
                &t("CompositionRelationship"),
                &t("ApplicationComponent"),
                &t("BusinessActor")
            )
            .is_err());
        // Associations can attach to relationships ("Relationship" as endpoint).
        assert!(r
            .check_relationship(
                &t("AssociationRelationship"),
                &t("BusinessActor"),
                &t("ServingRelationship")
            )
            .is_ok());
    }

    #[test]
    fn typed_attributes_come_from_the_ecore() {
        let r = registry();
        let props = r.properties(&t("AccessRelationship"));
        assert!(props.iter().any(|p| p.name == "accessType"));
        assert!(r
            .check_value(
                &t("AccessRelationship"),
                "accessType",
                &Value::String("read".into())
            )
            .is_ok());
        assert!(r
            .check_value(
                &t("AccessRelationship"),
                "accessType",
                &Value::String("delete".into())
            )
            .is_err());
        assert!(r
            .properties(&t("AssociationRelationship"))
            .iter()
            .any(|p| p.name == "directed"));
        assert!(r
            .properties(&t("InfluenceRelationship"))
            .iter()
            .any(|p| p.name == "strength"));
    }

    #[test]
    fn viewpoints_expand_layer_groups() {
        let r = registry();
        let vp = r.viewpoint(PREFIX, "organization").unwrap();
        assert_eq!(vp.name, "Organization");
        assert!(r.viewpoint_allows(vp, &t("BusinessActor")));
        assert!(r.viewpoint_allows(vp, &t("Junction")));
        assert!(!r.viewpoint_allows(vp, &t("Node")));
        let coop = r.viewpoint(PREFIX, "business_process_cooperation").unwrap();
        assert!(r.viewpoint_allows(coop, &t("ApplicationComponent")));
    }
}
