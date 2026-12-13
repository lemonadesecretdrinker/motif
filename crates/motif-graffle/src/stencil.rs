//! OmniGraffle stencils of typed shapes: every element and relationship
//! type of a language, drawn as Motif draws it and carrying its type, so
//! what people draw in OmniGraffle is typed from the first shape.

use crate::drawing::{Drawing, Line, Rect, Shape, Sheet};
use crate::keys;
use motif_meta::{ConceptKind, TypeRef};
use motif_render::Colour;

const COLUMNS: usize = 6;
const W: f64 = 120.0;
const H: f64 = 55.0;
const GAP_X: f64 = 30.0;
const GAP_Y: f64 = 40.0;
const MARGIN: f64 = 36.0;

fn fill(ty: &TypeRef, registry: &motif_meta::Registry) -> Colour {
    match ty.package() {
        "archimate" => motif_render::layer_colour(registry, ty),
        "c4" => match ty.local_name() {
            "Person" => Colour(0x08, 0x42, 0x7b),
            "SoftwareSystem" | "SoftwareSystemInstance" => Colour(0x11, 0x68, 0xbd),
            "Component" => Colour(0x85, 0xbb, 0xf0),
            "DeploymentNode" | "InfrastructureNode" | "Group" | "DeploymentEnvironment" => {
                Colour(255, 255, 255)
            }
            _ => Colour(0x43, 0x8d, 0xd5),
        },
        _ => Colour(0xf2, 0xf2, 0xf4),
    }
}

fn shape_for(ty: &TypeRef, registry: &motif_meta::Registry) -> (&'static str, bool) {
    let behaviour = registry.is_a(ty, &motif_core::t(motif_core::BEHAVIOUR))
        || [
            "archimate:BusinessProcess",
            "archimate:BusinessFunction",
            "archimate:BusinessService",
            "archimate:ApplicationService",
            "archimate:ApplicationFunction",
            "archimate:ApplicationProcess",
            "archimate:TechnologyService",
            "archimate:TechnologyFunction",
            "archimate:TechnologyProcess",
            "archimate:Capability",
            "archimate:ValueStream",
            "archimate:WorkPackage",
        ]
        .contains(&ty.as_str());
    match ty.local_name() {
        "Junction" => ("Circle", false),
        "DataStore" | "MessageQueue" => ("Cylinder", false),
        "CommunicationNetwork" | "Network" => ("Cloud", false),
        _ => ("Rectangle", behaviour),
    }
}

/// The stencil's types for `language`: concrete element types, then
/// relationship types, in the language's own order.
pub fn types(language: &str) -> (Vec<TypeRef>, Vec<TypeRef>) {
    let registry = crate::registry();
    let Some(pkg) = registry.package(language) else {
        return (vec![], vec![]);
    };
    let mut el = vec![];
    let mut rel = vec![];
    for (t, c) in &pkg.concepts {
        if c.is_abstract {
            continue;
        }
        match c.kind {
            ConceptKind::Element => el.push(t.clone()),
            ConceptKind::Relationship => rel.push(t.clone()),
            _ => {}
        }
    }
    (el, rel)
}

/// A stencil for one language as a drawing.
pub fn drawing(language: &str) -> Option<Drawing> {
    let registry = crate::registry();
    let pkg = registry.package(language)?;
    let (elements, relationships) = types(language);
    let mut sheet = Sheet {
        title: pkg.name.clone(),
        data: vec![("motif:language".into(), language.into())],
        ..Default::default()
    };
    let mut id = 2;
    for (n, t) in elements.iter().enumerate() {
        id += 1;
        let (col, row) = (n % COLUMNS, n / COLUMNS);
        let (shape, rounded) = shape_for(t, &registry);
        let f = fill(t, &registry);
        let dark = (f.0 as u32 + f.1 as u32 + f.2 as u32) < 450;
        let junction = t.local_name() == "Junction";
        let (w, h) = if junction { (14.0, 14.0) } else { (W, H) };
        sheet.shapes.push(Shape {
            id,
            bounds: Rect {
                x: MARGIN + col as f64 * (W + GAP_X),
                y: MARGIN + row as f64 * (H + GAP_Y),
                w,
                h,
            },
            shape: shape.into(),
            rounded,
            text: if junction {
                String::new()
            } else {
                motif_render::type_words(t)
            },
            data: vec![(keys::TYPE.into(), t.to_string())],
            fill: Some((f.0, f.1, f.2)),
            stroke: true,
            stroke_colour: Some((92, 92, 92)),
            text_colour: Some(if dark { (255, 255, 255) } else { (0, 0, 0) }),
            text_size: Some(11.0),
            ..Default::default()
        });
    }
    let top = MARGIN + elements.len().div_ceil(COLUMNS) as f64 * (H + GAP_Y) + GAP_Y;
    for (n, t) in relationships.iter().enumerate() {
        id += 1;
        let (col, row) = (n % 3, n / 3);
        let x = MARGIN + col as f64 * 2.0 * (W + GAP_X);
        let y = top + row as f64 * GAP_Y;
        let (dash, sh, th) = motif_render::notation(t.local_name(), None, false);
        let arrow = |h| match h {
            motif_render::Head::None => "0",
            motif_render::Head::OpenArrow => "StickArrow",
            motif_render::Head::FilledArrow => "FilledArrow",
            motif_render::Head::HollowTriangle => "UMLInheritance",
            motif_render::Head::FilledDiamond => "FilledDiamond",
            motif_render::Head::HollowDiamond => "Diamond",
            motif_render::Head::Dot => "FilledBall",
            motif_render::Head::Circle => "Ball",
        };
        let c4 = t.package() == motif_c4::PREFIX;
        sheet.lines.push(Line {
            id,
            tail: None,
            head: None,
            points: vec![(x, y), (x + 2.0 * W, y)],
            head_arrow: if c4 {
                "FilledArrow".into()
            } else {
                arrow(th).into()
            },
            tail_arrow: if c4 { "0".into() } else { arrow(sh).into() },
            pattern: match (c4, dash) {
                (true, _) => 1,
                (_, motif_render::Dash::Solid) => 0,
                (_, motif_render::Dash::Dashed) => 1,
                (_, motif_render::Dash::Dotted) => 2,
            },
            colour: Some((0, 0, 0)),
            width: Some(1.0),
            data: vec![(keys::TYPE.into(), t.to_string())],
            notes: String::new(),
            label: motif_render::type_words(t)
                .trim_end_matches(" Relationship")
                .to_string(),
            label_at: Some(0.5),
        });
    }
    Some(Drawing {
        sheets: vec![sheet],
        data: vec![("motif:stencil".into(), language.into())],
    })
}

/// A stencil file (`.gstencil`) for one language: the flat form, which
/// OmniGraffle reads as a stencil or opens as a document.
pub fn stencil(language: &str) -> Option<Vec<u8>> {
    let d = drawing(language)?;
    Some(crate::file::to_flat(&crate::drawing::write(&d)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_archimate_element_type_is_on_the_stencil_typed() {
        let d = drawing("archimate").unwrap();
        let s = &d.sheets[0];
        let (el, rel) = types("archimate");
        assert!(el.len() > 50, "{}", el.len());
        assert_eq!(s.shapes.len(), el.len());
        assert_eq!(s.lines.len(), rel.len());
        assert!(s.shapes.iter().all(|x| x
            .value(keys::TYPE)
            .is_some_and(|t| TypeRef::parse(t).is_ok())));
    }
}
