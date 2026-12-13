//! The partner's language-model work, provider-neutral: reading what
//! someone wants to design (the front door), and drafting a section's
//! words from its elements. Each builds a [`ChatRequest`] and reads the
//! answer back, so the app can run it on any provider chosen in Settings
//! and tests can run it on a stand-in. Without a provider, [`guess_intent`]
//! reads the description with plain rules.

use crate::design::{self, Design, Section};
use crate::pack::{Catalogue, ScopePack};
use motif_ai::{ChatProvider, ChatRequest, Message, Part, StopReason, ToolSpec};
use motif_model::Model;
use serde_json::{json, Value as Json};

/// What someone wants to design, read from their own words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Intent {
    /// The scope card to start from.
    pub scope: String,
    /// Tailoring answers that hold, by trigger id.
    pub triggers: Vec<String>,
    /// A short name for the design.
    pub name: String,
    /// One or two sentences on why.
    pub why: String,
}

#[derive(Debug)]
pub enum PartnerError {
    Ai(motif_ai::AiError),
    /// The model answered in words instead (often a question).
    Answered(String),
    Refused,
    Nothing,
}

impl std::fmt::Display for PartnerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PartnerError::Ai(e) => write!(f, "{e}"),
            PartnerError::Answered(t) => write!(f, "{t}"),
            PartnerError::Refused => write!(f, "the model declined"),
            PartnerError::Nothing => write!(f, "the model gave no answer"),
        }
    }
}

impl From<motif_ai::AiError> for PartnerError {
    fn from(e: motif_ai::AiError) -> Self {
        PartnerError::Ai(e)
    }
}

// ---------------------------------------------------------------------------
// The front door

/// Words that point at a scope, strongest first.
const SCOPE_WORDS: &[(&str, &[&str])] = &[
    ("soap", &["strategy on a page", "vision", "strategy"]),
    ("tom", &["operating model", "target operating", "tom"]),
    ("bmc", &["business model", "canvas"]),
    ("swot", &["swot", "scenario"]),
    ("cap", &["capability", "capabilities", "wardley"]),
    ("tax", &["taxonomy", "ontology", "vocabulary"]),
    ("naf", &["naf", "nato"]),
    ("a3", &["a3", "root cause", "lean"]),
    ("exr", &["experiment", "trial", "prototype"]),
    ("lld", &["low-level", "low level", "lld", "product choice"]),
    ("sdp", &["operate", "support model", "service design"]),
    ("risk", &["risk", "pre-mortem"]),
    ("bar", &["business analysis", "problem statement"]),
    ("ear", &["enterprise architecture", "estate"]),
    (
        "hld",
        &[
            "system", "service", "app", "portal", "platform", "online", "design",
        ],
    ),
];

/// Words that tick a tailoring answer.
const TRIGGER_WORDS: &[(&str, &[&str])] = &[
    (
        "data",
        &[
            "personal",
            "payment",
            "financial",
            "claims",
            "customer data",
            "gdpr",
            "bank",
        ],
    ),
    (
        "cust",
        &["customer", "public", "citizen", "user", "online", "app"],
    ),
    (
        "brown",
        &[
            "replace", "existing", "migrate", "legacy", "today", "current",
        ],
    ),
    (
        "part",
        &["supplier", "partner", "vendor", "outsourc", "third party"],
    ),
    (
        "harm",
        &["safety", "harm", "medical", "patient", "weapon", "vehicle"],
    ),
    ("exp", &["experiment", "trial", "spike", "prototype"]),
];

/// Whether `w` appears in `t` as a word (or, for longer words, the start
/// of one: "outsourc" finds "outsourced").
fn has(t: &str, w: &str) -> bool {
    let edge = |c: Option<char>| !matches!(c, Some(c) if c.is_alphanumeric());
    t.match_indices(w).any(|(i, _)| {
        edge(t[..i].chars().next_back())
            && (w.chars().count() > 4 || edge(t[i + w.len()..].chars().next()))
    })
}

