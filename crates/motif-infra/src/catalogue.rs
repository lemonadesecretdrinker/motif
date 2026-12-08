//! The technology catalogue: typed entries that `technology` attributes
//! name by key, so "PostgreSQL" on a C4 container and "postgresql-16" on a
//! VM are the same, checkable thing rather than free text.
//!
//! The built-in catalogue ships with Motif; a team adds its own entries as a
//! pack (the same JSON shape) and they are merged in. [`check`] finds every
//! technology value in a model that is not a catalogue key, and says which
//! entry it most likely means; [`normalise`] turns those it is sure of into
//! keys.

use motif_meta::{Value, ValueType};
use motif_model::{security::Actor, Command, Model, ObjectId};
use serde::{Deserialize, Serialize};

const BUILTIN: &str = include_str!("../packs/technology.json");

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub product: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub category: String,
    /// The core concept the technology is when modelled as an element.
    #[serde(default)]
    pub core: String,
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Catalogue {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
    pub entries: Vec<Entry>,
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl Catalogue {
    pub fn builtin() -> Catalogue {
        serde_json::from_str(BUILTIN).expect("built-in catalogue is valid")
    }

    pub fn from_json(s: &str) -> Result<Catalogue, serde_json::Error> {
        serde_json::from_str(s)
    }

    /// Add a team's entries; an entry with the same key replaces ours.
    pub fn merge(&mut self, other: Catalogue) {
        for e in other.entries {
            self.entries.retain(|x| x.key != e.key);
            self.entries.push(e);
        }
    }

    pub fn get(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }

    /// The entry a piece of text means: its key, its name, or an alias,
    /// ignoring case and punctuation.
    pub fn resolve(&self, text: &str) -> Option<&Entry> {
        if let Some(e) = self.get(text) {
            return Some(e);
        }
        let n = norm(text);
        if n.is_empty() {
            return None;
        }
        self.entries.iter().find(|e| {
            norm(&e.key) == n || norm(&e.name) == n || e.aliases.iter().any(|a| norm(a) == n)
        })
    }

    /// Entries whose name or alias shares a word with the text, best first.
    pub fn suggest(&self, text: &str) -> Vec<&Entry> {
        let words: Vec<String> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() > 1)
            .map(|w| w.to_lowercase())
            .collect();
        let mut scored: Vec<(usize, &Entry)> = self
            .entries
            .iter()
            .map(|e| {
                let hay =
                    format!("{} {} {}", e.name, e.product, e.aliases.join(" ")).to_lowercase();
                (words.iter().filter(|w| hay.contains(w.as_str())).count(), e)
            })
            .filter(|(s, _)| *s > 0)
            .collect();
        scored.sort_by_key(|s| std::cmp::Reverse(s.0));
        scored.into_iter().map(|(_, e)| e).take(3).collect()
    }
}

/// A technology value that is not a catalogue key.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub id: ObjectId,
    pub element: String,
    pub attribute: String,
    pub value: String,
    /// The entry it surely means (a name or alias), if any.
    pub means: Option<String>,
    /// Entries it might mean, when it is not sure.
    pub suggestions: Vec<String>,
}

impl Finding {
    pub fn message(&self) -> String {
        match &self.means {
            Some(k) => format!(
                "{}: \"{}\" is the catalogue entry `{k}`; store the key so it stays typed.",
                self.element, self.value
            ),
            None if !self.suggestions.is_empty() => format!(
                "{}: \"{}\" is not in the technology catalogue. Did you mean {}? Or add it to your catalogue pack.",
                self.element,
                self.value,
                self.suggestions.join(", ")
            ),
            None => format!(
                "{}: \"{}\" is not in the technology catalogue. Add it to your catalogue pack.",
                self.element, self.value
            ),
        }
    }
}

/// Every technology value in `model` that is not a catalogue key.
pub fn check(model: &Model, actor: &Actor, catalogue: &Catalogue) -> Vec<Finding> {
    let reg = model.registry();
    let mut out = vec![];
    for c in model.visible(actor) {
        for def in reg.properties(&c.ty) {
            let ValueType::Catalogue { catalogue: which } = &def.value_type else {
                continue;
            };
            if which != &catalogue.id {
                continue;
            }
            let Some(Value::String(v)) = c.attributes.get(&def.name) else {
                continue;
            };
            if catalogue.get(v).is_some() {
                continue;
            }
            let means = catalogue.resolve(v).map(|e| e.key.clone());
            let suggestions = if means.is_some() {
                vec![]
            } else {
                catalogue
                    .suggest(v)
                    .into_iter()
                    .map(|e| format!("{} (`{}`)", e.name, e.key))
                    .collect()
            };
            out.push(Finding {
                id: c.id.clone(),
                element: if c.name.is_empty() {
                    c.ty.local_name().into()
                } else {
                    c.name.clone()
                },
                attribute: def.name.clone(),
                value: v.clone(),
                means,
                suggestions,
            });
        }
    }
    out
}

/// Commands that replace names and aliases with catalogue keys, for the
/// findings the catalogue is sure of.
pub fn normalise(model: &Model, actor: &Actor, catalogue: &Catalogue) -> Vec<Command> {
    check(model, actor, catalogue)
        .into_iter()
        .filter_map(|f| {
            let key = f.means?;
            Some(Command::SetAttribute {
                id: f.id,
                name: f.attribute,
                value: Some(Value::String(key)),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vcf;

    #[test]
    fn resolves_names_and_aliases() {
        let c = Catalogue::builtin();
        assert_eq!(c.resolve("Postgres").unwrap().key, "postgresql-16");
        assert_eq!(c.resolve("vCenter Server").unwrap().key, "vcenter-9");
        assert_eq!(c.resolve("java and spring mvc").unwrap().key, "java-spring");
        assert!(c.resolve("Cobol").is_none());
        assert!(c
            .suggest("Oracle 19c")
            .iter()
            .any(|e| e.key == "oracle-database"));
    }

    #[test]
    fn finds_and_fixes_untyped_technology() {
        let mut host = motif_model::Concept::element(vcf::t("EsxiHost"), "esx01").with_id("h");
        host.attributes
            .insert("technology".into(), Value::String("ESXi".into()));
        let mut vm =
            motif_model::Concept::element(crate::t("VirtualMachine"), "app01").with_id("v");
        vm.attributes.insert(
            "technology".into(),
            Value::String("Ubuntu 22.10 custom".into()),
        );
        let mut ok = motif_model::Concept::element(crate::t("VirtualMachine"), "db01").with_id("d");
        ok.attributes
            .insert("technology".into(), Value::String("rhel-9".into()));
        let (mut m, a) = vcf::tests::build(vec![host, vm, ok]);
        let cat = Catalogue::builtin();
        let f = check(&m, &a, &cat);
        assert_eq!(f.len(), 2, "{f:?}");
        assert_eq!(f[0].means.as_deref(), Some("esxi-9"));
        assert!(f[1].means.is_none());
        assert!(
            f[1].message().contains("Ubuntu 24.04 LTS"),
            "{}",
            f[1].message()
        );
        let fix = normalise(&m, &a, &cat);
        m.apply(&a, fix).unwrap();
        assert_eq!(check(&m, &a, &cat).len(), 1);
    }
}
