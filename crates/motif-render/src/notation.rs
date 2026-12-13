//! Drawing any view in another notation: ArchiMate (the model's own), C4,
//! SysML v2, UML 2.5, BPMN 2.0 or OmniGraffle.
//!
//! The notation is a view setting ([`motif_model::view::NOTATION_KEY`]) and
//! is appearance only: the model keeps its own types. An element gets its
//! SysML or UML look by translating the model through the baseline core
//! into that language, as C4 does ([`crate::c4`]), so each shape shows the
//! keyword of the type it maps to (`«component»`, `«part def»`). What the
//! language has no type for is a grey box naming its own type, so a view
//! never mixes notations without saying so.
//!
//! OmniGraffle has no types of its own: a drawing read from OmniGraffle
//! keeps each shape's and line's look (shape, corners, dashes, arrow heads)
//! as `graffle:*` features on the view, and the OmniGraffle notation draws
//! them that way again. Views made in Motif get OmniGraffle's plain look:
//! white boxes and filled arrow heads.

use crate::{Colour, Dash, Head, Point, Rect};
use motif_meta::TypeRef;
use motif_model::security::Actor;
use motif_model::view::{View, ViewConnection, ViewObject};
use motif_model::{Concept, Model, ObjectId};
use std::collections::HashMap;

/// The notations a view can be drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Notation {
    /// The model's own language (ArchiMate for an Archi model).
    Own,
    C4,
    SysML,
    Uml,
    Bpmn,
    Graffle,
}

impl Notation {
    pub const ALL: [Notation; 6] = [
        Notation::Own,
        Notation::C4,
        Notation::SysML,
        Notation::Uml,
        Notation::Bpmn,
        Notation::Graffle,
    ];

    /// The notation a view is saved with.
    pub fn of(view: &View) -> Notation {
        view.notation().map_or(Notation::Own, Notation::parse)
    }

    /// From the saved value; anything unknown is the model's own.
    pub fn parse(s: &str) -> Notation {
        match s.to_ascii_lowercase().as_str() {
            "c4" => Notation::C4,
            "sysml" => Notation::SysML,
            "uml" => Notation::Uml,
            "bpmn" => Notation::Bpmn,
            "graffle" | "omnigraffle" => Notation::Graffle,
            _ => Notation::Own,
        }
    }

    /// The value saved on the view: `None` for the model's own.
    pub fn key(self) -> Option<&'static str> {
        match self {
            Notation::Own => None,
            Notation::C4 => Some("c4"),
            Notation::SysML => Some("sysml"),
            Notation::Uml => Some("uml"),
            Notation::Bpmn => Some("bpmn"),
            Notation::Graffle => Some("graffle"),
        }
    }

    /// The name in menus.
    pub fn label(self) -> &'static str {
        match self {
            Notation::Own => "ArchiMate",
            Notation::C4 => "C4",
            Notation::SysML => "SysML v2",
            Notation::Uml => "UML",
            Notation::Bpmn => "BPMN",
            Notation::Graffle => "OmniGraffle",
        }
    }

    /// The language package whose types the notation shows.
    fn language(self) -> Option<&'static str> {
        match self {
            Notation::SysML => Some(motif_sysml::PREFIX),
            Notation::Uml => Some(motif_uml::PREFIX),
            Notation::Bpmn => Some(motif_bpmn::PREFIX),
            _ => None,
        }
    }

    /// Whether [`roles`] and [`line_roles`] draw this notation (C4 and the
    /// model's own are drawn elsewhere).
    pub fn drawn_here(self) -> bool {
        matches!(
            self,
            Notation::SysML | Notation::Uml | Notation::Bpmn | Notation::Graffle
        )
    }
}

/// A figure a notation draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Box,
    Rounded,
    /// A box with UML's component icon at its top right.
    Component,
    /// A three-dimensional box.
    Node,
    /// A stick figure with the name under it.
    Stick,
    Ellipse,
    /// A folder with a tab: packages.
    Folder,
    /// A small filled circle: where an activity starts.
    Start,
    /// A ringed circle: where an activity ends.
    End,
    Diamond,
    /// A box with a folded corner.
    Note,
    Cylinder,
    Cloud,
    /// BPMN task: a rounded box with its kind's marker at its top left.
    Task(TaskMark),
    /// BPMN collapsed sub-process: a rounded box with a [+] at its foot.
    SubProcess,
    /// BPMN call activity: a rounded box with a thick border.
    CallActivity,
    /// BPMN event: a circle with its trigger's marker; name under it.
    Event(Ring, Mark),
    /// BPMN gateway: a diamond with its kind's marker; name under it.
    Gateway(GateMark),
    /// BPMN data object: a page with a folded corner; name under it.
    Page,
    /// BPMN data store: a small cylinder; name under it.
    Store,
    /// BPMN message: an envelope; name under it.
    Envelope,
    /// BPMN pool or lane: a box with a band under its name.
    Pool,
}

/// The marker on a BPMN task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TaskMark {
    None,
    User,
    Service,
    Send,
    Receive,
    Manual,
    Script,
    Rule,
}

/// A BPMN event's ring: thin (start), double (intermediate), thick (end).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ring {
    Start,
    Intermediate,
    End,
}

/// What sets off (or is thrown by) a BPMN event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    None,
    Message,
    Timer,
    Signal,
    Error,
    Escalation,
    Conditional,
    Terminate,
}

/// The marker in a BPMN gateway.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GateMark {
    /// No marker: exclusive, drawn plain.
    None,
    Exclusive,
    Parallel,
    Inclusive,
    EventBased,
    Complex,
}

impl Shape {
    /// Shapes whose name goes under them, not inside.
    pub fn name_below(self) -> bool {
        matches!(
            self,
            Shape::Stick
                | Shape::Start
                | Shape::End
                | Shape::Event(..)
                | Shape::Gateway(_)
                | Shape::Page
                | Shape::Store
                | Shape::Envelope
        )
    }
}

/// How an element is drawn in a notation.
#[derive(Clone, Debug, PartialEq)]
pub struct Role {
    /// The type the notation shows, e.g. `uml:Component`.
    pub ty: TypeRef,
    /// The keyword in guillemets over the name, or "" for none.
    pub keyword: String,
    pub shape: Shape,
    pub fill: Colour,
    pub stroke: Colour,
    pub ink: Colour,
    pub dashed: bool,
}

