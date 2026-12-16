//! Motif models out to OmniGraffle, drawn as Motif draws them, with each
//! shape and line carrying what it means.

use crate::drawing::{Drawing, Line, Rect, Rgb, Shape, Sheet};
use crate::keys;
use crate::rtf::Align;
use motif_meta::{TypeRef, Value};
use motif_model::security::Actor;
use motif_model::view::{View, ViewObject};
use motif_model::{Concept, Model, ObjectId};
use motif_render::{c4, Colour, Dash, Figure, Head, Item};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct ExportOptions {
    /// The views to write, in order; all of them when empty.
    pub views: Vec<ObjectId>,
    /// Add a last canvas with the elements and relationships no view shows,
    /// so the whole model goes across.
    pub everything: bool,
    /// Draw every view in C4 notation.
    pub c4: bool,
    /// Write the zipped package of OmniGraffle 7.16 and later, rather than
    /// the flat file every version opens.
    pub zipped: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions {
            views: vec![],
            everything: true,
            c4: false,
            zipped: false,
        }
    }
}

/// What went across, and what did not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportReport {
    /// Elements and relationships written with their type and id.
    pub exact: usize,
    pub sheets: usize,
    /// Written, but nearer-than-equal: reason → names.
    pub approximate: BTreeMap<String, Vec<String>>,
    /// Not written: reason → names.
    pub lost: BTreeMap<String, Vec<String>>,
}

impl ExportReport {
    fn near(&mut self, why: impl Into<String>, what: impl Into<String>) {
        self.approximate
            .entry(why.into())
            .or_default()
            .push(what.into());
    }

    fn lose(&mut self, why: impl Into<String>, what: impl Into<String>) {
        self.lost.entry(why.into()).or_default().push(what.into());
    }
}

/// Where a canvas starts drawing.
const MARGIN: f64 = 36.0;
/// The last canvas's grid.
const CELL_W: f64 = 160.0;
const CELL_H: f64 = 80.0;
const COLUMNS: usize = 5;

fn rgb(c: Colour) -> Rgb {
    (c.0, c.1, c.2)
}

fn arrow(h: Head) -> &'static str {
    match h {
        Head::None => "0",
        Head::OpenArrow => "StickArrow",
        Head::FilledArrow => "FilledArrow",
        Head::HollowTriangle => "UMLInheritance",
        Head::FilledDiamond => "FilledDiamond",
        Head::HollowDiamond => "Diamond",
        Head::Dot => "FilledBall",
        Head::Circle => "Ball",
    }
}

fn value_text(v: &Value) -> String {
    match v {
        Value::Boolean(b) => b.to_string(),
        Value::Integer(i) => i.to_string(),
        Value::String(s) => s.clone(),
    }
}

/// The key/value data that says what a shape or line means.
fn concept_data(model: &Model, c: &Concept, meaning: Option<&String>) -> Vec<(String, String)> {
    let mut d = vec![
        (keys::ID.to_string(), c.id.to_string()),
        (keys::TYPE.to_string(), c.ty.to_string()),
    ];
    if let Some(m) = meaning {
        d.push((keys::MEANING.to_string(), m.clone()));
    }
    if let Some(s) = c
        .specialisation
        .as_ref()
        .and_then(|id| model.meta().specialisations.iter().find(|s| &s.id == id))
    {
        d.push((keys::SPECIALISATION.to_string(), s.name.clone()));
    }
    for (k, v) in &c.attributes {
        d.push((format!("{}{k}", keys::ATTR), value_text(v)));
    }
    for p in &c.properties {
        d.push((p.key.clone(), p.value.clone()));
    }
    d
}

struct Ids {
    next: i64,
}

impl Ids {
    fn take(&mut self) -> i64 {
        self.next += 1;
        self.next
    }
}

