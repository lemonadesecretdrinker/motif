//! Extraction without a language model: tables mapped column by column,
//! list items under typed headings, and sentences matched against verb
//! patterns ("X uses Y", "X is hosted on Y"). Everything is typed from
//! vocabularies and every relationship is one the metamodel allows, chosen
//! from a preference list; nothing is guessed beyond that.

use crate::source::{Block, BlockKind, Source};
use crate::{Candidates, Cite, Origin};
use motif_meta::{Registry, TypeRef};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

fn t(name: &str) -> TypeRef {
    motif_archimate::t(name)
}

/// Words in a table header or heading that name an element type, longest
/// first so "business service" wins over "service".
const TYPE_WORDS: &[(&str, &str)] = &[
    ("business service", "BusinessService"),
    ("application service", "ApplicationService"),
    ("technology service", "TechnologyService"),
    ("infrastructure service", "TechnologyService"),
    ("business process", "BusinessProcess"),
    ("business function", "BusinessFunction"),
    ("business object", "BusinessObject"),
    ("business actor", "BusinessActor"),
    ("business role", "BusinessRole"),
    ("business event", "BusinessEvent"),
    ("business interface", "BusinessInterface"),
    ("application component", "ApplicationComponent"),
    ("application interface", "ApplicationInterface"),
    ("application function", "ApplicationFunction"),
    ("application process", "ApplicationProcess"),
    ("data object", "DataObject"),
    ("system software", "SystemSoftware"),
    ("work package", "WorkPackage"),
    ("value stream", "ValueStream"),
    ("course of action", "CourseOfAction"),
    ("communication network", "CommunicationNetwork"),
    ("information object", "BusinessObject"),
    ("capabilit", "Capability"),
    ("application", "ApplicationComponent"),
    ("system", "ApplicationComponent"),
    ("solution", "ApplicationComponent"),
    ("component", "ApplicationComponent"),
    ("app", "ApplicationComponent"),
    ("service", "ApplicationService"),
    ("process", "BusinessProcess"),
    ("interface", "ApplicationInterface"),
    ("api", "ApplicationInterface"),
    ("data", "DataObject"),
    ("entit", "DataObject"),
    ("server", "Node"),
    ("node", "Node"),
    ("host", "Node"),
    ("device", "Device"),
    ("database", "SystemSoftware"),
    ("middleware", "SystemSoftware"),
    ("software", "SystemSoftware"),
    ("network", "CommunicationNetwork"),
    ("artifact", "Artifact"),
    ("artefact", "Artifact"),
    ("organisation", "BusinessActor"),
    ("organization", "BusinessActor"),
    ("department", "BusinessActor"),
    ("stakeholder", "Stakeholder"),
    ("actor", "BusinessActor"),
    ("team", "BusinessActor"),
    ("role", "BusinessRole"),
    ("requirement", "Requirement"),
    ("principle", "Principle"),
    ("constraint", "Constraint"),
    ("goal", "Goal"),
    ("objective", "Goal"),
    ("outcome", "Outcome"),
    ("driver", "Driver"),
    ("location", "Location"),
    ("site", "Location"),
    ("project", "WorkPackage"),
    ("initiative", "WorkPackage"),
    ("deliverable", "Deliverable"),
    ("product", "Product"),
    ("contract", "Contract"),
    ("event", "BusinessEvent"),
];

/// The element type a header or heading names, if any. Words must start at
/// a word boundary ("app" in "applications" counts, "app" in "whatsapp"
/// does not).
pub fn type_named(text: &str) -> Option<TypeRef> {
    let lower = format!(" {} ", text.to_lowercase().replace(['_', '-', '/'], " "));
    TYPE_WORDS
        .iter()
        .find(|(w, _)| lower.contains(&format!(" {w}")))
        .map(|(_, ty)| t(ty))
}

/// Last words of a name that tell its type: "Claims System", "Billing
/// Service", "Finance Team".
const NAME_ENDINGS: &[(&str, &str)] = &[
    ("business service", "BusinessService"),
    ("business process", "BusinessProcess"),
    ("data warehouse", "SystemSoftware"),
    ("data lake", "SystemSoftware"),
    ("service", "ApplicationService"),
    ("services", "ApplicationService"),
    ("system", "ApplicationComponent"),
    ("systems", "ApplicationComponent"),
    ("application", "ApplicationComponent"),
    ("app", "ApplicationComponent"),
    ("portal", "ApplicationComponent"),
    ("platform", "ApplicationComponent"),
    ("engine", "ApplicationComponent"),
    ("gateway", "ApplicationComponent"),
    ("hub", "ApplicationComponent"),
    ("suite", "ApplicationComponent"),
    ("tool", "ApplicationComponent"),
    ("website", "ApplicationComponent"),
    ("crm", "ApplicationComponent"),
    ("erp", "ApplicationComponent"),
    ("api", "ApplicationInterface"),
    ("interface", "ApplicationInterface"),
    ("database", "SystemSoftware"),
    ("db", "SystemSoftware"),
    ("dbms", "SystemSoftware"),
    ("message broker", "SystemSoftware"),
    ("queue", "SystemSoftware"),
    ("middleware", "SystemSoftware"),
    ("server", "Node"),
    ("servers", "Node"),
    ("cluster", "Node"),
    ("mainframe", "Node"),
    ("data centre", "Facility"),
    ("data center", "Facility"),
    ("network", "CommunicationNetwork"),
    ("process", "BusinessProcess"),
    ("team", "BusinessActor"),
    ("department", "BusinessActor"),
    ("unit", "BusinessActor"),
    ("office", "BusinessActor"),
    ("centre", "BusinessActor"),
    ("center", "BusinessActor"),
    ("division", "BusinessActor"),
    ("manager", "BusinessRole"),
    ("officer", "BusinessRole"),
    ("owner", "BusinessRole"),
    ("analyst", "BusinessRole"),
    ("clerk", "BusinessRole"),
    ("administrator", "BusinessRole"),
    ("handler", "BusinessRole"),
    ("capability", "Capability"),
    ("management", "Capability"),
    ("requirement", "Requirement"),
    ("principle", "Principle"),
    ("goal", "Goal"),
    ("programme", "WorkPackage"),
    ("program", "WorkPackage"),
    ("project", "WorkPackage"),
    ("record", "BusinessObject"),
    ("form", "BusinessObject"),
    ("invoice", "BusinessObject"),
    ("order", "BusinessObject"),
];

