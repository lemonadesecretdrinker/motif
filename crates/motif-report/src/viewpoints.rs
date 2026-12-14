//! What each ArchiMate viewpoint is for, in Motif's own words. Archi's
//! viewpoint list names the allowed concepts only; a reader of a report
//! needs to know why the view exists, who it is for and what it answers.

pub struct Purpose {
    /// "shows ..." completes the sentence "This view ...".
    pub shows: &'static str,
    pub for_whom: &'static str,
    pub answers: &'static [&'static str],
}

pub fn archimate(id: &str) -> Option<Purpose> {
    let p = |shows, for_whom, answers| {
        Some(Purpose {
            shows,
            for_whom,
            answers,
        })
    };
    match id {
        "organization" => p(
            "shows the structure of the organisation: its actors, roles, collaborations and locations",
            "enterprise architects, process architects and managers",
            &["Who is in the organisation?", "Who works with whom?", "Where does the work happen?"],
        ),
        "business_process_cooperation" => p(
            "shows how business processes relate to each other and to their environment",
            "process owners and business architects",
            &["Which processes depend on which?", "Which services and data do the processes share?"],
        ),
        "product" => p(
            "shows what a product holds: its services, its contract and the value it gives",
            "product managers and business architects",
            &["What does the product give the customer?", "Which services make the product?"],
        ),
        "application_cooperation" => p(
            "shows how applications relate to each other: their interfaces, flows and shared services",
            "application and integration architects",
            &["Which applications exchange data?", "Which interfaces do they use?"],
        ),
        "application_structure" => p(
            "shows the internal structure of one or more applications: their components, interfaces and data",
            "application architects and developers",
            &["What is the application made of?", "Which data does it hold?"],
        ),
        "application_usage" => p(
            "shows how business processes and actors use applications",
            "business architects and application owners",
            &["Which applications support which processes?", "Who uses which application?"],
        ),
        "implementation_deployment" => p(
            "shows how applications run on the technology",
            "infrastructure and application architects, operations",
            &["Where does each application run?", "Which technology does a change touch?"],
        ),
        "technology" => p(
            "shows the technology: nodes, devices, system software and networks",
            "infrastructure architects and operations",
            &["What technology is there?", "How is it connected?"],
        ),
        "technology_usage" => p(
            "shows how applications use the technology",
            "infrastructure and application architects",
            &["Which technology services do the applications need?"],
        ),
        "information_structure" => p(
            "shows the structure of the information: business objects, data objects and artifacts, and how they relate",
            "information and data architects",
            &["What information does the business use?", "Where is it stored?"],
        ),
        "service_realization" => p(
            "shows how processes and applications make the business services real",
            "business architects and service owners",
            &["What makes each service work?"],
        ),
        "physical" => p(
            "shows the physical environment: equipment, facilities, distribution networks and materials",
            "infrastructure architects and facility managers",
            &["What physical things does the enterprise need?", "How are they connected?"],
        ),
        "stakeholder" => p(
            "shows the stakeholders, their drivers, and the assessments and goals that follow from them",
            "senior managers and enterprise architects",
            &["Who cares about the change?", "What drives them?"],
        ),
        "goal_realization" => p(
            "shows how high goals divide into lower goals, outcomes, principles and requirements",
            "senior managers, enterprise architects and business analysts",
            &["How do we reach each goal?", "Which requirements follow from it?"],
        ),
        "requirements_realization" => p(
            "shows which core elements make the requirements real",
            "architects, analysts and test teams",
            &["What meets each requirement?", "Which requirements have nothing to meet them?"],
        ),
        "motivation" => p(
            "shows all of the motivation: stakeholders, drivers, goals, principles, requirements and meanings",
            "senior managers and enterprise architects",
            &["Why do we make this change?"],
        ),
        "strategy" => p(
            "shows the strategy at a high level: capabilities, value streams, resources and the outcomes they give",
            "senior managers and strategy teams",
            &["What must the enterprise be able to do?", "What outcome does each part give?"],
        ),
        "capability" => p(
            "shows the capabilities of the enterprise and how they relate",
            "senior managers and business architects",
            &["What can the enterprise do?", "Which capabilities need investment?"],
        ),
        "value_stream" => p(
            "shows the value streams, the capabilities that support them and the stakeholders that get value",
            "senior managers and business architects",
            &["How does the enterprise make value?", "Which capabilities support each stage?"],
        ),
        "outcome_realization" => p(
            "shows how capabilities and core elements give the outcomes",
            "senior managers and enterprise architects",
            &["Which parts of the enterprise give each outcome?"],
        ),
        "resource" => p(
            "shows the resources, the capabilities they enable, and the drivers and goals behind them",
            "senior managers and portfolio managers",
            &["Which resources does the enterprise need?", "Where do we invest?"],
        ),
        "project" => p(
            "shows the work: work packages, deliverables, events and the people that do the work",
            "programme and project managers",
            &["What work is there?", "Who does it?", "What does it deliver?"],
        ),
        "migration" => p(
            "shows the move from one state to the next: plateaus and the gaps between them",
            "enterprise architects and portfolio managers",
            &["Which states does the change go through?", "What changes between them?"],
        ),
        "implementation_migration" => p(
            "shows how the work (projects and deliverables) relates to the plateaus and to the architecture it changes",
            "programme managers and enterprise architects",
            &["Which work makes each plateau real?", "Which parts of the architecture does it change?"],
        ),
        "layered" => p(
            "shows several layers in one picture, from the business to the technology",
            "all stakeholders",
            &["How do the layers depend on each other?"],
        ),
        _ => None,
    }
}
