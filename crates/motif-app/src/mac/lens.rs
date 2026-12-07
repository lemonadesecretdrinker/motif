//! Lens in the app: the exploration session, its animated layout, the
//! control bar above the canvas and the inspector's Lens blocks. The graph
//! logic lives in `motif-explore`; the picture in `motif_render::lens`.

use super::canvas::{Decor, Kind, LensOverlay};
use super::draw::{self, fill_rect, hairline, p, rect, rounded, Style, Weight};
use super::panels::Block;
use super::theme::{self, ns, Swatch};
use motif_explore::{
    place, Arrangement, BoxSize, Edge, Flow, Graph, Grow, Layer, Lens, Mode, Node, Placement,
    Session,
};
use motif_meta::Registry;
use motif_model::security::Actor;
use motif_model::{Model, ObjectId};
use motif_render::lens::Camera;
use motif_render::{Rect, Scene};
use objc2_app_kit::NSTextAlignment;
use objc2_foundation::{NSPoint, NSRect};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Element size in Lens.
pub const BOX: BoxSize = BoxSize { w: 172.0, h: 50.0 };
/// More elements than this in 3D and Lens starts with one floor in focus.
const BUSY: usize = 14;
/// Height of the control bar above the canvas.
pub const BAR_H: f64 = 114.0;
const ANIMATION: Duration = Duration::from_millis(520);

#[derive(Clone, Debug, PartialEq)]
pub enum BarAction {
    Layout(Arrangement),
    Lens(Lens),
    Grow(Grow),
    Layer(Layer),
    Trail(Node),
    Exit,
    Save,
}

pub struct LensUi {
    pub graph: Graph,
    pub session: Session,
    pub arrangement: Arrangement,
    pub target: Placement,
    from: HashMap<Node, (f64, f64)>,
    pub now: HashMap<Node, (f64, f64)>,
    started: Option<Instant>,
    /// Layers present in the model, for the layer toggles.
    pub layers: Vec<Layer>,
    pub bar_hits: Vec<(NSRect, BarAction)>,
    /// A one-off message for the inspector, such as "Saved as view".
    pub note: Option<String>,
    /// Bounds of the finished layout, kept steady while things move.
    bounds: Option<Rect>,
    registry: Registry,
    /// How the 3D picture is seen now, and where a turn is heading.
    pub camera: Camera,
    camera_from: Camera,
    camera_to: Camera,
    /// In 3D, the floor in focus; the others fade. `None` shows all.
    pub floor: Option<Layer>,
    /// Lens picks the floor until the person does.
    floor_auto: bool,
}

impl LensUi {
    pub fn new(model: &Model, actor: &Actor, centre: Option<&ObjectId>) -> Option<LensUi> {
        let graph = Graph::new(&model.query(actor), model.registry());
        let start = centre
            .and_then(|id| graph.lookup(id))
            .filter(|n| !graph.node(*n).is_relationship)
            .or_else(|| {
                // The best-connected element is a good first centre.
                (0..graph.len())
                    .filter(|n| !graph.node(*n).is_relationship)
                    .max_by_key(|n| (graph.touching(*n).len(), std::cmp::Reverse(*n)))
            })?;
        let mut layers: Vec<Layer> = (0..graph.len())
            .filter(|n| !graph.node(*n).is_relationship)
            .map(|n| graph.node(n).layer)
            .collect();
        layers.sort();
        layers.dedup();
        let session = Session::new(&graph, start);
        let mut ui = LensUi {
            graph,
            session,
            arrangement: Arrangement::Orbit,
            target: Placement::default(),
            from: HashMap::new(),
            now: HashMap::new(),
            started: None,
            layers,
            bar_hits: vec![],
            note: None,
            bounds: None,
            registry: model.registry().clone(),
            camera: Camera::FLAT,
            camera_from: Camera::FLAT,
            camera_to: Camera::TILTED,
            floor: None,
            floor_auto: true,
        };
        ui.relayout(false);
        Some(ui)
    }

