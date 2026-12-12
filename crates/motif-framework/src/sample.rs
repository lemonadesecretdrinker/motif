//! A sample NAF architecture in ArchiMate: maritime search and rescue.
//!
//! It touches every NAF row: capabilities with a vision, effects and a
//! roadmap; services; logical nodes, needlines, activities and an
//! information model with terms; physical resources, data, protocols and
//! standards. Every element is an ArchiMate element, NAF concepts are
//! specialisations, and the names are invented. Used by tests, the CLI's
//! `motif naf sample` and the screenshots.

use crate::Framework;
use motif_meta::{Registry, TypeRef};
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model, ModelError, ObjectId, Property};
use std::collections::HashMap;
use std::sync::Arc;

struct B<'a> {
    f: &'a Framework,
    meta: motif_model::view::ModelMeta,
    cmds: Vec<Command>,
    ids: HashMap<String, ObjectId>,
    n: usize,
}

impl B<'_> {
    fn el(&mut self, ty: &str, spec: Option<&str>, name: &str, doc: &str) -> ObjectId {
        self.n += 1;
        let id = ObjectId(format!("sar-{:03}", self.n));
        let mut c = Concept::element(TypeRef::new("archimate", ty), name).with_id(id.clone());
        c.documentation = doc.into();
        if let Some(s) = spec {
            let fc = self
                .f
                .concepts
                .iter()
                .find(|fc| {
                    fc.specialisation.as_deref() == Some(s) && fc.types.iter().any(|t| t == ty)
                })
                .unwrap_or_else(|| panic!("no NAF concept {s} on {ty}"));
            c.specialisation = self.f.specialisation_id(fc, ty);
        }
        self.cmds.push(Command::Create(Box::new(c)));
        self.ids.insert(name.into(), id.clone());
        id
    }

    fn prop(&mut self, name: &str, key: &str, value: &str) {
        let id = self.ids[name].clone();
        for c in self.cmds.iter_mut() {
            if let Command::Create(c) = c {
                if c.id == id {
                    c.properties.push(Property {
                        key: key.into(),
                        value: value.into(),
                    });
                }
            }
        }
    }

    fn rel(&mut self, ty: &str, from: &str, to: &str, name: &str) {
        self.rel_spec(ty, None, from, to, name)
    }

    fn rel_spec(&mut self, ty: &str, spec: Option<&str>, from: &str, to: &str, name: &str) {
        let s = self
            .ids
            .get(from)
            .unwrap_or_else(|| panic!("no {from}"))
            .clone();
        let t = self
            .ids
            .get(to)
            .unwrap_or_else(|| panic!("no {to}"))
            .clone();
        let ty_name = format!("{ty}Relationship");
        let mut r =
            Concept::relationship(TypeRef::new("archimate", &ty_name), s.clone(), t.clone())
                .with_id(format!("{}--{}--{}", s.0, ty.to_lowercase(), t.0));
        r.name = name.into();
        if let Some(sp) = spec {
            let fc = self
                .f
                .concepts
                .iter()
                .find(|fc| fc.specialisation.as_deref() == Some(sp))
                .unwrap();
            r.specialisation = self.f.specialisation_id(fc, &ty_name);
        }
        self.cmds.push(Command::Create(Box::new(r)));
    }
}

