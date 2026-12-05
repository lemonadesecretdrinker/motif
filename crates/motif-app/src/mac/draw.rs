//! Drawing helpers shared by the canvas and the panels: text, shadows and
//! the small type icons. All of it assumes a flipped view.

use super::theme::{ns, nsa, Swatch};
use motif_render::Colour;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSAffineTransformNSAppKitAdditions, NSBezierPath, NSFont, NSFontAttributeName,
    NSFontWeightBold, NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold,
    NSForegroundColorAttributeName, NSGraphicsContext, NSLineBreakMode, NSLineCapStyle,
    NSLineJoinStyle, NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSShadow,
    NSStringDrawingOptions, NSStringNSExtendedStringDrawing, NSTextAlignment,
};
use objc2_foundation::{
    NSAffineTransform, NSAttributedStringKey, NSDictionary, NSPoint, NSRect, NSSize, NSString,
};

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

pub fn p(x: f64, y: f64) -> NSPoint {
    NSPoint::new(x, y)
}

// ---------------------------------------------------------------------------
// Text

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
    Bold,
}

#[derive(Clone, Copy)]
pub struct Style {
    pub size: f64,
    pub weight: Weight,
    pub colour: Colour,
    pub align: NSTextAlignment,
    /// Wrap onto more lines (true) or truncate one line with "…" (false).
    pub wrap: bool,
    /// Fixed-width letters, for source text.
    pub mono: bool,
}

impl Style {
    pub fn new(size: f64, weight: Weight, colour: Colour) -> Style {
        Style {
            size,
            weight,
            colour,
            align: NSTextAlignment::Left,
            wrap: false,
            mono: false,
        }
    }

    pub fn monospaced(mut self) -> Style {
        self.mono = true;
        self
    }

    pub fn wrapped(mut self) -> Style {
        self.wrap = true;
        self
    }

    pub fn aligned(mut self, align: NSTextAlignment) -> Style {
        self.align = align;
        self
    }

    fn font(&self) -> Retained<NSFont> {
        let weight = unsafe {
            match self.weight {
                Weight::Regular => NSFontWeightRegular,
                Weight::Medium => NSFontWeightMedium,
                Weight::Semibold => NSFontWeightSemibold,
                Weight::Bold => NSFontWeightBold,
            }
        };
        if self.mono {
            NSFont::monospacedSystemFontOfSize_weight(self.size, weight)
        } else {
            NSFont::systemFontOfSize_weight(self.size, weight)
        }
    }

    fn attributes(&self) -> Retained<NSDictionary<NSAttributedStringKey, AnyObject>> {
        let font = self.font();
        let colour = ns(self.colour);
        let para = NSMutableParagraphStyle::new();
        para.setLineBreakMode(if self.wrap {
            NSLineBreakMode::ByWordWrapping
        } else {
            NSLineBreakMode::ByTruncatingTail
        });
        para.setAlignment(self.align);
        let keys: [&NSAttributedStringKey; 3] = unsafe {
            [
                NSFontAttributeName,
                NSForegroundColorAttributeName,
                NSParagraphStyleAttributeName,
            ]
        };
        let values: [&AnyObject; 3] = [&font, &colour, &para];
        NSDictionary::from_slices(&keys, &values)
    }

    /// Height of one line.
    pub fn line_height(&self) -> f64 {
        let f = self.font();
        (f.ascender() - f.descender() + f.leading()).ceil()
    }
}

fn options() -> NSStringDrawingOptions {
    NSStringDrawingOptions::UsesLineFragmentOrigin
        | NSStringDrawingOptions::TruncatesLastVisibleLine
}

/// Draw text inside `r`, from its top edge, clipped to its height.
pub fn text(s: &str, r: NSRect, st: Style) {
    if s.is_empty() || r.size.width <= 1.0 {
        return;
    }
    let mut r = r;
    if !st.wrap {
        r.size.height = r.size.height.max(st.line_height());
    }
    unsafe {
        NSString::from_str(s).drawWithRect_options_attributes_context(
            r,
            options(),
            Some(&st.attributes()),
            None,
        )
    };
}