/// How a line is drawn in a notation.
#[derive(Clone, Debug, PartialEq)]
pub struct LineRole {
    pub dash: Dash,
    pub source_head: Head,
    pub target_head: Head,
    /// The keyword in guillemets on the line, or "".
    pub keyword: String,
    pub colour: Colour,
    pub width: f64,
}

/// Each element's and relationship's type in a language, by id.
pub struct Translated {
    pub language: &'static str,
    concepts: HashMap<ObjectId, Concept>,
}

/// Translate the model into the notation's language, once per drawing.
pub fn translate(model: &Model, actor: &Actor, notation: Notation) -> Option<Translated> {
    let language = notation.language()?;
    let tr = crate::c4::translator(crate::c4::registry(model));
    let concepts = tr
        .translate(model, actor, language)
        .concepts
        .into_iter()
        .filter(|c| c.ty.package() == language)
        .map(|c| (c.id.clone(), c))
        .collect();
    Some(Translated { language, concepts })
}

const WHITE: Colour = Colour(255, 255, 255);
const BLACK: Colour = Colour(0, 0, 0);
const GREY_FILL: Colour = Colour(0xe8, 0xe8, 0xec);
const GREY_INK: Colour = Colour(0x55, 0x55, 0x5c);

/// An element's role in SysML or UML, or in OmniGraffle from the shape's
/// saved look.
pub fn role(
    notation: Notation,
    translated: Option<&Translated>,
    c: &Concept,
    o: &ViewObject,
) -> Option<Role> {
    if c.endpoints.is_some() {
        return None;
    }
    match notation {
        Notation::Graffle => Some(graffle_role(c, o)),
        Notation::SysML | Notation::Uml | Notation::Bpmn => {
            let t = translated?;
            let own = (c.ty.package() == t.language).then_some(c);
            let as_lang = own.or_else(|| t.concepts.get(&c.id));
            Some(match as_lang {
                Some(x) if notation == Notation::Bpmn => bpmn_role(x),
                Some(x) => language_role(notation, &x.ty),
                None => Role {
                    ty: c.ty.clone(),
                    keyword: crate::type_words(&c.ty),
                    shape: Shape::Box,
                    fill: GREY_FILL,
                    stroke: Colour(0x88, 0x88, 0x90),
                    ink: GREY_INK,
                    dashed: false,
                },
            })
        }
        _ => None,
    }
}

fn language_role(notation: Notation, ty: &TypeRef) -> Role {
    let (keyword, shape) = match notation {
        Notation::Uml => {
            let (k, s) = motif_uml::notation(ty).unwrap_or(("", motif_uml::Shape::Box));
            let shape = match s {
                motif_uml::Shape::Box => Shape::Box,
                motif_uml::Shape::Component => Shape::Component,
                motif_uml::Shape::Node => Shape::Node,
                motif_uml::Shape::Stick => Shape::Stick,
                motif_uml::Shape::Ellipse => Shape::Ellipse,
                motif_uml::Shape::Rounded => Shape::Rounded,
                motif_uml::Shape::Folder => Shape::Folder,
                motif_uml::Shape::Start => Shape::Start,
                motif_uml::Shape::End => Shape::End,
                motif_uml::Shape::Diamond => Shape::Diamond,
                motif_uml::Shape::Note => Shape::Note,
            };
            // The component icon says «component»; UML shows one or the
            // other.
            let k = if shape == Shape::Component { "" } else { k };
            (k.to_string(), shape)
        }
        _ => {
            let k = motif_sysml::keyword(ty).unwrap_or("");
            let n = ty.local_name();
            // SysML v2 draws definitions and usages as boxes; usages of
            // actions and states have rounded corners, as in SysML v1.
            let shape = match n {
                "DecisionNode" | "MergeNode" => Shape::Diamond,
                "ForkNode" | "JoinNode" => Shape::Box,
                "Package" => Shape::Folder,
                "ActionUsage" | "AcceptActionUsage" | "StateUsage" | "ActionDefinition"
                | "StateDefinition" => Shape::Rounded,
                _ => Shape::Box,
            };
            let k = match n {
                // A decision says what it is by its shape.
                "DecisionNode" | "MergeNode" | "ForkNode" | "JoinNode" => "",
                _ => k,
            };
            (k.to_string(), shape)
        }
    };
    let fill = match shape {
        Shape::Start | Shape::End => BLACK,
        Shape::Note => Colour(0xfb, 0xf7, 0xdc),
        _ => WHITE,
    };
    Role {
        ty: ty.clone(),
        keyword,
        shape,
        fill,
        stroke: BLACK,
        ink: BLACK,
        dashed: false,
    }
}

fn attr<'a>(c: &'a Concept, key: &str) -> &'a str {
    match c.attributes.get(key) {
        Some(motif_meta::Value::String(s)) => s.as_str(),
        _ => "",
    }
}

/// How BPMN draws an element: by its type and, for tasks, events and
/// gateways, by its kind (`taskType`, `trigger`, `gatewayType`).
fn bpmn_role(c: &Concept) -> Role {
    let shape = match c.ty.local_name() {
        "Task" => Shape::Task(match attr(c, "taskType") {
            "user" => TaskMark::User,
            "service" => TaskMark::Service,
            "send" => TaskMark::Send,
            "receive" => TaskMark::Receive,
            "manual" => TaskMark::Manual,
            "script" => TaskMark::Script,
            "businessRule" => TaskMark::Rule,
            _ => TaskMark::None,
        }),
        "SubProcess" => Shape::SubProcess,
        "CallActivity" => Shape::CallActivity,
        "Process" => Shape::Rounded,
        e @ ("StartEvent" | "IntermediateEvent" | "EndEvent") => {
            let ring = match e {
                "StartEvent" => Ring::Start,
                "EndEvent" => Ring::End,
                _ => Ring::Intermediate,
            };
            Shape::Event(ring, event_mark(attr(c, "trigger")))
        }
        "Gateway" => Shape::Gateway(match attr(c, "gatewayType") {
            "exclusive" => GateMark::Exclusive,
            "parallel" => GateMark::Parallel,
            "inclusive" => GateMark::Inclusive,
            "eventBased" => GateMark::EventBased,
            "complex" => GateMark::Complex,
            _ => GateMark::None,
        }),
        "DataObject" => Shape::Page,
        "DataStore" => Shape::Store,
        "Message" => Shape::Envelope,
        "Participant" | "Lane" => Shape::Pool,
        _ => Shape::Box,
    };
    Role {
        ty: c.ty.clone(),
        keyword: String::new(),
        shape,
        fill: WHITE,
        stroke: BLACK,
        ink: BLACK,
        dashed: false,
    }
}

