//! Rules for typing OmniGraffle shapes and lines that carry no type of their
//! own. They are pack data (`packs/rules.json`), so a team can add its own
//! house style: its colours, its stencil shapes, the words on its lines.

use crate::drawing::{Line, Rgb, Shape};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct Rules {
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// Colour classes by name, matched to the nearest within reach.
    #[serde(default)]
    pub layers: BTreeMap<String, [u8; 3]>,
    /// House palettes by drawing style (`vmware`): a sheet filled in one
    /// is read in that style.
    #[serde(default)]
    pub palettes: BTreeMap<String, BTreeMap<String, [u8; 3]>>,
    pub shapes: Vec<ShapeRule>,
    pub lines: Vec<LineRule>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ShapeWhen {
    /// OmniGraffle shape names; any of them.
    #[serde(default)]
    pub shape: Vec<String>,
    pub small: Option<bool>,
    pub text: Option<bool>,
    pub rounded: Option<bool>,
    pub dashed: Option<bool>,
    /// A colour class from `layers`.
    pub layer: Option<String>,
    /// Whether other shapes sit inside it.
    pub holds: Option<bool>,
    /// A key/value pair the shape's data must have: `[key, value]`.
    pub data: Option<[String; 2]>,
    /// The drawing's style: `archimate`, `c4` or `vmware`.
    pub style: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ShapeRule {
    #[serde(default)]
    pub when: ShapeWhen,
    /// A type with its language: `core:Process`, `archimate:Node`, `c4:DataStore`.
    #[serde(rename = "type")]
    pub ty: String,
    pub why: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct LineWhen {
    /// Arrow names at the line's end; `*` is any arrow.
    #[serde(default)]
    pub head: Vec<String>,
    /// Arrow names at the line's start.
    #[serde(default)]
    pub tail: Vec<String>,
    pub dashed: Option<bool>,
    pub dotted: Option<bool>,
    /// Words, any of which the line's label must hold.
    #[serde(default)]
    pub words: Vec<String>,
    /// The drawing's style: `archimate`, `c4` or `vmware`.
    pub style: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct LineRule {
    #[serde(default)]
    pub when: LineWhen,
    /// A core relation family (`Serving`), or a type with its language.
    pub family: String,
    /// The family runs the other way to the line.
    #[serde(default)]
    pub reversed: bool,
    pub why: String,
}

/// How a sheet is drawn, from what is on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Plain,
    ArchiMate,
    C4,
    /// Drawn with VMware's stencils and colours.
    Vmware,
}

impl Style {
    fn name(self) -> &'static str {
        match self {
            Style::Plain => "plain",
            Style::ArchiMate => "archimate",
            Style::C4 => "c4",
            Style::Vmware => "vmware",
        }
    }
}

/// What a shape looks like, for the rules.
pub struct ShapeFacts<'a> {
    pub shape: &'a Shape,
    pub holds: bool,
    pub style: Style,
}

const SMALL: f64 = 30.0;
/// How far (in RGB distance) a fill may be from a layer colour.
const REACH: f64 = 24.0;

fn has_arrow(a: &str) -> bool {
    !(a.is_empty() || a == "0" || a == "None")
}

/// The built-in rules as written, to copy and change.
pub const BUILTIN: &str = include_str!("../packs/rules.json");

impl Rules {
    /// The rules Motif ships with.
    pub fn builtin() -> Rules {
        serde_json::from_str(BUILTIN).expect("built-in rules parse")
    }

    pub fn from_json(text: &str) -> Result<Rules, serde_json::Error> {
        serde_json::from_str(text)
    }

    /// The colour class of a fill, if it is near one.
    pub fn layer(&self, fill: Option<Rgb>) -> Option<&str> {
        nearest(&self.layers, fill)
    }

    /// The colour of a house palette (`vmware`) a fill is, if it is near one.
    pub fn palette_colour(&self, palette: &str, fill: Option<Rgb>) -> Option<&str> {
        nearest(self.palettes.get(palette)?, fill)
    }

    pub fn shape(&self, f: &ShapeFacts) -> Option<&ShapeRule> {
        let s = f.shape;
        let layer = self.layer(s.fill);
        let text = !s.text.trim().is_empty();
        let small = s.bounds.w <= SMALL && s.bounds.h <= SMALL;
        self.shapes.iter().find(|r| {
            let w = &r.when;
            (w.shape.is_empty() || w.shape.iter().any(|n| n.eq_ignore_ascii_case(&s.shape)))
                && w.small.map_or(true, |v| v == small)
                && w.text.map_or(true, |v| v == text)
                && w.rounded.map_or(true, |v| v == s.rounded)
                && w.dashed.map_or(true, |v| v == s.dashed)
                && w.holds.map_or(true, |v| v == f.holds)
                && w.layer.as_deref().map_or(true, |l| Some(l) == layer)
                && w.style.as_deref().map_or(true, |x| x == f.style.name())
                && w.data.as_ref().map_or(true, |[k, v]| {
                    s.value(k).is_some_and(|x| x.eq_ignore_ascii_case(v))
                })
        })
    }

    pub fn line(&self, l: &Line, style: Style) -> Option<&LineRule> {
        let label = l.label.to_lowercase();
        let arrow_ok = |names: &[String], a: &str| {
            names.is_empty()
                || names
                    .iter()
                    .any(|n| (n == "*" && has_arrow(a)) || n.eq_ignore_ascii_case(a))
        };
        self.lines.iter().find(|r| {
            let w = &r.when;
            arrow_ok(&w.head, &l.head_arrow)
                && arrow_ok(&w.tail, &l.tail_arrow)
                && w.dashed.map_or(true, |v| v == (l.pattern != 0))
                && w.dotted.map_or(true, |v| v == (l.pattern == 2))
                && (w.words.is_empty() || w.words.iter().any(|x| contains_words(&label, x)))
                && w.style.as_deref().map_or(true, |s| s == style.name())
        })
    }
}

/// The named colour nearest `fill`, within reach.
fn nearest(colours: &BTreeMap<String, [u8; 3]>, fill: Option<Rgb>) -> Option<&str> {
    let (r, g, b) = fill?;
    colours
        .iter()
        .map(|(n, c)| {
            let d = ((r as f64 - c[0] as f64).powi(2)
                + (g as f64 - c[1] as f64).powi(2)
                + (b as f64 - c[2] as f64).powi(2))
            .sqrt();
            (n, d)
        })
        .filter(|(_, d)| *d <= REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, _)| n.as_str())
}