    /// Lay out again and, if `animate`, move things there smoothly: elements
    /// already shown glide, new ones grow out of their neighbour.
    pub fn relayout(&mut self, animate: bool) {
        self.target = place(&self.graph, &self.session, self.arrangement, BOX);
        // Keep the centre where it was on screen, so the eye has an anchor.
        if let (Some(old), Some(new)) = (
            self.now.get(&self.session.centre).copied(),
            self.target.at.get(&self.session.centre).copied(),
        ) {
            let (dx, dy) = (old.0 - new.0, old.1 - new.1);
            for v in self.target.at.values_mut() {
                v.0 += dx;
                v.1 += dy;
            }
            for (_, y, _) in self.target.bands.iter_mut() {
                *y += dy;
            }
        }
        let mut from = HashMap::new();
        for (&n, &to) in &self.target.at {
            let start = self.now.get(&n).copied().or_else(|| {
                self.graph
                    .touching(n)
                    .iter()
                    .map(|r| self.graph.rel(*r).other(n))
                    .find_map(|o| self.now.get(&o).copied())
            });
            from.insert(n, start.unwrap_or(to));
        }
        self.from = from;
        // Going into 3D unfolds the floors out of the flat picture.
        if self.arrangement == Arrangement::Depth {
            self.camera_from = if self.camera.lift > 0.0 {
                self.camera
            } else {
                Camera::FLAT
            };
            if self.camera_to.lift == 0.0 {
                self.camera_to = Camera::TILTED;
            }
        } else {
            self.camera = Camera::FLAT;
            self.camera_from = Camera::FLAT;
        }
        self.pick_floor();
        self.bounds = None;
        // Bounds come from the finished picture. In 3D they stay put while
        // it turns, so a turn may run a little past the edge.
        self.camera = self.camera_to;
        let mut ls = self.lens_scene(&self.target.at, &self.registry);
        if self.arrangement == Arrangement::Depth {
            ls.fit_bounds();
        }
        self.bounds = Some(ls.scene.bounds);
        let depth = self.arrangement == Arrangement::Depth;
        if animate {
            self.started = Some(Instant::now());
            self.now = self.from.clone();
            self.camera = if depth {
                self.camera_from
            } else {
                Camera::FLAT
            };
        } else {
            self.started = None;
            self.now = self.target.at.clone();
            self.camera = if depth { self.camera_to } else { Camera::FLAT };
        }
    }

    /// Keep the floor in focus sensible: on a busy picture Lens starts on
    /// the busiest floor (the asked-about element's on a tie); a floor that
    /// has gone is let go.
    fn pick_floor(&mut self) {
        if self.arrangement != Arrangement::Depth {
            return;
        }
        let present = |l: Layer| self.target.levels.iter().any(|(x, _)| *x == l);
        if self.floor_auto {
            let start = match &self.session.mode {
                Mode::Impact(i) => i.start,
                Mode::Route { from, .. } => *from,
                Mode::Explore => self.session.centre,
            };
            let busy = self.session.shown.len() > BUSY && self.target.levels.len() > 1;
            let on = |l: Layer| {
                self.session
                    .shown
                    .iter()
                    .filter(|n| self.graph.node(**n).layer == l)
                    .count()
            };
            let home = self.graph.node(start).layer;
            self.floor = busy.then(|| {
                self.target
                    .levels
                    .iter()
                    .map(|(l, _)| *l)
                    .max_by_key(|l| (on(*l), *l == home))
                    .unwrap_or(home)
            });
        }
        if self.floor.is_some_and(|f| !present(f)) {
            self.floor = None;
        }
    }

    /// Bring one floor into focus, or with `None` show them all evenly.
    pub fn focus_floor(&mut self, f: Option<Layer>) {
        self.floor = f;
        self.floor_auto = false;
        self.relayout(true);
    }

    /// A click on `n` in 3D brings its floor into focus if another floor
    /// was. Returns true if the focus moved.
    pub fn follow(&mut self, n: Node) -> bool {
        let l = self.graph.node(n).layer;
        if self.arrangement != Arrangement::Depth || self.floor.map_or(true, |f| f == l) {
            return false;
        }
        self.focus_floor(Some(l));
        true
    }