/// Acronyms that name applications on their own.
const APP_ACRONYMS: &[&str] = &[
    "CRM", "ERP", "HRIS", "CMS", "DMS", "ECM", "ESB", "IAM", "SSO", "MDM", "PLM", "SCM", "WMS",
    "TMS", "POS", "LMS", "ITSM", "EDW", "DWH",
];

/// The type a name's ending implies, if any.
pub fn type_of_name(name: &str) -> Option<TypeRef> {
    if APP_ACRONYMS.contains(&name.trim()) {
        return Some(t("ApplicationComponent"));
    }
    let lower = name.to_lowercase();
    NAME_ENDINGS
        .iter()
        .find(|(w, _)| lower == *w || lower.ends_with(&format!(" {w}")))
        .filter(|(w, _)| lower != *w)
        .map(|(_, ty)| t(ty))
}

/// How a relationship should go, best first: (relationship type, whether
/// the first-named thing is the source).
type Prefs = &'static [(&'static str, bool)];

/// The first preference ArchiMate allows between the two ends, as
/// (type, source is `a`).
pub fn choose(
    registry: &Registry,
    prefs: Prefs,
    a: &TypeRef,
    b: &TypeRef,
) -> Option<(TypeRef, bool)> {
    prefs.iter().find_map(|(rel, a_first)| {
        let ty = t(rel);
        let (s, tg) = if *a_first { (a, b) } else { (b, a) };
        registry
            .allowed_relations(s, tg)
            .contains(&ty)
            .then_some((ty, *a_first))
    })
}

// ---------------------------------------------------------------------------
// Tables

/// What a table column holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "role")]
pub enum Column {
    /// The names of the elements the rows describe.
    Subject {
        ty: String,
    },
    /// Text for each element's documentation.
    Documentation,
    /// Names of related elements of this type, and how they relate.
    Related {
        ty: String,
        link: Link,
    },
    /// A property, keyed by the header.
    Property,
    Ignore,
}

/// How a column's elements relate to the row's element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    /// The row's element uses them (they serve it).
    Uses,
    /// The row's element serves or supports them.
    Serves,
    /// They host the row's element.
    HostedOn,
    /// They own or are responsible for the row's element.
    OwnedBy,
    /// The row's element realizes them.
    Realizes,
    /// Data flows from the row's element to them.
    FlowsTo,
    /// The row's element is made up of them.
    Contains,
    /// The row's element reads or writes them.
    Accesses,
    /// They contain the row's element (a location, say).
    Within,
    /// Some other connection.
    Associated,
}

impl Link {
    fn prefs(self) -> Prefs {
        match self {
            Link::Uses => &[
                ("ServingRelationship", false),
                ("FlowRelationship", false),
                ("AssociationRelationship", true),
            ],
            Link::Serves => &[
                ("ServingRelationship", true),
                ("RealizationRelationship", true),
                ("AssociationRelationship", true),
            ],
            Link::HostedOn => &[
                ("ServingRelationship", false),
                ("AssignmentRelationship", false),
                ("RealizationRelationship", false),
                ("AssociationRelationship", true),
            ],
            Link::OwnedBy => &[
                ("AssignmentRelationship", false),
                ("AssociationRelationship", false),
            ],
            Link::Realizes => &[
                ("RealizationRelationship", true),
                ("ServingRelationship", true),
                ("InfluenceRelationship", true),
                ("AssociationRelationship", true),
            ],
            Link::FlowsTo => &[
                ("FlowRelationship", true),
                ("ServingRelationship", true),
                ("AssociationRelationship", true),
            ],
            Link::Contains => &[
                ("CompositionRelationship", true),
                ("AggregationRelationship", true),
                ("AssociationRelationship", true),
            ],
            Link::Accesses => &[
                ("AccessRelationship", true),
                ("AssociationRelationship", true),
            ],
            Link::Within => &[
                ("AggregationRelationship", false),
                ("AssociationRelationship", true),
            ],
            Link::Associated => &[("AssociationRelationship", true)],
        }
    }
}

