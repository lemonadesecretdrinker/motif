//! Simplified Technical English (ASD-STE100) for assured writing.
//!
//! A design sets how strictly its words follow STE, from 0 to 100%. The
//! strength turns rules on and tightens limits: at 0% nothing applies; at
//! 100% sentences keep to the STE limit for descriptive writing (25
//! words), paragraphs to six sentences, and every rule below is on. The
//! rules follow the public summary of the specification. The word list is
//! Motif's own, a short set of common words and their plain forms; it is
//! not the STE dictionary, which a licensed copy of the specification
//! holds.

/// The strength a new design starts with.
pub const DEFAULT: u8 = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// A sentence over the word limit.
    Long,
    /// A paragraph over the sentence limit.
    Paragraph,
    /// A word with a simpler, approved form.
    Word,
    /// A passive verb ("is stored by").
    Passive,
    /// A progressive tense ("is running"): STE keeps to simple tenses.
    Progressive,
    /// A Latin abbreviation or "etc.".
    Abbreviation,
}

impl Rule {
    pub fn label(self) -> &'static str {
        match self {
            Rule::Long => "Sentence too long",
            Rule::Paragraph => "Paragraph too long",
            Rule::Word => "Simpler word",
            Rule::Passive => "Passive voice",
            Rule::Progressive => "Not a simple tense",
            Rule::Abbreviation => "Abbreviation",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub rule: Rule,
    /// What it is about, as written (a sentence opening, a word).
    pub text: String,
    /// The approved form, where one replaces it word for word.
    pub instead: Option<String>,
}

/// The rules at one strength.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    pub strength: u8,
}

/// Words and phrases with a simpler form, all in lower case. Motif's own
/// list, not the STE dictionary.
const WORDS: &[(&str, &str)] = &[
    ("in order to", "to"),
    ("prior to", "before"),
    ("in the event that", "if"),
    ("with regard to", "about"),
    ("a number of", "some"),
    ("at this point in time", "now"),
    ("utilise", "use"),
    ("utilize", "use"),
    ("utilises", "uses"),
    ("utilizes", "uses"),
    ("leverage", "use"),
    ("leverages", "uses"),
    ("commence", "start"),
    ("commences", "starts"),
    ("terminate", "stop"),
    ("terminates", "stops"),
    ("approximately", "about"),
    ("additional", "more"),
    ("assist", "help"),
    ("assists", "helps"),
    ("facilitate", "help"),
    ("facilitates", "helps"),
    ("ensure", "make sure"),
    ("ensures", "makes sure"),
    ("obtain", "get"),
    ("obtains", "gets"),
    ("purchase", "buy"),
    ("sufficient", "enough"),
    ("numerous", "many"),
    ("demonstrate", "show"),
    ("demonstrates", "shows"),
    ("indicate", "show"),
    ("indicates", "shows"),
    ("modify", "change"),
    ("modifies", "changes"),
    ("regarding", "about"),
    ("subsequently", "then"),
    ("endeavour", "try"),
    ("whilst", "while"),
    ("via", "through"),
    ("henceforth", "from now on"),
    ("thereby", "and so"),
    ("aforementioned", "this"),
    ("initiate", "start"),
    ("initiates", "starts"),
];

const ABBREVIATIONS: &[(&str, &str)] = &[
    ("e.g.", "for example"),
    ("i.e.", "that is"),
    ("etc.", "name each item"),
    ("viz.", "namely"),
];

const BE: &[&str] = &[
    "is", "are", "was", "were", "be", "been", "being", "am", "isn't", "aren't",
];

/// Past participles that do not end in -ed, common in design writing.
const IRREGULAR: &[&str] = &[
    "built", "done", "made", "kept", "held", "sent", "given", "taken", "shown", "known", "run",
    "written", "chosen", "set", "put", "brought", "bought", "found", "paid", "read", "sold",
    "told", "won", "drawn", "driven", "seen",
];

/// "-ed" words that read as adjectives after "is", not passives.
const STATIVE: &[&str] = &[
    "related",
    "based",
    "used",
    "needed",
    "called",
    "named",
    "limited",
    "required",
    "located",
    "connected",
    "concerned",
    "involved",
    "interested",
    "assigned",
    "owned",
    "allowed",
    "confirmed",
    "proposed",
];

impl Rules {
    pub fn new(strength: u8) -> Rules {
        Rules {
            strength: strength.min(100),
        }
    }

