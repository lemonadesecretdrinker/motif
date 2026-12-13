//! BPMN 2.0 as a Motif language package: processes, activities, events,
//! gateways, data, pools and lanes, and the flows between them.
//!
//! Nesting is held as a relationship: a task inside a process is
//! `Contains`, a lane inside a pool `LaneSet`, and work in a lane
//! `LaneMembership`.

use indexmap::IndexMap;
use motif_meta::{
    ConceptKind, ConceptType, MetamodelPackage, PropertyDef, RelationRule, RelationshipTable,
    TypeRef, ValueType,
};
use std::sync::Arc;

mod mapping;
pub mod xml;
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

pub const TRIGGERS: &[&str] = &[
    "none",
    "message",
    "timer",
    "signal",
    "error",
    "escalation",
    "conditional",
    "terminate",
];

/// The palette, as a BPMN modeller lays it out: (group, label, type,
/// attribute set on it, its value). Each kind of task, event and gateway is
/// its own choice; the kind is an attribute of the one type.
pub const PALETTE: &[(&str, &str, &str, &str, &str)] = &[
    ("Activities", "Task", "Task", "", ""),
    ("Activities", "User Task", "Task", "taskType", "user"),
    ("Activities", "Service Task", "Task", "taskType", "service"),
    ("Activities", "Send Task", "Task", "taskType", "send"),
    ("Activities", "Receive Task", "Task", "taskType", "receive"),
    ("Activities", "Manual Task", "Task", "taskType", "manual"),
    ("Activities", "Script Task", "Task", "taskType", "script"),
    (
        "Activities",
        "Business Rule Task",
        "Task",
        "taskType",
        "businessRule",
    ),
    ("Activities", "Sub-Process", "SubProcess", "", ""),
    ("Activities", "Call Activity", "CallActivity", "", ""),
    ("Events", "Start Event", "StartEvent", "", ""),
    (
        "Events",
        "Message Start Event",
        "StartEvent",
        "trigger",
        "message",
    ),
    (
        "Events",
        "Timer Start Event",
        "StartEvent",
        "trigger",
        "timer",
    ),
    (
        "Events",
        "Signal Start Event",
        "StartEvent",
        "trigger",
        "signal",
    ),
    ("Events", "Intermediate Event", "IntermediateEvent", "", ""),
    (
        "Events",
        "Message Event",
        "IntermediateEvent",
        "trigger",
        "message",
    ),
    (
        "Events",
        "Timer Event",
        "IntermediateEvent",
        "trigger",
        "timer",
    ),
    (
        "Events",
        "Signal Event",
        "IntermediateEvent",
        "trigger",
        "signal",
    ),
    (
        "Events",
        "Error Event",
        "IntermediateEvent",
        "trigger",
        "error",
    ),
    ("Events", "End Event", "EndEvent", "", ""),
    (
        "Events",
        "Message End Event",
        "EndEvent",
        "trigger",
        "message",
    ),
    ("Events", "Error End Event", "EndEvent", "trigger", "error"),
    (
        "Events",
        "Escalation End Event",
        "EndEvent",
        "trigger",
        "escalation",
    ),
    (
        "Events",
        "Terminate End Event",
        "EndEvent",
        "trigger",
        "terminate",
    ),
    (
        "Gateways",
        "Exclusive Gateway",
        "Gateway",
        "gatewayType",
        "exclusive",
    ),
    (
        "Gateways",
        "Parallel Gateway",
        "Gateway",
        "gatewayType",
        "parallel",
    ),
    (
        "Gateways",
        "Inclusive Gateway",
        "Gateway",
        "gatewayType",
        "inclusive",
    ),
    (
        "Gateways",
        "Event-Based Gateway",
        "Gateway",
        "gatewayType",
        "eventBased",
    ),
    (
        "Gateways",
        "Complex Gateway",
        "Gateway",
        "gatewayType",
        "complex",
    ),
    ("Data", "Data Object", "DataObject", "", ""),
    ("Data", "Data Store", "DataStore", "", ""),
    ("Data", "Message", "Message", "", ""),
    ("Pools and Lanes", "Pool", "Participant", "", ""),
    ("Pools and Lanes", "Lane", "Lane", "", ""),
    ("Pools and Lanes", "Process", "Process", "", ""),
];

/// A relationship type's name as BPMN modellers say it.
pub fn line_label(name: &str) -> &str {
    match name {
        "SequenceFlow" => "Sequence Flow",
        "MessageFlow" => "Message Flow",
        "DataInputAssociation" => "Data Input",
        "DataOutputAssociation" => "Data Output",
        "LaneMembership" => "In Lane",
        "LaneSet" => "Has Lane",
        "Executes" => "Pool Runs Process",
        "Contains" => "Contains",
        _ => "Association",
    }
}

/// Why BPMN refuses a join its type table would allow, if it does:
/// nothing flows into a start event or out of an end event, and data is
/// read or written by activities only.
pub fn refused(relation: &str, source: &str, target: &str) -> Option<&'static str> {
    match relation {
        "SequenceFlow" | "MessageFlow" if target == "StartEvent" && relation == "SequenceFlow" => {
            Some("a start event begins the flow: nothing flows into it")
        }
        "SequenceFlow" if source == "EndEvent" => {
            Some("an end event ends the flow: nothing flows out of it")
        }
        "MessageFlow" if source == "EndEvent" && target == "EndEvent" => {
            Some("two end events cannot exchange messages")
        }
        "MessageFlow" if source == "StartEvent" => {
            Some("a start event receives messages; it does not send them")
        }
        "MessageFlow" if target == "EndEvent" => {
            Some("an end event sends messages; it does not receive them")
        }
        _ => None,
    }
}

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
    "LaneSet",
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
    ("LaneSet", "Participant", "Lane"),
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
            "StartEvent" | "IntermediateEvent" | "EndEvent" => {
                vec![enumeration("trigger", TRIGGERS)]
            }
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
