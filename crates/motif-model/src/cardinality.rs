//! How many things sit at each end of a relationship: its cardinality
//! (multiplicity in UML and SysML), such as one to many or many to many.
//!
//! ArchiMate has no cardinality, and Archi has no field for it. So Motif
//! keeps it in two properties on the relationship, which Archi keeps as
//! they are, so a round trip through Archi loses nothing:
//!
//! - `motif:cardinality.source`: how many sources go with one target;
//! - `motif:cardinality.target`: how many targets go with one source.
//!
//! The values are written as in UML: `1`, `0..1`, `0..*` (or `*`), `1..*`,
//! `2..4`. Where a rule of the language fixes an end, that end is implied
//! when nothing is declared: in ArchiMate a part belongs to one whole
//! only, so the whole's end of a composition is `1`.

use crate::{Concept, Property};
use std::fmt;

/// The property for the source end.
pub const SOURCE: &str = "motif:cardinality.source";
/// The property for the target end.
pub const TARGET: &str = "motif:cardinality.target";

/// How many things one end allows: at least `min`, at most `max`
/// (`None` for no limit, "many").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cardinality {
    pub min: u32,
    pub max: Option<u32>,
}

impl Cardinality {
    pub const ONE: Cardinality = Cardinality {
        min: 1,
        max: Some(1),
    };
    pub const ZERO_OR_ONE: Cardinality = Cardinality {
        min: 0,
        max: Some(1),
    };
    pub const ZERO_OR_MORE: Cardinality = Cardinality { min: 0, max: None };
    pub const ONE_OR_MORE: Cardinality = Cardinality { min: 1, max: None };

    /// The usual choices, in the order a menu shows them.
    pub const CHOICES: [Cardinality; 4] = [
        Cardinality::ONE,
        Cardinality::ZERO_OR_ONE,
        Cardinality::ONE_OR_MORE,
        Cardinality::ZERO_OR_MORE,
    ];

    /// Read a cardinality as UML writes it (`1`, `0..1`, `*`, `0..*`,
    /// `1..*`, `2..4`, `n`), or in words (`one`, `many`, `one or more`,
    /// `zero or one`, `zero or more`, `optional`). `None` if it is neither.
    pub fn parse(s: &str) -> Option<Cardinality> {
        let s = s.trim().to_ascii_lowercase();
        let words = match s.as_str() {
            "one" | "exactly one" => Some(Cardinality::ONE),
            "optional" | "zero or one" | "none or one" => Some(Cardinality::ZERO_OR_ONE),
            "many" | "zero or more" | "none or more" | "any" => Some(Cardinality::ZERO_OR_MORE),
            "one or more" | "at least one" => Some(Cardinality::ONE_OR_MORE),
            _ => None,
        };
        if words.is_some() {
            return words;
        }
        let bound = |b: &str| -> Option<Option<u32>> {
            match b.trim() {
                "*" | "n" | "m" => Some(None),
                n => n.parse::<u32>().ok().map(Some),
            }
        };
        let c = match s.split_once("..") {
            Some((lo, hi)) => {
                let min = bound(lo)??;
                Cardinality {
                    min,
                    max: bound(hi)?,
                }
            }
            None => match bound(&s)? {
                // A lone `*` is UML's short form of `0..*`.
                None => Cardinality::ZERO_OR_MORE,
                Some(n) => Cardinality {
                    min: n,
                    max: Some(n),
                },
            },
        };
        match c.max {
            Some(max) if max < c.min || max == 0 => None,
            _ => Some(c),
        }
    }

    /// More than one is allowed.
    pub fn is_many(self) -> bool {
        self.max.is_none_or(|m| m > 1)
    }

    /// In plain words: "exactly one", "one or more" and so on.
    pub fn words(self) -> String {
        match (self.min, self.max) {
            (1, Some(1)) => "exactly one".into(),
            (0, Some(1)) => "zero or one".into(),
            (0, None) => "zero or more".into(),
            (1, None) => "one or more".into(),
            (a, None) => format!("{a} or more"),
            (a, Some(b)) if a == b => format!("exactly {a}"),
            (a, Some(b)) => format!("{a} to {b}"),
        }
    }
}

impl fmt::Display for Cardinality {
    /// As UML writes it, with `0..*` in full so it reads plainly.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.max {
            Some(m) if m == self.min => write!(f, "{m}"),
            Some(m) => write!(f, "{}..{m}", self.min),
            None => write!(f, "{}..*", self.min),
        }
    }
}