/// Whether `text` has `words` as whole words.
fn contains_words(text: &str, words: &str) -> bool {
    let mut from = 0;
    while let Some(i) = text[from..].find(words) {
        let at = from + i;
        let before = text[..at].chars().next_back();
        let after = text[at + words.len()..].chars().next();
        if before.map_or(true, |c| !c.is_alphanumeric())
            && after.map_or(true, |c| !c.is_alphanumeric())
        {
            return true;
        }
        from = at + words.len();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::Rect;

    fn shape(name: &str, fill: Option<Rgb>, rounded: bool, text: &str) -> Shape {
        Shape {
            shape: name.into(),
            fill,
            rounded,
            text: text.into(),
            stroke: true,
            bounds: Rect {
                w: 120.0,
                h: 55.0,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn built_in_rules_type_shapes_by_colour_and_shape() {
        let r = Rules::builtin();
        let t = |s: Shape| {
            r.shape(&ShapeFacts {
                shape: &s,
                holds: false,
                style: Style::Plain,
            })
            .unwrap()
            .ty
            .clone()
        };
        assert_eq!(
            t(shape("Rectangle", Some((181, 255, 255)), false, "CRM")),
            "archimate:ApplicationComponent"
        );
        assert_eq!(
            t(shape("Rectangle", Some((180, 250, 255)), true, "Pay")),
            "archimate:ApplicationService"
        );
        assert_eq!(
            t(shape("Cylinder", Some((255, 255, 255)), false, "DB")),
            "c4:DataStore"
        );
        assert_eq!(
            t(shape("Rectangle", Some((255, 255, 255)), false, "X")),
            "core:Component"
        );
        assert_eq!(
            t(shape("Rectangle", Some((255, 255, 255)), true, "Do")),
            "core:Process"
        );
    }

    #[test]
    fn built_in_rules_read_arrows_and_words() {
        let r = Rules::builtin();
        let l = |head: &str, tail: &str, pattern: i64, label: &str, style| {
            let line = Line {
                head_arrow: head.into(),
                tail_arrow: tail.into(),
                pattern,
                label: label.into(),
                ..Default::default()
            };
            let rule = r.line(&line, style).unwrap();
            (rule.family.clone(), rule.reversed)
        };
        assert_eq!(
            l("0", "FilledDiamond", 0, "", Style::Plain),
            ("Composition".into(), false)
        );
        assert_eq!(
            l("UMLInheritance", "0", 1, "", Style::Plain),
            ("Realisation".into(), false)
        );
        assert_eq!(
            l("StickArrow", "0", 0, "", Style::ArchiMate),
            ("Serving".into(), false)
        );
        assert_eq!(
            l("FilledArrow", "0", 0, "Makes API calls", Style::C4),
            ("Serving".into(), true)
        );
        assert_eq!(
            l("StickArrow", "0", 0, "", Style::C4),
            ("Serving".into(), true)
        );
        assert_eq!(
            l("0", "0", 0, "", Style::Plain),
            ("Association".into(), false)
        );
        assert!(!contains_words("houses", "uses"));
    }

    /// The VMware palette the rules read is VMware's, as typed in the
    /// icon pack's kit (less the text colour).
    #[test]
    fn the_vmware_palette_matches_the_kit() {
        let r = Rules::builtin();
        let kit = motif_infra::icons::Icons::builtin().kit;
        let want: BTreeMap<String, [u8; 3]> = kit
            .colours
            .iter()
            .filter(|c| c.r#use != "text")
            .map(|c| (c.name.clone(), c.rgb().unwrap()))
            .collect();
        assert_eq!(r.palettes["vmware"], want);
        assert_eq!(
            r.palette_colour("vmware", Some((38, 143, 206))),
            Some("Ocean")
        );
    }
}
