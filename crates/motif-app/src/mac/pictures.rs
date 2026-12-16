//! Pictures on the canvas: a view (or one shape) shown as pictures from
//! image packs instead of ArchiMate figures. The scene decides where each
//! picture goes; this draws it. Every picture still shows a typed element:
//! a shape with no picture in its packs gets a token naming its type.

use super::canvas::Decor;
use super::draw::{self, rect, rounded, Style, Weight};
use super::theme::{self, ns, nsa, Swatch};
use motif_render::{Label, Picture, Rect};
use objc2::rc::Retained;
use objc2::{AnyThread, DefinedClass};
use objc2_app_kit::{
    NSBitmapImageRep, NSCompositingOperation, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage,
    NSTextAlignment,
};
use objc2_foundation::{NSData, NSPoint, NSRect, NSSize};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// Each element's picture outside views (boards, cards, chips), by its
    /// `data:` URI. Rebuilt when the document or its packs change.
    static ELEMENTS: RefCell<HashMap<motif_model::ObjectId, String>> =
        RefCell::new(HashMap::new());
    /// Images by their `data:` URI, decoded once. `None` when AppKit could
    /// not read the image, so it is drawn as a token instead.
    static IMAGES: RefCell<HashMap<String, Option<Retained<NSImage>>>> =
        RefCell::new(HashMap::new());
}

/// The image for a picture, decoded and kept for next time.
pub fn image(href: &str) -> Option<Retained<NSImage>> {
    IMAGES.with(|cache| {
        cache
            .borrow_mut()
            .entry(href.to_string())
            .or_insert_with(|| {
                let bytes = motif_pack::data_uri_bytes(href)?;
                let data = NSData::with_bytes(&bytes);
                let img = NSImage::initWithData(NSImage::alloc(), &data)?;
                // Drawn from a bitmap made once: an SVG redrawn live at each
                // zoom and scroll can come back blank.
                Some(raster(&img).unwrap_or(img))
            })
            .clone()
    })
}

/// The image drawn once into a bitmap, at most 640 pixels on its long
/// side: sharp at the canvas's largest zoom on a Retina screen.
fn raster(img: &NSImage) -> Option<Retained<NSImage>> {
    raster_at(img, 640.0)
}

/// The image drawn once into a bitmap `long` pixels on its long side.
fn raster_at(img: &NSImage, long: f64) -> Option<Retained<NSImage>> {
    let size = img.size();
    let (w, h) = if size.width > 0.0 && size.height > 0.0 {
        (size.width, size.height)
    } else {
        (1.0, 1.0)
    };
    let k = long / w.max(h);
    let (pw, ph) = ((w * k).round().max(1.0), (h * k).round().max(1.0));
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            pw as isize,
            ph as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }?;
    let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&ctx));
    img.drawInRect_fromRect_operation_fraction(
        NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(pw, ph)),
        NSRect::ZERO,
        NSCompositingOperation::Copy,
        1.0,
    );
    ctx.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    let out = NSImage::initWithSize(NSImage::alloc(), NSSize::new(w * k / 4.0, h * k / 4.0));
    out.addRepresentation(&rep);
    Some(out)
}

/// A view's operational scene (an OV-1 drawing in SVG), made into a
/// bitmap twice its size so it stays sharp on a Retina screen.
pub fn scene_image(svg: &str, width: f64, height: f64) -> Option<Retained<NSImage>> {
    let img = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(svg.as_bytes()))?;
    img.setSize(NSSize::new(width, height));
    raster_at(&img, 2.0 * width.max(height))
}

