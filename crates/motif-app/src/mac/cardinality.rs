//! Setting a relationship's cardinality from the inspector: each end on
//! its own (`1`, `0..1`, `1..*`, `0..*`), or both at once by kind (one to
//! many, many to many...). Kept in the relationship's properties, so Archi
//! keeps it too.

use super::{actor, Delegate};
use motif_model::cardinality::{self, Cardinality, Ends, Kind};
use motif_model::{Command, ObjectId};
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSPopUpButton};
use objc2_foundation::{ns_string, NSString};

const KINDS: [Kind; 4] = [
    Kind::OneToOne,
    Kind::OneToMany,
    Kind::ManyToOne,
    Kind::ManyToMany,
];

/// The inspector rows for a relationship's cardinality.
pub(super) fn blocks(
    b: &mut Vec<super::panels::Block>,
    c: &motif_model::Concept,
    source: &str,
    target: &str,
) {
    use super::panels::Block;
    if !cardinality::applies_to(c.ty.local_name()) {
        return;
    }
    let ends = cardinality::of(c);
    let show = |e: Option<Cardinality>| e.map_or("Not set".to_string(), |c| c.to_string());
    b.push(Block::Section("Cardinality".into()));
    b.push(Block::Row {
        label: "Kind".into(),
        note: ends
            .kind()
            .map_or("Not set".to_string(), |k| k.words().to_string()),
        key: format!("card:kind:{}", c.id),
    });
    b.push(Block::Row {
        label: format!("{source} end"),
        note: show(ends.source),
        key: format!("card:source:{}", c.id),
    });
    b.push(Block::Row {
        label: format!("{target} end"),
        note: show(ends.target),
        key: format!("card:target:{}", c.id),
    });
    if let (Some(s), Some(t)) = (ends.source, ends.target) {
        b.push(Block::Muted(format!(
            "Each {target} goes with {} {source}; each {source} with {} {target}.",
            s.words(),
            t.words()
        )));
    }
    for p in cardinality::check(c) {
        b.push(Block::Muted(p));
    }
}

impl Delegate {
    /// `key` is `kind:<id>`, `source:<id>` or `target:<id>`.
    pub(super) fn pick_cardinality(&self, key: &str) {
        let Some((which, id)) = key.split_once(':') else {
            return;
        };
        let id = ObjectId(id.to_string());
        let (concept, source, target) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let m = doc.model();
            let a = actor();
            let Ok(c) = m.get(&a, &id) else { return };
            let Some(e) = &c.endpoints else { return };
            let name = |x: &ObjectId| m.get(&a, x).map(|c| c.name.clone()).unwrap_or_default();
            (c.clone(), name(&e.source), name(&e.target))
        };
        let declared = cardinality::declared(&concept);
        let now = cardinality::of(&concept);
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        let pop = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            super::draw::rect(0.0, 0.0, 300.0, 26.0),
            false,
        );
        pop.addItemWithTitle(ns_string!("Not set"));
        let (title, info) = match which {
            "kind" => (
                format!("Cardinality of {source} \u{2192} {target}"),
                "Many ends are set to 0..* and one ends to 1. Set either end on its own for 0..1 or 1..*.".to_string(),
            ),
            "source" => (
                format!("{source} end"),
                format!("How many of {source} go with one {target}."),
            ),
            _ => (
                format!("{target} end"),
                format!("How many of {target} go with one {source}."),
            ),
        };
        alert.setMessageText(&NSString::from_str(&title));
        alert.setInformativeText(&NSString::from_str(&info));
        let current = if which == "kind" {
            for k in KINDS {
                pop.addItemWithTitle(&NSString::from_str(k.words()));
            }
            now.kind().and_then(|k| KINDS.iter().position(|x| *x == k))
        } else {
            for c in Cardinality::CHOICES {
                pop.addItemWithTitle(&NSString::from_str(&format!("{c}  ({})", c.words())));
            }
            let end = if which == "source" {
                now.source
            } else {
                now.target
            };
            end.and_then(|e| Cardinality::CHOICES.iter().position(|x| *x == e))
        };
        pop.selectItemAtIndex(current.map_or(0, |i| i as isize + 1));
        alert.setAccessoryView(Some(&pop));
        alert.addButtonWithTitle(ns_string!("Set"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let i = pop.indexOfSelectedItem().max(0) as usize;
        let ends = match which {
            "kind" => match i {
                0 => Ends::default(),
                i => Ends::of_kind(KINDS[i - 1]),
            },
            side => {
                let pick = i.checked_sub(1).map(|i| Cardinality::CHOICES[i]);
                if side == "source" {
                    Ends::new(pick, declared.target)
                } else {
                    Ends::new(declared.source, pick)
                }
            }
        };
        if ends == declared {
            return;
        }
        let properties = cardinality::with_ends(&concept.properties, ends);
        self.apply_edit(vec![Command::SetProperties { id, properties }], None);
    }
}
