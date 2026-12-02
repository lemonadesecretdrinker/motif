//! Colours and layer palette. The app has its own look, softer than Archi's
//! defaults; a fill the modeller chose is kept.

use motif_meta::{Registry, TypeRef};
use motif_render::Colour;
use objc2::rc::Retained;
use objc2_app_kit::NSColor;

pub const WINDOW: Colour = Colour(0xF6, 0xF6, 0xF8);
pub const SIDEBAR: Colour = Colour(0xF3, 0xF3, 0xF6);
pub const CANVAS: Colour = Colour(0xFB, 0xFB, 0xFD);
pub const GRID: Colour = Colour(0xD5, 0xD5, 0xDC);
pub const INSPECTOR: Colour = Colour(0xFA, 0xFA, 0xFB);
pub const HAIRLINE: Colour = Colour(0xE2, 0xE2, 0xE7);
pub const INK: Colour = Colour(0x1D, 0x1D, 0x1F);
pub const INK2: Colour = Colour(0x6E, 0x6E, 0x73);
pub const INK3: Colour = Colour(0x8E, 0x8E, 0x93);
pub const ACCENT: Colour = Colour(0x0A, 0x66, 0xD8);
pub const ROW_SELECTED: Colour = Colour(0xDC, 0xE8, 0xFB);
pub const GOOD: Colour = Colour(0x1F, 0x7A, 0x3F);
pub const GOOD_TINT: Colour = Colour(0xE3, 0xF1, 0xE8);
pub const LINE: Colour = Colour(0x6E, 0x6E, 0x73);
pub const WHITE: Colour = Colour(0xFF, 0xFF, 0xFF);
pub const BLACK: Colour = Colour(0, 0, 0);

pub fn ns(c: Colour) -> Retained<NSColor> {
    nsa(c, 1.0)
}

pub fn nsa(c: Colour, alpha: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(
        c.0 as f64 / 255.0,
        c.1 as f64 / 255.0,
        c.2 as f64 / 255.0,
        alpha,
    )
}

/// Scale a colour towards black: 1.0 keeps it, 0.0 is black.
pub fn shade(c: Colour, k: f64) -> Colour {
    let f = |v: u8| (v as f64 * k).round().clamp(0.0, 255.0) as u8;
    Colour(f(c.0), f(c.1), f(c.2))
}

/// Move a colour towards white: 0.0 keeps it, 1.0 is white.
pub fn tint(c: Colour, k: f64) -> Colour {
    let f = |v: u8| (v as f64 + (255.0 - v as f64) * k).round() as u8;
    Colour(f(c.0), f(c.1), f(c.2))
}

/// Relative luminance, 0 (black) to 1 (white).
pub fn luminance(c: Colour) -> f64 {
    let lin = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
}

/// How one kind of element is painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swatch {
    pub fill: Colour,
    pub border: Colour,
    /// Icon and type-line colour.
    pub ink: Colour,
    /// Name colour.
    pub text: Colour,
}

impl Swatch {
    /// A swatch built around a fill the modeller chose.
    pub fn around(fill: Colour) -> Swatch {
        if luminance(fill) < 0.3 {
            // Dark fills get light text, as Archi does.
            Swatch {
                fill,
                border: shade(fill, 0.8),
                ink: tint(fill, 0.75),
                text: WHITE,
            }
        } else {
            Swatch {
                fill,
                border: shade(fill, 0.78),
                ink: shade(fill, 0.42),
                text: INK,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    Strategy,
    Business,
    Application,
    Technology,
    Motivation,
    Implementation,
    Other,
}

impl Layer {
    pub const ALL: [Layer; 7] = [
        Layer::Strategy,
        Layer::Business,
        Layer::Application,
        Layer::Technology,
        Layer::Motivation,
        Layer::Implementation,
        Layer::Other,
    ];

    pub fn of(registry: &Registry, ty: &TypeRef) -> Layer {
        let is = |n: &str| registry.is_a(ty, &motif_archimate::t(n));
        if is("StrategyElement") {
            Layer::Strategy
        } else if is("BusinessElement") {
            Layer::Business
        } else if is("ApplicationElement") {
            Layer::Application
        } else if is("TechnologyElement") || is("PhysicalElement") {
            Layer::Technology
        } else if is("MotivationElement") {
            Layer::Motivation
        } else if is("ImplementationMigrationElement") {
            Layer::Implementation
        } else {
            Layer::Other
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Layer::Strategy => "Strategy",
            Layer::Business => "Business",
            Layer::Application => "Application",
            Layer::Technology => "Technology",
            Layer::Motivation => "Motivation",
            Layer::Implementation => "Implementation",
            Layer::Other => "Other",
        }
    }

    pub fn swatch(self) -> Swatch {
        let (fill, border, ink) = match self {
            Layer::Strategy => (0xFCEBD3, 0xE5BC7E, 0x8A5A14),
            Layer::Business => (0xFFF6CC, 0xE8D27A, 0x7A6410),
            Layer::Application => (0xDDEEFF, 0x93BDF0, 0x1F5FA8),
            Layer::Technology => (0xE2F4DA, 0x9FCF8C, 0x2F6B1F),
            Layer::Motivation => (0xECE9FC, 0xB3A9EC, 0x4B3BA8),
            Layer::Implementation => (0xFDE4E6, 0xEAA4AB, 0x9A2F3A),
            Layer::Other => (0xF1F1F4, 0xC7C7CE, 0x5A5A60),
        };
        Swatch {
            fill: hex(fill),
            border: hex(border),
            ink: hex(ink),
            text: INK,
        }
    }
}

const fn hex(v: u32) -> Colour {
    Colour((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// The swatch for one element type, with the modeller's fill if they chose
/// one other than Archi's default.
pub fn swatch_for(registry: &Registry, ty: &TypeRef, fill: Option<Colour>) -> Swatch {
    if let Some(f) = fill {
        if f != archi_default(registry, ty) {
            return Swatch::around(f);
        }
    }
    match ty.local_name() {
        "Location" => Swatch {
            fill: hex(0xFDEBD8),
            border: hex(0xE9B27C),
            ink: hex(0x9A5A1A),
            text: INK,
        },
        "Grouping" => Swatch {
            fill: WHITE,
            border: hex(0xB9B9C0),
            ink: INK2,
            text: INK,
        },
        _ => Layer::of(registry, ty).swatch(),
    }
}

/// Archi's default fill for a type, so a stored default isn't mistaken for
/// a choice.
fn archi_default(registry: &Registry, ty: &TypeRef) -> Colour {
    match ty.local_name() {
        "Location" => return Colour(251, 184, 117),
        "Grouping" => return WHITE,
        "Plateau" | "Gap" => return Colour(224, 255, 224),
        _ => {}
    }
    match Layer::of(registry, ty) {
        Layer::Strategy => Colour(245, 222, 170),
        Layer::Business => Colour(255, 255, 181),
        Layer::Application => Colour(181, 255, 255),
        Layer::Technology => Colour(201, 231, 183),
        Layer::Motivation => Colour(204, 204, 255),
        Layer::Implementation => Colour(255, 224, 224),
        Layer::Other => WHITE,
    }
}

/// "ApplicationComponent" → "Application Component".
pub fn type_label(local: &str) -> String {
    let mut out = String::new();
    for (i, ch) in local.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

/// "ServingRelationship" → "Serving".
pub fn relation_label(local: &str) -> String {
    type_label(local.strip_suffix("Relationship").unwrap_or(local))
}
