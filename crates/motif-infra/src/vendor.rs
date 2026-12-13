//! Small languages that build on the infrastructure language and the core:
//! each type either specialises an infrastructure type (a Kubernetes worker
//! node is an infrastructure host) or a core concept directly (an AI agent
//! is a core component). Either way it is typed against the baseline
//! metamodel, keeps the rules of what it specialises, and translates to
//! ArchiMate, C4 or SysML through the core.

use crate::{infra_type, InfraType, PREFIX as INFRA};
use indexmap::IndexMap;
use motif_meta::mapping::{Grade, Level, MappingTable, TypeMapping};
use motif_meta::{ConceptKind, ConceptType, MetamodelPackage, TypeRef};
use std::sync::Arc;

/// One type: its name, what it specialises (`infra:Host` or
/// `core:Component`), and what it means.
#[derive(Clone, Copy, Debug)]
pub struct VendorType {
    pub name: &'static str,
    pub specialises: &'static str,
    /// The TARS level it usually sits at, when the core concept alone does
    /// not say.
    pub level: Option<Level>,
    pub meaning: &'static str,
}

pub(crate) const fn vt(
    name: &'static str,
    specialises: &'static str,
    meaning: &'static str,
) -> VendorType {
    VendorType {
        name,
        specialises,
        level: None,
        meaning,
    }
}

impl VendorType {
    /// The supertype as a type reference.
    pub fn supertype(&self) -> TypeRef {
        let (pkg, name) = self
            .specialises
            .split_once(':')
            .unwrap_or((INFRA, self.specialises));
        TypeRef::new(pkg, name)
    }

    /// The infrastructure type it specialises, if it specialises one.
    pub fn infra(&self) -> Option<&'static InfraType> {
        let st = self.supertype();
        (st.package() == INFRA)
            .then(|| infra_type(st.local_name()))
            .flatten()
    }

    /// The core concept it means.
    pub fn core(&self) -> TypeRef {
        match self.infra() {
            Some(it) => TypeRef::new("core", it.core),
            None => self.supertype(),
        }
    }
}

/// The package for a vendor language.
pub(crate) fn package(
    prefix: &str,
    name: &str,
    version: &str,
    types: &[VendorType],
) -> Arc<MetamodelPackage> {
    let mut concepts = IndexMap::new();
    for ty in types {
        concepts.insert(
            TypeRef::new(prefix, ty.name),
            ConceptType {
                id: TypeRef::new(prefix, ty.name),
                name: ty.name.into(),
                kind: ConceptKind::Element,
                is_abstract: false,
                supertypes: vec![ty.supertype()],
                properties: ty
                    .infra()
                    .map(|it| crate::properties(it.name))
                    .unwrap_or_default(),
            },
        );
    }
    // The infrastructure and core rules both apply, so a connector from a
    // vendor element offers what its supertype would.
    let mut relationships = crate::package().relationships.clone();
    relationships.merge(&motif_core::package().relationships);
    Arc::new(MetamodelPackage {
        prefix: prefix.into(),
        name: name.into(),
        version: version.into(),
        concepts,
        relationships,
        viewpoints: vec![],
    })
}

/// Each type lands on the core as what it specialises: exactly as the
/// infrastructure type does, or narrower than a core concept.
pub(crate) fn mapping(prefix: &str, types: &[VendorType]) -> MappingTable {
    let mut m = MappingTable::new(prefix);
    for ty in types {
        let (level, grain, grade) = match ty.infra() {
            Some(it) => (ty.level.or(it.level), it.grain, it.grade),
            None => (ty.level, None, Grade::Narrower),
        };
        m.elements.push(TypeMapping {
            language_type: TypeRef::new(prefix, ty.name),
            core: ty.core(),
            level,
            mode: None,
            grain,
            grade,
            when: None,
            inbound_only: false,
            note: ty.meaning.into(),
        });
    }
    m
}

#[cfg(test)]
mod tests {
    use motif_meta::{Registry, TypeRef};

    fn reg() -> Registry {
        let mut r = Registry::new();
        r.register(motif_core::package()).unwrap();
        for p in crate::packages() {
            r.register(p).unwrap();
        }
        r
    }

    /// Every Kubernetes, OpenShift and agentic AI type is a core concept
    /// and maps to the core, so it translates like any other language.
    #[test]
    fn vendor_types_are_core_concepts_and_map() {
        let r = reg();
        for (prefix, types, table) in [
            (crate::k8s::PREFIX, crate::k8s::TYPES, crate::k8s::mapping()),
            (crate::ai::PREFIX, crate::ai::TYPES, crate::ai::mapping()),
        ] {
            for ty in types {
                let t = TypeRef::new(prefix, ty.name);
                assert!(r.is_a(&t, &ty.core()), "{t} is not a {}", ty.core());
                assert!(!table.outbound(&t).is_empty(), "{t}");
            }
        }
        let pod = crate::k8s::t("Pod");
        assert!(r.is_a(&pod, &TypeRef::new("core", "Node")));
        let node = crate::k8s::t("Node");
        assert!(r.is_a(&node, &crate::t("Host")));
        let guard = crate::ai::t("Guardrail");
        assert!(r.is_a(&guard, &TypeRef::new("core", "Constraint")));
    }

    /// The infrastructure and core rules both apply: a Kubernetes node is
    /// contained in a rack, and a guardrail constrains an agent.
    #[test]
    fn vendor_types_keep_their_supertypes_rules() {
        let r = reg();
        let rels = r.allowed_relations(&crate::t("Rack"), &crate::k8s::t("Node"));
        assert!(rels.contains(&crate::t("Contains")), "{rels:?}");
        let rels = r.allowed_relations(&crate::k8s::t("Cluster"), &crate::k8s::t("Node"));
        assert!(rels.contains(&crate::t("Contains")), "{rels:?}");
        let any = r.allowed_relations(&crate::ai::t("Guardrail"), &crate::ai::t("Agent"));
        assert!(!any.is_empty());
    }
}