    /// Advance the animation. Returns true while it is still running.
    pub fn tick(&mut self) -> bool {
        let Some(t0) = self.started else {
            return false;
        };
        let k = (t0.elapsed().as_secs_f64() / ANIMATION.as_secs_f64()).min(1.0);
        let e = if k < 0.5 {
            4.0 * k * k * k
        } else {
            1.0 - (-2.0 * k + 2.0).powi(3) / 2.0
        };
        self.now = self
            .target
            .at
            .iter()
            .map(|(n, to)| {
                let a = self.from.get(n).copied().unwrap_or(*to);
                (*n, (a.0 + (to.0 - a.0) * e, a.1 + (to.1 - a.1) * e))
            })
            .collect();
        if self.arrangement == Arrangement::Depth {
            self.camera = self.camera_from.towards(self.camera_to, e);
        }
        if k >= 1.0 {
            self.started = None;
        }
        self.started.is_some()
    }

    /// Jump to the end of any animation.
    pub fn settle(&mut self) {
        self.started = None;
        self.now = self.target.at.clone();
        if self.arrangement == Arrangement::Depth {
            self.camera = self.camera_to;
        }
    }

    /// Turn the 3D picture by a mouse drag. Returns false outside 3D.
    pub fn turn(&mut self, dx: f64, dy: f64) -> bool {
        if self.arrangement != Arrangement::Depth || self.animating() {
            return false;
        }
        self.camera = self.camera.turned(dx, dy);
        self.camera_to = self.camera;
        true
    }

    /// Set the 3D camera outright (for scripted snapshots).
    pub fn set_camera(&mut self, c: Camera) {
        self.camera = c;
        self.camera_to = c;
    }

    /// A view of what is on screen, ready for `Command::CreateView`.
    pub fn to_view(&self, name: &str) -> motif_model::view::View {
        self.session.to_view(&self.graph, &self.target, BOX, name)
    }

    pub fn animating(&self) -> bool {
        self.started.is_some()
    }

    fn build(&self, at: &HashMap<Node, (f64, f64)>, registry: &Registry) -> (Scene, LensOverlay) {
        let ls = self.lens_scene(at, registry);
        let mut scene = ls.scene;
        if let Some(b) = self.bounds {
            scene.bounds = b;
        }
        (
            scene,
            LensOverlay {
                rings: ls.rings,
                bands: ls.bands,
                nodes: ls.nodes,
                floors: ls.floors,
            },
        )
    }

    fn lens_scene(
        &self,
        at: &HashMap<Node, (f64, f64)>,
        registry: &Registry,
    ) -> motif_render::lens::LensScene {
        if self.arrangement == Arrangement::Depth {
            motif_render::lens::scene_3d(
                &self.graph,
                &self.session,
                &self.target,
                at,
                (BOX.w, BOX.h),
                registry,
                self.camera,
                self.floor,
            )
        } else {
            motif_render::lens::scene(
                &self.graph,
                &self.session,
                &self.target,
                at,
                (BOX.w, BOX.h),
                registry,
            )
        }
    }

    /// The picture as it stands now, with the app's look for each element.
    pub fn frame(&self, registry: &Registry) -> (Scene, HashMap<ObjectId, Decor>, LensOverlay) {
        let (scene, overlay) = self.build(&self.now, registry);
        let mut decor = HashMap::new();
        for &n in &self.session.shown {
            let info = self.graph.node(n);
            let local = info.ty.local_name().to_string();
            decor.insert(
                info.id.clone(),
                Decor {
                    kind: Kind::Element,
                    type_label: theme::type_label(&local),
                    swatch: theme::swatch_for(registry, &info.ty, None),
                    icon: local,
                    concept: Some(info.id.clone()),
                    view_ref: None,
                    has_children: false,
                },
            );
        }
        (scene, decor, overlay)
    }

    pub fn selected_id(&self) -> Option<ObjectId> {
        self.session.selected.map(|n| self.graph.node(n).id.clone())
    }

    pub fn find(&self, name: &str) -> Option<Node> {
        let exact = self.graph.named(name);
        if let Some(n) = exact.first() {
            return Some(*n);
        }
        let lower = motif_explore::loose(name);
        (0..self.graph.len())
            .filter(|n| {
                let i = self.graph.node(*n);
                !i.is_relationship && motif_explore::loose(&i.name).contains(&lower)
            })
            .max_by_key(|n| (self.graph.touching(*n).len(), std::cmp::Reverse(*n)))
    }