/// Write the model's views as an OmniGraffle document.
pub fn export(model: &Model, actor: &Actor, options: &ExportOptions) -> (Vec<u8>, ExportReport) {
    let (drawing, report) = drawing(model, actor, options);
    let plist = crate::drawing::write(&drawing);
    let bytes = if options.zipped {
        crate::file::to_zipped(&plist, &[])
    } else {
        crate::file::to_flat(&plist)
    };
    (bytes, report)
}

/// The model as drawings, before they are written.
pub fn drawing(model: &Model, actor: &Actor, options: &ExportOptions) -> (Drawing, ExportReport) {
    let mut report = ExportReport::default();
    // What every element means in the core, shown beside its own type.
    let registry = crate::registry_with(model.registry());
    let core = crate::translator(registry).translate(model, actor, motif_core::PREFIX);
    let meaning: HashMap<ObjectId, String> = core
        .concepts
        .iter()
        .map(|c| {
            let level = c
                .properties
                .iter()
                .find(|p| p.key == motif_core::LEVEL_KEY)
                .map(|p| format!(" ({})", p.value))
                .unwrap_or_default();
            (c.id.clone(), format!("{}{level}", c.ty))
        })
        .collect();

    let views: Vec<&View> = if options.views.is_empty() {
        model.visible_views(actor).collect()
    } else {
        options
            .views
            .iter()
            .filter_map(|id| model.view(actor, id).ok())
            .collect()
    };
    let mut d = Drawing {
        sheets: vec![],
        data: vec![(keys::MODEL.to_string(), model.meta().name.clone())],
    };
    let mut shown: HashSet<ObjectId> = HashSet::new();
    for v in views {
        let sheet = sheet_of(model, actor, v, options, &meaning, &mut shown, &mut report);
        d.sheets.push(sheet);
    }
    if options.everything {
        let rest: Vec<&Concept> = model
            .visible(actor)
            .filter(|c| !shown.contains(&c.id))
            .filter(|c| {
                model.registry().concept(&c.ty).is_ok_and(|t| {
                    matches!(
                        t.kind,
                        motif_meta::ConceptKind::Element | motif_meta::ConceptKind::Relationship
                    )
                })
            })
            .collect();
        if !rest.is_empty() {
            d.sheets
                .push(rest_sheet(model, actor, &rest, &meaning, &mut report));
        }
    }
    for c in model.visible(actor) {
        if c.label.is_some() {
            report.lose(
                "security labels have no place in OmniGraffle",
                c.name.clone(),
            );
        }
    }
    report.sheets = d.sheets.len();
    (d, report)
}