/// A BPMN event trigger as its marker.
pub fn event_mark(trigger: &str) -> Mark {
    match trigger {
        "message" => Mark::Message,
        "timer" => Mark::Timer,
        "signal" => Mark::Signal,
        "error" => Mark::Error,
        "escalation" => Mark::Escalation,
        "conditional" => Mark::Conditional,
        "terminate" => Mark::Terminate,
        _ => Mark::None,
    }
}

/// Feature keys an OmniGraffle import keeps each shape's look in.
pub mod keys {
    /// OmniGraffle's shape name: `Rectangle`, `Circle`, `Cylinder`...
    pub const SHAPE: &str = "graffle:shape";
    /// "true" when the rectangle has rounded corners.
    pub const ROUNDED: &str = "graffle:rounded";
    /// "true" for a dashed outline.
    pub const DASHED: &str = "graffle:dashed";
    /// OmniGraffle's arrow name at a line's target (`FilledArrow`).
    pub const HEAD: &str = "graffle:head";
    /// OmniGraffle's arrow name at a line's source.
    pub const TAIL: &str = "graffle:tail";
    /// 0 solid, 1 dashed, 2 dotted.
    pub const PATTERN: &str = "graffle:pattern";
}

fn feature<'a>(features: &'a [motif_model::Property], key: &str) -> Option<&'a str> {
    features
        .iter()
        .find(|p| p.key == key)
        .map(|p| p.value.as_str())
}

fn graffle_role(c: &Concept, o: &ViewObject) -> Role {
    let f = &o.features;
    let rounded = feature(f, keys::ROUNDED) == Some("true");
    let shape = match feature(f, keys::SHAPE).unwrap_or("Rectangle") {
        "Circle" | "Ellipse" => Shape::Ellipse,
        "Cylinder" => Shape::Cylinder,
        "Cloud" => Shape::Cloud,
        "Diamond" => Shape::Diamond,
        "NoteShape" | "Note" => Shape::Note,
        _ if rounded => Shape::Rounded,
        _ => Shape::Box,
    };
    // Colours come from the drawing only on shapes read from OmniGraffle;
    // anything else gets OmniGraffle's plain white box.
    let from_drawing = f.iter().any(|p| p.key.starts_with("graffle:"));
    let colour = |k: &str| {
        o.style
            .get(k)
            .filter(|_| from_drawing)
            .and_then(|c| Colour::parse(c))
    };
    Role {
        ty: c.ty.clone(),
        keyword: String::new(),
        shape,
        fill: colour("fillColor").unwrap_or(WHITE),
        stroke: colour("lineColor").unwrap_or(BLACK),
        ink: colour("fontColor").unwrap_or(BLACK),
        dashed: feature(f, keys::DASHED) == Some("true"),
    }
}

/// OmniGraffle's arrow names as heads.
pub fn graffle_head(name: &str) -> Head {
    match name {
        "FilledArrow" | "SharpArrow" | "FilledDoubleArrow" => Head::FilledArrow,
        "StickArrow" | "Arrow" | "DoubleArrow" | "OpenArrow" => Head::OpenArrow,
        "UMLInheritance" | "Triangle" | "HollowArrow" => Head::HollowTriangle,
        "FilledDiamond" => Head::FilledDiamond,
        "Diamond" => Head::HollowDiamond,
        "FilledBall" | "FilledCircle" => Head::Dot,
        "Ball" | "Circle" => Head::Circle,
        _ => Head::None,
    }
}

/// A line's look in SysML, UML or OmniGraffle. `reversed` says the line's
/// type in the language runs the other way from the line as drawn, so its
/// heads swap ends.
pub fn line_role(
    notation: Notation,
    translated: Option<&Translated>,
    rel: Option<&Concept>,
    l: &ViewConnection,
) -> Option<LineRole> {
    let plain = |dash, target_head| LineRole {
        dash,
        source_head: Head::None,
        target_head,
        keyword: String::new(),
        colour: BLACK,
        width: 1.0,
    };
    match notation {
        Notation::Graffle => {
            let f = &l.features;
            let saved = feature(f, keys::HEAD).is_some() || feature(f, keys::TAIL).is_some();
            let dash = match feature(f, keys::PATTERN) {
                Some("1") => Dash::Dashed,
                Some("2") => Dash::Dotted,
                _ if rel.is_none() && !saved => Dash::Dashed,
                _ => Dash::Solid,
            };
            let colour = l
                .style
                .get("lineColor")
                .filter(|_| saved)
                .and_then(|c| Colour::parse(c))
                .unwrap_or(BLACK);
            Some(LineRole {
                dash,
                source_head: feature(f, keys::TAIL).map_or(Head::None, graffle_head),
                target_head: if saved {
                    feature(f, keys::HEAD).map_or(Head::None, graffle_head)
                } else if rel.is_some() {
                    Head::FilledArrow
                } else {
                    Head::None
                },
                keyword: String::new(),
                colour,
                width: l
                    .style
                    .get("lineWidth")
                    .and_then(|w| w.parse().ok())
                    .unwrap_or(1.0),
            })
        }
        Notation::SysML | Notation::Uml | Notation::Bpmn => {
            let Some(rel) = rel else {
                return Some(plain(Dash::Dashed, Head::None));
            };
            let t = translated?;
            let own = (rel.ty.package() == t.language).then_some(rel);
            let Some(x) = own.or_else(|| t.concepts.get(&rel.id)) else {
                // Nothing in the language: a plain line naming its type.
                let mut p = plain(Dash::Solid, Head::None);
                p.keyword = crate::type_words(&rel.ty);
                p.colour = GREY_INK;
                return Some(p);
            };
            let reversed = match (&rel.endpoints, &x.endpoints) {
                (Some(a), Some(b)) => a.source != b.source,
                _ => false,
            };
            let mut r = language_line(notation, &x.ty);
            if reversed {
                std::mem::swap(&mut r.source_head, &mut r.target_head);
            }
            Some(r)
        }
        _ => None,
    }
}