    pub fn status(&self) -> String {
        let edges = self.session.edges(&self.graph);
        let via = edges
            .iter()
            .filter(|e| matches!(e, Edge::Via { .. }))
            .count();
        let what = match &self.session.mode {
            Mode::Explore => format!(
                "Lens   ·   centred on {}",
                self.graph.node(self.session.centre).name
            ),
            Mode::Impact(i) => match i.flow {
                Flow::Downstream => format!(
                    "Lens   ·   what breaks if {} fails",
                    self.graph.node(i.start).name
                ),
                Flow::Upstream => format!(
                    "Lens   ·   what {} relies on",
                    self.graph.node(i.start).name
                ),
            },
            Mode::Route { from, to, .. } => format!(
                "Lens   ·   routes from {} to {}",
                self.graph.node(*from).name,
                self.graph.node(*to).name
            ),
        };
        let mut s = format!(
            "{what}   ·   {}   ·   {}",
            count(self.session.shown.len(), "element"),
            count(edges.len() - via, "relationship")
        );
        if via > 0 {
            s.push_str(&format!("   ·   {via} through hidden layers"));
        }
        if let (Arrangement::Depth, Some(f)) = (self.arrangement, self.floor) {
            s.push_str(&format!("   ·   {} floor in focus", f.name()));
        }
        s
    }

