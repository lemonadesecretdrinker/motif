//! Resolving candidates: merging the document's own duplicates, then
//! matching against elements already in the model.
//!
//! Names are compared by rule: the same name, an acronym and its expansion
//! ("CRM", "Customer Relationship Management"), the same name without a
//! generic word ("Claims System", "Claims"), and near-identical spellings.
//! A match must agree on type. Weaker resemblances, such as one name inside
//! another ("CRM", "Salesforce CRM") or a same-named element of another
//! type, are kept apart and listed as uncertain, for a language model or
//! the architect to settle.

use crate::{norm, Candidate, Candidates, Matched};
use motif_draft::Known;
use motif_model::ObjectId;
use std::collections::HashMap;

/// Words that say what kind of thing something is, not which one.
const GENERIC: &[&str] = &[
    "system",
    "systems",
    "application",
    "app",
    "platform",
    "solution",
    "tool",
    "software",
    "the",
];

fn tokens(s: &str) -> Vec<String> {
    norm(s)
        .split(|c: char| !c.is_alphanumeric() && c != '&')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// The name without generic words.
fn core(s: &str) -> String {
    let t: Vec<String> = tokens(s)
        .into_iter()
        .filter(|w| !GENERIC.contains(&w.as_str()))
        .collect();
    if t.is_empty() {
        tokens(s).join(" ")
    } else {
        t.join(" ")
    }
}

/// Whether `short` is the initials of `long`.
fn acronym_of(short: &str, long: &str) -> bool {
    let s: String = short.chars().filter(|c| c.is_alphanumeric()).collect();
    if s.len() < 2 || s.len() > 6 || s.chars().any(|c| c.is_lowercase()) {
        return false;
    }
    let initials: String = tokens(long)
        .iter()
        .filter(|w| !["of", "and", "for", "the", "&"].contains(&w.as_str()))
        .filter_map(|w| w.chars().next())
        .collect::<String>()
        .to_uppercase();
    initials == s.to_uppercase() && tokens(long).len() >= 2
}

/// Sørensen–Dice similarity of character pairs.
pub fn dice(a: &str, b: &str) -> f32 {
    let pairs = |s: &str| -> Vec<(char, char)> {
        let c: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
        c.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let (pa, mut pb) = (pairs(a), pairs(b));
    if pa.is_empty() || pb.is_empty() {
        return if a == b { 1.0 } else { 0.0 };
    }
    let total = pa.len() + pb.len();
    let mut shared = 0;
    for p in pa {
        if let Some(i) = pb.iter().position(|q| *q == p) {
            pb.swap_remove(i);
            shared += 1;
        }
    }
    2.0 * shared as f32 / total as f32
}

/// How two names compare.
#[derive(Clone, Debug, PartialEq)]
pub enum Likeness {
    /// The same thing, and how we know.
    Same(&'static str, f32),
    /// Perhaps the same thing.
    Maybe(&'static str),
    Different,
}

/// Compare two names of the same type.
pub fn likeness(a: &str, b: &str) -> Likeness {
    let (na, nb) = (norm(a), norm(b));
    if na == nb {
        return Likeness::Same("same name", 1.0);
    }
    if acronym_of(a.trim(), b) || acronym_of(b.trim(), a) {
        return Likeness::Same("acronym", 0.85);
    }
    let (ca, cb) = (core(a), core(b));
    if ca == cb && !ca.is_empty() {
        return Likeness::Same("same name without a generic word", 0.85);
    }
    let d = dice(&na, &nb);
    if d >= 0.9 && na.len() >= 6 {
        return Likeness::Same("near-identical spelling", 0.8);
    }
    let (ta, tb) = (tokens(&ca), tokens(&cb));
    let inside = |x: &[String], y: &[String]| {
        !x.is_empty() && x.len() < y.len() && x.iter().all(|w| y.contains(w))
    };
    if inside(&ta, &tb) || inside(&tb, &ta) {
        return Likeness::Maybe("one name contains the other");
    }
    if d >= 0.75 {
        return Likeness::Maybe("similar spelling");
    }
    Likeness::Different
}

/// A candidate that may be an existing element.
#[derive(Clone, Debug, PartialEq)]
pub struct Uncertain {
    pub candidate: usize,
    pub existing: ObjectId,
    pub existing_name: String,
    pub existing_type: String,
    pub why: String,
}

/// What resolving decided.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resolution {
    /// Candidates that are existing elements.
    pub existing: HashMap<usize, ObjectId>,
    pub matched: Vec<Matched>,
    /// Possible matches, kept as new for now.
    pub uncertain: Vec<Uncertain>,
    pub notes: Vec<String>,
}

impl Resolution {
    /// Settle an uncertain match as the same element.
    pub fn accept(&mut self, u: &Uncertain, name: &str, how: &str) {
        self.existing.insert(u.candidate, u.existing.clone());
        self.matched.push(Matched {
            name: name.to_string(),
            existing: u.existing.clone(),
            existing_name: u.existing_name.clone(),
            how: how.to_string(),
            confidence: 0.75,
        });
        self.uncertain.retain(|x| x != u);
    }

    /// Notes for the uncertain matches still open.
    pub fn note_uncertain(&mut self, candidates: &Candidates) {
        for u in &self.uncertain {
            self.notes.push(format!(
                "\u{201c}{}\u{201d} may be the existing {} \u{201c}{}\u{201d} ({}); proposed as new",
                candidates.elements[u.candidate].name,
                u.existing_type,
                u.existing_name,
                u.why
            ));
        }
    }
}

/// Merge the document's duplicates of each other.
pub fn merge_duplicates(candidates: &mut Candidates) {
    let n = candidates.elements.len();
    let mut root: Vec<usize> = (0..n).collect();
    fn find(root: &mut [usize], i: usize) -> usize {
        let mut i = i;
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&candidates.elements[i], &candidates.elements[j]);
            if a.ty != b.ty {
                continue;
            }
            if let Likeness::Same(..) = likeness(&a.name, &b.name) {
                let (ri, rj) = (find(&mut root, i), find(&mut root, j));
                if ri != rj {
                    // Keep the longer, fuller name.
                    let (keep, fold) = if candidates.elements[rj].name.len()
                        > candidates.elements[ri].name.len()
                    {
                        (rj, ri)
                    } else {
                        (ri, rj)
                    };
                    root[fold] = keep;
                }
            }
        }
    }
    let roots: Vec<usize> = (0..n).map(|i| find(&mut root, i)).collect();
    if roots.iter().enumerate().all(|(i, r)| i == *r) {
        return;
    }
    let mut index: HashMap<usize, usize> = HashMap::new();
    let mut elements: Vec<Candidate> = vec![];
    for (i, r) in roots.iter().enumerate() {
        if i == *r {
            index.insert(i, elements.len());
            elements.push(candidates.elements[i].clone());
        }
    }
    for (i, r) in roots.iter().enumerate() {
        if i == *r {
            continue;
        }
        let from = candidates.elements[i].clone();
        let into = &mut elements[index[r]];
        if !into.aliases.contains(&from.name) && norm(&from.name) != norm(&into.name) {
            into.aliases.push(from.name.clone());
        }
        into.aliases.extend(from.aliases);
        into.confidence = into.confidence.max(from.confidence);
        for o in from.origins {
            if !into.origins.contains(&o) {
                into.origins.push(o);
            }
        }
        for c in from.cites {
            if !into.cites.contains(&c) {
                into.cites.push(c);
            }
        }
        if into.documentation.is_empty() {
            into.documentation = from.documentation;
        }
        for p in from.properties {
            if !into.properties.iter().any(|(k, _)| *k == p.0) {
                into.properties.push(p);
            }
        }
    }
    let old = std::mem::take(&mut candidates.relationships);
    candidates.elements = elements;
    for r in old {
        let (s, t) = (index[&roots[r.source]], index[&roots[r.target]]);
        let origin = r.origins[0];
        for c in r.cites {
            candidates.relate(r.ty.clone(), s, t, origin, r.confidence, c);
        }
    }
}

/// Merge duplicates, then match candidates to the model's elements.
pub fn resolve(candidates: &mut Candidates, existing: &[Known]) -> Resolution {
    merge_duplicates(candidates);
    let mut out = Resolution::default();
    for (i, cand) in candidates.elements.iter().enumerate() {
        let names: Vec<&String> = std::iter::once(&cand.name).chain(&cand.aliases).collect();
        let mut best: Option<(f32, &'static str, ObjectId, String)> = None;
        let mut maybe: Option<Uncertain> = None;
        for e in existing {
            for name in &names {
                match likeness(name, &e.name) {
                    Likeness::Same(how, conf) if e.ty == cand.ty => {
                        if best.as_ref().map_or(true, |b| conf > b.0) {
                            best = Some((conf, how, e.id.clone(), e.name.clone()));
                        }
                    }
                    Likeness::Same(how, _) => {
                        // Same name, other type: a weak guess yields.
                        if cand.confidence < 0.7 && best.is_none() && how == "same name" {
                            best = Some((
                                0.7,
                                "same name (type from the model)",
                                e.id.clone(),
                                e.name.clone(),
                            ));
                        } else if maybe.is_none() {
                            maybe = Some(Uncertain {
                                candidate: i,
                                existing: e.id.clone(),
                                existing_name: e.name.clone(),
                                existing_type: e.ty.local_name().to_string(),
                                why: format!("{how}, but a different type"),
                            });
                        }
                    }
                    Likeness::Maybe(why) if e.ty == cand.ty && maybe.is_none() => {
                        maybe = Some(Uncertain {
                            candidate: i,
                            existing: e.id.clone(),
                            existing_name: e.name.clone(),
                            existing_type: e.ty.local_name().to_string(),
                            why: why.to_string(),
                        });
                    }
                    _ => {}
                }
            }
        }
        match (best, maybe) {
            (Some((conf, how, id, name)), _) => {
                out.existing.insert(i, id.clone());
                out.matched.push(Matched {
                    name: cand.name.clone(),
                    existing: id,
                    existing_name: name,
                    how: how.to_string(),
                    confidence: conf,
                });
            }
            (None, Some(u)) => out.uncertain.push(u),
            (None, None) => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_compare_by_rule() {
        assert!(matches!(
            likeness("CRM", "Customer Relationship Management"),
            Likeness::Same("acronym", _)
        ));
        assert!(matches!(
            likeness("Claims System", "Claims"),
            Likeness::Same(..)
        ));
        assert!(matches!(
            likeness("the Customer Portal", "Customer Portal"),
            Likeness::Same("same name", _)
        ));
        assert!(matches!(
            likeness("Policy Administraton", "Policy Administration"),
            Likeness::Same("near-identical spelling", _)
        ));
        assert!(matches!(
            likeness("CRM", "Salesforce CRM"),
            Likeness::Maybe(_)
        ));
        assert_eq!(likeness("Billing", "Payroll"), Likeness::Different);
    }
}
