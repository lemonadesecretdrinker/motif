//! Lens pictures: a [`Session`] laid out by a [`Placement`] as an ordinary
//! [`Scene`] (so the app canvas and SVG export draw it like any view), plus
//! what only Lens shows: "+N" badges, impact halos, orbit rings and layer
//! bands. In 3D ([`project`]), layers become floors seen in perspective.

use crate::{n, notation, Align, Colour, Dash, Figure, Head, Item, Label, Point, Rect, Scene};
use motif_explore::{session::ends, Edge, Graph, Layer, Mode, Node, Placement, Session};
use motif_meta::Registry;
use motif_model::ObjectId;
use std::collections::HashMap;
use std::fmt::Write;

pub const INK: Colour = Colour(0x1D, 0x1D, 0x1F);
pub const LINE: Colour = Colour(0x55, 0x55, 0x5B);
pub const ACCENT: Colour = Colour(0x0A, 0x66, 0xD8);
pub const HOT: Colour = Colour(0xD9, 0x48, 0x0F);
pub const WARM: Colour = Colour(0xE8, 0xA3, 0x3D);
pub const COOL: Colour = Colour(0x6A, 0x8F, 0xD8);
pub const FADED: Colour = Colour(0xCF, 0xCF, 0xD6);
pub const GHOST: Colour = Colour(0x9A, 0x9A, 0xA5);

/// One shown element.
#[derive(Clone, Debug, PartialEq)]
pub struct LensNode {
    pub node: Node,
    pub id: ObjectId,
    pub rect: Rect,
    /// Elements one more step out that are not shown yet.
    pub more: usize,
    /// Impact distance colour, if this picture is an impact.
    pub halo: Option<Colour>,
    /// Steps from the start of an impact.
    pub steps: Option<usize>,
    pub centre: bool,
    pub dim: bool,
}