/// Read a description with plain rules: the first scope whose words appear,
/// else a High-Level Design, and the tailoring answers it mentions.
pub fn guess_intent(text: &str, catalogue: &Catalogue) -> Intent {
    let t = text.to_lowercase();
    let scope = SCOPE_WORDS
        .iter()
        .find(|(id, words)| {
            catalogue.scopes.iter().any(|s| s.id == *id) && words.iter().any(|w| has(&t, w))
        })
        .map(|(id, _)| id.to_string())
        .unwrap_or_else(|| "hld".into());
    let triggers = TRIGGER_WORDS
        .iter()
        .filter(|(_, words)| words.iter().any(|w| has(&t, w)))
        .map(|(id, _)| id.to_string())
        .collect();
    let name = short_name(text);
    let why = catalogue
        .scopes
        .iter()
        .find(|s| s.id == scope)
        .map(|s| format!("{}: {}", s.name, s.summary))
        .unwrap_or_default();
    Intent {
        scope,
        triggers,
        name,
        why,
    }
}

/// The first few words, as a name.
fn short_name(text: &str) -> String {
    let first = text.split(['.', '\n', ',']).next().unwrap_or("").trim();
    let words: Vec<&str> = first.split_whitespace().take(6).collect();
    let mut name = words.join(" ");
    if let Some(c) = name.get(..1) {
        name = c.to_uppercase() + &name[1..];
    }
    name
}

pub const INTENT_TOOL: &str = "choose_scope";

const INTENT_SYSTEM: &str = "You help an architect start a design in Motif. From their description, choose the one scope that fits best, tick the tailoring answers that clearly hold, and give the design a short name of at most six words. Call the choose_scope tool once. Do not invent facts the description does not give; leave a tailoring answer unticked when unsure.";

/// The request that reads a description into an [`Intent`].
pub fn intent_request(text: &str, catalogue: &Catalogue, packs: &[ScopePack]) -> ChatRequest {
    let scopes: Vec<String> = catalogue.scopes.iter().map(|s| s.id.clone()).collect();
    let mut triggers: Vec<String> = vec![];
    let mut list = String::new();
    for p in packs {
        for t in &p.triggers {
            if !triggers.contains(&t.id) {
                triggers.push(t.id.clone());
                list.push_str(&format!("- {}: {}\n", t.id, t.text));
            }
        }
    }
    let cards: String = catalogue
        .scopes
        .iter()
        .map(|s| format!("- {}: {}. {}\n", s.id, s.name, s.summary))
        .collect();
    let tool = ToolSpec {
        name: INTENT_TOOL.into(),
        description: "Choose the scope, the tailoring answers and a name for the design.".into(),
        input_schema: json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["scope", "triggers", "name", "why"],
            "properties": {
                "scope": {"type": "string", "enum": scopes},
                "triggers": {"type": "array", "items": {"type": "string", "enum": triggers}},
                "name": {"type": "string"},
                "why": {"type": "string", "description": "One sentence on why this scope fits."}
            }
        }),
        strict: true,
    };
    ChatRequest {
        system: INTENT_SYSTEM.into(),
        messages: vec![Message::user(format!(
            "Scopes:\n{cards}\nTailoring answers:\n{list}\nDescription:\n{text}"
        ))],
        tools: vec![tool],
        max_tokens: 1_000,
    }
}

fn tool_input<'a>(content: &'a [Part], name: &str) -> Option<&'a Json> {
    content.iter().find_map(|p| match p {
        Part::ToolCall { name: n, input, .. } if n == name => Some(input),
        _ => None,
    })
}

/// Ask a provider what the description is for, checking its answer
/// against the catalogue.
pub fn ask_intent(
    provider: &dyn ChatProvider,
    text: &str,
    catalogue: &Catalogue,
    packs: &[ScopePack],
) -> Result<Intent, PartnerError> {
    let resp = provider.send(&intent_request(text, catalogue, packs))?;
    if resp.stop == StopReason::Refusal {
        return Err(PartnerError::Refused);
    }
    let Some(input) = tool_input(&resp.content, INTENT_TOOL) else {
        let t = resp.text().trim().to_string();
        return Err(if t.is_empty() {
            PartnerError::Nothing
        } else {
            PartnerError::Answered(t)
        });
    };
    let fallback = guess_intent(text, catalogue);
    let scope = input["scope"]
        .as_str()
        .filter(|s| catalogue.scopes.iter().any(|c| c.id == *s))
        .map(str::to_string)
        .unwrap_or(fallback.scope);
    let known: Vec<&str> = packs
        .iter()
        .flat_map(|p| p.triggers.iter().map(|t| t.id.as_str()))
        .collect();
    let triggers = input["triggers"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|t| t.as_str())
                .filter(|t| known.contains(t))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or(fallback.triggers);
    let name = input["name"]
        .as_str()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .unwrap_or(fallback.name);
    let why = input["why"].as_str().unwrap_or("").trim().to_string();
    Ok(Intent {
        scope,
        triggers,
        name,
        why,
    })
}