fn sheet_of(
    model: &Model,
    actor: &Actor,
    v: &View,
    options: &ExportOptions,
    meaning: &HashMap<ObjectId, String>,
    shown: &mut HashSet<ObjectId>,
    report: &mut ExportReport,
) -> Sheet {
    let mut view = v.clone();
    if options.c4 {
        view.set_notation(Some("c4"));
    }
    if view.representation != motif_model::view::Representation::Notation {
        report.near(
            "views shown as pictures or domain symbols are drawn in their notation (pictures are appearance only)",
            v.name.clone(),
        );
    }
    let scene = match motif_render::scene_of(
        model,
        actor,
        &view,
        &motif_pack::Images::default(),
        Some(motif_model::view::Representation::Notation),
    ) {
        Ok(s) => s,
        Err(e) => {
            report.lose(format!("the view could not be drawn: {e}"), v.name.clone());
            return Sheet {
                title: v.name.clone(),
                ..Default::default()
            };
        }
    };
    let dx = MARGIN - scene.bounds.x;
    let dy = MARGIN - scene.bounds.y;
    let objects: HashMap<&ObjectId, &ViewObject> =
        v.objects().into_iter().map(|o| (&o.id, o)).collect();
    let lines: HashMap<&ObjectId, &motif_model::view::ViewConnection> =
        v.connections().into_iter().map(|c| (&c.id, c)).collect();
    // Each shape's parent, for nesting.
    let mut parent_of: HashMap<&ObjectId, &ViewObject> = HashMap::new();
    fn walk<'a>(o: &'a ViewObject, out: &mut HashMap<&'a ObjectId, &'a ViewObject>) {
        for c in &o.children {
            out.insert(&c.id, o);
            walk(c, out);
        }
    }
    for o in &v.children {
        walk(o, &mut parent_of);
    }
    let mut ids = Ids { next: 2 };
    let mut gid: HashMap<ObjectId, i64> = HashMap::new();
    let mut sheet = Sheet {
        title: v.name.clone(),
        data: vec![(keys::ID.to_string(), v.id.to_string())],
        ..Default::default()
    };
    if let Some(vp) = &v.viewpoint {
        sheet.data.push((keys::VIEWPOINT.into(), vp.clone()));
    }
    if let Some(n) = view.notation() {
        sheet.data.push((keys::NOTATION.into(), n.to_string()));
    }
    // Relationships drawn as lines on this view.
    let drawn: HashSet<&ObjectId> = scene
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { id, .. } => lines.get(id).and_then(|l| l.relationship.as_ref()),
            _ => None,
        })
        .collect();
    for item in &scene.items {
        let Item::Box {
            id,
            rect,
            figure,
            fill,
            stroke,
            label,
            ..
        } = item
        else {
            continue;
        };
        let Some(o) = objects.get(id) else { continue };
        let g = ids.take();
        gid.insert(id.clone(), g);
        let (shape, rounded, dashed, fill) = match figure {
            Figure::Rounded => ("Rectangle", true, false, *fill),
            Figure::Junction { or } => (
                "Circle",
                false,
                false,
                Some(if *or {
                    Colour(255, 255, 255)
                } else {
                    Colour(0, 0, 0)
                }),
            ),
            Figure::C4(c4::Shape::Person)
            | Figure::C4(c4::Shape::Box)
            | Figure::C4(c4::Shape::Browser) => ("Rectangle", true, false, *fill),
            Figure::C4(c4::Shape::Cylinder) | Figure::C4(c4::Shape::Pipe) => {
                ("Cylinder", false, false, *fill)
            }
            Figure::C4(c4::Shape::Node) => ("Rectangle", false, false, None),
            Figure::C4(c4::Shape::Boundary) => ("Rectangle", false, true, None),
            Figure::Group => ("Rectangle", false, false, *fill),
            Figure::Drawn(d, dashed) => {
                use motif_render::notation::Shape as D;
                let name = match d {
                    D::Ellipse | D::Start | D::End => "Circle",
                    D::Cylinder => "Cylinder",
                    D::Cloud => "Cloud",
                    D::Diamond => "Diamond",
                    _ => "Rectangle",
                };
                (name, *d == D::Rounded, *dashed, *fill)
            }
            _ => ("Rectangle", false, false, *fill),
        };
        let holder = !o.children.is_empty() || matches!(figure, Figure::Group);
        let mut data = vec![(keys::SHAPE.to_string(), o.id.to_string())];
        let mut notes = String::new();
        match o.concept.as_ref().and_then(|c| model.get(actor, c).ok()) {
            Some(c) => {
                data.extend(concept_data(model, c, meaning.get(&c.id)));
                notes = c.documentation.clone();
                if shown.insert(c.id.clone()) {
                    report.exact += 1;
                }
                // The relationship this nesting shows, when no line does.
                if let Some(p) = parent_of.get(&o.id).and_then(|p| p.concept.as_ref()) {
                    let r = model.relationships_of(&c.id).find(|r| {
                        !drawn.contains(&r.id)
                            && r.endpoints.as_ref().is_some_and(|e| {
                                (&e.source == p && e.target == c.id)
                                    || (e.source == c.id && &e.target == p)
                            })
                    });
                    let any = model.relationships_of(&c.id).any(|r| {
                        r.endpoints.as_ref().is_some_and(|e| {
                            (&e.source == p && e.target == c.id)
                                || (e.source == c.id && &e.target == p)
                        })
                    });
                    if let Some(r) = r {
                        let e = r.endpoints.as_ref().unwrap();
                        let way = if &e.source == p {
                            "parent-child"
                        } else {
                            "child-parent"
                        };
                        data.push((keys::NESTING.into(), format!("{} {} {way}", r.id, r.ty)));
                        if shown.insert(r.id.clone()) {
                            report.exact += 1;
                        }
                    } else if !any {
                        data.push((keys::NESTING.into(), keys::NO_RELATIONSHIP.into()));
                    }
                }
            }
            None => {
                data.push((keys::TYPE.to_string(), o.ty.to_string()));
            }
        }
        let text = label.as_ref().map(|l| l.text.clone()).unwrap_or_else(|| {
            o.texts
                .get("content")
                .cloned()
                .unwrap_or_else(|| o.name.clone())
        });
        let left = label
            .as_ref()
            .is_some_and(|l| l.align == motif_render::Align::Start)
            || holder;
        sheet.shapes.push(Shape {
            id: g,
            bounds: Rect {
                x: rect.x + dx,
                y: rect.y + dy,
                w: rect.w,
                h: rect.h,
            },
            shape: shape.into(),
            rounded,
            text,
            notes,
            data,
            fill: fill.map(rgb),
            stroke: true,
            stroke_colour: Some(rgb(*stroke)),
            dashed,
            text_colour: label.as_ref().map(|l| rgb(l.colour)),
            text_size: label.as_ref().map(|l| l.size),
            align: Some(if left { Align::Left } else { Align::Centre }),
            label_for: None,
            image: false,
            group: None,
        });
    }
    for item in &scene.items {
        let Item::Line {
            id,
            points,
            stroke,
            width,
            dash,
            source_head,
            target_head,
            label,
            ..
        } = item
        else {
            continue;
        };
        let Some(l) = lines.get(id) else { continue };
        let g = ids.take();
        gid.insert(id.clone(), g);
        let mut data = vec![(keys::SHAPE.to_string(), l.id.to_string())];
        let mut notes = String::new();
        // Words Motif adds to say what an unnamed line is stay out: on the
        // way back in, a line's words become its name.
        let mut name = label
            .as_ref()
            .filter(|x| x.colour != motif_render::TYPE_INK)
            .map(|x| x.text.clone())
            .unwrap_or_default();
        match l
            .relationship
            .as_ref()
            .and_then(|r| model.get(actor, r).ok())
        {
            Some(r) => {
                data.extend(concept_data(model, r, meaning.get(&r.id)));
                notes = r.documentation.clone();
                if !r.name.is_empty() {
                    name = r.name.clone();
                }
                if shown.insert(r.id.clone()) {
                    report.exact += 1;
                }
            }
            None => data.push((keys::TYPE.to_string(), l.ty.to_string())),
        }
        let end = |e: &ObjectId| gid.get(e).copied();
        if objects.contains_key(&l.source) != objects.contains_key(&l.target)
            || (!objects.contains_key(&l.source) && !objects.contains_key(&l.target))
        {
            report.near(
                "lines to other lines are drawn loose, as OmniGraffle joins lines to shapes",
                name.clone(),
            );
        }
        sheet.lines.push(Line {
            id: g,
            tail: end(&l.source).filter(|_| objects.contains_key(&l.source)),
            head: end(&l.target).filter(|_| objects.contains_key(&l.target)),
            points: points.iter().map(|p| (p.x + dx, p.y + dy)).collect(),
            head_arrow: arrow(*target_head).into(),
            tail_arrow: arrow(*source_head).into(),
            pattern: match dash {
                Dash::Solid => 0,
                Dash::Dashed => 1,
                Dash::Dotted => 2,
            },
            colour: Some(rgb(*stroke)),
            width: Some(*width),
            data,
            notes,
            label: name,
            label_at: Some(0.5),
        });
    }
    sheet
}

