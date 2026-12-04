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
