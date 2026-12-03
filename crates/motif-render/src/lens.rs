//! Lens pictures: a [`Session`] laid out by a [`Placement`] as an ordinary
//! [`Scene`] (so the app canvas and SVG export draw it like any view), plus
//! what only Lens shows: "+N" badges, impact halos, orbit rings and layer
//! bands.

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
                x: self.rect.x + self.rect.w - 4.0,
                y: self.rect.y + 2.0,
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
    let (w, h) = size;
    let pos = |n: Node| at.get(&n).or(placement.at.get(&n)).copied();
    let rect_of = |n: Node| {
        pos(n).map(|(x, y)| Rect {
            x: x - w / 2.0,
            y: y - h / 2.0,
            w,
            h,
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
    for e in &edges {
        let (a, b) = ends(g, e);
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
        let points = if bend == 0.0 {
            vec![ra.edge_towards(cb), rb.edge_towards(ca)]
        } else {
            vec![ra.edge_towards(mid), mid, rb.edge_towards(mid)]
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
                });
            }
        }
    }

    let mut nodes = vec![];
    for &n in &s.shown {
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
            image: None,
            label: Some(Label {
                text: info.name.clone(),
                colour: INK,
                size: 12.0,
                align: Align::Centre,
                position: Align::Centre,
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

/// Box size Lens uses for elements.
pub const SIZE: (f64, f64) = (156.0, 46.0);

/// The layer names, for toolbars.
pub fn layer_names() -> Vec<(Layer, &'static str)> {
    Layer::ALL.iter().map(|l| (*l, l.name())).collect()
}
