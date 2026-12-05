//! Prose with element chips. A section's prose is plain text, so it reads
//! well anywhere (Archi shows it as the view's documentation). Names of the
//! elements a section holds become chips bound to those elements when the
//! prose is shown: writing a name is how a sentence points at the model.

use motif_model::{Concept, ObjectId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    /// An element's name, as written, bound to that element.
    Chip {
        text: String,
        element: ObjectId,
    },
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Split prose into text and chips. Longer names win over names they
/// contain; a name only matches whole words, ignoring case.
pub fn pieces(text: &str, elements: &[&Concept]) -> Vec<Piece> {
    let mut names: Vec<(Vec<char>, &ObjectId)> = elements
        .iter()
        .filter(|c| c.name.trim().chars().count() >= 2)
        .map(|c| {
            (
                c.name.trim().to_lowercase().chars().collect::<Vec<_>>(),
                &c.id,
            )
        })
        .collect();
    names.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
    let chars: Vec<char> = text.chars().collect();
    let lower: Vec<char> = text
        .chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect();
    let mut out = vec![];
    let mut plain = String::new();
    let mut i = 0;
    while i < chars.len() {
        let starts_word = i == 0 || !is_word(chars[i - 1]);
        let found = starts_word
            .then(|| {
                names.iter().find(|(n, _)| {
                    let end = i + n.len();
                    end <= lower.len()
                        && lower[i..end] == n[..]
                        && (end == chars.len() || !is_word(chars[end]))
                })
            })
            .flatten();
        match found {
            Some((n, id)) => {
                if !plain.is_empty() {
                    out.push(Piece::Text(std::mem::take(&mut plain)));
                }
                out.push(Piece::Chip {
                    text: chars[i..i + n.len()].iter().collect(),
                    element: (*id).clone(),
                });
                i += n.len();
            }
            None => {
                plain.push(chars[i]);
                i += 1;
            }
        }
    }
    if !plain.is_empty() {
        out.push(Piece::Text(plain));
    }
    out
}

/// Product names, versions, protocols, ports and addresses: what the L2
/// guard rule keeps out of a logical design.
pub fn guard_hits(text: &str) -> Vec<String> {
    const PRODUCTS: &[&str] = &[
        "PostgreSQL",
        "Postgres",
        "Oracle",
        "MySQL",
        "SQL Server",
        "MongoDB",
        "Redis",
        "Kafka",
        "RabbitMQ",
        "gRPC",
        "REST",
        "GraphQL",
        "SOAP",
        "AWS",
        "Azure",
        "GCP",
        "Kubernetes",
        "OpenShift",
        "Docker",
        "Java",
        "Python",
        "Node.js",
        "Salesforce",
        "SAP",
        "ServiceNow",
        "Lambda",
        "S3",
    ];
    let mut out: Vec<String> = vec![];
    let mut push = |s: String| {
        if !out.iter().any(|x| x.eq_ignore_ascii_case(&s)) {
            out.push(s);
        }
    };
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || ",;:()[]\"'".contains(c))
        .filter(|w| !w.is_empty())
        .collect();
    for (i, w) in words.iter().enumerate() {
        let bare = w.trim_end_matches(['.', '!', '?']);
        if let Some(p) = PRODUCTS.iter().find(|p| p.eq_ignore_ascii_case(bare)) {
            // "REST" and "SOAP" only count in capitals.
            if !matches!(*p, "REST" | "SOAP" | "SAP") || bare == *p {
                push((*p).to_string());
            }
        }
        if bare.eq_ignore_ascii_case("port") {
            if let Some(n) = words.get(i + 1) {
                let n = n.trim_end_matches(['.', '!', '?']);
                if n.len() >= 2 && n.len() <= 5 && n.chars().all(|c| c.is_ascii_digit()) {
                    push(format!("port {n}"));
                }
            }
        }
        // Versions such as 16, v2.1 or 3.11.4 after a product, or any
        // dotted version.
        let v = bare.strip_prefix(['v', 'V']).unwrap_or(bare);
        let dotted = v.split('.').count() >= 2
            && v.split('.')
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
        if dotted {
            push(bare.to_string());
        }
        if v.chars().all(|c| c.is_ascii_digit()) && !v.is_empty() && i > 0 {
            let prev = words[i - 1].trim_end_matches(['.', '!', '?']);
            if PRODUCTS.iter().any(|p| p.eq_ignore_ascii_case(prev)) {
                push(format!("{prev} {bare}"));
            }
        }
        // IPv4 addresses.
        if bare.split('.').count() == 4
            && bare
                .split('.')
                .all(|p| !p.is_empty() && p.len() <= 3 && p.chars().all(|c| c.is_ascii_digit()))
        {
            push(bare.to_string());
        }
    }
    // "PostgreSQL 16" says all that "PostgreSQL" does.
    let all = out.clone();
    out.retain(|h| {
        !all.iter()
            .any(|o| o != h && o.starts_with(&format!("{h} ")))
    });
    out
}

