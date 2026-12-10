//! An OmniGraffle document as drawings: sheets (canvases) of shapes and
//! lines, read from and written to the property list. Nothing here knows
//! about meaning; [`crate::import`] and [`crate::export`] do that.

use crate::plist::Plist;
use crate::rtf;

/// A point or size in OmniGraffle's coordinates (points, y down).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains(&self, o: &Rect) -> bool {
        o.x >= self.x - 0.5
            && o.y >= self.y - 0.5
            && o.x + o.w <= self.x + self.w + 0.5
            && o.y + o.h <= self.y + self.h + 0.5
    }

    pub fn area(&self) -> f64 {
        self.w * self.h
    }

    pub fn centre(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// A colour, 0-255 per channel.
pub type Rgb = (u8, u8, u8);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// OmniGraffle's number for the graphic, unique in its sheet.
    pub id: i64,
    pub bounds: Rect,
    /// OmniGraffle's shape name: `Rectangle`, `Circle`, `Cylinder`, `Cloud`,
    /// `Diamond`, or a stencil's own.
    pub shape: String,
    /// Rounded corners.
    pub rounded: bool,
    pub text: String,
    pub notes: String,
    /// Key/value data (OmniGraffle's Object Data inspector), in order.
    pub data: Vec<(String, String)>,
    /// The fill colour, when the fill is drawn.
    pub fill: Option<Rgb>,
    /// Whether the outline is drawn.
    pub stroke: bool,
    pub stroke_colour: Option<Rgb>,
    pub dashed: bool,
    pub text_colour: Option<Rgb>,
    pub text_size: Option<f64>,
    pub align: Option<rtf::Align>,
    /// The line this shape labels, if it is a line label.
    pub label_for: Option<i64>,
    /// Whether it shows a picture.
    pub image: bool,
    /// The OmniGraffle group it was in, if any.
    pub group: Option<i64>,
}