fn language_line(notation: Notation, ty: &TypeRef) -> LineRole {
    let n = ty.local_name();
    let (dash, source_head, target_head, keyword) = match notation {
        Notation::Bpmn => match n {
            "SequenceFlow" => (Dash::Solid, Head::None, Head::FilledArrow, ""),
            // A small open circle where it leaves, an open triangle where
            // it arrives.
            "MessageFlow" => (Dash::Dashed, Head::Circle, Head::HollowTriangle, ""),
            "DataInputAssociation" | "DataOutputAssociation" => {
                (Dash::Dotted, Head::None, Head::OpenArrow, "")
            }
            _ => (Dash::Dotted, Head::None, Head::None, ""),
        },
        Notation::Uml => {
            let k = motif_uml::line_keyword(ty).unwrap_or("");
            match n {
                // The diamond is at the whole, which is the source here.
                "Composition" => (Dash::Solid, Head::FilledDiamond, Head::None, k),
                "Aggregation" => (Dash::Solid, Head::HollowDiamond, Head::None, k),
                "Generalization" => (Dash::Solid, Head::None, Head::HollowTriangle, k),
                "Realization" => (Dash::Dashed, Head::None, Head::HollowTriangle, k),
                "Dependency" | "Usage" | "Deployment" | "Manifestation" | "Include" | "Extend" => {
                    (Dash::Dashed, Head::None, Head::OpenArrow, k)
                }
                "ControlFlow" | "ObjectFlow" | "Transition" => {
                    (Dash::Solid, Head::None, Head::OpenArrow, k)
                }
                _ => (Dash::Solid, Head::None, Head::None, k),
            }
        }
        _ => match n {
            "OwnedMember" => (Dash::Solid, Head::FilledDiamond, Head::None, ""),
            "ReferenceMember" => (Dash::Solid, Head::HollowDiamond, Head::None, ""),
            "Specialization" => (Dash::Solid, Head::None, Head::HollowTriangle, ""),
            "FeatureTyping" => (Dash::Dashed, Head::None, Head::HollowTriangle, ""),
            "Perform" => (Dash::Dashed, Head::None, Head::OpenArrow, "perform"),
            "Exhibit" => (Dash::Dashed, Head::None, Head::OpenArrow, "exhibit"),
            "Satisfy" => (Dash::Dashed, Head::None, Head::OpenArrow, "satisfy"),
            "Verify" => (Dash::Dashed, Head::None, Head::OpenArrow, "verify"),
            "Allocation" => (Dash::Dashed, Head::None, Head::OpenArrow, "allocate"),
            "Dependency" => (Dash::Dashed, Head::None, Head::OpenArrow, ""),
            "Succession" => (Dash::Solid, Head::None, Head::OpenArrow, ""),
            "FlowConnection" => (Dash::Solid, Head::None, Head::FilledArrow, "flow"),
            _ => (Dash::Solid, Head::None, Head::None, ""),
        },
    };
    LineRole {
        dash,
        source_head,
        target_head,
        keyword: keyword.to_string(),
        colour: BLACK,
        width: 1.0,
    }
}

/// What a shape says: its keyword in guillemets over its name.
pub fn text(c: &Concept, role: &Role) -> String {
    let name = c.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if role.keyword.is_empty() {
        name
    } else {
        format!("«{}»\n{name}", role.keyword)
    }
}

/// What a line says: its keyword, then its name.
pub fn line_text(name: &str, role: &LineRole) -> String {
    match (role.keyword.is_empty(), name.is_empty()) {
        (true, _) => name.to_string(),
        (false, true) => format!("«{}»", role.keyword),
        (false, false) => format!("«{}»\n{name}", role.keyword),
    }
}

/// Each shape's role and text, by shape id, for a view in this notation.
pub fn shape_roles(
    model: &Model,
    actor: &Actor,
    v: &View,
    notation: Notation,
    translated: Option<&Translated>,
) -> HashMap<ObjectId, (Role, String)> {
    fn walk(
        model: &Model,
        actor: &Actor,
        objs: &[ViewObject],
        notation: Notation,
        translated: Option<&Translated>,
        out: &mut HashMap<ObjectId, (Role, String)>,
    ) {
        for o in objs {
            walk(model, actor, &o.children, notation, translated, out);
            let Some(c) = o.concept.as_ref().and_then(|id| model.get(actor, id).ok()) else {
                continue;
            };
            let Some(mut r) = role(notation, translated, c, o) else {
                continue;
            };
            // A shape that holds others is a frame: a box with its keyword
            // and name on one line at its top left.
            let holds = o.children.iter().any(|ch| ch.concept.is_some());
            if holds {
                r.shape = match r.shape {
                    Shape::Stick
                    | Shape::Ellipse
                    | Shape::Start
                    | Shape::End
                    | Shape::Diamond
                    | Shape::Event(..)
                    | Shape::Gateway(_)
                    | Shape::Page
                    | Shape::Store
                    | Shape::Envelope => Shape::Box,
                    // An expanded sub-process.
                    Shape::Task(_) | Shape::SubProcess | Shape::CallActivity => Shape::Rounded,
                    Shape::Cloud | Shape::Note | Shape::Cylinder => Shape::Rounded,
                    s => s,
                };
                if matches!(r.fill, BLACK) {
                    r.fill = WHITE;
                }
            }
            let mut t = text(c, &r);
            if holds {
                t = t.replacen('\n', " ", 1);
            }
            if r.shape == Shape::Stick {
                t = format!("{}\n\n\n{t}", crate::fit::TALLER);
            }
            out.insert(o.id.clone(), (r, t));
        }
    }
    let mut out = HashMap::new();
    if notation.drawn_here() {
        walk(model, actor, &v.children, notation, translated, &mut out);
    }
    out
}

/// One step of an outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Move(Point),
    Line(Point),
    /// A cubic curve: two control points, then the end.
    Curve(Point, Point, Point),
    Close,
}

/// A part of a figure: filled with the shape's fill (or with its stroke
/// colour when `ink`), or only stroked.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub steps: Vec<Step>,
    pub filled: bool,
    /// Filled with the stroke colour (a start node's dot).
    pub ink: bool,
}