/// Build the sample into a new model on `registry` (ArchiMate and the core).
pub fn maritime(registry: Arc<Registry>, actor: &Actor) -> Result<Model, ModelError> {
    let f = crate::naf();
    let mut meta = motif_model::view::ModelMeta {
        id: "maritime-sar".into(),
        name: "Maritime search and rescue".into(),
        purpose: "A sample NAF v4 architecture drawn in ArchiMate. All names are invented.".into(),
        ..Default::default()
    };
    f.install(&mut meta);
    let mut b = B {
        f: &f,
        meta,
        cmds: vec![],
        ids: HashMap::new(),
        n: 0,
    };

    // C: concepts.
    b.el(
        "Driver",
        Some("Enterprise Vision"),
        "Safe seas by 2030",
        "Every person in danger at sea gets help in time.",
    );
    b.el(
        "Goal",
        None,
        "Reach any casualty within 2 hours",
        "A rescue unit is with the casualty no more than 2 hours after the alert.",
    );
    b.el(
        "Outcome",
        Some("Effect"),
        "Lives saved at sea",
        "Fewer people die at sea.",
    );
    b.el(
        "Capability",
        None,
        "Maritime security",
        "The ability to keep people, ships and coasts safe.",
    );
    b.el(
        "Capability",
        None,
        "Search and rescue",
        "The ability to find and recover people in danger at sea.",
    );
    b.el(
        "Capability",
        None,
        "Surveillance",
        "The ability to know what is at sea and where.",
    );
    b.el(
        "Capability",
        None,
        "Maritime interdiction",
        "The ability to stop and board a vessel.",
    );
    b.el(
        "Capability",
        None,
        "Casualty location",
        "The ability to find a casualty.",
    );
    b.el(
        "Capability",
        None,
        "Casualty recovery",
        "The ability to take a casualty out of the water to safety.",
    );
    b.el(
        "Capability",
        None,
        "Airborne search",
        "Find a casualty from an aircraft.",
    );
    b.el("Capability", None, "Surface search", "");
    b.el(
        "Grouping",
        Some("Capability Group"),
        "Coastal operations",
        "Capabilities used near the coast.",
    );
    b.el(
        "Requirement",
        Some("Effectiveness Criteria"),
        "Time to casualty under 2 hours",
        "Measured from alert to first unit on scene.",
    );
    b.el(
        "BusinessObject",
        Some("Measure"),
        "Response time (minutes)",
        "Minutes from alert to first unit on scene.",
    );
    b.el(
        "Requirement",
        Some("Strategic Constraint"),
        "Budget held flat to 2028",
        "The operating budget does not grow before 2028.",
    );
    b.el(
        "BusinessProcess",
        Some("Standard Operational Activity"),
        "Coordinate a rescue",
        "The standard process a rescue centre follows.",
    );
    b.el(
        "Plateau",
        Some("Enterprise Phase"),
        "Phase 1 (2026 to 2027)",
        "Crewed aircraft and lifeboats only.",
    );
    b.el(
        "Plateau",
        Some("Enterprise Phase"),
        "Phase 2 (2028 to 2030)",
        "Drones join the search.",
    );
    b.el(
        "Capability",
        Some("Capability Increment"),
        "Search with drones",
        "Long-range drones search first and guide crewed units.",
    );
    b.el(
        "WorkPackage",
        Some("Capability Project"),
        "Drone search project",
        "Buys and brings into service the search drones.",
    );
    b.el(
        "ImplementationEvent",
        Some("Capability Milestone"),
        "Drones in service",
        "The first drone flight is on call.",
    );

    b.rel(
        "Influence",
        "Safe seas by 2030",
        "Reach any casualty within 2 hours",
        "",
    );
    b.rel(
        "Realization",
        "Lives saved at sea",
        "Reach any casualty within 2 hours",
        "",
    );
    b.rel("Realization", "Search and rescue", "Lives saved at sea", "");
    b.rel("Composition", "Maritime security", "Search and rescue", "");
    b.rel("Composition", "Maritime security", "Surveillance", "");
    b.rel(
        "Composition",
        "Maritime security",
        "Maritime interdiction",
        "",
    );
    b.rel("Composition", "Search and rescue", "Casualty location", "");
    b.rel("Composition", "Search and rescue", "Casualty recovery", "");
    b.rel("Specialization", "Airborne search", "Casualty location", "");
    b.rel("Specialization", "Surface search", "Casualty location", "");
    b.rel("Aggregation", "Coastal operations", "Search and rescue", "");
    b.rel("Aggregation", "Coastal operations", "Surveillance", "");
    b.rel("Serving", "Surveillance", "Casualty location", "");
    b.rel(
        "Association",
        "Time to casualty under 2 hours",
        "Search and rescue",
        "",
    );
    b.rel(
        "Association",
        "Response time (minutes)",
        "Time to casualty under 2 hours",
        "",
    );
    b.rel(
        "Association",
        "Budget held flat to 2028",
        "Search with drones",
        "limits",
    );
    b.rel(
        "Realization",
        "Coordinate a rescue",
        "Search and rescue",
        "",
    );
    b.rel("Composition", "Search and rescue", "Search with drones", "");
    b.rel(
        "Aggregation",
        "Phase 2 (2028 to 2030)",
        "Search with drones",
        "",
    );
    b.rel(
        "Realization",
        "Drone search project",
        "Search with drones",
        "",
    );
    b.rel(
        "Triggering",
        "Drone search project",
        "Drones in service",
        "",
    );
    b.rel(
        "Triggering",
        "Phase 1 (2026 to 2027)",
        "Phase 2 (2028 to 2030)",
        "",
    );

    // S: services.
    b.el(
        "BusinessService",
        None,
        "Distress alerting",
        "Takes a distress call and passes it to a rescue centre.",
    );
    b.el(
        "ApplicationService",
        None,
        "Maritime picture",
        "Shows what is at sea and where.",
    );
    b.el(
        "ApplicationService",
        None,
        "Casualty tracking",
        "Shows where each casualty is and who is going to help.",
    );
    b.el(
        "Requirement",
        Some("Service Policy"),
        "Alerts acknowledged within 60 seconds",
        "A person answers every alert in 60 seconds or less.",
    );
    b.el(
        "ApplicationInterface",
        None,
        "Rescue coordination portal",
        "Where coordinators see and task the search.",
    );
    b.el(
        "BusinessRole",
        Some("Service Consumer"),
        "Rescue coordinator",
        "Uses the services to plan and run a rescue.",
    );
    b.rel(
        "Specialization",
        "Casualty tracking",
        "Maritime picture",
        "",
    );
    b.rel("Realization", "Distress alerting", "Casualty location", "");
    b.rel("Realization", "Casualty tracking", "Casualty location", "");
    b.rel("Realization", "Maritime picture", "Surveillance", "");
    b.rel(
        "Association",
        "Alerts acknowledged within 60 seconds",
        "Distress alerting",
        "",
    );
    b.rel(
        "Assignment",
        "Rescue coordination portal",
        "Casualty tracking",
        "",
    );
    b.rel("Serving", "Casualty tracking", "Rescue coordinator", "");

    // L: logical.
    b.el(
        "Location",
        Some("Logical Location"),
        "At sea",
        "Anywhere on the water.",
    );
    b.el(
        "Location",
        Some("Logical Location"),
        "Ashore",
        "On land: centres and stations.",
    );
    b.el(
        "BusinessActor",
        Some("Node"),
        "Rescue coordination centre",
        "Plans and runs every rescue.",
    );
    b.el(
        "Equipment",
        Some("Node"),
        "Search aircraft",
        "Searches from the air and reports what it sees.",
    );
    b.el(
        "Equipment",
        Some("Node"),
        "Lifeboat",
        "Goes to the casualty and takes them out of the water.",
    );
    b.el(
        "Equipment",
        Some("Node"),
        "Vessel in distress",
        "A ship or boat that needs help.",
    );
    b.el(
        "Equipment",
        Some("Node"),
        "Coastal radar station",
        "Watches the sea near the coast.",
    );
    b.el(
        "BusinessActor",
        Some("Node"),
        "Hospital",
        "Takes care of casualties after recovery.",
    );
    for (loc, node) in [
        ("At sea", "Search aircraft"),
        ("At sea", "Lifeboat"),
        ("At sea", "Vessel in distress"),
        ("Ashore", "Rescue coordination centre"),
        ("Ashore", "Coastal radar station"),
        ("Ashore", "Hospital"),
    ] {
        b.rel("Aggregation", loc, node, "");
    }
    for (from, to, what) in [
        (
            "Vessel in distress",
            "Rescue coordination centre",
            "Distress alert",
        ),
        (
            "Rescue coordination centre",
            "Search aircraft",
            "Search tasking",
        ),
        (
            "Search aircraft",
            "Rescue coordination centre",
            "Sighting report",
        ),
        ("Rescue coordination centre", "Lifeboat", "Recovery tasking"),
        (
            "Coastal radar station",
            "Rescue coordination centre",
            "Track data",
        ),
        ("Lifeboat", "Hospital", "Casualty handover"),
    ] {
        b.rel_spec("Flow", Some("Needline"), from, to, what);
    }
    b.el(
        "BusinessProcess",
        Some("Operational Activity"),
        "Detect distress",
        "Notice that someone needs help.",
    );
    b.el(
        "BusinessProcess",
        Some("Operational Activity"),
        "Plan the search",
        "Choose the search area and the units.",
    );
    b.el(
        "BusinessProcess",
        Some("Operational Activity"),
        "Search the area",
        "Cover the search area until the casualty is found.",
    );
    b.el(
        "BusinessProcess",
        Some("Operational Activity"),
        "Recover the casualty",
        "Take the casualty to safety.",
    );
    b.rel("Triggering", "Detect distress", "Plan the search", "");
    b.rel("Triggering", "Plan the search", "Search the area", "");
    b.rel("Triggering", "Search the area", "Recover the casualty", "");
    b.rel("Composition", "Coordinate a rescue", "Plan the search", "");
    b.rel(
        "Assignment",
        "Rescue coordination centre",
        "Plan the search",
        "",
    );
    b.rel("Serving", "Search aircraft", "Search the area", "");
    b.rel("Serving", "Lifeboat", "Recover the casualty", "");
    b.rel("Serving", "Coastal radar station", "Detect distress", "");
    b.el(
        "BusinessEvent",
        Some("Logical Event"),
        "Distress call received",
        "A call or beacon signal reaches the centre.",
    );
    b.rel(
        "Triggering",
        "Distress call received",
        "Detect distress",
        "",
    );
    b.el(
        "Requirement",
        Some("Operational Constraint"),
        "Aircraft stay 500 ft above the casualty",
        "Rotor wash must not put the casualty in more danger.",
    );
    b.rel(
        "Association",
        "Aircraft stay 500 ft above the casualty",
        "Search the area",
        "",
    );

    // L7: information model, with terms.
    b.el(
        "BusinessObject",
        Some("Information Element"),
        "Report",
        "Information one node sends to another about the situation.",
    );
    b.el(
        "BusinessObject",
        Some("Information Element"),
        "Distress alert",
        "A report that someone needs help, with where and how many.",
    );
    b.el(
        "BusinessObject",
        Some("Information Element"),
        "Sighting report",
        "A report of something seen in the search area.",
    );
    b.el(
        "BusinessObject",
        Some("Information Element"),
        "Search plan",
        "The areas to search, the pattern and the units.",
    );
    b.el(
        "BusinessObject",
        Some("Information Element"),
        "Search area",
        "One area of sea to search, with its boundary.",
    );
    b.el(
        "BusinessObject",
        Some("Information Element"),
        "Casualty record",
        "What is known about one casualty.",
    );
    b.prop("Distress alert", "attr:position", "string");
    b.prop("Distress alert", "attr:time", "dateTime");
    b.prop("Distress alert", "attr:persons on board", "integer");
    b.prop("Sighting report", "attr:position", "string");
    b.prop("Casualty record", "attr:condition", "string");
    b.rel("Specialization", "Distress alert", "Report", "");
    b.rel("Specialization", "Sighting report", "Report", "");
    b.rel("Composition", "Search plan", "Search area", "");
    b.rel(
        "Association",
        "Sighting report",
        "Casualty record",
        "locates",
    );
    b.rel("Association", "Distress alert", "Casualty record", "opens");
    b.rel("Access", "Plan the search", "Search plan", "");
    b.rel("Access", "Detect distress", "Distress alert", "");
    b.el(
        "Meaning",
        Some("Term"),
        "Casualty",
        "A person in danger at sea who needs help.",
    );
    b.el(
        "Meaning",
        Some("Term"),
        "Distress",
        "A state of grave danger that needs help at once.",
    );
    b.el(
        "Meaning",
        Some("Term"),
        "Person in the water",
        "A casualty who is in the water, not on a vessel.",
    );
    b.el("Meaning", Some("Term"), "SAR", "");
    b.prop("SAR", "alias", "Search and rescue");
    b.prop("Casualty", "alias", "Survivor, PIW");
    b.rel("Specialization", "Person in the water", "Casualty", "");
    b.rel("Association", "Casualty", "Casualty record", "classifies");
    b.rel("Association", "Distress", "Distress alert", "classifies");
    b.rel("Association", "Casualty", "Distress", "");

    // P: physical.
    b.el(
        "BusinessActor",
        Some("Organisation"),
        "Coastguard operations",
        "The organisation that runs the rescue centres.",
    );
    b.el(
        "BusinessRole",
        Some("Post"),
        "SAR mission coordinator",
        "The post that leads one rescue.",
    );
    b.el(
        "ApplicationComponent",
        None,
        "SARIS coordination system",
        "Software the centre uses to plan and track a rescue.",
    );
    b.el(
        "Equipment",
        None,
        "Search helicopter",
        "A helicopter fitted for search and rescue.",
    );
    b.el(
        "Equipment",
        None,
        "All-weather lifeboat",
        "A lifeboat that can go out in any weather.",
    );
    b.el(
        "Equipment",
        None,
        "Long-range search drone",
        "A drone that searches for 20 hours.",
    );
    b.el(
        "Equipment",
        None,
        "Coastal radar",
        "A radar that watches the sea up to 40 nautical miles out.",
    );
    b.el(
        "ApplicationFunction",
        Some("Resource Function"),
        "Track casualties",
        "Keeps the position of each casualty up to date.",
    );
    b.el(
        "DataObject",
        Some("Data Entity"),
        "Casualty table",
        "The table that holds casualty records.",
    );
    b.el(
        "Artifact",
        Some("Protocol"),
        "AIS",
        "Ships send their identity and position by radio.",
    );
    b.el(
        "Constraint",
        Some("Standard"),
        "IAMSAR Manual",
        "The international manual for search and rescue.",
    );
    b.el(
        "Constraint",
        Some("Standard"),
        "GMDSS",
        "The global maritime distress and safety system.",
    );
    b.el(
        "Constraint",
        Some("Standard"),
        "Maritime standards",
        "Standards that apply at sea.",
    );
    b.el(
        "CommunicationNetwork",
        None,
        "Maritime VHF network",
        "The radio network ships and the coastguard use.",
    );
    b.el(
        "Plateau",
        Some("Configuration"),
        "Fleet 2027",
        "The aircraft, boats and systems in service in 2027.",
    );
    b.rel_spec(
        "Association",
        Some("Correspondence"),
        "Coastguard operations",
        "Rescue coordination centre",
        "realises",
    );
    b.rel_spec(
        "Association",
        Some("Correspondence"),
        "SARIS coordination system",
        "Rescue coordination centre",
        "realises",
    );
    b.rel("Realization", "Search helicopter", "Search aircraft", "");
    b.rel(
        "Realization",
        "Long-range search drone",
        "Search aircraft",
        "",
    );
    b.rel("Realization", "All-weather lifeboat", "Lifeboat", "");
    b.rel("Realization", "Coastal radar", "Coastal radar station", "");
    b.rel(
        "Assignment",
        "Coastguard operations",
        "SAR mission coordinator",
        "",
    );
    b.rel(
        "Assignment",
        "SARIS coordination system",
        "Track casualties",
        "",
    );
    b.rel("Realization", "Track casualties", "Casualty tracking", "");
    b.rel("Realization", "Casualty table", "Casualty record", "");
    b.rel("Access", "Track casualties", "Casualty table", "");
    b.rel("Aggregation", "Maritime standards", "IAMSAR Manual", "");
    b.rel("Aggregation", "Maritime standards", "GMDSS", "");
    b.rel("Aggregation", "Fleet 2027", "Search helicopter", "");
    b.rel("Aggregation", "Fleet 2027", "All-weather lifeboat", "");
    b.rel("Aggregation", "Fleet 2027", "SARIS coordination system", "");
    b.rel("Association", "AIS", "Maritime VHF network", "");
    b.rel(
        "Realization",
        "SARIS coordination system",
        "IAMSAR Manual",
        "",
    );

    let mut m = Model::new(registry);
    let mut cmds = vec![Command::SetMeta(Box::new(b.meta.clone()))];
    cmds.append(&mut b.cmds);
    m.apply(actor, cmds)?;
    Ok(m)
}