/// The size `s` takes when wrapped to `width`.
pub fn measure(s: &str, width: f64, st: Style) -> NSSize {
    if s.is_empty() {
        return NSSize::new(0.0, 0.0);
    }
    let r = unsafe {
        NSString::from_str(s).boundingRectWithSize_options_attributes_context(
            NSSize::new(width, 100_000.0),
            options(),
            Some(&st.attributes()),
            None,
        )
    };
    NSSize::new(r.size.width.ceil(), r.size.height.ceil())
}

/// Width of one line of text.
pub fn width_of(s: &str, st: Style) -> f64 {
    measure(s, 100_000.0, Style { wrap: false, ..st }).width
}

// ---------------------------------------------------------------------------
// Shapes

pub fn fill_rect(r: NSRect, c: Colour) {
    ns(c).setFill();
    NSBezierPath::fillRect(r);
}

pub fn rounded(r: NSRect, radius: f64) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(r, radius, radius)
}

/// A horizontal or vertical one-pixel line.
pub fn hairline(from: NSPoint, to: NSPoint, c: Colour) {
    ns(c).setStroke();
    let path = NSBezierPath::bezierPath();
    path.moveToPoint(from);
    path.lineToPoint(to);
    path.setLineWidth(1.0);
    path.stroke();
}

/// Fill `path` with a soft drop shadow beneath it.
pub fn fill_with_shadow(path: &NSBezierPath, fill: Colour, alpha: f64, blur: f64, dy: f64) {
    NSGraphicsContext::saveGraphicsState_class();
    let shadow = NSShadow::new();
    shadow.setShadowColor(Some(&nsa(Colour(0, 0, 0), alpha)));
    // Shadow offsets are unflipped: negative moves the shadow down.
    shadow.setShadowOffset(NSSize::new(0.0, -dy));
    shadow.setShadowBlurRadius(blur);
    shadow.set();
    ns(fill).setFill();
    path.fill();
    NSGraphicsContext::restoreGraphicsState_class();
}

// ---------------------------------------------------------------------------
// Type icons, drawn in a 16×16 box like Archi's figure icons.

/// Draw the icon for a type (by local name) with its top-left at `at`,
/// scaled by `scale`.
pub fn icon(name: &str, at: NSPoint, scale: f64, ink: Colour) {
    NSGraphicsContext::saveGraphicsState_class();
    let t = NSAffineTransform::transform();
    t.translateXBy_yBy(at.x, at.y);
    t.scaleBy(scale);
    t.concat();
    ns(ink).setStroke();
    ns(ink).setFill();
    glyph(name);
    NSGraphicsContext::restoreGraphicsState_class();
}

fn path() -> Retained<NSBezierPath> {
    let b = NSBezierPath::bezierPath();
    b.setLineWidth(1.2);
    b.setLineJoinStyle(NSLineJoinStyle::Round);
    b.setLineCapStyle(NSLineCapStyle::Round);
    b
}

fn poly(points: &[(f64, f64)], close: bool) {
    let b = path();
    b.moveToPoint(p(points[0].0, points[0].1));
    for &(x, y) in &points[1..] {
        b.lineToPoint(p(x, y));
    }
    if close {
        b.closePath();
    }
    b.stroke();
}

fn line(a: (f64, f64), b: (f64, f64)) {
    poly(&[a, b], false);
}

fn oval(x: f64, y: f64, w: f64, h: f64) {
    let b = NSBezierPath::bezierPathWithOvalInRect(rect(x, y, w, h));
    b.setLineWidth(1.2);
    b.stroke();
}

fn dot(x: f64, y: f64, r: f64) {
    NSBezierPath::bezierPathWithOvalInRect(rect(x - r, y - r, 2.0 * r, 2.0 * r)).fill();
}

fn rrect(x: f64, y: f64, w: f64, h: f64, radius: f64) {
    let b = rounded(rect(x, y, w, h), radius);
    b.setLineWidth(1.2);
    b.stroke();
}