/// A canvas with everything no view shows, in a grid, so the whole model
/// goes across and comes back.
fn rest_sheet(
    model: &Model,
    actor: &Actor,
    rest: &[&Concept],
    meaning: &HashMap<ObjectId, String>,
    report: &mut ExportReport,
) -> Sheet {
    let mut sheet = Sheet {
        title: "Not on any view".into(),
        ..Default::default()
    };
    let mut ids = Ids { next: 2 };
    let mut at: HashMap<ObjectId, i64> = HashMap::new();
    let mut n = 0usize;
    let mut place = |c: &Concept, sheet: &mut Sheet, ids: &mut Ids, extra: bool| -> i64 {
        let g = ids.take();
        let col = n % COLUMNS;
        let row = n / COLUMNS;
        n += 1;
        let fill = motif_render::layer_colour(model.registry(), &c.ty);
        let mut data = concept_data(model, c, meaning.get(&c.id));
        if extra {
            data.retain(|(k, _)| k == keys::ID || k == keys::TYPE);
        }
        sheet.shapes.push(Shape {
            id: g,
            bounds: Rect {
                x: MARGIN + col as f64 * CELL_W,
                y: MARGIN + row as f64 * CELL_H,
                w: 120.0,
                h: 55.0,
            },
            shape: "Rectangle".into(),
            rounded: false,
            text: if c.name.is_empty() {
                motif_render::type_words(&c.ty)
            } else {
                c.name.clone()
            },
            notes: if extra {
                String::new()
            } else {
                c.documentation.clone()
            },
            data,
            fill: Some(rgb(fill)),
            stroke: true,
            stroke_colour: Some((92, 92, 92)),
            ..Default::default()
        });
        g
    };
    for c in rest.iter().filter(|c| c.endpoints.is_none()) {
        let g = place(c, &mut sheet, &mut ids, false);
        at.insert(c.id.clone(), g);
        report.exact += 1;
    }
    for r in rest.iter().filter(|c| c.endpoints.is_some()) {
        let e = r.endpoints.as_ref().unwrap();
        let mut end = |id: &ObjectId, sheet: &mut Sheet, ids: &mut Ids| -> Option<i64> {
            if let Some(g) = at.get(id) {
                return Some(*g);
            }
            // An end drawn elsewhere: a copy here, so the line has ends.
            let c = model.get(actor, id).ok()?;
            if c.endpoints.is_some() {
                return None;
            }
            let g = place(c, sheet, ids, true);
            at.insert(id.clone(), g);
            Some(g)
        };
        let (Some(s), Some(t)) = (
            end(&e.source, &mut sheet, &mut ids),
            end(&e.target, &mut sheet, &mut ids),
        ) else {
            report.lose(
                "relationships to relationships are not drawn on the last canvas",
                r.name.clone(),
            );
            continue;
        };
        let centre = |g: i64| {
            let b = sheet.shape(g).unwrap().bounds;
            (b.x + b.w / 2.0, b.y + b.h / 2.0)
        };
        let (dash, sh, th) = motif_render::notation(
            r.ty.local_name(),
            r.attributes.get("accessType").and_then(|v| match v {
                Value::String(s) => Some(s.as_str()),
                _ => None,
            }),
            matches!(r.attributes.get("directed"), Some(Value::Boolean(true))),
        );
        let g = ids.take();
        sheet.lines.push(Line {
            id: g,
            tail: Some(s),
            head: Some(t),
            points: vec![centre(s), centre(t)],
            head_arrow: arrow(th).into(),
            tail_arrow: arrow(sh).into(),
            pattern: match dash {
                Dash::Solid => 0,
                Dash::Dashed => 1,
                Dash::Dotted => 2,
            },
            colour: Some((0, 0, 0)),
            width: Some(1.0),
            data: concept_data(model, r, meaning.get(&r.id)),
            notes: r.documentation.clone(),
            label: r.name.clone(),
            label_at: Some(0.5),
        });
        report.exact += 1;
    }
    sheet
}

/// The type a shape says it has, for tests and tools.
pub fn shape_type(s: &Shape) -> Option<TypeRef> {
    s.value(keys::TYPE).and_then(|t| TypeRef::parse(t).ok())
}