impl LensNode {
    /// The "+N" badge's centre and radius.
    pub fn badge(&self) -> (Point, f64) {
        (
            Point {
                // Just above the top-right corner, clear of the type icon.
                x: self.rect.x + self.rect.w + 2.0,
                y: self.rect.y - 11.0,
            },
            10.0,
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LensScene {
    pub scene: Scene,
    pub nodes: Vec<LensNode>,
    /// Orbit rings: centre, x radius, y radius.
    pub rings: Vec<(Point, f64, f64)>,
    /// Layer bands and their names.
    pub bands: Vec<(Rect, String)>,
    /// In 3D, each layer's floor as a four-cornered outline, farthest
    /// first.
    pub floors: Vec<(Vec<Point>, Layer)>,
}

impl LensScene {
    /// The shown element under a point, if any.
    pub fn node_at(&self, p: Point) -> Option<&LensNode> {
        self.nodes.iter().rev().find(|n| {
            let r = n.rect;
            p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h
        })
    }

    /// The element whose "+N" badge is under a point, if any.
    pub fn badge_at(&self, p: Point) -> Option<&LensNode> {
        self.nodes.iter().rev().find(|n| {
            let (c, r) = n.badge();
            n.more > 0 && (p.x - c.x).powi(2) + (p.y - c.y).powi(2) <= (r + 3.0).powi(2)
        })
    }
}

/// Lay a session out for drawing. `at` overrides the placement's centres
/// (the app passes positions part-way through an animation).
pub fn scene(
    g: &Graph,
    s: &Session,
    placement: &Placement,
    at: &HashMap<Node, (f64, f64)>,
    size: (f64, f64),
    registry: &Registry,
) -> LensScene {
    scene_in(g, s, placement, at, size, registry, None)
}

/// The 3D picture: `at` gives each element's place on its floor, as for
/// [`scene`], and `camera` how it is seen.
pub fn scene_3d(
    g: &Graph,
    s: &Session,
    placement: &Placement,
    at: &HashMap<Node, (f64, f64)>,
    size: (f64, f64),
    registry: &Registry,
    camera: Camera,
) -> LensScene {
    let p = project(g, s, placement, at, size, camera);
    scene_in(g, s, placement, &p.at.clone(), size, registry, Some(&p))
}

fn scene_in(
    g: &Graph,
    s: &Session,
    placement: &Placement,
    at: &HashMap<Node, (f64, f64)>,
    size: (f64, f64),
    registry: &Registry,
    depth: Option<&Projected>,
) -> LensScene {
    let (w, h) = size;
    let pos = |n: Node| at.get(&n).or(placement.at.get(&n)).copied();
    let scale = |n: Node| depth.and_then(|d| d.scale.get(&n)).copied().unwrap_or(1.0);
    let holds = |n: Node| placement.size.contains_key(&n);
    // Each box keeps its place and grows taller until its name fits. A box
    // that holds others is the size the layout made it.
    let rect_of = |n: Node| {
        let k = scale(n);
        pos(n).map(|(x, y)| {
            let (bw, bh) = placement.size.get(&n).copied().unwrap_or((w, h));
            let r = Rect {
                x: x - bw / 2.0,
                y: y - bh / 2.0,
                w: bw,
                h: bh,
            };
            let r = if holds(n) {
                r
            } else {
                crate::fit::taller(r, &g.node(n).name)
            };
            let c = r.centre();
            Rect {
                x: c.x - r.w * k / 2.0,
                y: c.y - r.h * k / 2.0,
                w: r.w * k,
                h: r.h * k,
            }
        })
    };
    let highlighted = s.highlighted();
    let on_route = s.on_route();
    let impact = match &s.mode {
        Mode::Impact(i) => Some(i),
        _ => None,
    };
    let mut items = vec![];

    // Lines first, so boxes sit on top.
    let edges = s.edges(g);
    let mut pair_count: HashMap<(Node, Node), usize> = HashMap::new();
    // Manhattan lines go round the boxes they do not join (flat only).
    let mut router = (s.manhattan && depth.is_none()).then(crate::route::Router::new);
    let all_rects: Vec<(Node, Rect)> = s
        .shown
        .iter()
        .filter_map(|n| rect_of(*n).map(|r| (*n, r)))
        .collect();
    let mut routed: HashMap<ObjectId, (Rect, Rect)> = HashMap::new();
    // Short lines first: they take the straight runs.
    let mut edges = edges;
    if router.is_some() {
        let span = |e: &Edge| {
            let (a, b) = ends(g, e);
            match (rect_of(a), rect_of(b)) {
                (Some(p), Some(q)) => {
                    let (p, q) = (p.centre(), q.centre());
                    (p.x - q.x).abs() + (p.y - q.y).abs()
                }
                _ => f64::MAX,
            }
        };
        edges.sort_by(|a, b| span(a).total_cmp(&span(b)));
    }
    let within = |n: Node, of: Node| {
        let mut cur = placement.parent.get(&n);
        while let Some(&c) = cur {
            if c == of {
                return true;
            }
            cur = placement.parent.get(&c);
        }
        false
    };
    for e in &edges {
        let (a, b) = ends(g, e);
        // Nesting says it already, as in Archi.
        if placement.nested_pair(a, b) {
            continue;
        }
        let (Some(ra), Some(rb)) = (rect_of(a), rect_of(b)) else {
            continue;
        };
        let key = (a.min(b), a.max(b));
        let k = *pair_count.entry(key).and_modify(|c| *c += 1).or_insert(0);
        let bend = if k == 0 {
            0.0
        } else {
            (if k % 2 == 1 { 1.0 } else { -1.0 }) * k.div_ceil(2) as f64 * 22.0
        };
        let (ca, cb) = (ra.centre(), rb.centre());
        let (dx, dy) = (cb.x - ca.x, cb.y - ca.y);
        let d = (dx * dx + dy * dy).sqrt().max(1.0);
        let mid = Point {
            x: (ca.x + cb.x) / 2.0 - dy / d * bend,
            y: (ca.y + cb.y) / 2.0 + dx / d * bend,
        };
        let straight = if bend == 0.0 {
            vec![ra.edge_towards(cb), rb.edge_towards(ca)]
        } else {
            vec![ra.edge_towards(mid), mid, rb.edge_towards(mid)]
        };
        let manhattan = router.as_mut().and_then(|router| {
            // Avoid every box but the two ends, what holds them and what
            // they hold.
            let avoid: Vec<Rect> = all_rects
                .iter()
                .filter(|(n, _)| {
                    *n != a
                        && *n != b
                        && !within(a, *n)
                        && !within(b, *n)
                        && !within(*n, a)
                        && !within(*n, b)
                })
                .map(|(_, r)| *r)
                .collect();
            router.route(
                crate::route::End::Rect(ra),
                crate::route::End::Rect(rb),
                &avoid,
            )
        });
        let points = match manhattan {
            Some(p) => {
                let id = match e {
                    Edge::Direct(r) => g.rel(*r).id.clone(),
                    Edge::Via { a, b, .. } => {
                        ObjectId(format!("via:{}:{}", g.node(*a).id, g.node(*b).id))
                    }
                };
                routed.insert(id, (ra, rb));
                p
            }
            None => straight,
        };
        match e {
            Edge::Direct(r) => {
                let rel = g.rel(*r);
                let (dash, sh, th) = notation(rel.ty.local_name(), rel.access.as_deref(), false);
                let lit = highlighted.contains(r);
                let (stroke, width) = match (&s.mode, lit) {
                    (Mode::Explore, _) => (LINE, 1.0),
                    (Mode::Impact(_), true) => (HOT, 2.0),
                    (Mode::Route { .. }, true) => (ACCENT, 2.2),
                    _ => (FADED, 1.0),
                };
                // Lines are drawn from the relationship's source to its
                // target, so the ArchiMate ends sit on the right sides.
                let points = if rel.source == a {
                    points
                } else {
                    points.into_iter().rev().collect()
                };
                items.push(Item::Line {
                    id: rel.id.clone(),
                    points,
                    stroke,
                    width,
                    dash,
                    source_head: sh,
                    target_head: th,
                    label: None,
                    label_at: None,
                    ends: [None, None],
                });
            }
            Edge::Via { a, b, through } => {
                let names: Vec<&str> = through.iter().map(|t| g.node(*t).name.as_str()).collect();
                items.push(Item::Line {
                    id: ObjectId(format!("via:{}:{}", g.node(*a).id, g.node(*b).id)),
                    points,
                    stroke: GHOST,
                    width: 1.4,
                    dash: Dash::Dotted,
                    source_head: Head::None,
                    target_head: Head::None,
                    label: Some(Label {
                        text: format!("via {}", names.join(", ")),
                        colour: GHOST,
                        size: 10.0,
                        align: Align::Centre,
                        position: Align::Centre,
                    }),
                    label_at: None,
                    ends: [None, None],
                });
            }
        }
    }

    if router.is_some() {
        // Lines sharing a stretch are pulled apart so each can be followed.
        let shapes: Vec<Rect> = all_rects.iter().map(|(_, r)| *r).collect();
        let mut nudged: Vec<crate::route::Nudged> = vec![];
        for i in items.iter_mut() {
            if let Item::Line { id, points, .. } = i {
                if let Some(&(ra, rb)) = routed.get(id) {
                    // Lines run source to target; the ends follow suit.
                    let first = points.first().copied();
                    let (src, tgt) = match first {
                        Some(p) if near(rb, p) && !near(ra, p) => (rb, ra),
                        _ => (ra, rb),
                    };
                    nudged.push(crate::route::Nudged {
                        points,
                        source: Some(src),
                        target: Some(tgt),
                        fixed: false,
                    });
                }
            }
        }
        crate::route::nudge(&mut nudged, &shapes);
    }

    let mut nodes = vec![];
    // Farthest first, so nearer elements cover them; flat, holders first
    // so what they hold sits on top.
    let order: Vec<Node> = match depth {
        Some(d) => d.order.clone(),
        None => {
            let mut o: Vec<Node> = s.shown.iter().copied().collect();
            o.sort_by_key(|n| placement.depth_of(*n));
            o
        }
    };
    for n in order {
        let Some(r) = rect_of(n) else { continue };
        let info = g.node(n);
        let behaviour = registry.is_a(&info.ty, &motif_archimate::t("BehaviorElement"))
            || info.ty.local_name().ends_with("Service");
        let steps = impact.and_then(|i| i.steps.get(&n).copied());
        let halo = steps.map(|d| match d {
            0 => INK,
            1 => HOT,
            2 => WARM,
            _ => COOL,
        });
        let dim = on_route.as_ref().is_some_and(|set| !set.contains(&n));
        items.push(Item::Box {
            id: info.id.clone(),
            rect: r,
            figure: if behaviour {
                Figure::Rounded
            } else {
                Figure::Rectangle
            },
            fill: Some(crate::layer_colour(registry, &info.ty)),
            stroke: if n == s.centre {
                INK
            } else {
                Colour(0x9A, 0x9A, 0xA5)
            },
            shows: info.ty.clone(),
            look: crate::Look::Figure,
            label: Some(Label {
                text: info.name.clone(),
                colour: INK,
                // A holder's name is one line over what it holds: smaller
                // type if it must, never over its contents.
                size: if holds(n) {
                    let fits = (r.w - 16.0) / (info.name.chars().count().max(1) as f64 * 0.58);
                    fits.clamp(9.0, 12.0) * scale(n)
                } else {
                    12.0 * scale(n)
                },
                align: Align::Centre,
                position: if holds(n) {
                    Align::Start
                } else {
                    Align::Centre
                },
            }),
        });
        nodes.push(LensNode {
            node: n,
            id: info.id.clone(),
            rect: r,
            more: s.more(g, n),
            halo,
            steps,
            centre: n == s.centre,
            dim,
        });
    }

    let origin = pos(s.centre).unwrap_or((0.0, 0.0));
    if let Some(d) = depth {
        return LensScene {
            scene: Scene {
                title: format!("Lens: {}", g.node(s.centre).name),
                bounds: d.bounds,
                items,
            },
            nodes,
            rings: vec![],
            bands: vec![],
            floors: d.floors.clone(),
        };
    }
    let rings = if matches!(s.mode, Mode::Route { .. }) {
        vec![]
    } else {
        placement
            .rings
            .iter()
            .map(|(rx, ry)| {
                (
                    Point {
                        x: origin.0,
                        y: origin.1,
                    },
                    *rx,
                    *ry,
                )
            })
            .collect()
    };
    let mut bounds = crate::extent(&items);
    for (c, rx, ry) in &rings {
        bounds = union(
            bounds,
            Rect {
                x: c.x - rx - 20.0,
                y: c.y - ry - 20.0,
                w: 2.0 * rx + 40.0,
                h: 2.0 * ry + 40.0,
            },
        );
    }
    let bands: Vec<(Rect, String)> =
        if placement.bands.is_empty() || matches!(s.mode, Mode::Route { .. }) {
            vec![]
        } else {
            let left = bounds.x - 110.0;
            let width = bounds.w + 140.0;
            placement
                .bands
                .iter()
                .map(|(l, y, bh)| {
                    (
                        Rect {
                            x: left,
                            y: y - bh / 2.0,
                            w: width,
                            h: *bh,
                        },
                        l.name().to_string(),
                    )
                })
                .collect()
        };
    for (r, _) in &bands {
        bounds = union(bounds, *r);
    }
    // Room for badges and the via labels.
    bounds = Rect {
        x: bounds.x - 16.0,
        y: bounds.y - 24.0,
        w: bounds.w + 32.0,
        h: bounds.h + 40.0,
    };
    LensScene {
        scene: Scene {
            title: format!("Lens: {}", g.node(s.centre).name),
            bounds,
            items,
        },
        nodes,
        rings,
        bands,
        floors: vec![],
    }
}

impl LensScene {
    /// Shrink the bounds to what is drawn (for export; the app keeps the
    /// steady 3D bounds so turning does not jump).
    pub fn fit_bounds(&mut self) {
        let mut b = crate::extent(&self.scene.items);
        for (pts, _) in &self.floors {
            for p in pts {
                b = union(
                    b,
                    Rect {
                        x: p.x,
                        y: p.y,
                        w: 0.0,
                        h: 0.0,
                    },
                );
            }
        }
        self.scene.bounds = Rect {
            x: b.x - 24.0,
            y: b.y - 24.0,
            w: b.w + 48.0,
            h: b.h + 48.0,
        };
    }
}

/// How the 3D picture is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Turn about the vertical, in radians.
    pub yaw: f64,
    /// How far above the floors the eye is: 0 is level with them, a
    /// quarter turn looks straight down.
    pub pitch: f64,
    /// 0 lays every floor flat on one another (the orbit seen from above);
    /// 1 stacks them at full height.
    pub lift: f64,
}

impl Camera {
    /// Straight down with the floors together: looks like the flat orbit.
    pub const FLAT: Camera = Camera {
        yaw: 0.0,
        pitch: std::f64::consts::FRAC_PI_2,
        lift: 0.0,
    };
    /// The usual 3D view.
    pub const TILTED: Camera = Camera {
        yaw: -0.38,
        pitch: 0.46,
        lift: 1.0,
    };

    /// Part of the way from `self` to `to`.
    pub fn towards(self, to: Camera, k: f64) -> Camera {
        Camera {
            yaw: self.yaw + (to.yaw - self.yaw) * k,
            pitch: self.pitch + (to.pitch - self.pitch) * k,
            lift: self.lift + (to.lift - self.lift) * k,
        }
    }

    /// Turn by a drag of (dx, dy) points.
    pub fn turned(self, dx: f64, dy: f64) -> Camera {
        Camera {
            yaw: self.yaw - dx * 0.008,
            pitch: (self.pitch + dy * 0.008).clamp(0.08, std::f64::consts::FRAC_PI_2),
            lift: self.lift,
        }
    }
}

/// Where the 3D picture puts things on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Projected {
    pub at: HashMap<Node, (f64, f64)>,
    /// How much nearer (above 1) or farther (below 1) each element is.
    pub scale: HashMap<Node, f64>,
    /// Shown elements, farthest first.
    pub order: Vec<Node>,
    pub floors: Vec<(Vec<Point>, Layer)>,
    /// The same whichever way the picture is turned, so it does not jump.
    pub bounds: Rect,
}

/// Project the floors and elements into a perspective picture.
pub fn project(
    g: &Graph,
    s: &Session,
    placement: &Placement,
    at: &HashMap<Node, (f64, f64)>,
    size: (f64, f64),
    cam: Camera,
) -> Projected {
    let pos = |n: Node| at.get(&n).or(placement.at.get(&n)).copied();
    // Centre the floors on the shown elements.
    let shown: Vec<Node> = s
        .shown
        .iter()
        .copied()
        .filter(|n| pos(*n).is_some())
        .collect();
    let (mut x0, mut x1, mut z0, mut z1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &n in &shown {
        let (x, y) = pos(n).unwrap_or_default();
        x0 = x0.min(x);
        x1 = x1.max(x);
        z0 = z0.min(y);
        z1 = z1.max(y);
    }
    if shown.is_empty() {
        (x0, x1, z0, z1) = (0.0, 0.0, 0.0, 0.0);
    }
    let pad = size.0 * 0.5;
    let (x0, x1, z0, z1) = (x0 - pad, x1 + pad, z0 - pad, z1 + pad);
    let (cx, cz) = ((x0 + x1) / 2.0, (z0 + z1) / 2.0);
    // Height grows upwards; the page's y grows downwards.
    // Seen from straight above, the floor reads like the flat orbit.
    let world = |x: f64, z: f64, height: f64| (x - cx, -height * cam.lift, cz - z);
    let top = placement.levels.first().map(|l| l.1.abs()).unwrap_or(0.0);
    let radius = (((x1 - x0) / 2.0).powi(2) + ((z1 - z0) / 2.0).powi(2) + top * top)
        .sqrt()
        .max(200.0);
    let eye = radius * 4.0;
    let (sy, cy) = cam.yaw.sin_cos();
    let (sp, cp) = cam.pitch.sin_cos();
    // Returns page point and distance from the eye.
    let view = |(x, y, z): (f64, f64, f64)| {
        let x1 = x * cy - z * sy;
        let z1 = x * sy + z * cy;
        // Looking down by `pitch`: things at the back rise up the page.
        let y2 = y * cp - z1 * sp;
        let z2 = y * sp + z1 * cp;
        let k = eye / (eye + z2);
        (
            Point {
                x: x1 * k,
                y: y2 * k,
            },
            k,
            z2,
        )
    };
    let mut at2 = HashMap::new();
    let mut scale = HashMap::new();
    let mut depth: Vec<(f64, Node)> = vec![];
    for &n in &shown {
        let (x, z) = pos(n).unwrap_or_default();
        let (p, k, d) = view(world(x, z, placement.height(g.node(n).layer)));
        at2.insert(n, (p.x, p.y));
        scale.insert(n, k);
        depth.push((d, n));
    }
    depth.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut floors: Vec<(f64, Vec<Point>, Layer)> = placement
        .levels
        .iter()
        .map(|(l, hgt)| {
            let corners = [(x0, z0), (x1, z0), (x1, z1), (x0, z1)];
            let pts: Vec<(Point, f64)> = corners
                .iter()
                .map(|(x, z)| {
                    let (p, _, d) = view(world(*x, *z, *hgt));
                    (p, d)
                })
                .collect();
            let d = pts.iter().map(|p| p.1).sum::<f64>() / 4.0;
            (d, pts.into_iter().map(|p| p.0).collect(), *l)
        })
        .collect();
    floors.sort_by(|a, b| b.0.total_cmp(&a.0));
    // The picture fits in the circle the whole model sweeps when turned:
    // a point `radius` out shows at most radius·eye/√(eye²−radius²) across.
    let far = radius * eye / (eye * eye - radius * radius).sqrt() + size.0 * 0.6;
    Projected {
        at: at2,
        scale,
        order: depth.into_iter().map(|d| d.1).collect(),
        floors: floors.into_iter().map(|f| (f.1, f.2)).collect(),
        bounds: Rect {
            x: -far,
            y: -far,
            w: 2.0 * far,
            h: 2.0 * far,
        },
    }
}

fn union(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = (a.x + a.w).max(b.x + b.w);
    let y1 = (a.y + a.h).max(b.y + b.h);
    Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

/// A Lens picture as SVG: the scene, with rings and bands beneath and
/// badges and halos on top.
pub fn svg(ls: &LensScene) -> String {
    let base = crate::svg(&ls.scene);
    let mut under = String::new();
    for (pts, layer) in &ls.floors {
        let d: Vec<String> = pts
            .iter()
            .map(|p| format!("{},{}", n(p.x), n(p.y)))
            .collect();
        let fill = floor_colour(*layer);
        let _ = write!(
            under,
            r##"<polygon points="{}" fill="{}" fill-opacity="0.35" stroke="{}" stroke-opacity="0.8"/>"##,
            d.join(" "),
            fill.hex(),
            fill.hex()
        );
        if let Some(p) = pts
            .iter()
            .min_by(|a, b| (a.x + a.y).total_cmp(&(b.x + b.y)))
        {
            let _ = write!(
                under,
                r##"<text x="{}" y="{}" font-size="14" font-weight="bold" fill="#48484a" letter-spacing="1">{}</text>"##,
                n(p.x + 10.0),
                n(p.y + 18.0),
                crate::esc(&layer.name().to_uppercase())
            );
        }
    }
    for (r, name) in &ls.bands {
        let _ = write!(
            under,
            r##"<rect x="{}" y="{}" width="{}" height="{}" rx="10" fill="#ebebf0"/><text x="{}" y="{}" font-size="10" font-weight="bold" fill="#8e8e93" letter-spacing="1">{}</text>"##,
            n(r.x),
            n(r.y),
            n(r.w),
            n(r.h),
            n(r.x + 12.0),
            n(r.y + 16.0),
            crate::esc(&name.to_uppercase())
        );
    }
    for (c, rx, ry) in &ls.rings {
        let _ = write!(
            under,
            r##"<ellipse cx="{}" cy="{}" rx="{}" ry="{}" fill="none" stroke="#e3e3ea"/>"##,
            n(c.x),
            n(c.y),
            n(*rx),
            n(*ry)
        );
    }
    let mut over = String::new();
    for node in &ls.nodes {
        let r = node.rect;
        if let Some(c) = node.halo {
            let _ = write!(
                over,
                r##"<rect x="{}" y="{}" width="{}" height="{}" rx="9" fill="none" stroke="{}" stroke-width="3"/>"##,
                n(r.x - 4.0),
                n(r.y - 4.0),
                n(r.w + 8.0),
                n(r.h + 8.0),
                c.hex()
            );
        }
        if node.centre {
            let _ = write!(
                over,
                r##"<rect x="{}" y="{}" width="{}" height="{}" rx="6" fill="none" stroke="#1d1d1f" stroke-width="2"/>"##,
                n(r.x),
                n(r.y),
                n(r.w),
                n(r.h)
            );
        }
        if node.dim {
            let _ = write!(
                over,
                r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#ffffff" fill-opacity="0.7"/>"##,
                n(r.x - 1.0),
                n(r.y - 1.0),
                n(r.w + 2.0),
                n(r.h + 2.0)
            );
        }
        if node.more > 0 {
            let (c, rad) = node.badge();
            let _ = write!(
                over,
                r##"<circle cx="{}" cy="{}" r="{}" fill="#0a66d8"/><text x="{}" y="{}" font-size="10" font-weight="bold" fill="#ffffff" text-anchor="middle">+{}</text>"##,
                n(c.x),
                n(c.y),
                n(rad),
                n(c.x),
                n(c.y + 3.5),
                node.more
            );
        }
    }
    // Beneath: after the background rect. On top: before the end.
    let bg_end = base
        .match_indices("/>")
        .find(|(i, _)| base[..*i].contains("<rect"))
        .map(|(i, _)| i + 2)
        .unwrap_or(0);
    let end = base.rfind("</svg>").unwrap_or(base.len());
    format!(
        "{}{}{}{}{}",
        &base[..bg_end],
        under,
        &base[bg_end..end],
        over,
        &base[end..]
    )
}

/// A floor's colour: the layer's own, a little stronger than its boxes.
pub fn floor_colour(l: Layer) -> Colour {
    match l {
        Layer::Motivation => Colour(0xCC, 0xC4, 0xF2),
        Layer::Strategy => Colour(0xF2, 0xD3, 0xA8),
        Layer::Business => Colour(0xF5, 0xE3, 0x8C),
        Layer::Application => Colour(0xA9, 0xD3, 0xF2),
        Layer::Technology | Layer::Physical => Colour(0xB5, 0xE0, 0xA6),
        Layer::Implementation => Colour(0xF2, 0xBF, 0xC8),
        Layer::Other => Colour(0xD8, 0xD8, 0xDE),
    }
}

/// Box size Lens uses for elements.
pub const SIZE: (f64, f64) = (156.0, 46.0);

/// The layer names, for toolbars.
pub fn layer_names() -> Vec<(Layer, &'static str)> {
    Layer::ALL.iter().map(|l| (*l, l.name())).collect()
}

/// Whether a point sits on (or by) a box's edge.
fn near(r: Rect, p: Point) -> bool {
    p.x >= r.x - 1.0 && p.x <= r.x + r.w + 1.0 && p.y >= r.y - 1.0 && p.y <= r.y + r.h + 1.0
}