/// Work out every element's picture, for boards, cards and chips. Called
/// when a document opens and after every change.
pub fn index(model: &motif_model::Model, images: &motif_pack::Images) {
    let a = super::actor();
    let mut uris: HashMap<(String, String), String> = HashMap::new();
    let mut found = HashMap::new();
    for c in model.visible(&a) {
        if model
            .registry()
            .instantiable(&c.ty, motif_meta::ConceptKind::Element)
            .is_err()
        {
            continue;
        }
        let Some((source, href, _)) = motif_render::concept_picture(model, images, c) else {
            continue;
        };
        // One copy of each URI, however many elements share the picture.
        let href = match source {
            motif_render::PictureSource::Pack { pack, file } => {
                uris.entry((pack, file)).or_insert(href).clone()
            }
            motif_render::PictureSource::Model { .. } => href,
        };
        found.insert(c.id.clone(), href);
    }
    ELEMENTS.with(|e| *e.borrow_mut() = found);
}

/// Draw an element's picture in `at`, if it has one. Returns whether it
/// drew, so callers can leave room only when there is a picture.
pub fn badge(id: &motif_model::ObjectId, at: NSRect, draw_it: bool) -> bool {
    let Some(img) = ELEMENTS
        .with(|e| e.borrow().get(id).cloned())
        .and_then(|h| image(&h))
    else {
        return false;
    };
    if draw_it {
        unsafe {
            img.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
                at,
                NSRect::ZERO,
                NSCompositingOperation::SourceOver,
                1.0,
                true,
                None,
            );
        }
    }
    true
}

/// Whether an element has a picture to show.
pub fn has_badge(id: &motif_model::ObjectId) -> bool {
    ELEMENTS.with(|e| e.borrow().contains_key(id))
}

fn nsrect(r: &Rect) -> NSRect {
    rect(r.x, r.y, r.w, r.h)
}

/// A picture, or a token naming the type when there is none.
pub fn picture(p: &Picture, d: &Decor) {
    let at = nsrect(&p.at);
    match p.href.as_deref().and_then(image) {
        Some(img) => unsafe {
            img.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
                at,
                NSRect::ZERO,
                NSCompositingOperation::SourceOver,
                1.0,
                true,
                None,
            );
        },
        None => token(&p.at, d),
    }
}

fn token(r: &Rect, d: &Decor) {
    let inset = r.w * 0.08;
    let body = rounded(
        rect(
            r.x + inset,
            r.y + inset,
            r.w - 2.0 * inset,
            r.h - 2.0 * inset,
        ),
        r.w * 0.18,
    );
    ns(d.swatch.fill).setFill();
    body.fill();
    ns(d.swatch.border).setStroke();
    body.setLineWidth(1.0);
    body.stroke();
    if !d.icon.is_empty() && r.w >= 40.0 {
        draw::icon(
            &d.icon,
            draw::p(r.x + r.w / 2.0 - 9.0, r.y + r.h * 0.22),
            0.75,
            d.swatch.ink,
        );
    }
    let st = Style::new(9.0, Weight::Medium, d.swatch.ink)
        .wrapped()
        .aligned(NSTextAlignment::Center);
    draw::text(
        &d.type_label,
        rect(
            r.x + inset + 2.0,
            r.y + r.h * 0.5,
            r.w - 2.0 * inset - 4.0,
            r.h * 0.42,
        ),
        st,
    );
}

/// A shape drawn as a picture, with its name underneath or beside it.
pub fn shape(r: &Rect, p: &Picture, d: &Decor, label: Option<&Label>) {
    picture(p, d);
    let Some(name) = label.map(|l| l.text.as_str()).filter(|t| !t.is_empty()) else {
        return;
    };
    let st = Style::new(11.5, Weight::Medium, theme::INK).wrapped();
    if p.name_beside {
        let x = p.at.x + p.at.w + 5.0;
        let w = (r.x + r.w - x).max(40.0);
        let h = draw::measure(name, w, st)
            .height
            .min(st.line_height() * 3.0);
        draw::text(
            name,
            rect(x, p.at.y + p.at.h / 2.0 - h / 2.0, w, h + 2.0),
            st,
        );
    } else {
        // The whole name, never split inside a word: the scene left room
        // for it.
        draw::text(
            name,
            name_box(r, p, name),
            st.aligned(NSTextAlignment::Center),
        );
    }
}