/// The section in words, written from the model: what each element does
/// to the others, by the relationships between them, then the elements
/// nothing links. Every name is an element, so the words become chips. A
/// section with no prose of its own shows this, and the document prints
/// it, so the model always reaches the page. The words keep to the
/// design's Simplified Technical English rules: long lists split into
/// sentences under the word limit, and sentences into paragraphs under
/// the sentence limit.
pub fn from_model(
    model: &motif_model::Model,
    actor: &motif_model::security::Actor,
    elements: &[&Concept],
    rules: &crate::ste::Rules,
) -> String {
    use crate::design::{relation_verb, type_label};
    const MOST: usize = 14;
    if elements.is_empty() {
        return String::new();
    }
    let _ = actor;
    let ids: Vec<&ObjectId> = elements.iter().map(|c| &c.id).collect();
    let name = |id: &ObjectId| {
        elements
            .iter()
            .find(|c| &c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_default()
    };
    // (source, verb) → targets, in the order the elements are placed.
    let mut said: Vec<(ObjectId, &'static str, Vec<String>)> = vec![];
    let mut linked: Vec<&ObjectId> = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for c in elements {
        for r in model.relationships_of(&c.id) {
            let Some(e) = r.endpoints.as_ref() else {
                continue;
            };
            if !ids.contains(&&e.source) || !ids.contains(&&e.target) || !seen.insert(r.id.clone())
            {
                continue;
            }
            let verb = relation_verb(r.ty.local_name(), true);
            let target = name(&e.target);
            match said
                .iter_mut()
                .find(|(s, v, _)| *s == e.source && *v == verb)
            {
                Some((_, _, ts)) => ts.push(target),
                None => said.push((e.source.clone(), verb, vec![target])),
            }
            for end in [&e.source, &e.target] {
                if let Some(i) = ids.iter().position(|x| *x == end) {
                    linked.push(ids[i]);
                }
            }
        }
    }
    let limit = rules.max_words();
    let mut out: Vec<String> = vec![];
    for (s, v, ts) in said.iter().take(MOST) {
        let lead = format!("{} {v}", name(s));
        for part in fit(&lead, ts, limit) {
            out.push(format!("{lead} {}.", join(&part)));
        }
    }
    if said.len() > MOST {
        out.push(format!("The model has {} more links.", said.len() - MOST));
    }
    let alone: Vec<&&Concept> = elements
        .iter()
        .filter(|c| !linked.contains(&&c.id))
        .collect();
    if !alone.is_empty() {
        // Group the unlinked by what they are: "Applications: A, B."
        let mut kinds: Vec<(String, Vec<String>)> = vec![];
        for c in alone {
            let k = type_label(c.ty.local_name());
            match kinds.iter_mut().find(|(x, _)| *x == k) {
                Some((_, v)) => v.push(c.name.clone()),
                None => kinds.push((k, vec![c.name.clone()])),
            }
        }
        let mut first = out.is_empty();
        if rules.is_on() {
            // One sentence for each kind, so each stays short.
            for (k, v) in &kinds {
                let k = k.to_lowercase();
                let k = if v.len() == 1 { k } else { format!("{k}s") };
                let lead = format!(
                    "{} the {k}",
                    if first { "It holds" } else { "It also holds" }
                );
                for part in fit(&lead, v, limit) {
                    out.push(format!("{lead} {}.", join(&part)));
                }
                first = false;
            }
        } else {
            let parts: Vec<String> = kinds
                .iter()
                .map(|(k, v)| {
                    let k = k.to_lowercase();
                    let k = if v.len() == 1 { k } else { format!("{k}s") };
                    format!("the {k} {}", join(v))
                })
                .collect();
            let lead = if first { "It holds" } else { "It also holds" };
            out.push(format!("{lead} {}.", join(&parts)));
        }
    }
    match rules.max_sentences() {
        Some(n) => out
            .chunks(n)
            .map(|c| c.join(" "))
            .collect::<Vec<_>>()
            .join("\n\n"),
        None => out.join(" "),
    }
}

/// Split `items` into runs that each make a sentence of `lead` and the run
/// within `limit` words. An item longer than the limit stands alone.
fn fit(lead: &str, items: &[String], limit: Option<usize>) -> Vec<Vec<String>> {
    let Some(limit) = limit else {
        return vec![items.to_vec()];
    };
    let count = |s: &str| s.split_whitespace().count();
    let base = count(lead);
    let mut out: Vec<Vec<String>> = vec![];
    let mut run: Vec<String> = vec![];
    let mut words = base;
    for it in items {
        // Each item adds its words and a joining word ("and", or a comma
        // that the next "and" moves).
        let add = count(it) + usize::from(!run.is_empty());
        if !run.is_empty() && words + add > limit {
            out.push(std::mem::take(&mut run));
            words = base;
        }
        words += count(it) + usize::from(!run.is_empty());
        run.push(it.clone());
    }
    if !run.is_empty() {
        out.push(run);
    }
    out
}

fn join(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(name: &str) -> Concept {
        Concept::element(motif_archimate::t("BusinessActor"), name)
    }

    #[test]
    fn names_become_chips_on_whole_words_longest_first() {
        let a = el("Claim");
        let b = el("Claim intake");
        let p = pieces("The claim goes to Claim intake. Claimant stays.", &[&a, &b]);
        assert_eq!(
            p,
            vec![
                Piece::Text("The ".into()),
                Piece::Chip {
                    text: "claim".into(),
                    element: a.id.clone()
                },
                Piece::Text(" goes to ".into()),
                Piece::Chip {
                    text: "Claim intake".into(),
                    element: b.id.clone()
                },
                Piece::Text(". Claimant stays.".into()),
            ]
        );
    }

    #[test]
    fn guard_rule_finds_products_versions_and_ports() {
        let hits = guard_hits(
            "Claim intake stores it in PostgreSQL 16 and calls Fraud scoring over gRPC on port 8443.",
        );
        assert!(!hits.contains(&"PostgreSQL".to_string()));
        assert!(hits.contains(&"PostgreSQL 16".to_string()));
        assert!(hits.contains(&"gRPC".to_string()));
        assert!(hits.contains(&"port 8443".to_string()));
        assert!(guard_hits("The portal keeps each claim for seven years.").is_empty());
    }
}
