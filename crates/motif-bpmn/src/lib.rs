//! BPMN 2.0 as a Motif language package: processes, activities, events,
//! gateways, data, pools and lanes, and the flows between them.
//!
//! Nesting (a task inside a process, a lane inside a pool) is held as a
//! `Contains` relationship, and lane membership as `LaneMembership`.

use indexmap::IndexMap;
use motif_meta::{
    ConceptKind, ConceptType, MetamodelPackage, PropertyDef, RelationRule, RelationshipTable,
    TypeRef, ValueType,
};
use std::sync::Arc;

mod mapping;
pub use mapping::mapping;

pub const PREFIX: &str = "bpmn";
pub const VERSION: &str = "2.0.2";

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

pub const TASK_TYPES: &[&str] = &[
    "none",
    "user",
    "service",
    "manual",
    "script",
    "send",
    "receive",
    "businessRule",
];
pub const GATEWAY_TYPES: &[&str] = &[
    "exclusive",
    "parallel",
    "inclusive",
    "eventBased",
    "complex",
];

/// (concrete type, family)
pub const ELEMENTS: &[(&str, &str)] = &[
    ("Process", "Container"),
    ("SubProcess", "Activity"),
    ("CallActivity", "Activity"),
    ("Task", "Activity"),
    ("StartEvent", "Event"),
    ("IntermediateEvent", "Event"),
    ("EndEvent", "Event"),
    ("Gateway", "FlowNode"),
    ("DataObject", "ItemAware"),
    ("DataStore", "ItemAware"),
    ("Message", "BaseElement"),
    ("Participant", "BaseElement"),
    ("Lane", "BaseElement"),
];

pub const RELATIONSHIPS: &[&str] = &[
    "SequenceFlow",
    "MessageFlow",
    "DataInputAssociation",
    "DataOutputAssociation",
    "LaneMembership",
    "Executes",
    "Contains",
    "Association",
];

const RULES: &[(&str, &str, &str)] = &[
    ("SequenceFlow", "FlowNode", "FlowNode"),
    ("MessageFlow", "Participant", "Participant"),
    ("MessageFlow", "FlowNode", "FlowNode"),
    ("MessageFlow", "Participant", "FlowNode"),
    ("MessageFlow", "FlowNode", "Participant"),
    ("DataInputAssociation", "ItemAware", "Activity"),
    ("DataInputAssociation", "Message", "Activity"),
    ("DataOutputAssociation", "Activity", "ItemAware"),
    ("DataOutputAssociation", "Activity", "Message"),
    ("LaneMembership", "Lane", "FlowNode"),
    ("Executes", "Participant", "Process"),
    ("Contains", "Process", "FlowNode"),
    ("Contains", "Process", "ItemAware"),
    ("Contains", "SubProcess", "FlowNode"),
    ("Contains", "Participant", "Lane"),
    ("Contains", "Lane", "Lane"),
    ("Association", "BaseElement", "BaseElement"),
];

fn enumeration(name: &str, literals: &[&str]) -> PropertyDef {
    PropertyDef {
        name: name.into(),
        value_type: ValueType::Enum {
            literals: literals.iter().map(|s| s.to_string()).collect(),
        },
        default: None,
    }
}

pub fn package() -> Arc<MetamodelPackage> {
    let mut concepts = IndexMap::new();
    let mut add = |name: &str, kind, abs, sup: Vec<&str>, props: Vec<PropertyDef>| {
        concepts.insert(
            t(name),
            ConceptType {
                id: t(name),
                name: name.into(),
                kind,
                is_abstract: abs,
                supertypes: sup.into_iter().map(t).collect(),
                properties: props,
            },
        );
    };
    use ConceptKind::*;
    add("BaseElement", Element, true, vec![], vec![]);
    add("Container", Element, true, vec!["BaseElement"], vec![]);
    add("FlowNode", Element, true, vec!["BaseElement"], vec![]);
    add("Activity", Element, true, vec!["FlowNode"], vec![]);
    add("Event", Element, true, vec!["FlowNode"], vec![]);
    add("ItemAware", Element, true, vec!["BaseElement"], vec![]);
    for &(name, fam) in ELEMENTS {
        let props = match name {
            "Task" => vec![enumeration("taskType", TASK_TYPES)],
            "Gateway" => vec![enumeration("gatewayType", GATEWAY_TYPES)],
            "StartEvent" | "IntermediateEvent" | "EndEvent" => vec![PropertyDef {
                name: "trigger".into(),
                value_type: ValueType::String,
                default: None,
            }],
            _ => vec![],
        };
        let sup = if name == "SubProcess" {
            vec![fam, "Container"]
        } else {
            vec![fam]
        };
        add(name, Element, false, sup, props);
    }
    add("Relationship", Relationship, true, vec![], vec![]);
    for r in RELATIONSHIPS {
        add(r, Relationship, false, vec!["Relationship"], vec![]);
    }
    let mut rel = RelationshipTable::default();
    for &(r, s, tg) in RULES {
        rel.allow(
            t(s),
            t(tg),
            RelationRule {
                relation: t(r),
                derived: false,
            },
        );
    }
    Arc::new(MetamodelPackage {
        prefix: PREFIX.into(),
        name: "BPMN 2.0 (Motif subset)".into(),
        version: VERSION.into(),
        concepts,
        relationships: rel,
        viewpoints: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::{Registry, Value};

    #[test]
    fn flows_join_flow_nodes_only() {
        let mut r = Registry::new();
        r.register(package()).unwrap();
        assert!(r
            .check_relationship(&t("SequenceFlow"), &t("Task"), &t("Gateway"))
            .is_ok());
        assert!(r
            .check_relationship(&t("SequenceFlow"), &t("Task"), &t("DataObject"))
            .is_err());
        assert!(r
            .check_value(&t("Task"), "taskType", &Value::String("user".into()))
            .is_ok());
    }
}