/// Where a picture's name is drawn under it, as the Mac sets the text.
pub fn name_box(r: &Rect, p: &Picture, name: &str) -> NSRect {
    let st = Style::new(11.5, Weight::Medium, theme::INK).wrapped();
    let longest = name
        .split_whitespace()
        .map(|w| draw::width_of(w, st))
        .fold(0.0, f64::max);
    let w = r.w.max(96.0).max(longest + 2.0);
    let c = p.at.x + p.at.w / 2.0;
    let h = draw::measure(name, w, st).height + 2.0;
    rect(c - w / 2.0, p.at.y + p.at.h + 1.0, w, h)
}

/// A shape holding other shapes, in pictures: a soft region in its layer's
/// colour, with its picture as a badge and its name beside the badge.
pub fn region(r: &Rect, p: Option<&Picture>, swatch: Swatch, name: &str) {
    let body = rounded(nsrect(r), 12.0);
    nsa(swatch.fill, 0.35).setFill();
    body.fill();
    nsa(swatch.border, 0.6).setStroke();
    body.setLineWidth(1.2);
    body.stroke();
    let st = Style::new(12.0, Weight::Semibold, theme::INK);
    match p {
        Some(p) => {
            let d = Decor {
                kind: super::canvas::Kind::Element,
                icon: String::new(),
                type_label: String::new(),
                swatch,
                concept: None,
                view_ref: None,
                has_children: true,
            };
            picture(p, &d);
            let x = p.at.x + p.at.w + 3.0;
            draw::text(
                name,
                rect(
                    x,
                    r.y - st.line_height() - 3.0,
                    (r.w - 30.0).max(40.0),
                    st.line_height(),
                ),
                st,
            );
        }
        None => {
            draw::text(
                name,
                rect(
                    r.x + 12.0,
                    r.y + 8.0,
                    (r.w - 24.0).max(40.0),
                    st.line_height(),
                ),
                st,
            );
        }
    }
}

/// A picture for a menu item: the type's pack picture at menu size. A
/// fresh image, so sizing it leaves the canvas's copy alone.
pub fn menu_image(href: &str) -> Option<Retained<NSImage>> {
    let bytes = motif_pack::data_uri_bytes(href)?;
    let img = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&bytes))?;
    img.setSize(NSSize::new(20.0, 20.0));
    Some(img)
}

// ---------------------------------------------------------------------------
// Switching views and shapes between ArchiMate and pictures

use super::canvas::CanvasState;
use super::panels::Block;
use super::Delegate;
use motif_edit::Document;
use motif_model::view::{PictureChoice, Representation, View};
use motif_model::{Command, ObjectId};
use motif_render::{Item, Look, PictureSource};

/// The packs a document can draw with: the built-in ones, then the shared
/// ones (Motif's packs folder and `MOTIF_PACKS`, where ArchiSense's packs
/// go), then those in its folder's `packs/`. A pack that fails to load is
/// reported and skipped.
pub fn images_for(doc: &Document) -> motif_pack::Images {
    let registry = doc.model().registry();
    let mut packs = motif_pack::builtin(registry);
    let local = doc
        .folder()
        .map(|f| motif_pack::discover(&f.join("packs"), registry))
        .unwrap_or_default();
    for p in motif_pack::shared(registry).into_iter().chain(local) {
        match p {
            Ok(p) => packs.push(p),
            Err(e) => eprintln!("Motif: image pack not loaded: {e}"),
        }
    }
    motif_pack::Images::new(packs)
}