    /// Inspector blocks for Lens: the selected element, what can be asked
    /// of it, and the account of what is on screen.
    pub fn inspector(&self, model: &Model, actor: &Actor) -> Vec<Block> {
        let g = &self.graph;
        let s = &self.session;
        let sel = s.selected.unwrap_or(s.centre);
        let info = g.node(sel);
        let local = info.ty.local_name();
        let mut b = vec![Block::Header {
            icon: local.to_string(),
            swatch: theme::swatch_for(model.registry(), &info.ty, None),
            title: info.name.clone(),
            subtitle: format!("{} · {}", theme::type_label(local), info.layer.name()),
        }];
        let mut kinds: Vec<(String, usize)> = vec![];
        for r in g.touching(sel) {
            let k = theme::relation_label(g.rel(*r).ty.local_name()).to_lowercase();
            match kinds.iter_mut().find(|(x, _)| *x == k) {
                Some((_, c)) => *c += 1,
                None => kinds.push((k, 1)),
            }
        }
        kinds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let views = model.query(actor).views_showing(&info.id).count();
        b.push(Block::Para(format!(
            "{}. Shown on {views} view{}.",
            if kinds.is_empty() {
                "No relationships".to_string()
            } else {
                kinds
                    .iter()
                    .map(|(k, c)| format!("{c} {k}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
            if views == 1 { "" } else { "s" }
        )));
        if sel != s.centre || !matches!(s.mode, Mode::Explore) {
            b.push(Block::Button {
                label: "Centre on this".into(),
                key: "focus".into(),
                primary: true,
            });
        }
        let more = s.more(g, sel);
        if more > 0 {
            b.push(Block::Button {
                label: format!("Show {more} more around it"),
                key: "grow".into(),
                primary: false,
            });
        }
        b.push(Block::Buttons(vec![
            ("Impact if it fails".into(), "down".into()),
            ("What it relies on".into(), "up".into()),
        ]));
        if sel != s.centre {
            b.push(Block::Button {
                label: format!("Route from {}", short(&g.node(s.centre).name, 22)),
                key: "route".into(),
                primary: false,
            });
        }

        if self.arrangement == Arrangement::Depth && self.target.levels.len() > 1 {
            b.push(Block::Section("Floors".into()));
            b.push(Block::Row {
                label: "All floors".into(),
                note: if self.floor.is_none() {
                    "shown".into()
                } else {
                    String::new()
                },
                key: "floor:all".into(),
            });
            for (l, _) in &self.target.levels {
                let count = s.shown.iter().filter(|n| g.node(**n).layer == *l).count();
                b.push(Block::Row {
                    label: format!("{} floor", l.name()),
                    note: if self.floor == Some(*l) {
                        "in focus".into()
                    } else {
                        count.to_string()
                    },
                    key: format!("floor:{}", l.name()),
                });
            }
            b.push(Block::Muted(
                "Pick a floor to read it close up; the others fade. Click a faded element to move there. Drag to turn."
                    .into(),
            ));
        }
        b.push(Block::Section("Lens explains".into()));
        for para in s.explain(g, model.registry()) {
            b.push(Block::Para(para));
        }
        if let Mode::Route { routes, .. } = &s.mode {
            if routes.len() > 1 {
                b.push(Block::Buttons(vec![
                    ("Previous route".into(), "prev".into()),
                    ("Next route".into(), "next".into()),
                ]));
            }
        }
        b.push(Block::Muted(
            "Written from the query result. An agent can explain it in its own words once a model provider is linked."
                .into(),
        ));
        if let Mode::Impact(i) = &s.mode {
            let hit = i.affected(g);
            b.push(Block::Section(format!(
                "{} · {}",
                match i.flow {
                    Flow::Downstream => "Affected",
                    Flow::Upstream => "Relies on",
                },
                hit.len()
            )));
            for n in hit.iter().take(40) {
                let k = i.steps[n];
                b.push(Block::Row {
                    label: g.node(*n).name.clone(),
                    note: format!("{k} step{}", if k == 1 { "" } else { "s" }),
                    key: format!("go:{n}"),
                });
            }
        }
        b.push(Block::Section("Keep it".into()));
        b.push(Block::Button {
            label: "Save as view".into(),
            key: "save".into(),
            primary: false,
        });
        if let Some(n) = &self.note {
            b.push(Block::Muted(n.clone()));
        }
        b
    }
}

/// The app's swatch for a Lens layer.
fn swatch_of(l: Layer) -> Swatch {
    use theme::Layer as T;
    match l {
        Layer::Motivation => T::Motivation,
        Layer::Strategy => T::Strategy,
        Layer::Business => T::Business,
        Layer::Application => T::Application,
        Layer::Technology | Layer::Physical => T::Technology,
        Layer::Implementation => T::Implementation,
        Layer::Other => T::Other,
    }
    .swatch()
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>())
    }
}

// ---------------------------------------------------------------------------
// The control bar

const PAD: f64 = 14.0;

fn chip(label: &str, x: f64, y: f64, on: bool, swatch: Option<Swatch>) -> NSRect {
    let st = Style::new(
        12.0,
        Weight::Medium,
        if on { theme::INK } else { theme::INK3 },
    );
    let sw = if swatch.is_some() { 14.0 } else { 0.0 };
    let w = draw::width_of(label, st) + 20.0 + sw;
    let r = rect(x, y, w, 24.0);
    let path = rounded(r, 12.0);
    ns(if on {
        theme::ROW_SELECTED
    } else {
        theme::WHITE
    })
    .setFill();
    path.fill();
    ns(if on { theme::ACCENT } else { theme::HAIRLINE }).setStroke();
    path.setLineWidth(1.0);
    path.stroke();
    if let Some(s) = swatch {
        let dot = rounded(rect(x + 10.0, y + 7.0, 10.0, 10.0), 3.0);
        ns(if on { s.fill } else { theme::WINDOW }).setFill();
        dot.fill();
        ns(s.border).setStroke();
        dot.stroke();
    }
    draw::text(label, rect(x + 10.0 + sw, y + 4.0, w - 20.0 - sw, 16.0), st);
    r
}

fn segmented(options: &[&str], picked: usize, x: f64, y: f64) -> Vec<NSRect> {
    let st = Style::new(12.0, Weight::Medium, theme::INK).aligned(NSTextAlignment::Center);
    let widths: Vec<f64> = options
        .iter()
        .map(|o| draw::width_of(o, st) + 22.0)
        .collect();
    let total: f64 = widths.iter().sum::<f64>() + 4.0;
    let outer = rounded(rect(x, y, total, 24.0), 7.0);
    ns(theme::HAIRLINE).setFill();
    outer.fill();
    let mut out = vec![];
    let mut cx = x + 2.0;
    for (i, (o, w)) in options.iter().zip(&widths).enumerate() {
        let r = rect(cx, y + 2.0, *w, 20.0);
        if i == picked {
            let seg = rounded(r, 5.0);
            draw::fill_with_shadow(&seg, theme::WHITE, 0.12, 1.5, 0.5);
        }
        let colour = if i == picked { theme::INK } else { theme::INK2 };
        draw::text(o, rect(cx, y + 5.0, *w, 16.0), Style { colour, ..st });
        out.push(r);
        cx += w;
    }
    out
}

/// A control in the bar's lower rows.
enum Ctl {
    Seg(Vec<String>, usize, Vec<BarAction>),
    Chip(String, bool, Option<Swatch>, BarAction),
}

impl Ctl {
    fn width(&self) -> f64 {
        let st = Style::new(12.0, Weight::Medium, theme::INK);
        match self {
            Ctl::Seg(opts, ..) => {
                opts.iter()
                    .map(|o| draw::width_of(o, st) + 22.0)
                    .sum::<f64>()
                    + 4.0
            }
            Ctl::Chip(name, _, sw, _) => {
                draw::width_of(name, st) + 20.0 + if sw.is_some() { 14.0 } else { 0.0 }
            }
        }
    }

