//! C4 notation for any view.
//!
//! A view whose notation is C4 ([`motif_model::view::NOTATION_KEY`]) draws
//! each element as the C4 role it plays: a person, a software system, a
//! container (a cylinder for a data store, a pipe for a queue), a component
//! or a deployment node, with its kind and technology under its name, as
//! the C4 model writes them. Elements that are C4 already keep their type.
//! Every other element gets its role by translating the model through the
//! baseline core into the C4 language, so nested application components
//! become systems, containers and components by grain, the same way the
//! Structurizr export reads them. Like pictures, this is appearance only:
//! the model keeps its own types.

use crate::{c4_text, Colour};
use motif_meta::{Registry, TypeRef, Value};
use motif_model::security::Actor;
use motif_model::{Concept, Model, ObjectId};
use motif_translate::Translator;
use std::collections::HashMap;
use std::sync::Arc;

/// How a C4 element is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A head over a rounded body.
    Person,
    /// A rounded box: systems, containers and components.
    Box,
    /// A data store.
    Cylinder,
    /// A message queue: a cylinder on its side.
    Pipe,
    /// A web application: a box with a browser bar.
    Browser,
    /// A deployment node: a plain outline with its name at the top left.
    Node,
    /// A software system or container holding others, a group or an
    /// environment: a dashed outline with its name at the top left.
    Boundary,
}

/// The C4 role an element plays on a view.
#[derive(Clone, Debug, PartialEq)]
pub struct Role {
    /// The C4 type, e.g. `c4:Container`.
    pub ty: TypeRef,
    pub technology: Option<String>,
    pub external: bool,
}

impl Role {
    /// The shape, given whether the element holds others on the view.
    pub fn shape(&self, holds: bool) -> Shape {
        let n = self.ty.local_name();
        if self.ty.package() != motif_c4::PREFIX {
            return if holds { Shape::Boundary } else { Shape::Box };
        }
        match n {
            "DeploymentNode" | "InfrastructureNode" => Shape::Node,
            "Group" | "DeploymentEnvironment" => Shape::Boundary,
            _ if holds => Shape::Boundary,
            "Person" => Shape::Person,
            "DataStore" => Shape::Cylinder,
            "MessageQueue" => Shape::Pipe,
            "WebApplication" => Shape::Browser,
            _ => Shape::Box,
        }
    }

    /// The C4 kind in words, as the bracket under a name shows it:
    /// "Container: Rust".
    pub fn caption(&self) -> String {
        if self.ty.package() != motif_c4::PREFIX {
            // Not a C4 type: the element's own type, in words.
            return format!("[{}]", crate::type_words(&self.ty));
        }
        let kind = match self.ty.local_name() {
            "SoftwareSystem" | "SoftwareSystemInstance" => "Software System",
            "DataStore" | "MessageQueue" | "WebApplication" | "ContainerInstance" => "Container",
            "DeploymentNode" => "Deployment Node",
            "InfrastructureNode" => "Infrastructure Node",
            "DeploymentEnvironment" => "Deployment Environment",
            other => other,
        };
        let kind = kind.to_string();
        let kind = if self.external {
            format!("External {kind}")
        } else {
            kind
        };
        match &self.technology {
            Some(t) if !t.is_empty() => format!("[{kind}: {t}]"),
            _ => format!("[{kind}]"),
        }
    }

    /// The C4 model's usual colours: dark blue people, blue systems, lighter
    /// containers, lightest components, grey for anything external.
    pub fn fill(&self) -> Option<Colour> {
        if self.external {
            return Some(match self.ty.local_name() {
                "Person" => Colour(0x68, 0x68, 0x68),
                _ => Colour(0x99, 0x99, 0x99),
            });
        }
        Some(match self.ty.local_name() {
            "Person" => Colour(0x08, 0x42, 0x7b),
            "SoftwareSystem" | "SoftwareSystemInstance" => Colour(0x11, 0x68, 0xbd),
            "Container" | "DataStore" | "MessageQueue" | "WebApplication" | "ContainerInstance" => {
                Colour(0x43, 0x8d, 0xd5)
            }
            "Component" => Colour(0x85, 0xbb, 0xf0),
            "DeploymentNode" | "InfrastructureNode" | "Group" | "DeploymentEnvironment" => {
                return None
            }
            // Not a C4 type: a neutral grey box.
            _ if self.ty.package() != motif_c4::PREFIX => Colour(0xe8, 0xe8, 0xec),
            _ => return None,
        })
    }

    /// Text on the shape: white on the darker fills.
    pub fn ink(&self) -> Colour {
        match self.fill() {
            Some(c) if (c.0 as u32 + c.1 as u32 + c.2 as u32) < 450 => Colour(255, 255, 255),
            _ => Colour(0, 0, 0),
        }
    }
}