/// The inspector's "Pictures" section for a view: how it is shown and
/// which packs it draws from. Each pack row turns that pack on or off.
/// `shown` is what the canvas shows now, which may be the session's
/// choice rather than the view's saved one.
pub fn view_section(
    b: &mut Vec<Block>,
    view: &View,
    images: &motif_pack::Images,
    shown: Representation,
    scene: Option<&str>,
) {
    let drawn_in = motif_render::notation::Notation::of(view).label();
    let pictures = shown == Representation::Pictures;
    b.push(Block::Section("Show As".into()));
    b.push(Block::Field(
        "Showing".into(),
        match (shown, scene) {
            (Representation::Pictures, Some(_)) => "Operational scene".to_string(),
            (Representation::Pictures, None) => "Pictures".to_string(),
            (Representation::Domain, _) => domain_label(view, images),
            _ => drawn_in.to_string(),
        },
    ));
    if let (true, Some(kit)) = (pictures, scene) {
        b.push(Block::Field("Scene".into(), kit.to_string()));
    }
    for (r, label) in [
        (Representation::Notation, format!("Show as {drawn_in}")),
        (Representation::Domain, "Show as Domain Symbols".to_string()),
        (Representation::Pictures, "Show as Pictures".to_string()),
    ] {
        if r != shown {
            b.push(Block::Button {
                label,
                key: format!("show:{}", r.key()),
                primary: false,
            });
        }
    }
    if pictures {
        // A scene kit fits, or the view has turned its scene off.
        let off = motif_render::ov1::wanted(view).is_none();
        if scene.is_some() || off {
            b.push(Block::Button {
                label: if off {
                    "Show as Scene (OV-1)".into()
                } else {
                    "Show as Plain Pictures".into()
                },
                key: "scene".into(),
                primary: false,
            });
        }
    }
    let symbols: Vec<&str> = images
        .symbols_of(&view.packs)
        .iter()
        .map(|p| p.id())
        .collect();
    let pics: Vec<&str> = images
        .pictures_of(&view.packs)
        .iter()
        .map(|p| p.id())
        .collect();
    b.push(Block::Section("Domain Symbols".into()));
    for p in symbol_sets(images) {
        let on = symbols.contains(&p.id());
        b.push(Block::Row {
            label: short_name(p),
            note: if on { "On".into() } else { "Off".into() },
            key: format!("pack:{}", p.id()),
        });
    }
    b.push(Block::Section("Pictures".into()));
    for p in picture_packs(images) {
        let on = pics.contains(&p.id());
        b.push(Block::Row {
            label: p.manifest.name.clone(),
            note: if on { "On".into() } else { "Off".into() },
            key: format!("pack:{}", p.id()),
        });
    }
    b.push(Block::Muted(
        "Symbols and pictures change how elements look, never what they are. Later packs win."
            .into(),
    ));
}

/// Tags of the picture tick list start here; the symbol sets' at 0.
const PICTURE_TAG: usize = 1000;

/// The domain symbol sets installed (VMware, Cisco, AWS...), in order.
pub fn symbol_sets(images: &motif_pack::Images) -> Vec<&motif_pack::Pack> {
    images
        .packs()
        .iter()
        .filter(|p| p.manifest.symbols)
        .collect()
}

/// The picture packs a view can draw from. Packs with no rules (such as
/// ArchiSense's drawings) choose nothing on their own; their pictures are
/// offered for one shape at a time.
pub fn picture_packs(images: &motif_pack::Images) -> Vec<&motif_pack::Pack> {
    images
        .packs()
        .iter()
        .filter(|p| !p.manifest.symbols && p.images().next().is_some())
        .collect()
}

/// A symbol set's short name, as the switch and its tick list say it.
pub fn short_name(p: &motif_pack::Pack) -> String {
    match p.id() {
        "vmware" => "VMware",
        "cisco" => "Cisco",
        "aws" => "AWS",
        "azure" => "Microsoft Azure",
        "kubernetes" => "Kubernetes",
        "redhat" => "Red Hat",
        "hashicorp" => "HashiCorp",
        "agentic" => "Agentic AI",
        "brands" => "Logos",
        _ => return p.manifest.name.clone(),
    }
    .into()
}

/// What the switch's middle segment says: the view's symbol sets.
pub fn domain_label(view: &View, images: &motif_pack::Images) -> String {
    let on = images.symbols_of(&view.packs);
    match on.as_slice() {
        [] => "Domain".into(),
        [one] => short_name(one),
        [a, b] => format!("{} + {}", short_name(a), short_name(b)),
        [a, rest @ ..] => format!("{} +{}", short_name(a), rest.len()),
    }
}