/// Header words for columns of related elements: (words, type, link).
const RELATED: &[(&[&str], &str, Link)] = &[
    (
        &[
            "business owner",
            "owned by",
            "owner",
            "owning",
            "responsible",
            "accountable",
            "managed by",
            "department",
            "team",
            "organisation",
            "organization",
            "business unit",
        ],
        "BusinessActor",
        Link::OwnedBy,
    ),
    (&["role"], "BusinessRole", Link::OwnedBy),
    (
        &[
            "hosted on",
            "hosting",
            "runs on",
            "host",
            "server",
            "infrastructure",
            "platform",
            "node",
            "deployed",
        ],
        "Node",
        Link::HostedOn,
    ),
    (
        &["database", "data store", "datastore", "db"],
        "SystemSoftware",
        Link::HostedOn,
    ),
    (
        &[
            "depends on",
            "dependenc",
            "uses",
            "consumes",
            "calls",
            "upstream",
            "source system",
        ],
        "ApplicationComponent",
        Link::Uses,
    ),
    (
        &[
            "integrates",
            "integration",
            "interfaces with",
            "connected",
            "feeds",
            "downstream",
            "target system",
            "sends to",
        ],
        "ApplicationComponent",
        Link::FlowsTo,
    ),
    (&["capabilit"], "Capability", Link::Realizes),
    (&["process"], "BusinessProcess", Link::Serves),
    (
        &["used by", "users", "user group", "consumers"],
        "BusinessActor",
        Link::Serves,
    ),
    (
        &["service", "provides", "exposes"],
        "ApplicationService",
        Link::Realizes,
    ),
    (
        &["interface", "api", "endpoint"],
        "ApplicationInterface",
        Link::Contains,
    ),
    (
        &["data object", "data", "stores", "information", "entities"],
        "DataObject",
        Link::Accesses,
    ),
    (
        &["location", "site", "region", "country"],
        "Location",
        Link::Within,
    ),
    (&["vendor", "supplier"], "BusinessActor", Link::Associated),
    (
        &["project", "work package", "delivered by", "programme"],
        "WorkPackage",
        Link::Associated,
    ),
    (&["goal", "objective"], "Goal", Link::Realizes),
    (&["requirement"], "Requirement", Link::Realizes),
];

const DOC_WORDS: &[&str] = &[
    "description",
    "purpose",
    "summary",
    "notes",
    "comment",
    "details",
    "function",
    "what it does",
];
const IGNORE_WORDS: &[&str] = &["#", "no", "no.", "ref", "id", "#id"];

fn header_has(header: &str, word: &str) -> bool {
    let h = format!(
        " {} ",
        header
            .to_lowercase()
            .replace(['_', '-', '/', '(', ')'], " ")
    );
    h.contains(&format!(" {word}"))
}

/// How a table maps to the model: which column names the elements, and
/// what every other column holds. Detected from the headers, and
/// replaceable by the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableMapping {
    /// The table's place among the document's tables, from 1.
    pub table: usize,
    pub columns: Vec<(String, Column)>,
}

impl TableMapping {
    fn subject(&self) -> Option<(usize, TypeRef)> {
        self.columns
            .iter()
            .enumerate()
            .find_map(|(i, (_, c))| match c {
                Column::Subject { ty } => Some((i, t(ty))),
                _ => None,
            })
    }
}

/// Read a table's headers (and the heading above it) to map its columns.
/// None when no column can be told to name elements.
pub fn map_table(index: usize, block: &Block, registry: &Registry) -> Option<TableMapping> {
    let BlockKind::Table(rows) = &block.kind else {
        return None;
    };
    let header = rows.first()?;
    let heading = block.loc.section.last().cloned().unwrap_or_default();
    let instantiable = |ty: &TypeRef| {
        registry
            .instantiable(ty, motif_meta::ConceptKind::Element)
            .is_ok()
    };

    // The subject: the first column whose header names a type that isn't a
    // relation column's word, else a "Name" column typed by the heading.
    let mut subject: Option<(usize, TypeRef)> = None;
    for (i, h) in header.iter().enumerate() {
        let lower = h.to_lowercase();
        let relational = RELATED.iter().any(|(words, _, link)| {
            *link != Link::Realizes
                && *link != Link::Serves
                && words
                    .iter()
                    .any(|w| header_has(&lower, w) && w.contains(' '))
        });
        if relational {
            continue;
        }
        if let Some(ty) = type_named(h).filter(instantiable) {
            subject = Some((i, ty));
            break;
        }
        if ["name", "title", "element"].contains(&lower.trim()) {
            if let Some(ty) = type_named(&heading).filter(instantiable) {
                subject = Some((i, ty));
                break;
            }
        }
    }
    let (subject_col, subject_ty) = subject?;

    let columns = header
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let lower = h.to_lowercase();
            let col = if i == subject_col {
                Column::Subject {
                    ty: subject_ty.local_name().to_string(),
                }
            } else if lower.trim().is_empty() || IGNORE_WORDS.contains(&lower.trim()) {
                Column::Ignore
            } else if DOC_WORDS.iter().any(|w| header_has(&lower, w)) {
                Column::Documentation
            } else if yes_no_column(rows, i) {
                Column::Property
            } else if let Some((_, ty, link)) = RELATED
                .iter()
                .find(|(words, _, _)| words.iter().any(|w| header_has(&lower, w)))
            {
                // A column of applications under "Depends on" keeps the
                // subject's own type when the subject is an application.
                let ty = if matches!(link, Link::Uses | Link::FlowsTo)
                    && subject_ty.local_name().starts_with("Application")
                {
                    subject_ty.local_name().to_string()
                } else {
                    ty.to_string()
                };
                Column::Related { ty, link: *link }
            } else {
                Column::Property
            };
            (h.clone(), col)
        })
        .collect();
    Some(TableMapping {
        table: index,
        columns,
    })
}