    /// The word limit for a sentence: 25 at 100%, looser below; none at 0.
    pub fn max_words(&self) -> Option<usize> {
        (self.strength > 0).then(|| 25 + (100 - self.strength as usize) * 25 / 100)
    }

    /// The sentence limit for a paragraph: 6 at 100%; none below 40%.
    pub fn max_sentences(&self) -> Option<usize> {
        (self.strength >= 40).then(|| 6 + (100 - self.strength as usize) / 10)
    }

    pub fn words(&self) -> bool {
        self.strength >= 30
    }
    pub fn abbreviations(&self) -> bool {
        self.strength >= 50
    }
    pub fn passive(&self) -> bool {
        self.strength >= 60
    }
    pub fn progressive(&self) -> bool {
        self.strength >= 70
    }

    pub fn is_on(&self) -> bool {
        self.strength > 0
    }

    /// The rules in words, for a language model that drafts.
    pub fn instructions(&self) -> String {
        if !self.is_on() {
            return String::new();
        }
        let mut out = format!(
            "Write in ASD-STE100 Simplified Technical English, at {}% strictness. ",
            self.strength
        );
        if let Some(n) = self.max_words() {
            out.push_str(&format!("Keep each sentence to {n} words or fewer. "));
        }
        if let Some(n) = self.max_sentences() {
            out.push_str(&format!("Keep each paragraph to {n} sentences or fewer. "));
        }
        out.push_str("Write one topic in each sentence. Use the article (the, a) before nouns. ");
        if self.words() {
            out.push_str(
                "Use simple, common words with one meaning each (use, not utilise; start, not commence; help, not facilitate). ",
            );
        }
        if self.abbreviations() {
            out.push_str("Do not use e.g., i.e. or etc. ");
        }
        if self.passive() {
            out.push_str("Use the active voice: say who does what. ");
        }
        if self.progressive() {
            out.push_str(
                "Use only simple tenses: present, past and future. Do not use -ing verb forms. ",
            );
        }
        out.trim_end().to_string()
    }

    /// Everything in `text` that breaks the rules at this strength.
    pub fn check(&self, text: &str) -> Vec<Finding> {
        let mut out = vec![];
        if !self.is_on() {
            return out;
        }
        for para in paragraphs(text) {
            let sentences = sentences(para);
            if let Some(max) = self.max_sentences() {
                if sentences.len() > max {
                    out.push(Finding {
                        rule: Rule::Paragraph,
                        text: format!(
                            "{} sentences, from \"{}\"",
                            sentences.len(),
                            opening(sentences[0])
                        ),
                        instead: None,
                    });
                }
            }
            for s in &sentences {
                let words: Vec<&str> = s.split_whitespace().collect();
                if let Some(max) = self.max_words() {
                    if words.len() > max {
                        out.push(Finding {
                            rule: Rule::Long,
                            text: format!("{} words: \"{}\"", words.len(), opening(s)),
                            instead: None,
                        });
                    }
                }
                let bare: Vec<String> = words.iter().map(|w| bare(w)).collect();
                for (i, w) in bare.iter().enumerate() {
                    if !BE.contains(&w.as_str()) {
                        continue;
                    }
                    // Skip one adverb: "is often used", "is not stored".
                    let mut j = i + 1;
                    if bare
                        .get(j)
                        .is_some_and(|n| n.ends_with("ly") || n == "not" || n == "also")
                    {
                        j += 1;
                    }
                    let Some(next) = bare.get(j) else { continue };
                    if self.passive()
                        && (next.ends_with("ed") && next.len() > 4
                            || IRREGULAR.contains(&next.as_str()))
                        && !STATIVE.contains(&next.as_str())
                    {
                        out.push(Finding {
                            rule: Rule::Passive,
                            text: format!("{} {}", words[i], words[j].trim_end_matches(['.', ','])),
                            instead: None,
                        });
                    }
                    if self.progressive() && next.ends_with("ing") && next.len() > 5 {
                        out.push(Finding {
                            rule: Rule::Progressive,
                            text: format!("{} {}", words[i], words[j].trim_end_matches(['.', ','])),
                            instead: None,
                        });
                    }
                }
            }
        }
        let lower = text.to_lowercase();
        if self.words() {
            for (from, to) in WORDS {
                if find_word(&lower, from).is_some() {
                    out.push(Finding {
                        rule: Rule::Word,
                        text: from.to_string(),
                        instead: Some(to.to_string()),
                    });
                }
            }
        }
        if self.abbreviations() {
            for (from, to) in ABBREVIATIONS {
                if lower.contains(from) {
                    out.push(Finding {
                        rule: Rule::Abbreviation,
                        text: from.to_string(),
                        instead: Some(to.to_string()),
                    });
                }
            }
        }
        out
    }