/// For a selected shape drawn as a picture: what the picture is and where
/// it comes from.
pub fn shape_section(
    b: &mut Vec<Block>,
    canvas: &CanvasState,
    shape: &ObjectId,
    images: &motif_pack::Images,
) {
    let Some(look) = canvas.scene.as_ref().and_then(|s| {
        s.items.iter().find_map(|i| match i {
            Item::Box { id, look, .. } if id == shape => Some(look),
            _ => None,
        })
    }) else {
        return;
    };
    let Some(p) = look.picture() else {
        return;
    };
    b.push(Block::Section("Picture".into()));
    let (shows, from) = match &p.source {
        Some(PictureSource::Pack { pack, .. }) => (
            p.caption.clone().unwrap_or_else(|| "Picture".into()),
            images
                .pack(pack)
                .map(|p| p.manifest.name.clone())
                .unwrap_or_else(|| pack.clone()),
        ),
        Some(PictureSource::Model { path }) => ("Image".into(), format!("This model ({path})")),
        None => (
            "Type token".into(),
            "No pack has a picture for this type".into(),
        ),
    };
    b.push(Block::Field("Shows".into(), shows));
    b.push(Block::Field("From".into(), from));
    if matches!(look, Look::Picture(_) | Look::Region(_)) {
        b.push(Block::Muted(
            "Right-click to show just this shape as ArchiMate or as a picture.".into(),
        ));
    }
}

impl Delegate {
    /// How the canvas shows the view now: the session's choice, else the
    /// current view's own.
    pub(super) fn shown_as(&self) -> Representation {
        self.ivars().pictures_everywhere.get().unwrap_or_else(|| {
            self.current_view_clone()
                .map(|v| v.representation)
                .unwrap_or_default()
        })
    }

    /// Whether the canvas shows pictures now.
    pub(super) fn pictures_on(&self) -> bool {
        self.shown_as() == Representation::Pictures
    }

    /// Show the view on the canvas as pictures (`Some(true)`), in its
    /// notation (`Some(false)`), or flip between the two (`None`).
    pub(super) fn set_view_pictures(&self, pictures: Option<bool>) {
        let want = match pictures.unwrap_or(!self.pictures_on()) {
            true => Representation::Pictures,
            false => Representation::Notation,
        };
        self.set_view_shown(want);
    }

    /// Show the view in its notation, as domain symbols, or as pictures.
    /// The choice holds as you move between views, and is saved with this
    /// one. One undo step.
    pub(super) fn set_view_shown(&self, want: Representation) {
        self.ivars().pictures_everywhere.set(Some(want));
        if let Some(seg) = self.ivars().pictures.borrow().as_ref() {
            seg.setSelectedSegment(want.index() as isize);
        }
        // In Lens the switch changes how Lens draws, and Lens stays.
        if self.ivars().lens.borrow().is_some() {
            self.ivars().work.borrow_mut().pictures_on = want == Representation::Pictures;
            self.lens_frame();
            if let Some(ui) = self.ivars().ui.borrow().as_ref() {
                ui.canvas.redraw();
                ui.tools.redraw();
            }
            return;
        }
        let Some(mut view) = self.current_view_clone() else {
            return;
        };
        if want == view.representation {
            self.after_edit(None);
            return;
        }
        view.representation = want;
        self.apply_edit(vec![Command::ReplaceView(Box::new(view))], None);
    }

    /// The Show As switch's tick list for the open view: domain symbol
    /// sets (`symbols`) or picture packs.
    pub(super) fn tick_menu(&self, symbols: bool) -> Retained<objc2_app_kit::NSMenu> {
        match self.current_view_clone() {
            Some(v) => self.tick_menu_for(&v, symbols),
            None => {
                let none = View::new(
                    ObjectId(String::new()),
                    motif_archimate::t("ArchimateDiagramModel"),
                    "",
                );
                self.tick_menu_for(&none, symbols)
            }
        }
    }