impl Shape {
    pub fn value(&self, key: &str) -> Option<&str> {
        self.data
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Free text: words with no fill and no outline.
    pub fn is_free_text(&self) -> bool {
        self.fill.is_none() && !self.stroke && !self.image
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub id: i64,
    /// The graphic the line starts from (its tail).
    pub tail: Option<i64>,
    /// The graphic the line points to (its head).
    pub head: Option<i64>,
    pub points: Vec<(f64, f64)>,
    /// OmniGraffle's arrow names at each end: `0` for none, `FilledArrow`,
    /// `StickArrow`, `UMLInheritance`, `FilledDiamond`, `Diamond`,
    /// `FilledBall`, `Ball` and others.
    pub head_arrow: String,
    pub tail_arrow: String,
    /// 0 solid; 1 and up dashed; 2 dotted.
    pub pattern: i64,
    pub colour: Option<Rgb>,
    pub width: Option<f64>,
    pub data: Vec<(String, String)>,
    pub notes: String,
    /// The words on the line: its own text, or its label shapes'.
    pub label: String,
    /// Where the label sits along the line, 0 to 1.
    pub label_at: Option<f64>,
}

impl Line {
    pub fn value(&self, key: &str) -> Option<&str> {
        self.data
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub title: String,
    pub shapes: Vec<Shape>,
    pub lines: Vec<Line>,
    /// Key/value data on the canvas itself.
    pub data: Vec<(String, String)>,
}

impl Sheet {
    pub fn shape(&self, id: i64) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub sheets: Vec<Sheet>,
    /// Document-level key/value data.
    pub data: Vec<(String, String)>,
}

// ---------------------------------------------------------------------------
// Reading

fn numbers(s: &str) -> Vec<f64> {
    s.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e' || c == 'E'))
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse().ok())
        .collect()
}

/// `{{x, y}, {w, h}}`.
pub fn parse_rect(s: &str) -> Option<Rect> {
    match numbers(s)[..] {
        [x, y, w, h] => Some(Rect { x, y, w, h }),
        _ => None,
    }
}

/// `{x, y}`.
pub fn parse_point(s: &str) -> Option<(f64, f64)> {
    match numbers(s)[..] {
        [x, y] => Some((x, y)),
        _ => None,
    }
}

fn channel(p: &Plist, key: &str) -> Option<u8> {
    p.num(key)
        .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// `{r, g, b}` from 0 to 1, or `w` for a grey.
pub fn parse_colour(p: &Plist) -> Option<Rgb> {
    if let (Some(r), Some(g), Some(b)) = (channel(p, "r"), channel(p, "g"), channel(p, "b")) {
        return Some((r, g, b));
    }
    channel(p, "w").map(|w| (w, w, w))
}

fn data_of(p: Option<&Plist>) -> Vec<(String, String)> {
    p.map(|d| {
        d.entries()
            .iter()
            .map(|(k, v)| (k.clone(), v.text()))
            .collect()
    })
    .unwrap_or_default()
}

fn text_of(p: &Plist) -> String {
    match p.get("Text") {
        Some(Plist::Dict(_)) => p
            .get("Text")
            .and_then(|t| t.str("Text"))
            .map(rtf::to_plain)
            .unwrap_or_default(),
        Some(Plist::String(s)) => rtf::to_plain(s),
        _ => String::new(),
    }
}

fn notes_of(p: &Plist) -> String {
    p.str("Notes").map(rtf::to_plain).unwrap_or_default()
}

fn graphics(
    list: &[Plist],
    group: Option<i64>,
    sheet: &mut Sheet,
    labels: &mut Vec<(i64, String, Option<f64>)>,
) {
    for g in list {
        let class = g.str("Class").unwrap_or("ShapedGraphic");
        let id = g.num("ID").unwrap_or(0.0) as i64;
        match class {
            "Group" | "TableGroup" | "SubGraph" => {
                graphics(
                    g.array("Graphics"),
                    Some(group.unwrap_or(id)),
                    sheet,
                    labels,
                );
            }
            "LineGraphic" => {
                let style = g.get("Style");
                let stroke = style.and_then(|s| s.get("stroke"));
                let end = |k: &str| g.get(k).and_then(|e| e.num("ID")).map(|n| n as i64);
                let arrow = |k: &str| {
                    stroke
                        .and_then(|s| s.get(k))
                        .map(Plist::text)
                        .unwrap_or_else(|| "0".into())
                };
                sheet.lines.push(Line {
                    id,
                    tail: end("Tail"),
                    head: end("Head"),
                    points: g
                        .array("Points")
                        .iter()
                        .filter_map(|p| match p {
                            Plist::String(s) => parse_point(s),
                            _ => None,
                        })
                        .collect(),
                    head_arrow: arrow("HeadArrow"),
                    tail_arrow: arrow("TailArrow"),
                    pattern: stroke.and_then(|s| s.num("Pattern")).unwrap_or(0.0) as i64,
                    colour: stroke.and_then(|s| s.get("Color")).and_then(parse_colour),
                    width: stroke.and_then(|s| s.num("Width")),
                    data: data_of(g.get("UserInfo")),
                    notes: notes_of(g),
                    label: text_of(g),
                    label_at: None,
                });
            }
            _ => {
                let style = g.get("Style");
                let fill = style.and_then(|s| s.get("fill"));
                let stroke = style.and_then(|s| s.get("stroke"));
                let fill_drawn = fill.and_then(|f| f.flag("Draws")).unwrap_or(true);
                let stroke_drawn = stroke.and_then(|f| f.flag("Draws")).unwrap_or(true);
                let fill_colour = fill
                    .and_then(|f| f.get("Color"))
                    .and_then(parse_colour)
                    .unwrap_or((255, 255, 255));
                let shape = g.str("Shape").unwrap_or("Rectangle").to_string();
                let text = text_of(g);
                // A line label: words fastened to a line.
                if let Some(l) = g.get("Line").and_then(|l| l.num("ID")) {
                    let at = g.get("Line").and_then(|l| l.num("Position"));
                    labels.push((l as i64, text, at));
                    continue;
                }
                let image = g.get("ImageID").is_some();
                let rtf_text = g.get("Text").and_then(|t| t.str("Text")).unwrap_or("");
                sheet.shapes.push(Shape {
                    id,
                    bounds: g.str("Bounds").and_then(parse_rect).unwrap_or_default(),
                    rounded: shape == "RoundRect"
                        || stroke.and_then(|s| s.num("CornerRadius")).unwrap_or(0.0) > 0.0,
                    shape,
                    text,
                    notes: notes_of(g),
                    data: data_of(g.get("UserInfo")),
                    fill: fill_drawn.then_some(fill_colour),
                    stroke: stroke_drawn,
                    stroke_colour: stroke.and_then(|s| s.get("Color")).and_then(parse_colour),
                    dashed: stroke.and_then(|s| s.num("Pattern")).unwrap_or(0.0) > 0.0,
                    text_colour: None,
                    text_size: rtf_size(rtf_text),
                    align: rtf_align(rtf_text),
                    label_for: None,
                    image,
                    group,
                });
            }
        }
    }
}

fn rtf_size(rtf: &str) -> Option<f64> {
    let i = rtf.find("\\fs")?;
    let digits: String = rtf[i + 3..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<f64>().ok().map(|n| n / 2.0)
}

fn rtf_align(rtf: &str) -> Option<rtf::Align> {
    if rtf.contains("\\ql") {
        Some(rtf::Align::Left)
    } else if rtf.contains("\\qr") {
        Some(rtf::Align::Right)
    } else if rtf.contains("\\qc") {
        Some(rtf::Align::Centre)
    } else {
        None
    }
}

fn sheet_of(p: &Plist, n: usize) -> Sheet {
    let mut sheet = Sheet {
        title: p
            .str("SheetTitle")
            .map(str::to_string)
            .unwrap_or_else(|| format!("Canvas {}", n + 1)),
        data: data_of(p.get("UserInfo")),
        ..Default::default()
    };
    let mut labels = vec![];
    graphics(p.array("GraphicsList"), None, &mut sheet, &mut labels);
    for (line, text, at) in labels {
        if let Some(l) = sheet.lines.iter_mut().find(|l| l.id == line) {
            if !text.is_empty() {
                if !l.label.is_empty() {
                    l.label.push(' ');
                }
                l.label.push_str(&text);
                l.label_at = at;
            }
        }
    }
    sheet
}

/// The drawings in a document's property list. Multi-canvas documents keep
/// their canvases under `Sheets`; older single-canvas ones keep the
/// graphics at the top.
pub fn read(p: &Plist) -> Drawing {
    let sheets = p.array("Sheets");
    let sheets = if sheets.is_empty() {
        vec![sheet_of(p, 0)]
    } else {
        sheets
            .iter()
            .enumerate()
            .map(|(n, s)| sheet_of(s, n))
            .collect()
    };
    Drawing {
        sheets,
        data: data_of(p.get("UserInfo")),
    }
}

// ---------------------------------------------------------------------------
// Writing

fn num(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

pub fn rect_text(r: &Rect) -> String {
    format!(
        "{{{{{}, {}}}, {{{}, {}}}}}",
        num(r.x),
        num(r.y),
        num(r.w),
        num(r.h)
    )
}

fn point_text((x, y): (f64, f64)) -> String {
    format!("{{{}, {}}}", num(x), num(y))
}

fn colour((r, g, b): Rgb) -> Plist {
    let c = |v: u8| {
        let s = format!("{:.6}", v as f64 / 255.0);
        Plist::s(s.trim_end_matches('0').trim_end_matches('.').to_string())
    };
    Plist::dict()
        .with("b", c(b))
        .with("g", c(g))
        .with("r", c(r))
}

fn user_info(data: &[(String, String)]) -> Option<Plist> {
    if data.is_empty() {
        return None;
    }
    Some(Plist::Dict(
        data.iter()
            .map(|(k, v)| (k.clone(), Plist::s(v.clone())))
            .collect(),
    ))
}

fn shape_plist(s: &Shape) -> Plist {
    let mut g = Plist::dict()
        .with("Bounds", Plist::s(rect_text(&s.bounds)))
        .with("Class", Plist::s("ShapedGraphic"))
        .with("ID", Plist::Integer(s.id));
    if !s.notes.is_empty() {
        g.set(
            "Notes",
            Plist::s(rtf::from_plain(&s.notes, 12.0, rtf::Align::Left, (0, 0, 0))),
        );
    }
    g.set(
        "Shape",
        Plist::s(if s.shape.is_empty() {
            "Rectangle"
        } else {
            &s.shape
        }),
    );
    let mut fill = Plist::dict();
    match s.fill {
        Some(c) => fill.set("Color", colour(c)),
        None => fill.set("Draws", Plist::s("NO")),
    }
    let mut stroke = Plist::dict();
    if let Some(c) = s.stroke_colour {
        stroke.set("Color", colour(c));
    }
    if s.rounded {
        stroke.set("CornerRadius", Plist::Integer(9));
    }
    if s.dashed {
        stroke.set("Pattern", Plist::Integer(1));
    }
    if !s.stroke {
        stroke.set("Draws", Plist::s("NO"));
    }
    g.set(
        "Style",
        Plist::dict()
            .with("fill", fill)
            .with("shadow", Plist::dict().with("Draws", Plist::s("NO")))
            .with("stroke", stroke),
    );
    if !s.text.is_empty() {
        let mut t = Plist::dict().with(
            "Text",
            Plist::s(rtf::from_plain(
                &s.text,
                s.text_size.unwrap_or(12.0),
                s.align.unwrap_or(rtf::Align::Centre),
                s.text_colour.unwrap_or((0, 0, 0)),
            )),
        );
        if matches!(s.align, Some(rtf::Align::Left)) {
            t.set("Align", Plist::Integer(0));
        }
        g.set("Text", t);
        if matches!(s.align, Some(rtf::Align::Left)) {
            // Top-left, as group and holder names sit.
            g.set("TextPlacement", Plist::Integer(0));
        }
    }
    if let Some(u) = user_info(&s.data) {
        g.set("UserInfo", u);
    }
    g
}

fn line_plist(l: &Line) -> Plist {
    let mut g = Plist::dict().with("Class", Plist::s("LineGraphic"));
    if let Some(h) = l.head {
        g.set("Head", Plist::dict().with("ID", Plist::Integer(h)));
    }
    g.set("ID", Plist::Integer(l.id));
    if !l.notes.is_empty() {
        g.set(
            "Notes",
            Plist::s(rtf::from_plain(&l.notes, 12.0, rtf::Align::Left, (0, 0, 0))),
        );
    }
    g.set(
        "Points",
        Plist::Array(l.points.iter().map(|p| Plist::s(point_text(*p))).collect()),
    );
    let mut stroke = Plist::dict()
        .with("HeadArrow", Plist::s(&l.head_arrow))
        .with("TailArrow", Plist::s(&l.tail_arrow));
    if let Some(c) = l.colour {
        stroke.set("Color", colour(c));
    }
    if l.pattern != 0 {
        stroke.set("Pattern", Plist::Integer(l.pattern));
    }
    if let Some(w) = l.width {
        stroke.set("Width", Plist::Real(w));
    }
    stroke.set("LineType", Plist::Integer(0));
    g.set(
        "Style",
        Plist::dict()
            .with("shadow", Plist::dict().with("Draws", Plist::s("NO")))
            .with("stroke", stroke),
    );
    if let Some(t) = l.tail {
        g.set("Tail", Plist::dict().with("ID", Plist::Integer(t)));
    }
    if let Some(u) = user_info(&l.data) {
        g.set("UserInfo", u);
    }
    g
}

/// A label fastened to a line, as OmniGraffle draws line text.
fn label_plist(id: i64, l: &Line) -> Plist {
    let (x, y) = point_along(&l.points, l.label_at.unwrap_or(0.5));
    let w = (l.label.chars().count() as f64 * 6.5 + 10.0).clamp(30.0, 220.0);
    let h = 16.0 * (1 + l.label.matches('\n').count()) as f64;
    Plist::dict()
        .with(
            "Bounds",
            Plist::s(rect_text(&Rect {
                x: x - w / 2.0,
                y: y - h / 2.0,
                w,
                h,
            })),
        )
        .with("Class", Plist::s("ShapedGraphic"))
        .with("FitText", Plist::s("YES"))
        .with("Flow", Plist::s("Resize"))
        .with("ID", Plist::Integer(id))
        .with(
            "Line",
            Plist::dict()
                .with("ID", Plist::Integer(l.id))
                .with("Position", Plist::Real(l.label_at.unwrap_or(0.5)))
                .with("RotationType", Plist::Integer(0)),
        )
        .with("Shape", Plist::s("Rectangle"))
        .with(
            "Style",
            Plist::dict()
                .with("fill", Plist::dict().with("Draws", Plist::s("NO")))
                .with("shadow", Plist::dict().with("Draws", Plist::s("NO")))
                .with("stroke", Plist::dict().with("Draws", Plist::s("NO"))),
        )
        .with(
            "Text",
            Plist::dict().with(
                "Text",
                Plist::s(rtf::from_plain(
                    &l.label,
                    10.0,
                    rtf::Align::Centre,
                    (0, 0, 0),
                )),
            ),
        )
        .with("Wrap", Plist::s("NO"))
}

/// The point a fraction of the way along a polyline.
pub fn point_along(points: &[(f64, f64)], t: f64) -> (f64, f64) {
    if points.is_empty() {
        return (0.0, 0.0);
    }
    let seg: Vec<f64> = points
        .windows(2)
        .map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt())
        .collect();
    let total: f64 = seg.iter().sum();
    if total == 0.0 {
        return points[0];
    }
    let mut left = total * t.clamp(0.0, 1.0);
    for (i, s) in seg.iter().enumerate() {
        if left <= *s && *s > 0.0 {
            let f = left / s;
            let (a, b) = (points[i], points[i + 1]);
            return (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
        }
        left -= s;
    }
    *points.last().unwrap()
}

fn sheet_plist(s: &Sheet, n: usize) -> Plist {
    // Front to back: OmniGraffle draws the first graphic on top. Labels,
    // then lines, then shapes from the innermost out.
    let mut list = vec![];
    let mut next = s
        .shapes
        .iter()
        .map(|x| x.id)
        .chain(s.lines.iter().map(|l| l.id))
        .max()
        .unwrap_or(0)
        + 1;
    for l in &s.lines {
        if !l.label.is_empty() && !l.points.is_empty() {
            list.push(label_plist(next, l));
            next += 1;
        }
    }
    for l in &s.lines {
        list.push(line_plist(l));
    }
    for sh in s.shapes.iter().rev() {
        list.push(shape_plist(sh));
    }
    let mut p = Plist::dict()
        .with("ActiveLayerIndex", Plist::Integer(0))
        .with("AutoAdjust", Plist::Bool(true))
        .with(
            "BackgroundGraphic",
            Plist::dict()
                .with("Bounds", Plist::s("{{0, 0}, {1118, 783}}"))
                .with("Class", Plist::s("SolidGraphic"))
                .with("ID", Plist::Integer(2))
                .with(
                    "Style",
                    Plist::dict()
                        .with("shadow", Plist::dict().with("Draws", Plist::s("NO")))
                        .with("stroke", Plist::dict().with("Draws", Plist::s("NO"))),
                ),
        )
        .with("CanvasOrigin", Plist::s("{0, 0}"))
        .with("ColumnAlign", Plist::Integer(1))
        .with("ColumnSpacing", Plist::Integer(36))
        .with("DisplayScale", Plist::s("1 0/72 in = 1.0000 in"))
        .with("GraphicsList", Plist::Array(list))
        .with("GridInfo", Plist::dict())
        .with("HPages", Plist::Integer(1))
        .with("KeepToScale", Plist::Bool(false))
        .with(
            "Layers",
            Plist::Array(vec![Plist::dict()
                .with("Lock", Plist::s("NO"))
                .with("Name", Plist::s("Layer 1"))
                .with("Print", Plist::s("YES"))
                .with("View", Plist::s("YES"))]),
        )
        .with("LayoutInfo", Plist::dict().with("Animate", Plist::s("NO")))
        .with("Orientation", Plist::Integer(2))
        .with("RowAlign", Plist::Integer(1))
        .with("RowSpacing", Plist::Integer(36))
        .with("SheetTitle", Plist::s(&s.title))
        .with("UniqueID", Plist::Integer(n as i64 + 1))
        .with("VPages", Plist::Integer(1));
    if let Some(u) = user_info(&s.data) {
        p.set("UserInfo", u);
    }
    p
}

/// The property list for a drawing, in the multi-canvas form OmniGraffle 5
/// introduced and later versions open and upgrade.
pub fn write(d: &Drawing) -> Plist {
    let mut p = Plist::dict()
        .with(
            "ApplicationVersion",
            Plist::Array(vec![
                Plist::s("com.omnigroup.OmniGraffle"),
                Plist::s("139.18.0.187838"),
            ]),
        )
        .with("CreationDate", Plist::s("2026-01-01 00:00:00 +0000"))
        .with("Creator", Plist::s("Motif"))
        .with("GraphDocumentVersion", Plist::Integer(8))
        .with("GuidesLocked", Plist::s("NO"))
        .with("GuidesVisible", Plist::s("YES"))
        .with("LinksVisible", Plist::s("NO"))
        .with("MagnetsVisible", Plist::s("NO"))
        .with("NotesVisible", Plist::s("NO"))
        .with("OriginVisible", Plist::s("NO"))
        .with("PageBreaks", Plist::s("YES"))
        .with("ReadOnly", Plist::s("NO"))
        .with(
            "Sheets",
            Plist::Array(
                d.sheets
                    .iter()
                    .enumerate()
                    .map(|(n, s)| sheet_plist(s, n))
                    .collect(),
            ),
        )
        .with("SmartAlignmentGuidesActive", Plist::s("YES"))
        .with("SmartDistanceGuidesActive", Plist::s("YES"))
        .with("UseEntirePage", Plist::Integer(0));
    if let Some(u) = user_info(&d.data) {
        p.set("UserInfo", u);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rects_points_and_colours() {
        assert_eq!(
            parse_rect("{{10.5, -2}, {120, 55}}"),
            Some(Rect {
                x: 10.5,
                y: -2.0,
                w: 120.0,
                h: 55.0
            })
        );
        assert_eq!(parse_point("{3, 4}"), Some((3.0, 4.0)));
        let c = Plist::dict()
            .with("r", Plist::s("1"))
            .with("g", Plist::s("0.5"))
            .with("b", Plist::s("0"));
        assert_eq!(parse_colour(&c), Some((255, 128, 0)));
    }

    #[test]
    fn a_drawing_reads_back() {
        let d = Drawing {
            sheets: vec![Sheet {
                title: "One".into(),
                shapes: vec![
                    Shape {
                        id: 3,
                        bounds: Rect {
                            x: 10.0,
                            y: 20.0,
                            w: 120.0,
                            h: 55.0,
                        },
                        shape: "Rectangle".into(),
                        text: "Portal".into(),
                        data: vec![("motif:type".into(), "archimate:ApplicationComponent".into())],
                        fill: Some((181, 255, 255)),
                        stroke: true,
                        ..Default::default()
                    },
                    Shape {
                        id: 4,
                        bounds: Rect {
                            x: 200.0,
                            y: 20.0,
                            w: 120.0,
                            h: 55.0,
                        },
                        shape: "Cylinder".into(),
                        rounded: true,
                        text: "Store".into(),
                        notes: "Keeps things".into(),
                        fill: Some((255, 255, 255)),
                        stroke: true,
                        ..Default::default()
                    },
                ],
                lines: vec![Line {
                    id: 5,
                    tail: Some(3),
                    head: Some(4),
                    points: vec![(130.0, 47.0), (200.0, 47.0)],
                    head_arrow: "FilledArrow".into(),
                    tail_arrow: "0".into(),
                    pattern: 1,
                    label: "writes".into(),
                    label_at: Some(0.5),
                    ..Default::default()
                }],
                data: vec![],
            }],
            data: vec![],
        };
        let back = read(&write(&d));
        let s = &back.sheets[0];
        assert_eq!(s.title, "One");
        assert_eq!(s.shapes.len(), 2);
        let a = s.shape(3).unwrap();
        assert_eq!(a.text, "Portal");
        assert_eq!(a.fill, Some((181, 255, 255)));
        assert_eq!(
            a.value("motif:type"),
            Some("archimate:ApplicationComponent")
        );
        let b = s.shape(4).unwrap();
        assert!(b.rounded);
        assert_eq!(b.notes, "Keeps things");
        assert_eq!(s.lines[0].label, "writes");
        assert_eq!((s.lines[0].tail, s.lines[0].head), (Some(3), Some(4)));
        assert_eq!(s.lines[0].pattern, 1);
        assert_eq!(s.lines[0].head_arrow, "FilledArrow");
    }
}