    /// Draw at `x` and return where it ends.
    fn draw(self, x: f64, y: f64, hits: &mut Vec<(NSRect, BarAction)>) -> f64 {
        match self {
            Ctl::Seg(opts, picked, acts) => {
                let refs: Vec<&str> = opts.iter().map(String::as_str).collect();
                let segs = segmented(&refs, picked, x, y);
                let end = segs.last().map(|r| r.origin.x + r.size.width).unwrap_or(x);
                hits.extend(segs.into_iter().zip(acts));
                end
            }
            Ctl::Chip(name, on, sw, act) => {
                let r = chip(&name, x, y, on, sw);
                hits.push((r, act));
                r.origin.x + r.size.width
            }
        }
    }
}

fn label_width(text: &str) -> f64 {
    draw::width_of(
        &text.to_uppercase(),
        Style::new(10.0, Weight::Semibold, theme::INK3),
    ) + 8.0
}

fn label(text: &str, x: f64, y: f64) -> f64 {
    let st = Style::new(10.0, Weight::Semibold, theme::INK3);
    let t = text.to_uppercase();
    draw::text(&t, rect(x, y + 6.0, 120.0, 14.0), st);
    x + draw::width_of(&t, st) + 8.0
}

/// Paint the bar above the canvas and record where its controls are.
pub fn paint_bar(ui: &mut LensUi, bounds: NSRect) {
    let w = bounds.size.width;
    fill_rect(bounds, theme::WINDOW);
    hairline(p(0.0, BAR_H - 0.5), p(w, BAR_H - 0.5), theme::HAIRLINE);
    let mut hits: Vec<(NSRect, BarAction)> = vec![];
    let g = &ui.graph;
    let s = &ui.session;

    // Row 1: the trail of centres, the question being asked, Save.
    let y1 = 10.0;
    let save_st = Style::new(12.0, Weight::Medium, theme::WHITE).aligned(NSTextAlignment::Center);
    let save_w = draw::width_of("Save as view", save_st) + 24.0;
    let save = rect(w - PAD - save_w, y1, save_w, 24.0);
    ns(theme::ACCENT).setFill();
    rounded(save, 7.0).fill();
    draw::text(
        "Save as view",
        rect(save.origin.x, y1 + 4.0, save_w, 16.0),
        save_st,
    );
    hits.push((save, BarAction::Save));

    let mut x = label("Trail", PAD, y1);
    let crumb_st = Style::new(12.5, Weight::Regular, theme::INK2);
    let room = save.origin.x - 16.0;
    let question = match &s.mode {
        Mode::Explore => None,
        Mode::Impact(i) => Some(match i.flow {
            Flow::Downstream => format!("What breaks if {} fails", g.node(i.start).name),
            Flow::Upstream => format!("What {} relies on", g.node(i.start).name),
        }),
        Mode::Route { from, to, .. } => Some(format!(
            "Routes from {} to {}",
            g.node(*from).name,
            g.node(*to).name
        )),
    };
    let q_room = question
        .as_ref()
        .map(|q| draw::width_of(q, Style::new(12.0, Weight::Semibold, theme::INK)) + 56.0)
        .unwrap_or(0.0);
    for (i, &n) in s.trail.iter().enumerate() {
        let current = n == s.centre && matches!(s.mode, Mode::Explore);
        let st = if current {
            Style::new(12.5, Weight::Semibold, theme::INK)
        } else {
            crumb_st
        };
        let name = short(&g.node(n).name, 24);
        let tw = draw::width_of(&name, st);
        if x + tw + 20.0 > room - q_room {
            break;
        }
        if i > 0 {
            draw::text("›", rect(x, y1 + 4.0, 10.0, 16.0), crumb_st);
            x += 14.0;
        }
        draw::text(&name, rect(x, y1 + 4.0, tw + 2.0, 16.0), st);
        hits.push((rect(x - 4.0, y1, tw + 8.0, 24.0), BarAction::Trail(n)));
        x += tw + 10.0;
    }
    if let Some(q) = question {
        let st = Style::new(12.0, Weight::Semibold, theme::INK);
        let qw = draw::width_of(&q, st);
        let r = rect(x + 8.0, y1, qw + 44.0, 24.0);
        let pill = rounded(r, 12.0);
        let edge = if matches!(s.mode, Mode::Impact(_)) {
            motif_render::lens::HOT
        } else {
            theme::ACCENT
        };
        ns(theme::WHITE).setFill();
        pill.fill();
        ns(edge).setStroke();
        pill.setLineWidth(1.2);
        pill.stroke();
        draw::text(&q, rect(r.origin.x + 12.0, y1 + 4.0, qw + 2.0, 16.0), st);
        let close = rect(r.origin.x + r.size.width - 26.0, y1 + 3.0, 18.0, 18.0);
        ns(theme::HAIRLINE).setFill();
        rounded(close, 9.0).fill();
        draw::text(
            "×",
            rect(close.origin.x, y1 + 3.0, 18.0, 16.0),
            Style::new(13.0, Weight::Medium, theme::INK2).aligned(NSTextAlignment::Center),
        );
        hits.push((close, BarAction::Exit));
    }

    // Rows 2 and 3: layout, relationship groups, direction, layers. Each
    // group moves to the next row whole when it does not fit, and layers
    // always start the last row.
    let layout = vec![Ctl::Seg(
        vec!["Orbit".into(), "Layers".into(), "3D".into()],
        match ui.arrangement {
            Arrangement::Orbit => 0,
            Arrangement::Layers => 1,
            Arrangement::Depth => 2,
        },
        vec![
            BarAction::Layout(Arrangement::Orbit),
            BarAction::Layout(Arrangement::Layers),
            BarAction::Layout(Arrangement::Depth),
        ],
    )];
    let show: Vec<Ctl> = [
        ("Dependency", Lens::DEPENDENCY),
        ("Structure", Lens::STRUCTURE),
        ("Behaviour", Lens::BEHAVIOUR),
        ("Association", Lens::ASSOCIATION),
    ]
    .into_iter()
    .map(|(name, l)| Ctl::Chip(name.into(), s.lens.contains(l), None, BarAction::Lens(l)))
    .collect();
    let grow = vec![Ctl::Seg(
        vec!["Both ways".into(), "Needs".into(), "Needed by".into()],
        match s.grow {
            Grow::Both => 0,
            Grow::Needs => 1,
            Grow::NeededBy => 2,
        },
        vec![
            BarAction::Grow(Grow::Both),
            BarAction::Grow(Grow::Needs),
            BarAction::Grow(Grow::NeededBy),
        ],
    )];
    let layers: Vec<Ctl> = ui
        .layers
        .iter()
        .map(|l| {
            Ctl::Chip(
                l.name().into(),
                !s.hidden.contains(l),
                Some(swatch_of(*l)),
                BarAction::Layer(*l),
            )
        })
        .collect();
    let groups = [
        ("Layout", layout, false),
        ("Show", show, false),
        ("Grow", grow, false),
        ("Layers", layers, true),
    ];
    let rows = [46.0, 78.0];
    let mut row = 0;
    let mut x = PAD;
    for (name, ctls, last_row) in groups {
        if last_row && row == 0 {
            row = 1;
            x = PAD;
        }
        let need = label_width(name) + ctls.iter().map(|c| c.width() + 6.0).sum::<f64>();
        if x > PAD && x + need > w - PAD && row + 1 < rows.len() {
            row += 1;
            x = PAD;
        }
        let y = rows[row];
        x = label(name, x, y);
        for c in ctls {
            if x + c.width() > w - PAD {
                break;
            }
            x = c.draw(x, y, &mut hits) + 6.0;
        }
        x += 14.0;
    }
    ui.bar_hits = hits;
}

pub fn bar_hit(ui: &LensUi, at: NSPoint) -> Option<BarAction> {
    ui.bar_hits
        .iter()
        .find(|(r, _)| {
            at.x >= r.origin.x
                && at.x <= r.origin.x + r.size.width
                && at.y >= r.origin.y
                && at.y <= r.origin.y + r.size.height
        })
        .map(|(_, a)| a.clone())
}

/// Apply a bar action. Returns a message to show, if any.
pub fn act(ui: &mut LensUi, a: BarAction) -> Option<String> {
    let g = &ui.graph;
    let s = &mut ui.session;
    let msg = match a {
        BarAction::Layout(arr) => {
            ui.arrangement = arr;
            None
        }
        BarAction::Lens(l) => {
            let next = if s.lens.contains(l) {
                lens_without(s.lens, l)
            } else {
                Some(s.lens | l)
            };
            match next {
                Some(n) => {
                    s.lens = n;
                    s.refresh(g);
                    None
                }
                None => Some("At least one kind of relationship stays shown.".into()),
            }
        }
        BarAction::Grow(d) => {
            s.grow = d;
            if matches!(s.mode, Mode::Explore) {
                s.refresh(g);
            }
            None
        }
        BarAction::Layer(l) => {
            if s.toggle_layer(g, l) {
                None
            } else {
                Some("The centre is in that layer, so it stays visible.".into())
            }
        }
        BarAction::Trail(n) => {
            s.focus(g, n);
            None
        }
        BarAction::Exit => {
            s.back_to_explore(g);
            None
        }
        BarAction::Save => return None,
    };
    ui.relayout(true);
    msg
}

fn lens_without(all: Lens, l: Lens) -> Option<Lens> {
    let parts = [
        Lens::DEPENDENCY,
        Lens::STRUCTURE,
        Lens::BEHAVIOUR,
        Lens::ASSOCIATION,
    ];
    let mut out: Option<Lens> = None;
    for p in parts {
        if all.contains(p) && p != l {
            out = Some(match out {
                Some(o) => o | p,
                None => p,
            });
        }
    }
    out
}

/// Apply an inspector button. Returns a message for the user, if any.
pub fn inspector_action(ui: &mut LensUi, key: &str) -> Option<String> {
    if let Some(f) = key.strip_prefix("floor:") {
        ui.focus_floor(Layer::parse(f));
        return None;
    }
    let g = &ui.graph;
    let s = &mut ui.session;
    let sel = s.selected.unwrap_or(s.centre);
    let msg = match key {
        "focus" => {
            s.focus(g, sel);
            None
        }
        "grow" => {
            s.grow_at(g, sel);
            None
        }
        "down" => {
            s.impact(g, sel, Flow::Downstream);
            None
        }
        "up" => {
            s.impact(g, sel, Flow::Upstream);
            None
        }
        "route" => {
            let from = s.centre;
            if s.route(g, from, sel) {
                None
            } else {
                Some(format!(
                    "No route from {} to {} with the relationships shown.",
                    g.node(from).name,
                    g.node(sel).name
                ))
            }
        }
        "prev" | "next" => {
            s.next_route(key == "next");
            None
        }
        k if k.starts_with("go:") => {
            if let Ok(n) = k[3..].parse::<Node>() {
                s.selected = Some(n);
            }
            return None;
        }
        _ => return None,
    };
    ui.relayout(true);
    msg
}