/// One to one, one to many, many to one or many to many, read from
/// source to target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    OneToOne,
    OneToMany,
    ManyToOne,
    ManyToMany,
}

impl Kind {
    pub fn words(self) -> &'static str {
        match self {
            Kind::OneToOne => "one to one",
            Kind::OneToMany => "one to many",
            Kind::ManyToOne => "many to one",
            Kind::ManyToMany => "many to many",
        }
    }

    /// The short tag: `1:1`, `1:N`, `N:1`, `M:N`.
    pub fn tag(self) -> &'static str {
        match self {
            Kind::OneToOne => "1:1",
            Kind::OneToMany => "1:N",
            Kind::ManyToOne => "N:1",
            Kind::ManyToMany => "M:N",
        }
    }
}

/// The two ends of one relationship.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ends {
    pub source: Option<Cardinality>,
    pub target: Option<Cardinality>,
}

impl Ends {
    pub fn new(source: Option<Cardinality>, target: Option<Cardinality>) -> Self {
        Ends { source, target }
    }

    pub fn is_empty(&self) -> bool {
        self.source.is_none() && self.target.is_none()
    }

    /// One to one, one to many and so on: known once both ends are.
    pub fn kind(&self) -> Option<Kind> {
        let (s, t) = (self.source?, self.target?);
        Some(match (s.is_many(), t.is_many()) {
            (false, false) => Kind::OneToOne,
            (false, true) => Kind::OneToMany,
            (true, false) => Kind::ManyToOne,
            (true, true) => Kind::ManyToMany,
        })
    }

    /// The ends of a kind, at their loosest: "many" is `0..*`, "one" `1`.
    pub fn of_kind(kind: Kind) -> Ends {
        let end = |many: bool| {
            Some(if many {
                Cardinality::ZERO_OR_MORE
            } else {
                Cardinality::ONE
            })
        };
        match kind {
            Kind::OneToOne => Ends::new(end(false), end(false)),
            Kind::OneToMany => Ends::new(end(false), end(true)),
            Kind::ManyToOne => Ends::new(end(true), end(false)),
            Kind::ManyToMany => Ends::new(end(true), end(true)),
        }
    }
}

fn property<'a>(c: &'a Concept, key: &str) -> Option<&'a str> {
    c.properties
        .iter()
        .find(|p| p.key == key)
        .map(|p| p.value.as_str())
}

/// The ends a relationship declares in its properties. A value that does
/// not read as a cardinality counts as not declared ([`check`] reports it).
pub fn declared(c: &Concept) -> Ends {
    let end = |key| property(c, key).and_then(Cardinality::parse);
    Ends::new(end(SOURCE), end(TARGET))
}

/// The ends a language rule fixes for a relationship type, by its local
/// name. In ArchiMate (3.2, section 5.1.1) a part belongs to one
/// composition only, so the whole's end is `1`.
pub fn implied(type_name: &str) -> Ends {
    match type_name {
        "CompositionRelationship" => Ends::new(Some(Cardinality::ONE), None),
        _ => Ends::default(),
    }
}

/// The ends of a relationship: what it declares, and where it declares
/// nothing, what its language implies.
pub fn of(c: &Concept) -> Ends {
    let d = declared(c);
    let i = implied(c.ty.local_name());
    Ends::new(d.source.or(i.source), d.target.or(i.target))
}

/// Whether the relationship type can carry a cardinality at all. A
/// specialisation relates two types, never things, so it cannot.
pub fn applies_to(type_name: &str) -> bool {
    !matches!(type_name, "SpecializationRelationship" | "Specialization")
}

/// The properties with the ends set: `None` clears an end. Other
/// properties keep their order.
pub fn with_ends(properties: &[Property], ends: Ends) -> Vec<Property> {
    let mut out: Vec<Property> = properties
        .iter()
        .filter(|p| p.key != SOURCE && p.key != TARGET)
        .cloned()
        .collect();
    for (key, end) in [(SOURCE, ends.source), (TARGET, ends.target)] {
        if let Some(c) = end {
            out.push(Property {
                key: key.into(),
                value: c.to_string(),
            });
        }
    }
    out
}