/// How far a cubic's control points go to draw a quarter ellipse.
const K: f64 = 0.552_284_75;

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn ellipse(c: Point, rx: f64, ry: f64) -> Vec<Step> {
    let (x, y) = (c.x, c.y);
    vec![
        Step::Move(p(x + rx, y)),
        Step::Curve(p(x + rx, y + K * ry), p(x + K * rx, y + ry), p(x, y + ry)),
        Step::Curve(p(x - K * rx, y + ry), p(x - rx, y + K * ry), p(x - rx, y)),
        Step::Curve(p(x - rx, y - K * ry), p(x - K * rx, y - ry), p(x, y - ry)),
        Step::Curve(p(x + K * rx, y - ry), p(x + rx, y - K * ry), p(x + rx, y)),
        Step::Close,
    ]
}

fn rect(r: &Rect) -> Vec<Step> {
    vec![
        Step::Move(p(r.x, r.y)),
        Step::Line(p(r.x + r.w, r.y)),
        Step::Line(p(r.x + r.w, r.y + r.h)),
        Step::Line(p(r.x, r.y + r.h)),
        Step::Close,
    ]
}

fn rounded(r: &Rect, rad: f64) -> Vec<Step> {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0);
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let k = rad * (1.0 - K);
    vec![
        Step::Move(p(x0 + rad, y0)),
        Step::Line(p(x1 - rad, y0)),
        Step::Curve(p(x1 - k, y0), p(x1, y0 + k), p(x1, y0 + rad)),
        Step::Line(p(x1, y1 - rad)),
        Step::Curve(p(x1, y1 - k), p(x1 - k, y1), p(x1 - rad, y1)),
        Step::Line(p(x0 + rad, y1)),
        Step::Curve(p(x0 + k, y1), p(x0, y1 - k), p(x0, y1 - rad)),
        Step::Line(p(x0, y0 + rad)),
        Step::Curve(p(x0, y0 + k), p(x0 + k, y0), p(x0 + rad, y0)),
        Step::Close,
    ]
}

fn part(steps: Vec<Step>, filled: bool) -> Part {
    Part {
        steps,
        filled,
        ink: false,
    }
}

/// The parts that draw a shape in its box, back to front.
pub fn outline(shape: Shape, r: &Rect) -> Vec<Part> {
    if let Some(parts) = bpmn_outline(shape, r) {
        return parts;
    }
    let c = p(r.x + r.w / 2.0, r.y + r.h / 2.0);
    match shape {
        Shape::Box => vec![part(rect(r), true)],
        Shape::Rounded => vec![part(rounded(r, 10.0), true)],
        Shape::Component => {
            // UML's component icon: a box with two small tabs on its left.
            let (w, h) = (14.0, 16.0);
            let x = r.x + r.w - w - 8.0;
            let y = r.y + 6.0;
            let icon = Rect { x, y, w, h };
            let tab = |ty: f64| Rect {
                x: x - 4.0,
                y: ty,
                w: 8.0,
                h: 4.0,
            };
            vec![
                part(rect(r), true),
                part(rect(&icon), true),
                part(rect(&tab(y + 3.0)), true),
                part(rect(&tab(y + 9.0)), true),
            ]
        }
        Shape::Node => {
            let d = (r.w.min(r.h) * 0.12).clamp(6.0, 14.0);
            let front = Rect {
                x: r.x,
                y: r.y + d,
                w: r.w - d,
                h: r.h - d,
            };
            let top = vec![
                Step::Move(p(r.x, r.y + d)),
                Step::Line(p(r.x + d, r.y)),
                Step::Line(p(r.x + r.w, r.y)),
                Step::Line(p(r.x + r.w - d, r.y + d)),
                Step::Close,
            ];
            let side = vec![
                Step::Move(p(r.x + r.w - d, r.y + d)),
                Step::Line(p(r.x + r.w, r.y)),
                Step::Line(p(r.x + r.w, r.y + r.h - d)),
                Step::Line(p(r.x + r.w - d, r.y + r.h)),
                Step::Close,
            ];
            vec![part(top, true), part(side, true), part(rect(&front), true)]
        }
        Shape::Stick => {
            // A stick figure in the top of the box; the name is under it.
            let h = (r.h - 20.0).clamp(24.0, 60.0);
            let head = h * 0.16;
            let cx = c.x;
            let y0 = r.y + 2.0;
            let neck = y0 + 2.0 * head;
            let hip = y0 + h * 0.62;
            let foot = y0 + h;
            let arm = y0 + h * 0.38;
            let span = h * 0.3;
            vec![
                part(ellipse(p(cx, y0 + head), head, head), true),
                part(
                    vec![
                        Step::Move(p(cx, neck)),
                        Step::Line(p(cx, hip)),
                        Step::Move(p(cx - span, arm)),
                        Step::Line(p(cx + span, arm)),
                        Step::Move(p(cx - span * 0.8, foot)),
                        Step::Line(p(cx, hip)),
                        Step::Line(p(cx + span * 0.8, foot)),
                    ],
                    false,
                ),
            ]
        }
        Shape::Ellipse => vec![part(ellipse(c, r.w / 2.0, r.h / 2.0), true)],
        Shape::Folder => {
            let tab_w = (r.w * 0.4).min(80.0);
            let tab_h = 12.0_f64.min(r.h / 3.0);
            let tab = Rect {
                x: r.x,
                y: r.y,
                w: tab_w,
                h: tab_h,
            };
            let body = Rect {
                x: r.x,
                y: r.y + tab_h,
                w: r.w,
                h: r.h - tab_h,
            };
            vec![part(rect(&tab), true), part(rect(&body), true)]
        }
        Shape::Start | Shape::End => {
            let rad = (r.w.min(r.h - 18.0) / 2.0).clamp(6.0, 11.0);
            let at = p(c.x, r.y + rad + 2.0);
            let mut parts = vec![];
            if shape == Shape::End {
                parts.push(Part {
                    steps: ellipse(at, rad, rad),
                    filled: true,
                    ink: false,
                });
                parts.push(Part {
                    steps: ellipse(at, rad * 0.6, rad * 0.6),
                    filled: true,
                    ink: true,
                });
            } else {
                parts.push(Part {
                    steps: ellipse(at, rad, rad),
                    filled: true,
                    ink: true,
                });
            }
            parts
        }
        Shape::Diamond => vec![part(
            vec![
                Step::Move(p(c.x, r.y)),
                Step::Line(p(r.x + r.w, c.y)),
                Step::Line(p(c.x, r.y + r.h)),
                Step::Line(p(r.x, c.y)),
                Step::Close,
            ],
            true,
        )],
        Shape::Note => {
            let f = 10.0_f64.min(r.w).min(r.h);
            vec![
                part(
                    vec![
                        Step::Move(p(r.x, r.y)),
                        Step::Line(p(r.x + r.w - f, r.y)),
                        Step::Line(p(r.x + r.w, r.y + f)),
                        Step::Line(p(r.x + r.w, r.y + r.h)),
                        Step::Line(p(r.x, r.y + r.h)),
                        Step::Close,
                    ],
                    true,
                ),
                part(
                    vec![
                        Step::Move(p(r.x + r.w - f, r.y)),
                        Step::Line(p(r.x + r.w - f, r.y + f)),
                        Step::Line(p(r.x + r.w, r.y + f)),
                    ],
                    false,
                ),
            ]
        }
        Shape::Cylinder => {
            let e = (r.h * 0.12).clamp(6.0, 14.0);
            let rx = r.w / 2.0;
            let top = p(c.x, r.y + e);
            let bottom = p(c.x, r.y + r.h - e);
            let mut body = vec![Step::Move(p(r.x, top.y)), Step::Line(p(r.x, bottom.y))];
            // The lower half of the bottom ellipse, left to right.
            body.push(Step::Curve(
                p(r.x, bottom.y + K * e),
                p(c.x - K * rx, bottom.y + e),
                p(c.x, bottom.y + e),
            ));
            body.push(Step::Curve(
                p(c.x + K * rx, bottom.y + e),
                p(r.x + r.w, bottom.y + K * e),
                p(r.x + r.w, bottom.y),
            ));
            body.push(Step::Line(p(r.x + r.w, top.y)));
            body.push(Step::Close);
            vec![part(body, true), part(ellipse(top, rx, e), true)]
        }
        Shape::Task(_)
        | Shape::SubProcess
        | Shape::CallActivity
        | Shape::Event(..)
        | Shape::Gateway(_)
        | Shape::Page
        | Shape::Store
        | Shape::Envelope
        | Shape::Pool => unreachable!("drawn by bpmn_outline"),
        Shape::Cloud => {
            // Puffs round an ellipse: one filled shape of overlapping
            // circles, then the outline of each puff's outer edge.
            let mut parts = vec![];
            let n = 8;
            let (rx, ry) = (r.w / 2.0 * 0.72, r.h / 2.0 * 0.62);
            let puff = (r.w.min(r.h) * 0.24).max(8.0);
            for i in 0..n {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                let at = p(c.x + rx * a.cos(), c.y + ry * a.sin());
                parts.push(part(ellipse(at, puff * 1.1, puff), true));
            }
            parts.push(Part {
                steps: ellipse(c, rx, ry),
                filled: true,
                ink: false,
            });
            // Fill the middle again with no outline, so inner puff edges
            // don't show.
            parts.push(Part {
                steps: ellipse(c, rx * 1.05, ry * 1.12),
                filled: true,
                ink: false,
            });
            parts
        }
    }
}