/// A registry with the core, C4 and infrastructure languages beside the
/// model's own.
pub fn registry(model: &Model) -> Arc<Registry> {
    let mut r = Registry::new();
    for p in model.registry().packages() {
        let _ = r.register(p.clone());
    }
    for p in [
        motif_core::package(),
        motif_c4::package(),
        motif_infra::package(),
        motif_infra::vcf::package(),
        motif_infra::k8s::package(),
        motif_infra::ai::package(),
        motif_sysml::package(),
        motif_uml::package(),
        motif_bpmn::package(),
    ] {
        if r.package(&p.prefix).is_none() {
            let _ = r.register(p);
        }
    }
    Arc::new(r)
}

/// A translator between ArchiMate, C4, infrastructure, VCF, SysML v2, UML
/// and BPMN.
pub fn translator(registry: Arc<Registry>) -> Translator {
    Translator::new(
        registry,
        [
            motif_archimate::mapping(),
            motif_c4::mapping(),
            motif_infra::mapping(),
            motif_infra::vcf::mapping(),
            motif_infra::k8s::mapping(),
            motif_infra::ai::mapping(),
            motif_sysml::mapping(),
            motif_uml::mapping(),
            motif_bpmn::mapping(),
        ],
    )
}

/// The C4 role of every element of the model that has one.
pub fn roles(model: &Model, actor: &Actor) -> HashMap<ObjectId, Role> {
    let mut out = HashMap::new();
    let native = |c: &Concept| c.ty.package() == motif_c4::PREFIX;
    let needs_translation = model
        .visible(actor)
        .any(|c| c.endpoints.is_none() && !native(c));
    let translated: HashMap<ObjectId, Concept> = if needs_translation {
        let tr = translator(registry(model));
        tr.translate(model, actor, motif_c4::PREFIX)
            .concepts
            .into_iter()
            .filter(|c| c.endpoints.is_none() && c.ty.package() == motif_c4::PREFIX)
            .map(|c| (c.id.clone(), c))
            .collect()
    } else {
        HashMap::new()
    };
    for c in model.visible(actor) {
        if c.endpoints.is_some() {
            continue;
        }
        let as_c4 = if native(c) {
            Some(c)
        } else {
            translated.get(&c.id)
        };
        let Some(t) = as_c4 else { continue };
        out.insert(
            c.id.clone(),
            Role {
                ty: t.ty.clone(),
                technology: text(t, "technology").or_else(|| text(c, "technology")),
                external: flag(t, "external") || flag(c, "external"),
            },
        );
    }
    out
}

/// An attribute or property, by any capitalisation of its key.
fn text(c: &Concept, key: &str) -> Option<String> {
    if let Some(Value::String(s)) = c.attributes.get(key) {
        return Some(s.clone());
    }
    c.properties
        .iter()
        .find(|p| p.key.eq_ignore_ascii_case(key))
        .map(|p| p.value.clone())
        .filter(|v| !v.is_empty())
}

fn flag(c: &Concept, key: &str) -> bool {
    match c.attributes.get(key) {
        Some(Value::Boolean(b)) => *b,
        _ => text(c, key).is_some_and(|v| v.eq_ignore_ascii_case("true")),
    }
}

/// A C4 relationship's label: what it says, then its technology in
/// brackets, as in "Reads from and writes to [SQL/TCP]".
pub fn line_text(name: &str, technology: Option<&str>) -> String {
    let words = if name.is_empty() { "Uses" } else { name };
    match technology {
        Some(t) if !t.is_empty() => format!("{words}\n[{t}]"),
        _ => words.to_string(),
    }
}

/// A relationship's technology, if it has one.
pub fn line_technology(c: &Concept) -> Option<String> {
    text(c, "technology")
}