    /// `text` with every word that has a simpler form replaced, keeping a
    /// capital at the start of a sentence. Nothing else changes.
    pub fn simplify(&self, text: &str) -> String {
        if !self.words() {
            return text.to_string();
        }
        let mut out = text.to_string();
        let mut list: Vec<(&str, &str)> = WORDS.to_vec();
        if self.abbreviations() {
            list.extend(ABBREVIATIONS.iter().filter(|(f, _)| *f != "etc.").copied());
        }
        for (from, to) in list {
            // Offsets in the lower-cased copy match only while lower-casing
            // keeps every byte length.
            if out.to_lowercase().len() != out.len() {
                break;
            }
            while let Some(at) = find_word(&out.to_lowercase(), from) {
                let was = &out[at..at + from.len()];
                let to = if was.chars().next().is_some_and(char::is_uppercase) {
                    let mut c = to.chars();
                    c.next()
                        .map(|f| f.to_uppercase().chain(c).collect())
                        .unwrap_or_default()
                } else {
                    to.to_string()
                };
                out.replace_range(at..at + from.len(), &to);
            }
        }
        out
    }
}

/// Where `word` starts in `lower` as a whole word, if it does. `lower` is
/// a lower-cased copy, so it has the same byte offsets for ASCII words.
fn find_word(lower: &str, word: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = lower[from..].find(word) {
        let at = from + i;
        let before = lower[..at].chars().next_back();
        let after = lower[at + word.len()..].chars().next();
        let edge = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric());
        if edge(before) && (word.ends_with('.') || edge(after)) {
            return Some(at);
        }
        from = at + word.len();
    }
    None
}

fn bare(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
        .to_lowercase()
}

fn opening(s: &str) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.len() <= 8 {
        s.trim().to_string()
    } else {
        format!("{} …", words[..8].join(" "))
    }
}

/// Paragraphs: text between blank lines.
pub fn paragraphs(text: &str) -> Vec<&str> {
    text.split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect()
}

/// Sentences: text up to ". ", "! " or "? ", so "v2.1" and "e.g." stay
/// whole where no space follows.
pub fn sentences(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let b = text.as_bytes();
    for i in 0..b.len() {
        if matches!(b[i], b'.' | b'!' | b'?')
            && !b.get(i + 1).is_some_and(|c| !c.is_ascii_whitespace())
        {
            let s = text[start..=i].trim();
            if !s.is_empty() {
                out.push(s);
            }
            start = i + 1;
        }
    }
    let rest = text[start..].trim();
    if !rest.is_empty() {
        out.push(rest);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strength_scales_the_rules() {
        assert_eq!(Rules::new(100).max_words(), Some(25));
        assert_eq!(Rules::new(80).max_words(), Some(30));
        assert_eq!(Rules::new(0).max_words(), None);
        assert_eq!(Rules::new(100).max_sentences(), Some(6));
        assert!(Rules::new(80).passive());
        assert!(!Rules::new(50).passive());
        assert!(Rules::new(0).check("We utilise it, e.g. daily.").is_empty());
    }

    #[test]
    fn finds_words_passives_and_tenses() {
        let r = Rules::new(80);
        let f = r.check("The claim is stored by Claim intake. It is running daily. We utilise it.");
        let rules: Vec<Rule> = f.iter().map(|f| f.rule).collect();
        assert!(rules.contains(&Rule::Passive));
        assert!(rules.contains(&Rule::Progressive));
        assert!(rules.contains(&Rule::Word));
        // "is related to" and "is assigned to" read as states, not passives.
        assert!(r.check("Board is related to Finance.").is_empty());
    }

    #[test]
    fn simplify_swaps_words_and_keeps_capitals() {
        let r = Rules::new(80);
        assert_eq!(
            r.simplify("Utilise the portal in order to commence a claim, e.g. online."),
            "Use the portal to start a claim, for example online."
        );
        // Whole words only.
        assert_eq!(r.simplify("Viaduct"), "Viaduct");
    }

    #[test]
    fn long_sentences_count_words() {
        let long = vec!["word"; 31].join(" ") + ".";
        assert_eq!(Rules::new(80).check(&long)[0].rule, Rule::Long);
        assert!(Rules::new(40).check(&long).is_empty());
    }
}