fn ink(steps: Vec<Step>) -> Part {
    Part {
        steps,
        filled: true,
        ink: true,
    }
}

fn lines(segments: &[(Point, Point)]) -> Part {
    let mut steps = vec![];
    for (a, b) in segments {
        steps.push(Step::Move(*a));
        steps.push(Step::Line(*b));
    }
    part(steps, false)
}

fn poly(points: &[Point]) -> Vec<Step> {
    let mut steps = vec![Step::Move(points[0])];
    steps.extend(points[1..].iter().map(|q| Step::Line(*q)));
    steps.push(Step::Close);
    steps
}

/// A small figure's box at the top middle of `r`, leaving room for the
/// name under it.
fn top_middle(r: &Rect, w: f64, h: f64) -> Rect {
    // Shrink to fit, keeping the figure's proportions.
    let k = (r.w / w).min((r.h - 16.0).max(h * 0.6) / h).min(1.0);
    let (w, h) = (w * k, h * k);
    Rect {
        x: r.x + (r.w - w) / 2.0,
        y: r.y + 2.0,
        w,
        h,
    }
}

/// An envelope in `b`: its body, then its flap.
fn envelope(b: &Rect, throwing: bool) -> Vec<Part> {
    let body = rect(b);
    let flap = vec![
        Step::Move(p(b.x, b.y)),
        Step::Line(p(b.x + b.w / 2.0, b.y + b.h * 0.55)),
        Step::Line(p(b.x + b.w, b.y)),
    ];
    if throwing {
        vec![ink(body), part(flap, true)]
    } else {
        vec![part(body, true), part(flap, false)]
    }
}