fn arc(cx: f64, cy: f64, r: f64, from: f64, to: f64) {
    let b = path();
    b.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(p(cx, cy), r, from, to);
    b.stroke();
}

fn glyph(name: &str) {
    let n = name;
    match n {
        "BusinessActor" => {
            oval(5.5, 1.0, 5.0, 5.0);
            line((8.0, 6.0), (8.0, 11.0));
            line((3.5, 8.0), (12.5, 8.0));
            poly(&[(4.5, 15.0), (8.0, 11.0), (11.5, 15.0)], false);
        }
        "BusinessRole" | "Stakeholder" => {
            let b = path();
            b.moveToPoint(p(12.0, 4.0));
            b.lineToPoint(p(4.0, 4.0));
            b.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(
                p(4.0, 8.0),
                4.0,
                270.0,
                90.0,
            );
            b.lineToPoint(p(12.0, 12.0));
            b.stroke();
            oval(9.5, 4.0, 5.0, 8.0);
        }
        _ if n.ends_with("Collaboration") => {
            oval(1.0, 3.5, 9.0, 9.0);
            oval(6.0, 3.5, 9.0, 9.0);
        }
        _ if n.ends_with("Interface") => {
            oval(8.0, 4.5, 7.0, 7.0);
            line((1.0, 8.0), (8.0, 8.0));
        }
        _ if n.ends_with("Process") => poly(
            &[
                (1.0, 5.5),
                (9.0, 5.5),
                (9.0, 2.5),
                (15.0, 8.0),
                (9.0, 13.5),
                (9.0, 10.5),
                (1.0, 10.5),
            ],
            true,
        ),
        _ if n.ends_with("Function") => poly(
            &[
                (3.0, 5.0),
                (8.0, 1.5),
                (13.0, 5.0),
                (13.0, 14.5),
                (8.0, 11.0),
                (3.0, 14.5),
            ],
            true,
        ),
        _ if n.ends_with("Interaction") => {
            arc(7.0, 8.0, 5.5, 90.0, 270.0);
            arc(9.0, 8.0, 5.5, 270.0, 90.0);
            line((7.0, 2.5), (7.0, 13.5));
            line((9.0, 2.5), (9.0, 13.5));
        }
        _ if n.ends_with("Event") => {
            let b = path();
            b.moveToPoint(p(1.0, 4.0));
            b.lineToPoint(p(11.0, 4.0));
            b.curveToPoint_controlPoint1_controlPoint2(p(11.0, 12.0), p(16.0, 4.0), p(16.0, 12.0));
            b.lineToPoint(p(1.0, 12.0));
            b.lineToPoint(p(4.5, 8.0));
            b.closePath();
            b.stroke();
        }
        _ if n.ends_with("Service") => rrect(1.0, 4.5, 14.0, 7.0, 3.5),
        "BusinessObject" | "DataObject" => {
            rrect(1.5, 3.0, 13.0, 10.0, 1.0);
            line((1.5, 6.0), (14.5, 6.0));
        }
        "Contract" => {
            rrect(1.5, 3.0, 13.0, 10.0, 1.0);
            line((1.5, 6.0), (14.5, 6.0));
            line((1.5, 10.0), (14.5, 10.0));
        }
        "Representation" | "Deliverable" => {
            let b = path();
            b.moveToPoint(p(1.5, 12.0));
            b.lineToPoint(p(1.5, 3.0));
            b.lineToPoint(p(14.5, 3.0));
            b.lineToPoint(p(14.5, 12.0));
            b.curveToPoint_controlPoint1_controlPoint2(p(1.5, 12.0), p(10.0, 9.0), p(6.0, 15.0));
            b.stroke();
        }
        "Product" => {
            rrect(1.5, 3.0, 13.0, 10.0, 1.0);
            poly(&[(1.5, 6.0), (7.5, 6.0), (7.5, 3.0)], false);
        }
        "ApplicationComponent" => {
            rrect(4.0, 2.0, 10.5, 12.0, 1.0);
            rrect(1.5, 4.5, 5.0, 2.5, 0.5);
            rrect(1.5, 9.0, 5.0, 2.5, 0.5);
        }
        "Node" | "TechnologyNode" => {
            rrect(1.5, 5.0, 10.0, 9.5, 0.5);
            poly(&[(1.5, 5.0), (4.5, 2.0), (14.5, 2.0), (11.5, 5.0)], false);
            poly(&[(14.5, 2.0), (14.5, 11.5), (11.5, 14.5)], false);
        }
        "Device" => {
            rrect(2.0, 2.5, 12.0, 8.5, 1.5);
            line((8.0, 11.0), (8.0, 14.0));
            line((4.5, 14.0), (11.5, 14.0));
        }
        "SystemSoftware" => {
            oval(1.5, 3.5, 10.0, 10.0);
            arc(9.0, 7.0, 5.0, 200.0, 110.0);
        }
        "Artifact" => {
            poly(
                &[
                    (3.0, 1.5),
                    (10.0, 1.5),
                    (13.0, 4.5),
                    (13.0, 14.5),
                    (3.0, 14.5),
                ],
                true,
            );
            poly(&[(10.0, 1.5), (10.0, 4.5), (13.0, 4.5)], false);
        }
        "CommunicationNetwork" => {
            line((3.0, 12.0), (13.0, 4.0));
            dot(3.0, 12.0, 2.0);
            dot(13.0, 4.0, 2.0);
        }
        "Path" => {
            line((1.5, 8.0), (14.5, 8.0));
            poly(&[(4.5, 5.0), (1.5, 8.0), (4.5, 11.0)], false);
            poly(&[(11.5, 5.0), (14.5, 8.0), (11.5, 11.0)], false);
        }
        "Equipment" => {
            oval(1.5, 1.5, 8.0, 8.0);
            oval(8.5, 8.5, 6.0, 6.0);
        }
        "Facility" => poly(
            &[
                (1.5, 14.5),
                (1.5, 3.0),
                (4.5, 3.0),
                (4.5, 8.0),
                (9.0, 5.0),
                (9.0, 8.0),
                (14.5, 5.0),
                (14.5, 14.5),
            ],
            true,
        ),
        "DistributionNetwork" => {
            line((1.5, 6.0), (14.5, 6.0));
            line((1.5, 10.0), (14.5, 10.0));
            poly(&[(12.0, 3.5), (14.5, 6.0), (12.0, 8.5)], false);
            poly(&[(4.0, 7.5), (1.5, 10.0), (4.0, 12.5)], false);
        }
        "Material" => poly(
            &[
                (4.5, 2.0),
                (11.5, 2.0),
                (15.0, 8.0),
                (11.5, 14.0),
                (4.5, 14.0),
                (1.0, 8.0),
            ],
            true,
        ),
        "Location" => {
            let b = path();
            b.moveToPoint(p(8.0, 15.0));
            b.curveToPoint_controlPoint1_controlPoint2(p(3.0, 6.0), p(5.0, 11.0), p(3.0, 8.5));
            b.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(
                p(8.0, 6.0),
                5.0,
                180.0,
                0.0,
            );
            b.curveToPoint_controlPoint1_controlPoint2(p(8.0, 15.0), p(13.0, 8.5), p(11.0, 11.0));
            b.stroke();
            dot(8.0, 6.0, 1.6);
        }
        "Grouping" => {
            let b = rounded(rect(1.5, 3.0, 13.0, 10.5), 1.0);
            b.setLineWidth(1.2);
            let dash = [2.0f64, 2.0];
            unsafe { b.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
            b.stroke();
        }
        "Capability" => {
            for (x, y) in [
                (10.0, 2.0),
                (6.0, 6.0),
                (10.0, 6.0),
                (2.0, 10.0),
                (6.0, 10.0),
                (10.0, 10.0),
            ] {
                rrect(x, y, 4.0, 4.0, 0.3);
            }
        }
        "Resource" => {
            rrect(1.5, 4.5, 11.0, 7.0, 2.0);
            rrect(12.5, 6.5, 2.0, 3.0, 0.5);
            line((4.5, 6.5), (4.5, 9.5));
            line((7.0, 6.5), (7.0, 9.5));
            line((9.5, 6.5), (9.5, 9.5));
        }
        "CourseOfAction" => {
            oval(5.5, 1.5, 9.0, 9.0);
            dot(10.0, 6.0, 1.5);
            line((1.5, 14.5), (6.5, 9.5));
        }
        "ValueStream" => poly(
            &[
                (1.0, 4.0),
                (11.0, 4.0),
                (15.0, 8.0),
                (11.0, 12.0),
                (1.0, 12.0),
                (4.5, 8.0),
            ],
            true,
        ),
        "Driver" => {
            oval(2.5, 2.5, 11.0, 11.0);
            line((8.0, 1.0), (8.0, 15.0));
            line((1.0, 8.0), (15.0, 8.0));
            line((3.0, 3.0), (13.0, 13.0));
            line((13.0, 3.0), (3.0, 13.0));
            dot(8.0, 8.0, 1.8);
        }
        "Assessment" => {
            oval(2.0, 2.0, 9.0, 9.0);
            line((9.5, 9.5), (14.5, 14.5));
        }
        "Goal" => {
            oval(1.5, 1.5, 13.0, 13.0);
            oval(4.5, 4.5, 7.0, 7.0);
            dot(8.0, 8.0, 1.5);
        }
        "Outcome" => {
            oval(1.5, 2.5, 12.0, 12.0);
            oval(4.5, 5.5, 6.0, 6.0);
            line((7.5, 8.5), (14.5, 1.5));
            poly(&[(11.0, 1.5), (14.5, 1.5), (14.5, 5.0)], false);
        }
        "Principle" => {
            rrect(2.0, 2.0, 12.0, 12.0, 2.0);
            line((8.0, 4.5), (8.0, 9.0));
            dot(8.0, 11.5, 1.0);
        }
        "Requirement" => poly(&[(4.5, 4.0), (15.0, 4.0), (11.5, 12.0), (1.0, 12.0)], true),
        "Constraint" => {
            poly(&[(4.5, 4.0), (15.0, 4.0), (11.5, 12.0), (1.0, 12.0)], true);
            line((7.5, 4.0), (4.0, 12.0));
        }
        "Meaning" => {
            let b = path();
            b.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(
                p(5.0, 9.0),
                3.5,
                90.0,
                250.0,
            );
            b.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(
                p(8.5, 6.0),
                4.0,
                190.0,
                340.0,
            );
            b.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle(
                p(11.5, 9.5),
                3.0,
                280.0,
                90.0,
            );
            b.closePath();
            b.stroke();
        }
        "Value" => oval(1.0, 4.0, 14.0, 8.0),
        "WorkPackage" => {
            arc(8.0, 8.0, 5.5, 60.0, 330.0);
            poly(&[(10.0, 0.5), (12.8, 3.4), (9.0, 4.5)], false);
        }
        "Plateau" => {
            let b = path();
            b.setLineWidth(1.8);
            for (x, y) in [(5.0, 4.0), (3.0, 8.0), (1.0, 12.0)] {
                b.moveToPoint(p(x, y));
                b.lineToPoint(p(x + 10.0, y));
            }
            b.stroke();
        }
        "Gap" => {
            oval(1.0, 3.0, 14.0, 10.0);
            line((0.0, 6.5), (16.0, 6.5));
            line((0.0, 9.5), (16.0, 9.5));
        }
        "View" | "DiagramModelReference" | "ArchimateDiagramModel" => {
            rrect(1.0, 1.5, 6.0, 4.5, 1.0);
            rrect(9.0, 1.5, 6.0, 4.5, 1.0);
            rrect(5.0, 10.0, 6.0, 4.5, 1.0);
            line((4.0, 6.0), (7.0, 10.0));
            line((12.0, 6.0), (9.0, 10.0));
        }
        "SketchModel" => {
            let b = path();
            b.moveToPoint(p(2.0, 12.0));
            b.curveToPoint_controlPoint1_controlPoint2(p(14.0, 4.0), p(5.0, 2.0), p(9.0, 14.0));
            b.stroke();
        }
        "CanvasModel" => {
            rrect(1.5, 2.5, 13.0, 11.0, 1.5);
            line((1.5, 6.0), (14.5, 6.0));
        }
        "Note" => {
            poly(
                &[
                    (2.0, 2.0),
                    (14.0, 2.0),
                    (14.0, 10.5),
                    (10.5, 14.0),
                    (2.0, 14.0),
                ],
                true,
            );
            line((4.5, 6.0), (11.5, 6.0));
            line((4.5, 9.0), (9.5, 9.0));
        }
        "Group" => {
            rrect(1.5, 4.0, 13.0, 10.0, 1.0);
            rrect(1.5, 1.5, 7.0, 2.5, 0.5);
        }
        _ if n.ends_with("Relationship") => {
            line((1.5, 13.5), (14.5, 2.5));
            poly(&[(9.0, 2.5), (14.5, 2.5), (14.5, 8.0)], false);
        }
        _ => rrect(2.5, 2.5, 11.0, 11.0, 2.5),
    }
}

/// A rounded tile with a type icon centred in it, as in the inspector header.
pub fn icon_tile(name: &str, r: NSRect, swatch: Swatch) {
    let tile = rounded(r, 8.0);
    ns(swatch.fill).setFill();
    tile.fill();
    ns(swatch.border).setStroke();
    tile.setLineWidth(1.0);
    tile.stroke();
    let scale = (r.size.width * 0.55) / 16.0;
    let s = 16.0 * scale;
    icon(
        name,
        p(
            r.origin.x + (r.size.width - s) / 2.0,
            r.origin.y + (r.size.height - s) / 2.0,
        ),
        scale,
        swatch.ink,
    );
}

// ---------------------------------------------------------------------------
// Fading a group of drawing as one

#[repr(C)]
#[allow(dead_code)] // Only ever behind a pointer.
struct CGContextOpaque {
    _private: [u8; 0],
}

// SAFETY: `-[NSGraphicsContext CGContext]` returns a `CGContextRef`, a
// pointer to the opaque `struct CGContext`.
unsafe impl objc2::encode::RefEncode for CGContextOpaque {
    const ENCODING_REF: objc2::encode::Encoding =
        objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGContext", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGContextSetAlpha(c: *mut CGContextOpaque, alpha: f64);
    fn CGContextBeginTransparencyLayer(c: *mut CGContextOpaque, aux: *const std::ffi::c_void);
    fn CGContextEndTransparencyLayer(c: *mut CGContextOpaque);
}

/// Draw `f` as one layer at `alpha`, so overlapping shapes fade together
/// rather than showing through each other.
pub fn with_alpha(alpha: f64, f: impl FnOnce()) {
    if alpha >= 0.999 {
        f();
        return;
    }
    if alpha <= 0.001 {
        return;
    }
    let Some(ctx) = NSGraphicsContext::currentContext() else {
        f();
        return;
    };
    let cg: *mut CGContextOpaque = unsafe { objc2::msg_send![&*ctx, CGContext] };
    if cg.is_null() {
        f();
        return;
    }
    NSGraphicsContext::saveGraphicsState_class();
    // SAFETY: `cg` is the current context's live CGContext, used only
    // while drawing into it, and every begin is matched by an end.
    unsafe {
        CGContextSetAlpha(cg, alpha);
        CGContextBeginTransparencyLayer(cg, std::ptr::null());
    }
    f();
    unsafe { CGContextEndTransparencyLayer(cg) };
    NSGraphicsContext::restoreGraphicsState_class();
}

/// Slow at both ends.
pub fn ease_in_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

/// 0 before `a`, 1 after `b`, smooth between.
pub fn smooth(a: f64, b: f64, t: f64) -> f64 {
    let x = ((t - a) / (b - a)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