/// What can stop a C4 view being made.
#[derive(Debug, thiserror::Error)]
pub enum C4ViewError {
    #[error("there is no C4 diagram called `{0}`")]
    NoDiagram(String),
    #[error("the model has nothing C4 can show as a {0}")]
    NoFocus(String),
    #[error(transparent)]
    Fill(#[from] motif_model::fill::FillError),
    #[error(transparent)]
    Model(#[from] motif_model::ModelError),
}

/// The model as C4: the same ids, C4 types.
pub fn as_c4(model: &Model, actor: &Actor) -> Result<Model, motif_model::ModelError> {
    let reg = registry(model);
    let tr = translator(reg.clone());
    tr.translate(model, actor, motif_c4::PREFIX)
        .into_model(reg, actor)
}

/// What a C4 diagram of this model could be about: each element that can
/// be the focus of `diagram` (a software system for a container view), as
/// (id, name). Empty for diagrams with no focus.
pub fn focus_choices(
    model: &Model,
    actor: &Actor,
    diagram: &str,
) -> Result<Vec<(ObjectId, String)>, C4ViewError> {
    let vp = motif_c4::viewpoints()
        .into_iter()
        .find(|v| v.id == diagram)
        .ok_or_else(|| C4ViewError::NoDiagram(diagram.into()))?;
    let Some(want) = vp.focus else {
        return Ok(vec![]);
    };
    let c4 = as_c4(model, actor)?;
    let reg = c4.registry();
    Ok(c4
        .visible(actor)
        .filter(|c| c.endpoints.is_none() && reg.is_a(&c.ty, &want))
        .map(|c| (c.id.clone(), c.name.clone()))
        .collect())
}

/// A new view of the model as the C4 `diagram` (`landscape`, `context`,
/// `container`, `component`, `dynamic` or `deployment`) about `focus`,
/// filled from the model and laid out top to bottom. The view shows the
/// model's own elements and relationships, drawn in C4 notation; nothing
/// in the model changes. Children sit inside their boundary, which the
/// model's own nesting relationship (composition) carries.
pub fn view(
    model: &Model,
    actor: &Actor,
    diagram: &str,
    focus: Option<&ObjectId>,
) -> Result<motif_model::view::View, C4ViewError> {
    use motif_edit::view::{new_view, put_line, put_shape, Point};
    use motif_layout::LayoutEngine;
    use motif_model::Command;

    let vp = motif_c4::viewpoints()
        .into_iter()
        .find(|v| v.id == diagram)
        .ok_or_else(|| C4ViewError::NoDiagram(diagram.into()))?;
    let c4 = as_c4(model, actor)?;
    let focus = match (focus, &vp.focus) {
        (Some(f), _) => Some(f.clone()),
        (None, None) => None,
        (None, Some(want)) => Some(
            c4.visible(actor)
                .find(|c| c.endpoints.is_none() && c4.registry().is_a(&c.ty, want))
                .map(|c| c.id.clone())
                .ok_or_else(|| C4ViewError::NoFocus(want.local_name().into()))?,
        ),
    };
    let mut filled = motif_model::fill::fill(&c4, actor, &vp, focus.as_ref())?;
    let roles = roles(model, actor);
    let person = |id: &ObjectId| roles.get(id).is_some_and(|r| r.ty.local_name() == "Person");
    // C4 diagrams show how people use systems, not how people work with
    // each other: lines between two people are left out, and a landscape
    // leaves out people who use no system.
    let ends = |rid: &ObjectId| {
        c4.get(actor, rid)
            .ok()
            .and_then(|r| r.endpoints.clone())
            .map(|e| (e.source, e.target))
    };
    filled
        .relationships
        .retain(|rid| !ends(rid).is_some_and(|(a, b)| person(&a) && person(&b)));
    if diagram == "landscape" {
        let linked: std::collections::HashSet<ObjectId> = filled
            .relationships
            .iter()
            .filter_map(ends)
            .flat_map(|(a, b)| [a, b])
            .collect();
        filled
            .outside
            .retain(|id| !person(id) || linked.contains(id));
    }
    let title = match &focus {
        Some(f) => format!("{}: {}", vp.name, model.get(actor, f)?.name),
        None => vp.name.clone(),
    };
    let (Command::CreateView(v), _) = new_view(&title, None) else {
        unreachable!("new_view makes a view")
    };
    let mut v = *v;
    v.set_notation(Some("c4"));
    v.documentation = vp.concerns.first().cloned().unwrap_or_default();

    // Each element's box is the size its C4 text needs.
    let size = |id: &ObjectId| -> (i32, i32) {
        let Ok(c) = model.get(actor, id) else {
            return (200, 110);
        };
        let Some(role) = roles.get(id) else {
            return (200, 110);
        };
        let mut text = c4_text(c, role, false);
        if role.shape(false) == Shape::Person {
            text = format!("\n\n\n{text}");
        }
        let r = crate::fit::notation(
            crate::Rect {
                x: 0.0,
                y: 0.0,
                w: 200.0,
                h: 110.0,
            },
            &text,
        );
        (r.w.ceil() as i32, r.h.ceil() as i32)
    };
    let origin = Point { x: 0.0, y: 0.0 };
    let mut shape_of: HashMap<ObjectId, ObjectId> = HashMap::new();
    let put = |v: &mut motif_model::view::View,
               id: &ObjectId,
               parent: Option<&ObjectId>,
               shape_of: &mut HashMap<ObjectId, ObjectId>| {
        if shape_of.contains_key(id) || model.get(actor, id).is_err() {
            return;
        }
        let p = parent.and_then(|p| shape_of.get(p)).cloned();
        if let Ok(s) = put_shape(v, id, origin, size(id), p.as_ref()) {
            shape_of.insert(id.clone(), s);
        }
    };
    let holds = !filled.inside.is_empty();
    // The parent boundary, the focus inside it, the focus's children inside
    // the focus, then everything around.
    if let Some(p) = &filled.parent {
        put(&mut v, p, None, &mut shape_of);
    }
    if let Some(f) = &filled.focus {
        let parent = filled.parent.as_ref().filter(|_| holds);
        put(&mut v, f, parent, &mut shape_of);
    }
    for id in &filled.inside {
        // Deep children (deployment) go inside what holds them.
        let holder = c4
            .visible(actor)
            .filter(|r| r.endpoints.as_ref().is_some_and(|e| &e.target == id))
            .filter(|r| matches!(r.ty.local_name(), "Contains" | "Deploys" | "Groups"))
            .find_map(|r| {
                let s = &r.endpoints.as_ref().unwrap().source;
                shape_of.contains_key(s).then(|| s.clone())
            });
        put(
            &mut v,
            id,
            holder.as_ref().or(filled.focus.as_ref()),
            &mut shape_of,
        );
    }
    for id in &filled.outside {
        put(&mut v, id, None, &mut shape_of);
    }
    // Lines for the model's own relationships between shown elements. A
    // relationship C4 made up (none in the model) has no line.
    for rid in &filled.relationships {
        let Ok(r) = model.get(actor, rid) else {
            continue;
        };
        let Some(e) = &r.endpoints else { continue };
        if let (Some(s), Some(t)) = (shape_of.get(&e.source), shape_of.get(&e.target)) {
            let _ = put_line(&mut v, s, t, rid);
        }
    }
    let mut opts = motif_layout::LayoutOptions::new();
    opts.insert(motif_layout::options::DIRECTION.into(), "DOWN".into());
    opts.insert(motif_layout::options::NODE_SPACING.into(), "60".into());
    opts.insert(motif_layout::options::LAYER_SPACING.into(), "90".into());
    // Room inside each boundary for its name and kind at the top left.
    opts.insert(motif_layout::options::PADDING.into(), "44".into());
    if diagram == "landscape" {
        // A landscape is read as a map, not a flow: people in a row on top,
        // then the systems in a near-square grid.
        grid(&mut v, &roles);
    } else if let Ok(p) = motif_layout::Layered.layout(&motif_layout::graph_of(&v), &opts) {
        v = motif_layout::apply(&v, &p);
    }
    Ok(v)
}

/// Lay out top-level shapes as rows: people first, then everything else,
/// in a grid about as wide as it is tall. Each row's cells are as wide as
/// its widest shape.
fn grid(v: &mut motif_model::view::View, roles: &HashMap<ObjectId, Role>) {
    use motif_model::view::Bounds;
    const GAP_X: i32 = 60;
    const GAP_Y: i32 = 70;
    let is_person = |o: &motif_model::view::ViewObject| {
        o.concept
            .as_ref()
            .and_then(|c| roles.get(c))
            .is_some_and(|r| r.ty.local_name() == "Person")
    };
    let (people, rest): (Vec<usize>, Vec<usize>) =
        (0..v.children.len()).partition(|&i| is_person(&v.children[i]));
    let size = |o: &motif_model::view::ViewObject| {
        let b = o.bounds.clone().unwrap_or_default();
        (b.width.unwrap_or(200), b.height.unwrap_or(110))
    };
    let total = people.len().max(rest.len()).max(1);
    let cols = ((total as f64 * 1.6).sqrt().ceil() as usize).clamp(1, 8);
    let cell_w = v.children.iter().map(|o| size(o).0).max().unwrap_or(200);
    let mut y = 0;
    for group in [people, rest] {
        for row in group.chunks(cols) {
            let h = row
                .iter()
                .map(|&i| size(&v.children[i]).1)
                .max()
                .unwrap_or(0);
            for (k, &i) in row.iter().enumerate() {
                let (w, hh) = size(&v.children[i]);
                v.children[i].bounds = Some(Bounds {
                    x: Some(k as i32 * (cell_w + GAP_X) + (cell_w - w) / 2),
                    y: Some(y + (h - hh) / 2),
                    width: Some(w),
                    height: Some(hh),
                });
            }
            y += h + GAP_Y;
        }
        if y > 0 {
            y += GAP_Y / 2;
        }
    }
}