/// What is wrong with a relationship's cardinality, in plain words.
pub fn check(c: &Concept) -> Vec<String> {
    let mut out = vec![];
    let ty = c.ty.local_name();
    for (key, end) in [(SOURCE, "source"), (TARGET, "target")] {
        if let Some(v) = property(c, key) {
            if Cardinality::parse(v).is_none() {
                out.push(format!(
                    "The {end} cardinality \"{v}\" is not one Motif can read. Use for example 1, 0..1, 1..* or 0..*."
                ));
            } else if !applies_to(ty) {
                out.push(
                    "A specialisation relates two types, not things, so it has no cardinality."
                        .into(),
                );
                break;
            }
        }
    }
    if ty == "CompositionRelationship" {
        if let Some(s) = declared(c).source.filter(|s| s.is_many()) {
            out.push(format!(
                "The whole's end of a composition is {s}, but in ArchiMate a part belongs to one whole only. Use 1 (or 0..1), or make it an aggregation."
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::TypeRef;

    fn rel(ty: &str, props: &[(&str, &str)]) -> Concept {
        let mut c = Concept::relationship(
            TypeRef::new("archimate", ty),
            crate::ObjectId::from("a"),
            crate::ObjectId::from("b"),
        );
        c.properties = props
            .iter()
            .map(|(k, v)| Property {
                key: (*k).into(),
                value: (*v).into(),
            })
            .collect();
        c
    }

    #[test]
    fn reads_uml_and_words() {
        let p = |s: &str| Cardinality::parse(s);
        assert_eq!(p("1"), Some(Cardinality::ONE));
        assert_eq!(p("0..1"), Some(Cardinality::ZERO_OR_ONE));
        assert_eq!(p("*"), Some(Cardinality::ZERO_OR_MORE));
        assert_eq!(p("0..*"), Some(Cardinality::ZERO_OR_MORE));
        assert_eq!(p("1..n"), Some(Cardinality::ONE_OR_MORE));
        assert_eq!(p(" Many "), Some(Cardinality::ZERO_OR_MORE));
        assert_eq!(p("one or more"), Some(Cardinality::ONE_OR_MORE));
        assert_eq!(
            p("2..4"),
            Some(Cardinality {
                min: 2,
                max: Some(4)
            })
        );
        assert_eq!(p("4..2"), None);
        assert_eq!(p("0"), None);
        assert_eq!(p("lots"), None);
        for c in Cardinality::CHOICES {
            assert_eq!(p(&c.to_string()), Some(c), "{c}");
        }
    }

    #[test]
    fn kinds_from_ends() {
        let e = |s: &str, t: &str| Ends::new(Cardinality::parse(s), Cardinality::parse(t));
        assert_eq!(e("1", "1").kind(), Some(Kind::OneToOne));
        assert_eq!(e("0..1", "1..*").kind(), Some(Kind::OneToMany));
        assert_eq!(e("*", "1").kind(), Some(Kind::ManyToOne));
        assert_eq!(e("*", "1..*").kind(), Some(Kind::ManyToMany));
        assert_eq!(Ends::new(Cardinality::parse("1"), None).kind(), None);
        for k in [
            Kind::OneToOne,
            Kind::OneToMany,
            Kind::ManyToOne,
            Kind::ManyToMany,
        ] {
            assert_eq!(Ends::of_kind(k).kind(), Some(k));
        }
    }

    #[test]
    fn stored_in_properties_and_composition_implied() {
        let r = rel("CompositionRelationship", &[("x", "y")]);
        assert_eq!(of(&r).source, Some(Cardinality::ONE));
        assert!(declared(&r).is_empty());
        let props = with_ends(&r.properties, Ends::of_kind(Kind::OneToMany));
        assert_eq!(props[0].key, "x");
        let r = Concept {
            properties: props,
            ..r
        };
        assert_eq!(of(&r).kind(), Some(Kind::OneToMany));
        assert!(check(&r).is_empty());
        let cleared = with_ends(&r.properties, Ends::default());
        assert_eq!(cleared.len(), 1);
    }

    #[test]
    fn checks() {
        assert!(check(&rel(
            "ServingRelationship",
            &[(SOURCE, "*"), (TARGET, "1..*")]
        ))
        .is_empty());
        assert_eq!(
            check(&rel("ServingRelationship", &[(TARGET, "lots")])).len(),
            1
        );
        assert_eq!(
            check(&rel("SpecializationRelationship", &[(TARGET, "1")])).len(),
            1
        );
        let bad = check(&rel("CompositionRelationship", &[(SOURCE, "0..*")]));
        assert!(bad[0].contains("one whole"), "{bad:?}");
        assert!(check(&rel("AggregationRelationship", &[(SOURCE, "0..*")])).is_empty());
    }
}
