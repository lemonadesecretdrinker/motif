//! How C4 lands on the Motif core.
//!
//! Software systems, containers and components are all core components; the
//! grain axis tells them apart (system, unit, part), so they translate
//! exactly. Instances are the same components in individual mode, deployed
//! on nodes. Groups and environments are core groupings, an environment
//! being the `environment` kind. C4 has no motivation, strategy or behaviour
//! elements, so those core concepts have no C4 counterpart and are reported
//! as not shown. Its one relationship, uses, runs against the core's serving.

use crate::{t, PREFIX};
use motif_meta::mapping::{
    Grade, Grain, Level, MappingTable, Mode, RelationMapping, TypeMapping, ValueMapping,
};
use motif_meta::TypeRef;

use Grade::*;
use Level::*;

fn core(n: &str) -> TypeRef {
    TypeRef::new("core", n)
}

struct Row {
    ty: &'static str,
    core: &'static str,
    level: Option<Level>,
    mode: Option<Mode>,
    grain: Option<Grain>,
    grade: Grade,
    inbound_only: bool,
    note: &'static str,
}

const fn row(ty: &'static str, core: &'static str, level: Option<Level>, grade: Grade) -> Row {
    Row {
        ty,
        core,
        level,
        mode: None,
        grain: None,
        grade,
        inbound_only: false,
        note: "",
    }
}

impl Row {
    const fn grain(mut self, g: Grain) -> Self {
        self.grain = Some(g);
        self
    }
    const fn individual(mut self) -> Self {
        self.mode = Some(Mode::Individual);
        self
    }
    const fn inbound(mut self) -> Self {
        self.inbound_only = true;
        self
    }
    const fn note(mut self, n: &'static str) -> Self {
        self.note = n;
        self
    }
}

const ELEMENTS: &[Row] = &[
    row("Person", "Role", Some(Conceptual), Close).note("A user of the system, usually a role"),
    row("Person", "Party", Some(Conceptual), Close)
        .inbound()
        .note("A named person or organisation"),
    row("Person", "Stakeholder", None, Close)
        .inbound()
        .note("Someone with an interest in the system"),
    row("SoftwareSystem", "Component", Some(Logical), Exact).grain(Grain::System),
    row("SoftwareSystem", "Collaboration", Some(Logical), Close)
        .inbound()
        .note("Several systems working together"),
    row("SoftwareSystem", "Product", Some(Conceptual), Close)
        .inbound()
        .note("What a customer gets"),
    row("Container", "Component", Some(Logical), Exact)
        .grain(Grain::Unit)
        .note("A separately deployable application or data store"),
    row("DataStore", "Component", Some(Logical), Narrower)
        .grain(Grain::Unit)
        .note("A container that stores data: a database, a bucket, a file store"),
    row("MessageQueue", "Component", Some(Logical), Narrower)
        .grain(Grain::Unit)
        .note("A container that passes messages: a queue or topic"),
    row("WebApplication", "Component", Some(Logical), Narrower)
        .grain(Grain::Unit)
        .note("A container that runs in a web browser"),
    row("Container", "Deployable", Some(Physical), Close)
        .inbound()
        .note("What gets deployed"),
    row("Component", "Component", Some(Logical), Exact)
        .grain(Grain::Part)
        .note("A grouping of code inside a container"),
    row("Component", "Interface", Some(Logical), Close)
        .inbound()
        .note("An entry point"),
    row("DeploymentNode", "Node", Some(Physical), Exact),
    row("DeploymentNode", "Facility", Some(Physical), Close)
        .inbound()
        .note("A data centre or site"),
    row("DeploymentNode", "Location", None, Close)
        .inbound()
        .note("Where things run"),
    row("InfrastructureNode", "Equipment", Some(Physical), Close)
        .note("A load balancer, firewall or DNS service"),
    row("InfrastructureNode", "Network", Some(Physical), Close).inbound(),
    row("SoftwareSystemInstance", "Component", Some(Physical), Exact)
        .grain(Grain::System)
        .individual()
        .note("One running copy of a software system"),
    row("ContainerInstance", "Component", Some(Physical), Exact)
        .grain(Grain::Unit)
        .individual()
        .note("One running copy of a container"),
    row("Group", "Grouping", None, Exact),
    row("DeploymentEnvironment", "Grouping", None, Exact)
        .note("Development, test, live: a grouping of the environment kind"),
];

/// (C4 relationship, core relation, grade, inbound only, reversed, note)
const RELATIONS: &[(&str, &str, Grade, bool, bool, &str)] = &[
    (
        "Uses",
        "Serving",
        Close,
        false,
        true,
        "Consumer uses provider: serving read backwards",
    ),
    (
        "Uses",
        "Flow",
        Close,
        true,
        false,
        "Something passed from one to the other",
    ),
    ("Uses", "Triggering", Close, true, false, ""),
    ("Uses", "Access", Close, true, false, "Reads or writes"),
    ("Uses", "Assignment", Close, true, false, ""),
    ("Uses", "Realisation", Close, true, false, ""),
    (
        "Uses",
        "Association",
        Close,
        true,
        false,
        "C4 has no plain association",
    ),
    ("Contains", "Composition", Exact, false, false, ""),
    ("Groups", "Aggregation", Exact, false, false, ""),
    ("InstanceOf", "DefinedBy", Exact, false, false, ""),
    (
        "Deploys",
        "Allocation",
        Exact,
        false,
        true,
        "The node hosts the instance: allocation read backwards",
    ),
    ("Deploys", "Assignment", Close, true, false, ""),
];

pub fn mapping() -> MappingTable {
    let mut m = MappingTable::new(PREFIX);
    for r in ELEMENTS {
        m.elements.push(TypeMapping {
            language_type: t(r.ty),
            core: core(r.core),
            level: r.level,
            mode: r.mode,
            grain: r.grain,
            grade: r.grade,
            when: None,
            inbound_only: r.inbound_only,
            note: r.note.into(),
        });
    }
    for &(ty, c, grade, inbound_only, reversed, note) in RELATIONS {
        m.relations.push(RelationMapping {
            language_type: t(ty),
            core: core(c),
            grade,
            when: None,
            inbound_only,
            reversed,
            note: note.into(),
        });
    }
    // An environment is a grouping of the environment kind; a group is any other.
    m.values.push(ValueMapping::new(
        t("DeploymentEnvironment"),
        "",
        "",
        "kind",
        "environment",
    ));
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package;
    use motif_meta::ConceptKind;

    #[test]
    fn every_c4_type_reaches_the_core() {
        let p = package();
        let m = mapping();
        for (ty, c) in &p.concepts {
            if c.is_abstract {
                continue;
            }
            match c.kind {
                ConceptKind::Element => assert!(!m.outbound(ty).is_empty(), "{ty}"),
                ConceptKind::Relationship => assert!(!m.relation_outbound(ty).is_empty(), "{ty}"),
                #[allow(unreachable_patterns)]
                _ => {}
            }
        }
        // Anything else can still come in, as an association stand-in.
        assert!(!m.relation_inbound(&core("Association")).is_empty());
    }

    #[test]
    fn grain_tells_systems_containers_and_components_apart() {
        let m = mapping();
        let grains: Vec<_> = ["SoftwareSystem", "Container", "Component"]
            .iter()
            .map(|n| m.outbound(&t(n))[0].grain)
            .collect();
        assert_eq!(
            grains,
            vec![Some(Grain::System), Some(Grain::Unit), Some(Grain::Part)]
        );
    }
}