/// A BPMN task's marker in a small box at the activity's top left.
fn task_mark(mark: TaskMark, r: &Rect) -> Vec<Part> {
    let m = Rect {
        x: r.x + 6.0,
        y: r.y + 5.0,
        w: 14.0,
        h: 14.0,
    };
    let c = p(m.x + 7.0, m.y + 7.0);
    match mark {
        TaskMark::None => vec![],
        TaskMark::User => vec![
            // Head and shoulders.
            part(ellipse(p(c.x, m.y + 4.0), 3.5, 3.5), true),
            part(
                vec![
                    Step::Move(p(m.x + 1.0, m.y + m.h)),
                    Step::Curve(
                        p(m.x + 1.0, m.y + 8.0),
                        p(m.x + m.w - 1.0, m.y + 8.0),
                        p(m.x + m.w - 1.0, m.y + m.h),
                    ),
                    Step::Close,
                ],
                true,
            ),
        ],
        TaskMark::Service => {
            // A cog: a ring with eight teeth.
            let mut teeth = vec![];
            for i in 0..8 {
                let a = i as f64 / 8.0 * std::f64::consts::TAU;
                let (dx, dy) = (a.cos(), a.sin());
                teeth.push((
                    p(c.x + dx * 4.5, c.y + dy * 4.5),
                    p(c.x + dx * 7.0, c.y + dy * 7.0),
                ));
            }
            vec![
                lines(&teeth),
                part(ellipse(c, 5.0, 5.0), true),
                part(ellipse(c, 2.0, 2.0), true),
            ]
        }
        TaskMark::Send | TaskMark::Receive => {
            let b = Rect {
                x: m.x,
                y: m.y + 2.0,
                w: 15.0,
                h: 10.0,
            };
            envelope(&b, mark == TaskMark::Send)
        }
        TaskMark::Manual => vec![
            // A flat hand: a palm and three fingers.
            part(
                rect(&Rect {
                    x: m.x,
                    y: m.y + 6.0,
                    w: 6.0,
                    h: 7.0,
                }),
                true,
            ),
            lines(&[
                (p(m.x + 6.0, m.y + 6.0), p(m.x + m.w, m.y + 6.0)),
                (p(m.x + 6.0, m.y + 8.5), p(m.x + m.w, m.y + 8.5)),
                (p(m.x + 6.0, m.y + 11.0), p(m.x + m.w - 2.0, m.y + 11.0)),
            ]),
        ],
        TaskMark::Script => vec![
            part(
                rect(&Rect {
                    x: m.x + 1.0,
                    y: m.y,
                    w: 12.0,
                    h: 14.0,
                }),
                true,
            ),
            lines(&[
                (p(m.x + 3.5, m.y + 4.0), p(m.x + 10.5, m.y + 4.0)),
                (p(m.x + 3.5, m.y + 7.0), p(m.x + 10.5, m.y + 7.0)),
                (p(m.x + 3.5, m.y + 10.0), p(m.x + 10.5, m.y + 10.0)),
            ]),
        ],
        TaskMark::Rule => vec![
            // A table with a header row.
            part(
                rect(&Rect {
                    x: m.x,
                    y: m.y + 2.0,
                    w: 15.0,
                    h: 11.0,
                }),
                true,
            ),
            ink(rect(&Rect {
                x: m.x,
                y: m.y + 2.0,
                w: 15.0,
                h: 3.0,
            })),
            lines(&[
                (p(m.x, m.y + 9.0), p(m.x + 15.0, m.y + 9.0)),
                (p(m.x + 5.0, m.y + 5.0), p(m.x + 5.0, m.y + 13.0)),
            ]),
        ],
    }
}

/// A BPMN event's marker inside a circle of radius `rad` at `c`. End
/// events throw, so their markers are filled.
fn event_mark_parts(mark: Mark, c: Point, rad: f64, throwing: bool) -> Vec<Part> {
    let s = rad * 0.55;
    let fill = |steps: Vec<Step>| {
        if throwing {
            ink(steps)
        } else {
            part(steps, true)
        }
    };
    match mark {
        Mark::None => vec![],
        Mark::Message => {
            let b = Rect {
                x: c.x - s,
                y: c.y - s * 0.65,
                w: 2.0 * s,
                h: 1.3 * s,
            };
            envelope(&b, throwing)
        }
        Mark::Timer => {
            let mut ticks = vec![];
            for i in 0..12 {
                let a = i as f64 / 12.0 * std::f64::consts::TAU;
                let (dx, dy) = (a.cos(), a.sin());
                ticks.push((
                    p(c.x + dx * s * 0.8, c.y + dy * s * 0.8),
                    p(c.x + dx * s, c.y + dy * s),
                ));
            }
            ticks.push((c, p(c.x, c.y - s * 0.7)));
            ticks.push((c, p(c.x + s * 0.5, c.y)));
            vec![part(ellipse(c, s * 1.05, s * 1.05), true), lines(&ticks)]
        }
        Mark::Signal => vec![fill(poly(&[
            p(c.x, c.y - s),
            p(c.x + s * 0.95, c.y + s * 0.65),
            p(c.x - s * 0.95, c.y + s * 0.65),
        ]))],
        Mark::Error => vec![fill(poly(&[
            p(c.x - s * 0.8, c.y + s * 0.8),
            p(c.x - s * 0.35, c.y - s * 0.8),
            p(c.x + s * 0.15, c.y + s * 0.1),
            p(c.x + s * 0.8, c.y - s * 0.8),
            p(c.x + s * 0.35, c.y + s * 0.8),
            p(c.x - s * 0.15, c.y - s * 0.1),
        ]))],
        Mark::Escalation => vec![fill(poly(&[
            p(c.x, c.y - s),
            p(c.x + s * 0.7, c.y + s * 0.8),
            p(c.x, c.y + s * 0.2),
            p(c.x - s * 0.7, c.y + s * 0.8),
        ]))],
        Mark::Conditional => {
            let b = Rect {
                x: c.x - s * 0.7,
                y: c.y - s * 0.85,
                w: s * 1.4,
                h: s * 1.7,
            };
            let mut ls = vec![];
            for i in 1..=4 {
                let y = b.y + b.h * i as f64 / 5.0;
                ls.push((p(b.x + 2.0, y), p(b.x + b.w - 2.0, y)));
            }
            vec![part(rect(&b), true), lines(&ls)]
        }
        Mark::Terminate => vec![ink(ellipse(c, rad * 0.62, rad * 0.62))],
    }
}

/// The size BPMN draws a small figure at (as BPMN tools do), for shapes
/// whose name goes under them.
pub fn figure_size(shape: Shape) -> Option<(f64, f64)> {
    Some(match shape {
        Shape::Event(..) => (36.0, 36.0),
        Shape::Gateway(_) => (50.0, 50.0),
        Shape::Page => (36.0, 50.0),
        Shape::Store => (50.0, 50.0),
        Shape::Envelope => (40.0, 26.0),
        _ => return None,
    })
}

/// Where a small BPMN figure is drawn in its shape's box: at the top
/// middle, its name under it. Lines join the figure, not the box.
pub fn figure_box(shape: Shape, r: &Rect) -> Option<Rect> {
    let (w, h) = figure_size(shape)?;
    Some(top_middle(r, w, h))
}

/// Where BPMN draws a small figure of a BPMN type (`StartEvent`,
/// `Gateway`, `DataObject`...) in a shape's box: what BPMN tools store as
/// its bounds.
pub fn bpmn_figure(ty: &str, r: &Rect) -> Option<Rect> {
    let shape = match ty {
        "StartEvent" | "IntermediateEvent" | "EndEvent" => Shape::Event(Ring::Start, Mark::None),
        "Gateway" => Shape::Gateway(GateMark::None),
        "DataObject" => Shape::Page,
        "DataStore" => Shape::Store,
        "Message" => Shape::Envelope,
        _ => return None,
    };
    figure_box(shape, r)
}