// ---------------------------------------------------------------------------
// Drafting a section's words

const PROSE_SYSTEM: &str = "You co-write one section of an architecture design document with an architect, who reviews every word before it is kept. Write the section's text as plain prose, in British English, in short sentences a non-specialist can follow. Name the elements listed for the section exactly as written, so each name becomes a link to the model; do not invent new systems, products, people or numbers. If the section is product-free (a logical design), name no products, versions, ports or addresses. Answer with the text only: no heading, no lists, no Markdown, at most 120 words.";

/// The request that drafts section `id`'s words from its elements.
pub fn prose_request(
    model: &Model,
    design: &Design,
    sections: &[Section<'_>],
    id: &str,
) -> Option<ChatRequest> {
    let s = sections
        .iter()
        .find(|s| s.key == id || s.plan.def.id == id)?;
    let def = s.plan.def;
    let title = if model.meta().name.is_empty() {
        "this design".to_string()
    } else {
        model.meta().name.clone()
    };
    let elements: String = s
        .elements
        .iter()
        .map(|c| {
            let mut line = format!(
                "- {} ({}, {})",
                c.name,
                design::type_label(c.ty.local_name()),
                design::Status::of(c).as_str()
            );
            if !c.documentation.is_empty() {
                line.push_str(&format!(": {}", c.documentation));
            }
            line + "\n"
        })
        .collect();
    let before: String = sections
        .iter()
        .take_while(|x| x.key != s.key)
        .filter(|x| !x.prose().trim().is_empty())
        .map(|x| format!("{}: {}\n", x.plan.def.title, x.prose()))
        .collect();
    let mut prompt = format!(
        "Design: {title}\nBrief: {}\n\nSection: {}\nWhat it asks: {}\n",
        design.brief, def.title, def.ask.pro
    );
    if def.guard {
        prompt.push_str("This section must stay product-free.\n");
    }
    if !s.items.is_empty() {
        prompt.push_str("\nThe method says this section must state, item by item:\n");
        for item in &s.items {
            prompt.push_str(&format!(
                "- {} {}: {} {}\n",
                item.reference,
                item.title,
                item.purpose,
                item.ask.join(" ")
            ));
        }
        prompt.push_str("Write the section's lead-in: two or three sentences that say what came before and what this section adds. The items are written on their own.\n");
    }
    prompt.push_str(&format!("\nElements in this section:\n{elements}"));
    if !s.prose().trim().is_empty() {
        prompt.push_str(&format!(
            "\nWhat is written now (improve it, keep what is right):\n{}\n",
            s.prose()
        ));
    }
    if !before.is_empty() {
        prompt.push_str(&format!("\nEarlier sections, for context:\n{before}"));
    }
    Some(ChatRequest {
        system: {
            let ste = design.rules().instructions();
            if ste.is_empty() {
                PROSE_SYSTEM.to_string()
            } else {
                format!("{PROSE_SYSTEM} {ste}")
            }
        },
        messages: vec![Message::user(prompt)],
        tools: vec![],
        max_tokens: 800,
    })
}

/// Run a drafting request and return the text, tidied.
pub fn ask_prose(provider: &dyn ChatProvider, req: &ChatRequest) -> Result<String, PartnerError> {
    let resp = provider.send(req)?;
    if resp.stop == StopReason::Refusal {
        return Err(PartnerError::Refused);
    }
    let text = resp
        .text()
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    if text.is_empty() {
        Err(PartnerError::Nothing)
    } else {
        Ok(text)
    }
}