    /// The tick list for `view`. Each item turns its pack on or off and
    /// shows the view that way; at least one stays ticked.
    pub(super) fn tick_menu_for(
        &self,
        view: &View,
        symbols: bool,
    ) -> Retained<objc2_app_kit::NSMenu> {
        use objc2::{sel, MainThreadOnly};
        use objc2_app_kit::{NSControlStateValueOff, NSControlStateValueOn, NSMenu, NSMenuItem};
        use objc2_foundation::NSString;
        let mtm = self.mtm();
        let title = if symbols {
            "Domain Symbols"
        } else {
            "Pictures"
        };
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        menu.setAutoenablesItems(false);
        let images = self.ivars().images.borrow();
        let (packs, on): (Vec<&motif_pack::Pack>, Vec<&str>) = if symbols {
            (
                symbol_sets(&images),
                images
                    .symbols_of(&view.packs)
                    .iter()
                    .map(|p| p.id())
                    .collect(),
            )
        } else {
            (
                picture_packs(&images),
                images
                    .pictures_of(&view.packs)
                    .iter()
                    .map(|p| p.id())
                    .collect(),
            )
        };
        let header = NSMenuItem::new(mtm);
        header.setTitle(&NSString::from_str(if symbols {
            "Show symbols from"
        } else {
            "Show pictures from"
        }));
        header.setEnabled(false);
        menu.addItem(&header);
        for (i, p) in packs.iter().enumerate() {
            let label = if symbols {
                short_name(p)
            } else {
                p.manifest.name.clone()
            };
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(&label),
                    Some(sel!(tickPack:)),
                    &NSString::from_str(""),
                )
            };
            unsafe { item.setTarget(Some(self)) };
            item.setTag(if symbols { i } else { PICTURE_TAG + i } as isize);
            item.setState(if on.contains(&p.id()) {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            if !p.manifest.description.is_empty() {
                item.setToolTip(Some(&NSString::from_str(&p.manifest.description)));
            }
            menu.addItem(&item);
        }
        menu
    }

    /// A tick list item was chosen.
    pub(super) fn tick_pack_tag(&self, tag: isize) {
        let id = {
            let images = self.ivars().images.borrow();
            let tag = tag.max(0) as usize;
            let p = if tag >= PICTURE_TAG {
                picture_packs(&images)
                    .get(tag - PICTURE_TAG)
                    .map(|p| p.id().to_string())
            } else {
                symbol_sets(&images).get(tag).map(|p| p.id().to_string())
            };
            p
        };
        if let Some(id) = id {
            self.tick_pack(&id);
        }
    }

    /// Turn the view's operational scene off (plain pictures) or back on.
    /// Saved with the view as `motif:scene`.
    pub(super) fn toggle_view_scene(&self) {
        let Some(mut view) = self.current_view_clone() else {
            return;
        };
        let key = motif_render::ov1::SCENE_KEY;
        if motif_render::ov1::wanted(&view).is_some() {
            view.properties.retain(|p| p.key != key);
            view.properties.push(motif_model::Property {
                key: key.into(),
                value: "off".into(),
            });
        } else {
            view.properties.retain(|p| p.key != key);
        }
        self.apply_edit(vec![Command::ReplaceView(Box::new(view))], None);
    }

    /// Give the selected shape its own choice, or let it follow the view.
    pub(super) fn set_shape_picture(&self, choice: Option<PictureChoice>) {
        let Some(shape) = self.ivars().canvas.borrow().selected.clone() else {
            return;
        };
        let Some(mut view) = self.current_view_clone() else {
            return;
        };
        let Some(o) = view.object_mut(&shape) else {
            return;
        };
        if o.picture == choice {
            return;
        }
        o.picture = choice;
        self.apply_edit(vec![Command::ReplaceView(Box::new(view))], Some(shape));
    }