fn bpmn_outline(shape: Shape, r: &Rect) -> Option<Vec<Part>> {
    let c = p(r.x + r.w / 2.0, r.y + r.h / 2.0);
    Some(match shape {
        Shape::Task(mark) => {
            let mut v = vec![part(rounded(r, 10.0), true)];
            v.extend(task_mark(mark, r));
            v
        }
        Shape::SubProcess => {
            let b = Rect {
                x: c.x - 7.0,
                y: r.y + r.h - 16.0,
                w: 14.0,
                h: 14.0,
            };
            vec![
                part(rounded(r, 10.0), true),
                part(rect(&b), true),
                lines(&[
                    (p(b.x + 3.0, b.y + 7.0), p(b.x + 11.0, b.y + 7.0)),
                    (p(b.x + 7.0, b.y + 3.0), p(b.x + 7.0, b.y + 11.0)),
                ]),
            ]
        }
        Shape::CallActivity => {
            // A thick border: the outer box in ink, the inner in the fill.
            let inner = Rect {
                x: r.x + 3.0,
                y: r.y + 3.0,
                w: r.w - 6.0,
                h: r.h - 6.0,
            };
            vec![ink(rounded(r, 10.0)), part(rounded(&inner, 8.0), true)]
        }
        Shape::Event(ring, mark) => {
            let b = top_middle(r, 36.0, 36.0);
            let rad = b.w.min(b.h) / 2.0;
            let at = p(c.x, b.y + rad);
            let mut v = match ring {
                Ring::Start => vec![part(ellipse(at, rad, rad), true)],
                Ring::Intermediate => vec![
                    part(ellipse(at, rad, rad), true),
                    part(ellipse(at, rad - 3.0, rad - 3.0), false),
                ],
                Ring::End => vec![
                    ink(ellipse(at, rad, rad)),
                    part(ellipse(at, rad - 3.0, rad - 3.0), true),
                ],
            };
            v.extend(event_mark_parts(mark, at, rad, ring == Ring::End));
            v
        }
        Shape::Gateway(mark) => {
            let b = top_middle(r, 50.0, 50.0);
            let d = b.w.min(b.h) / 2.0;
            let at = p(c.x, b.y + d);
            let mut v = vec![part(
                poly(&[
                    p(at.x, at.y - d),
                    p(at.x + d, at.y),
                    p(at.x, at.y + d),
                    p(at.x - d, at.y),
                ]),
                true,
            )];
            let s = d * 0.42;
            let bar = |a: f64| {
                let (dx, dy) = (a.cos() * s, a.sin() * s);
                let w = s * 0.18;
                let (nx, ny) = (-a.sin() * w, a.cos() * w);
                ink(poly(&[
                    p(at.x - dx + nx, at.y - dy + ny),
                    p(at.x + dx + nx, at.y + dy + ny),
                    p(at.x + dx - nx, at.y + dy - ny),
                    p(at.x - dx - nx, at.y - dy - ny),
                ]))
            };
            use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
            match mark {
                GateMark::None => {}
                GateMark::Exclusive => {
                    v.push(bar(FRAC_PI_4));
                    v.push(bar(-FRAC_PI_4));
                }
                GateMark::Parallel => {
                    v.push(bar(0.0));
                    v.push(bar(FRAC_PI_2));
                }
                GateMark::Complex => {
                    v.push(bar(0.0));
                    v.push(bar(FRAC_PI_2));
                    v.push(bar(FRAC_PI_4));
                    v.push(bar(-FRAC_PI_4));
                }
                GateMark::Inclusive => {
                    v.push(ink(ellipse(at, s * 1.05, s * 1.05)));
                    v.push(part(ellipse(at, s * 0.7, s * 0.7), true));
                }
                GateMark::EventBased => {
                    v.push(part(ellipse(at, s * 1.15, s * 1.15), false));
                    v.push(part(ellipse(at, s * 0.95, s * 0.95), false));
                    let k = s * 0.55;
                    let pts: Vec<Point> = (0..5)
                        .map(|i| {
                            let a = -FRAC_PI_2 + i as f64 / 5.0 * std::f64::consts::TAU;
                            p(at.x + a.cos() * k, at.y + a.sin() * k)
                        })
                        .collect();
                    v.push(part(poly(&pts), false));
                }
            }
            v
        }
        Shape::Page => {
            let b = top_middle(r, 36.0, 50.0);
            let f = 8.0;
            vec![
                part(
                    poly(&[
                        p(b.x, b.y),
                        p(b.x + b.w - f, b.y),
                        p(b.x + b.w, b.y + f),
                        p(b.x + b.w, b.y + b.h),
                        p(b.x, b.y + b.h),
                    ]),
                    true,
                ),
                part(
                    vec![
                        Step::Move(p(b.x + b.w - f, b.y)),
                        Step::Line(p(b.x + b.w - f, b.y + f)),
                        Step::Line(p(b.x + b.w, b.y + f)),
                    ],
                    false,
                ),
            ]
        }
        Shape::Store => {
            let b = top_middle(r, 50.0, 50.0);
            let mut v = outline(Shape::Cylinder, &b);
            // The second rim BPMN draws under the lid.
            let e = (b.h * 0.12).clamp(6.0, 14.0);
            let (rx, y) = (b.w / 2.0, b.y + e + 5.0);
            let mid = b.x + rx;
            v.push(part(
                vec![
                    Step::Move(p(b.x, y)),
                    Step::Curve(p(b.x, y + K * e), p(mid - K * rx, y + e), p(mid, y + e)),
                    Step::Curve(
                        p(mid + K * rx, y + e),
                        p(b.x + b.w, y + K * e),
                        p(b.x + b.w, y),
                    ),
                ],
                false,
            ));
            v
        }
        Shape::Envelope => envelope(&top_middle(r, 40.0, 26.0), false),
        Shape::Pool => {
            let band = 22.0_f64.min(r.h / 2.0);
            vec![
                part(rect(r), true),
                lines(&[(p(r.x, r.y + band), p(r.x + r.w, r.y + band))]),
            ]
        }
        _ => return None,
    })
}

/// Whether a part is drawn without its outline (the cloud's middle).
pub fn unstroked(shape: Shape, index: usize, count: usize) -> bool {
    shape == Shape::Cloud && index + 2 >= count
}