fn yes_no_column(rows: &[Vec<String>], col: usize) -> bool {
    let values: Vec<String> = rows
        .iter()
        .skip(1)
        .filter_map(|r| r.get(col))
        .map(|v| v.trim().to_lowercase())
        .filter(|v| !v.is_empty())
        .collect();
    !values.is_empty()
        && values.iter().all(|v| {
            [
                "yes", "no", "y", "n", "true", "false", "x", "\u{2713}", "\u{2714}", "-",
            ]
            .contains(&v.as_str())
                || v.chars()
                    .all(|c| c.is_ascii_digit() || c == '.' || c == '%' || c == '/')
        })
}

/// Cell values that say nothing.
fn empty_value(v: &str) -> bool {
    let l = v.trim().to_lowercase();
    l.is_empty()
        || [
            "-", "\u{2013}", "\u{2014}", "n/a", "na", "none", "tbd", "tbc", "?", "unknown",
        ]
        .contains(&l.as_str())
}

/// Split a cell holding several names.
pub fn split_names(cell: &str) -> Vec<String> {
    cell.split([',', ';', '\n', '\u{2022}'])
        .map(|s| s.trim().trim_end_matches('.').trim().to_string())
        .filter(|s| !empty_value(s))
        .collect()
}

/// Pull candidates from a mapped table.
pub fn from_table(
    mapping: &TableMapping,
    block: &Block,
    registry: &Registry,
    out: &mut Candidates,
) {
    let BlockKind::Table(rows) = &block.kind else {
        return;
    };
    let Some((subject_col, subject_ty)) = mapping.subject() else {
        return;
    };
    for (n, row) in rows.iter().enumerate().skip(1) {
        let Some(name) = row
            .get(subject_col)
            .map(|s| s.trim())
            .filter(|s| !empty_value(s))
        else {
            continue;
        };
        let mut loc = block.loc.clone();
        loc.row = Some(n);
        // A Markdown row's own line: after the header and its rule.
        loc.line = loc.line.map(|l| l + 1 + n as u32);
        let cite = Cite {
            loc,
            quote: row.join(" | "),
        };
        let subject = out.element(subject_ty.clone(), name, Origin::Table, 0.9, cite.clone());
        // Its own row is its source, ahead of rows that only mention it.
        let cites = &mut out.elements[subject].cites;
        if let Some(i) = cites.iter().position(|c| c.quote == cite.quote) {
            let own = cites.remove(i);
            cites.insert(0, own);
        }
        for (i, (header, col)) in mapping.columns.iter().enumerate() {
            let Some(value) = row.get(i).map(|v| v.trim()).filter(|v| !empty_value(v)) else {
                continue;
            };
            match col {
                Column::Subject { .. } | Column::Ignore => {}
                Column::Documentation => {
                    let e = &mut out.elements[subject];
                    if e.documentation.is_empty() {
                        e.documentation = value.to_string();
                    }
                }
                Column::Property => {
                    let e = &mut out.elements[subject];
                    if !e.properties.iter().any(|(k, _)| k == header) {
                        e.properties.push((header.clone(), value.to_string()));
                    }
                }
                Column::Related { ty, link } => {
                    let ty = t(ty);
                    if registry
                        .instantiable(&ty, motif_meta::ConceptKind::Element)
                        .is_err()
                    {
                        continue;
                    }
                    for other in split_names(value) {
                        let o = out.element(ty.clone(), &other, Origin::Table, 0.85, cite.clone());
                        let (a, b) = (subject_ty.clone(), out.elements[o].ty.clone());
                        if let Some((rel, a_first)) = choose(registry, link.prefs(), &a, &b) {
                            let weak = rel.local_name() == "AssociationRelationship"
                                && *link != Link::Associated;
                            let (s, tg) = if a_first { (subject, o) } else { (o, subject) };
                            out.relate(
                                rel,
                                s,
                                tg,
                                Origin::Table,
                                if weak { 0.6 } else { 0.85 },
                                cite.clone(),
                            );
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Lists under typed headings

/// List items under a heading that names a type ("Applications",
/// "Business Capabilities") become elements: the item's text up to a colon
/// or dash is the name, the rest its documentation.
pub fn from_list(block: &Block, registry: &Registry, out: &mut Candidates) {
    if block.kind != BlockKind::Item {
        return;
    }
    let Some(heading) = block.loc.section.last() else {
        return;
    };
    let Some(ty) = type_named(heading).filter(|ty| {
        registry
            .instantiable(ty, motif_meta::ConceptKind::Element)
            .is_ok()
    }) else {
        return;
    };
    let text = block.text.trim();
    let (name, doc) = [": ", " \u{2013} ", " \u{2014} ", " - "]
        .iter()
        .find_map(|sep| text.split_once(sep))
        .map(|(n, d)| (n.trim(), d.trim()))
        .unwrap_or((text, ""));
    let name = name.trim_end_matches('.');
    if name.is_empty() || name.split_whitespace().count() > 6 {
        return;
    }
    let cite = Cite {
        loc: block.loc.clone(),
        quote: text.to_string(),
    };
    let i = out.element(ty, name, Origin::List, 0.75, cite);
    if out.elements[i].documentation.is_empty() && !doc.is_empty() {
        out.elements[i].documentation = doc.to_string();
    }
}

// ---------------------------------------------------------------------------
// Sentences

/// Verb phrases and what they mean: (phrase, preferences with the left
/// side first, whether the right side runs "X to Y").
const VERBS: &[(&str, Prefs, bool)] = &[
    (
        "is hosted on",
        &[
            ("ServingRelationship", false),
            ("AssignmentRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "is hosted in",
        &[
            ("ServingRelationship", false),
            ("AssignmentRelationship", false),
            ("AggregationRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "is deployed on",
        &[
            ("ServingRelationship", false),
            ("AssignmentRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "is deployed to",
        &[
            ("ServingRelationship", false),
            ("AssignmentRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "is installed on",
        &[
            ("ServingRelationship", false),
            ("AssignmentRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "runs on",
        &[
            ("ServingRelationship", false),
            ("AssignmentRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "is owned by",
        &[
            ("AssignmentRelationship", false),
            ("AssociationRelationship", false),
        ],
        false,
    ),
    (
        "is managed by",
        &[
            ("AssignmentRelationship", false),
            ("AssociationRelationship", false),
        ],
        false,
    ),
    (
        "is operated by",
        &[
            ("AssignmentRelationship", false),
            ("AssociationRelationship", false),
        ],
        false,
    ),
    (
        "is maintained by",
        &[
            ("AssignmentRelationship", false),
            ("AssociationRelationship", false),
        ],
        false,
    ),
    (
        "is used by",
        &[
            ("ServingRelationship", true),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "is served by",
        &[
            ("ServingRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "is supported by",
        &[
            ("ServingRelationship", false),
            ("RealizationRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "is enabled by",
        &[
            ("ServingRelationship", false),
            ("RealizationRelationship", false),
        ],
        false,
    ),
    (
        "is part of",
        &[
            ("CompositionRelationship", false),
            ("AggregationRelationship", false),
        ],
        false,
    ),
    (
        "is triggered by",
        &[("TriggeringRelationship", false)],
        false,
    ),
    (
        "is assigned to",
        &[
            ("AssignmentRelationship", true),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "is realised by",
        &[("RealizationRelationship", false)],
        false,
    ),
    (
        "is realized by",
        &[("RealizationRelationship", false)],
        false,
    ),
    (
        "is implemented by",
        &[("RealizationRelationship", false)],
        false,
    ),
    (
        "is responsible for",
        &[
            ("AssignmentRelationship", true),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "belongs to",
        &[
            ("CompositionRelationship", false),
            ("AggregationRelationship", false),
        ],
        false,
    ),
    (
        "relies on",
        &[
            ("ServingRelationship", false),
            ("FlowRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "depends on",
        &[
            ("ServingRelationship", false),
            ("FlowRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "reads from",
        &[
            ("AccessRelationship", true),
            ("ServingRelationship", false),
            ("FlowRelationship", false),
        ],
        false,
    ),
    (
        "writes to",
        &[("AccessRelationship", true), ("FlowRelationship", true)],
        false,
    ),
    (
        "sends",
        &[("FlowRelationship", true), ("ServingRelationship", true)],
        true,
    ),
    ("passes", &[("FlowRelationship", true)], true),
    ("pushes", &[("FlowRelationship", true)], true),
    ("publishes", &[("FlowRelationship", true)], true),
    (
        "feeds",
        &[("FlowRelationship", true), ("ServingRelationship", true)],
        false,
    ),
    ("receives", &[("FlowRelationship", false)], true),
    (
        "consists of",
        &[
            ("CompositionRelationship", true),
            ("AggregationRelationship", true),
        ],
        false,
    ),
    (
        "is made up of",
        &[
            ("CompositionRelationship", true),
            ("AggregationRelationship", true),
        ],
        false,
    ),
    (
        "comprises",
        &[
            ("CompositionRelationship", true),
            ("AggregationRelationship", true),
        ],
        false,
    ),
    (
        "contains",
        &[
            ("CompositionRelationship", true),
            ("AggregationRelationship", true),
        ],
        false,
    ),
    (
        "includes",
        &[
            ("AggregationRelationship", true),
            ("CompositionRelationship", true),
        ],
        false,
    ),
    ("triggers", &[("TriggeringRelationship", true)], false),
    ("realises", &[("RealizationRelationship", true)], false),
    ("realizes", &[("RealizationRelationship", true)], false),
    ("implements", &[("RealizationRelationship", true)], false),
    (
        "delivers",
        &[
            ("RealizationRelationship", true),
            ("ServingRelationship", true),
        ],
        false,
    ),
    (
        "provides",
        &[
            ("RealizationRelationship", true),
            ("ServingRelationship", true),
        ],
        false,
    ),
    (
        "supports",
        &[
            ("ServingRelationship", true),
            ("RealizationRelationship", true),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    ("serves", &[("ServingRelationship", true)], false),
    (
        "enables",
        &[
            ("ServingRelationship", true),
            ("RealizationRelationship", true),
        ],
        false,
    ),
    (
        "hosts",
        &[
            ("ServingRelationship", true),
            ("AssignmentRelationship", true),
        ],
        false,
    ),
    (
        "owns",
        &[
            ("AssignmentRelationship", true),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "manages",
        &[
            ("AssignmentRelationship", true),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "operates",
        &[
            ("AssignmentRelationship", true),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "maintains",
        &[
            ("AssignmentRelationship", true),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    ("performs", &[("AssignmentRelationship", true)], false),
    ("accesses", &[("AccessRelationship", true)], false),
    (
        "stores",
        &[
            ("AccessRelationship", true),
            ("AggregationRelationship", true),
        ],
        false,
    ),
    ("updates", &[("AccessRelationship", true)], false),
    (
        "uses",
        &[
            ("ServingRelationship", false),
            ("AccessRelationship", true),
            ("FlowRelationship", false),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    (
        "calls",
        &[("ServingRelationship", false), ("FlowRelationship", false)],
        false,
    ),
    (
        "consumes",
        &[
            ("ServingRelationship", false),
            ("FlowRelationship", false),
            ("AccessRelationship", true),
        ],
        false,
    ),
    (
        "integrates with",
        &[
            ("FlowRelationship", true),
            ("AssociationRelationship", true),
        ],
        false,
    ),
    ("influences", &[("InfluenceRelationship", true)], false),
];

/// Split prose into sentences.
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        cur.push(*c);
        let end = matches!(c, '.' | '!' | '?')
            && chars.get(i + 1).map_or(true, |n| n.is_whitespace())
            && chars
                .get(i + 2)
                .map_or(true, |n| n.is_uppercase() || !n.is_alphabetic());
        // "e.g." and "i.e." do not end a sentence.
        let abbrev = cur.ends_with("e.g.") || cur.ends_with("i.e.") || cur.ends_with("etc.");
        if end && !abbrev {
            out.push(cur.trim().to_string());
            cur.clear();
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// Known names to look for in sentences, longest first, with their types.
#[derive(Default)]
pub struct Dictionary {
    /// (lower-case name, display name, type, candidate index or none for
    /// an existing element)
    terms: Vec<(String, String, TypeRef)>,
}

impl Dictionary {
    pub fn add(&mut self, name: &str, ty: &TypeRef) {
        let lower = name.trim().to_lowercase();
        if lower.len() < 2 || self.terms.iter().any(|(l, _, _)| *l == lower) {
            return;
        }
        self.terms
            .push((lower, name.trim().to_string(), ty.clone()));
        self.terms
            .sort_by_key(|(l, _, _)| std::cmp::Reverse(l.len()));
    }

    /// Known names in `phrase`, as (start byte, name, type).
    fn find(&self, phrase: &str) -> Vec<(usize, String, TypeRef)> {
        let lower = phrase.to_lowercase();
        let mut taken: Vec<(usize, usize)> = vec![];
        let mut out = vec![];
        for (l, name, ty) in &self.terms {
            let mut from = 0;
            while let Some(pos) = lower[from..].find(l.as_str()) {
                let s = from + pos;
                let e = s + l.len();
                from = e;
                let before = lower[..s].chars().next_back();
                let after = lower[e..].chars().next();
                let bounded = before.map_or(true, |c| !c.is_alphanumeric())
                    && after.map_or(true, |c| !c.is_alphanumeric() || c == 's');
                if bounded && !taken.iter().any(|(a, b)| s < *b && e > *a) {
                    taken.push((s, e));
                    out.push((s, name.clone(), ty.clone()));
                }
            }
        }
        out.sort_by_key(|(s, _, _)| *s);
        out
    }
}

/// Runs of capitalised words (and acronyms) in `phrase`, as (start byte,
/// text). Small words may join two capitalised ones ("Bank of England");
/// a leading "The" is dropped, and so is a lone capitalised first word.
fn capitalised(phrase: &str) -> Vec<(usize, String)> {
    const JOINS: [&str; 4] = ["of", "and", "for", "&"];
    const LEADS: [&str; 9] = [
        "The", "A", "An", "Our", "This", "Each", "Every", "Its", "Their",
    ];
    let mut out = vec![];
    let mut run: Vec<(usize, &str)> = vec![];
    let flush = |run: &mut Vec<(usize, &str)>, out: &mut Vec<(usize, String)>| {
        while run.last().is_some_and(|(_, w)| JOINS.contains(w)) {
            run.pop();
        }
        while run.first().is_some_and(|(_, w)| LEADS.contains(w)) {
            run.remove(0);
        }
        let lone_first = run.len() == 1
            && run[0].0 == 0
            && !run[0]
                .1
                .chars()
                .all(|c| c.is_uppercase() || !c.is_alphabetic());
        if !run.is_empty() && !lone_first {
            let text = run.iter().map(|(_, w)| *w).collect::<Vec<_>>().join(" ");
            out.push((run[0].0, text));
        }
        run.clear();
    };
    let mut pos = 0;
    for raw in phrase.split(' ') {
        let p = pos;
        pos += raw.len() + 1;
        let w = raw.trim_matches(|c: char| !c.is_alphanumeric());
        let cap = w.chars().next().is_some_and(char::is_uppercase);
        let stop = raw.ends_with([',', ';', ':', ')']) || raw.starts_with('(');
        if raw.starts_with('(') {
            flush(&mut run, &mut out);
        }
        if cap {
            run.push((p + raw.find(w).unwrap_or(0), w));
        } else if !run.is_empty() && JOINS.contains(&w) {
            run.push((p, w));
        } else {
            flush(&mut run, &mut out);
        }
        if stop {
            flush(&mut run, &mut out);
        }
    }
    flush(&mut run, &mut out);
    out
}

/// The thing named in `phrase` nearest its end (`last`) or start: a known
/// name first, else a capitalised name whose ending tells its type.
fn mention(phrase: &str, dict: &Dictionary, last: bool) -> Option<(String, TypeRef, bool)> {
    let known = dict.find(phrase);
    let known = if last { known.last() } else { known.first() };
    let guessed: Vec<(usize, String, TypeRef)> = capitalised(phrase)
        .into_iter()
        .filter_map(|(s, text)| type_of_name(&text).map(|ty| (s, text, ty)))
        .collect();
    let guessed = if last {
        guessed.last()
    } else {
        guessed.first()
    };
    match (known, guessed) {
        (Some(k), Some(g)) => {
            // Whichever is nearer the verb; a known name wins a tie.
            let k_better = if last { k.0 >= g.0 } else { k.0 <= g.0 };
            if k_better
                || g.1.to_lowercase().contains(&k.1.to_lowercase()) && g.1.len() == k.1.len()
            {
                Some((k.1.clone(), k.2.clone(), true))
            } else {
                Some((g.1.clone(), g.2.clone(), false))
            }
        }
        (Some(k), None) => Some((k.1.clone(), k.2.clone(), true)),
        (None, Some(g)) => Some((g.1.clone(), g.2.clone(), false)),
        (None, None) => None,
    }
}

/// Where a clause ends after the verb.
fn clause_end(s: &str) -> usize {
    let mut end = s.len();
    for stop in [
        ", ",
        "; ",
        " which ",
        " that ",
        " while ",
        " but ",
        " because ",
        " so that ",
        " and then ",
        ". ",
    ] {
        if let Some(i) = s.find(stop) {
            end = end.min(i);
        }
    }
    end
}

/// Relationships stated in a sentence.
pub fn from_sentence(
    sentence: &str,
    block: &Block,
    registry: &Registry,
    dict: &Dictionary,
    out: &mut Candidates,
) {
    let s = sentence.trim_end_matches(['.', '!', '?']);
    let lower = s.to_lowercase();
    // Every verb phrase in the sentence, earliest and longest first.
    let mut hits: Vec<(usize, &str, Prefs, bool)> = vec![];
    for (verb, prefs, to) in VERBS {
        let needle = format!(" {verb} ");
        let mut from = 0;
        while let Some(i) = lower[from..].find(&needle) {
            let at = from + i;
            if !hits
                .iter()
                .any(|(h, v, _, _)| at >= *h && at < h + v.len() + 2)
            {
                hits.push((at, verb, *prefs, *to));
            }
            from = at + needle.len();
        }
    }
    hits.sort_by_key(|(i, v, _, _)| (*i, std::cmp::Reverse(v.len())));
    hits.dedup_by_key(|(i, _, _, _)| *i);
    let cite = Cite {
        loc: block.loc.clone(),
        quote: sentence.trim().to_string(),
    };
    for (at, verb, prefs, to) in hits {
        // The left side runs back to the start of the clause.
        let left_all = &s[..at];
        let left_start = [", ", "; ", " which ", " that ", " and "]
            .iter()
            .filter_map(|p| left_all.rfind(p).map(|i| i + p.len()))
            .max()
            .unwrap_or(0);
        let left = &left_all[left_start..];
        let rest = &s[at + verb.len() + 2..];
        let mut right = &rest[..clause_end(rest)];
        let negated = [" not", " no longer", " never"]
            .iter()
            .any(|n| left.to_lowercase().ends_with(n))
            || right.to_lowercase().starts_with("not ");
        if negated {
            continue;
        }
        if to {
            let link = if verb == "receives" { " from " } else { " to " };
            match right.rfind(link) {
                Some(i) => right = &right[i + link.len()..],
                None if verb == "receives" || verb == "sends" => continue,
                None => {}
            }
        }
        let (Some(a), Some(b)) = (mention(left, dict, true), mention(right, dict, false)) else {
            continue;
        };
        if a.0.eq_ignore_ascii_case(&b.0) {
            continue;
        }
        let Some((rel, a_first)) = choose(registry, prefs, &a.1, &b.1) else {
            continue;
        };
        let guesses = [a.2, b.2].iter().filter(|k| !**k).count();
        let mut confidence = [0.7, 0.6, 0.5][guesses];
        if rel.local_name() == "AssociationRelationship" {
            confidence -= 0.15;
        }
        let element_conf = |known: bool| if known { 0.7 } else { 0.55 };
        let ia = out.element(
            a.1.clone(),
            &a.0,
            Origin::Sentence,
            element_conf(a.2),
            cite.clone(),
        );
        let ib = out.element(
            b.1.clone(),
            &b.0,
            Origin::Sentence,
            element_conf(b.2),
            cite.clone(),
        );
        let (src, tgt) = if a_first { (ia, ib) } else { (ib, ia) };
        // The element types may have been settled differently by an
        // earlier, stronger source; check again.
        let (st, tt) = (&out.elements[src].ty, &out.elements[tgt].ty);
        if !registry.allowed_relations(st, tt).contains(&rel) {
            continue;
        }
        out.relate(rel, src, tgt, Origin::Sentence, confidence, cite.clone());
    }
}

/// Every rule-based candidate in a document. `known` are names already in
/// the model, so sentences can refer to them.
pub fn extract(
    source: &Source,
    registry: &Registry,
    known: &[(String, TypeRef)],
    mappings: &HashMap<usize, TableMapping>,
) -> (Candidates, Vec<TableMapping>) {
    let mut out = Candidates::default();
    let mut used = vec![];
    let mut tables = 0;
    for b in &source.blocks {
        match &b.kind {
            BlockKind::Table(_) => {
                tables += 1;
                let mapping = mappings
                    .get(&tables)
                    .cloned()
                    .or_else(|| map_table(tables, b, registry));
                if let Some(m) = mapping {
                    from_table(&m, b, registry, &mut out);
                    used.push(m);
                }
            }
            BlockKind::Item => from_list(b, registry, &mut out),
            _ => {}
        }
    }
    let mut dict = Dictionary::default();
    for (name, ty) in known {
        dict.add(name, ty);
    }
    for e in &out.elements {
        dict.add(&e.name, &e.ty);
        for a in &e.aliases {
            dict.add(a, &e.ty);
        }
    }
    for b in &source.blocks {
        if matches!(b.kind, BlockKind::Paragraph | BlockKind::Item) {
            for s in sentences(&b.text) {
                for (full, short) in acronyms(&s) {
                    if let Some(ty) = type_of_name(&short).or_else(|| type_of_name(&full)) {
                        dict.add(&full, &ty);
                        dict.add(&short, &ty);
                    }
                }
                from_sentence(&s, b, registry, &dict, &mut out);
            }
        }
    }
    (out, used)
}

/// "Customer Relationship Management (CRM)": (full name, acronym).
pub fn acronyms(text: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        let Some(close) = rest[open..].find(')') else {
            break;
        };
        let inner = &rest[open + 1..open + close];
        let before = &rest[..open];
        if (2..=6).contains(&inner.len())
            && inner.chars().all(|c| c.is_ascii_uppercase() || c == '&')
        {
            let letters: Vec<char> = inner.chars().filter(|c| c.is_ascii_uppercase()).collect();
            let words: Vec<&str> = before.split_whitespace().collect();
            let n = letters.len();
            if words.len() >= n {
                let tail = &words[words.len() - n..];
                let initials: Vec<char> = tail
                    .iter()
                    .filter_map(|w| w.chars().next())
                    .map(|c| c.to_ascii_uppercase())
                    .collect();
                if initials == letters {
                    out.push((tail.join(" "), inner.to_string()));
                }
            }
        }
        rest = &rest[open + close..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_and_names_tell_types() {
        assert_eq!(
            type_named("Applications").unwrap().local_name(),
            "ApplicationComponent"
        );
        assert_eq!(
            type_named("Business Services").unwrap().local_name(),
            "BusinessService"
        );
        assert_eq!(
            type_named("Capability Map").unwrap().local_name(),
            "Capability"
        );
        assert!(type_named("Notes").is_none());
        assert_eq!(
            type_of_name("Claims System").unwrap().local_name(),
            "ApplicationComponent"
        );
        assert_eq!(
            type_of_name("Finance Team").unwrap().local_name(),
            "BusinessActor"
        );
        assert_eq!(
            type_of_name("CRM").unwrap().local_name(),
            "ApplicationComponent"
        );
        assert!(type_of_name("System").is_none());
        assert!(type_of_name("Paris").is_none());
    }

    #[test]
    fn sentences_split_but_not_on_abbreviations() {
        let s = sentences(
            "The Portal uses the CRM, e.g. for leads. Then it stops. Version 1.2 is out.",
        );
        assert_eq!(s.len(), 3, "{s:?}");
    }

    #[test]
    fn acronyms_are_found() {
        assert_eq!(
            acronyms("We use Customer Relationship Management (CRM) daily"),
            vec![("Customer Relationship Management".into(), "CRM".into())]
        );
        assert!(acronyms("the system (see below)").is_empty());
    }

    #[test]
    fn capitalised_runs() {
        let c = capitalised("The Claims System sends data to the Bank of England Gateway");
        let names: Vec<&str> = c.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(names, vec!["Claims System", "Bank of England Gateway"]);
    }
}