    /// Turn one pack (a picture pack or a domain symbol set) on or off for
    /// the view on the canvas. The last pack of its kind stays on.
    pub(super) fn toggle_pack(&self, id: &str) {
        let Some(view) = self.current_view_clone() else {
            return;
        };
        let Some(packs) = self.packs_toggled(&view, id) else {
            return;
        };
        let mut view = view;
        view.packs = packs;
        self.apply_edit(vec![Command::ReplaceView(Box::new(view))], None);
    }

    /// The view's pack list with `id` turned on or off, or `None` when it
    /// is the last of its kind still on.
    fn packs_toggled(&self, view: &View, id: &str) -> Option<Vec<String>> {
        let images = self.ivars().images.borrow();
        let all: Vec<String> = images.packs().iter().map(|p| p.id().to_string()).collect();
        let ids = |ps: Vec<&motif_pack::Pack>| -> Vec<String> {
            ps.iter().map(|p| p.id().to_string()).collect()
        };
        // An empty list (or no pack of one kind) means the packs on by
        // default; spell it out before changing it.
        let defaults = ids(images.chosen(&[]));
        let mut on = ids(images.chosen(&view.packs));
        let symbols = images.is_symbols(id);
        match on.iter().position(|p| p == id) {
            Some(i) => {
                let same_kind = on
                    .iter()
                    .filter(|p| images.is_symbols(p) == symbols)
                    .count();
                if same_kind <= 1 {
                    return None;
                }
                on.remove(i);
            }
            None => {
                // Back in its installed place, so the order stays sensible.
                on.push(id.to_string());
                on.sort_by_key(|p| all.iter().position(|a| a == p).unwrap_or(usize::MAX));
            }
        }
        Some(if on == defaults { vec![] } else { on })
    }

    /// The Show As switch's tick lists: turn a domain symbol set or a
    /// picture pack on or off, and show the view that way. One undo step.
    pub(super) fn tick_pack(&self, id: &str) {
        let Some(mut view) = self.current_view_clone() else {
            return;
        };
        let want = if self.ivars().images.borrow().is_symbols(id) {
            Representation::Domain
        } else {
            Representation::Pictures
        };
        // Ticking while the view shows the other way first shows it this
        // way, with the pack as it was.
        let showing = self.shown_as() == want;
        if showing {
            match self.packs_toggled(&view, id) {
                Some(p) => view.packs = p,
                None => {
                    self.ivars().status.borrow_mut().hint =
                        Some("At least one stays ticked.".into());
                    if let Some(ui) = self.ivars().ui.borrow().as_ref() {
                        ui.status.redraw();
                    }
                    return;
                }
            }
        } else {
            let on = self
                .ivars()
                .images
                .borrow()
                .chosen(&view.packs)
                .iter()
                .any(|p| p.id() == id);
            if !on {
                if let Some(p) = self.packs_toggled(&view, id) {
                    view.packs = p;
                }
            }
        }
        self.ivars().pictures_everywhere.set(Some(want));
        view.representation = want;
        self.apply_edit(vec![Command::ReplaceView(Box::new(view))], None);
    }

    pub(super) fn current_view_clone(&self) -> Option<View> {
        let id = self.current_view()?;
        let doc = self.ivars().doc.borrow();
        let doc = doc.as_ref()?;
        doc.model().view(&super::actor(), &id).ok().cloned()
    }

    /// The pack picture for a type, as the current view would draw it.
    pub(super) fn type_picture(&self, ty: &motif_meta::TypeRef) -> Option<String> {
        let view = self.current_view_clone()?;
        let images = self.ivars().images.borrow();
        let rule = images.picture(
            &view.packs,
            &motif_pack::Query {
                ty,
                specialisation: None,
                properties: &[],
                name: "",
            },
        )?;
        images.data_uri(rule.pack, rule.file)
    }

    /// `MOTIF_PICTURES=1` shows the view on the canvas as pictures, for
    /// checking the look without a person at the screen.
    pub(super) fn scripted_pictures(&self) {
        if std::env::var("MOTIF_PICTURES").is_ok_and(|v| v == "1") {
            self.set_view_pictures(Some(true));
        }
    }
}
