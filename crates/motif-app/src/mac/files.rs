//! Keeping work safe and taking it elsewhere: the ask to save before the
//! model in hand is replaced, and File > Export.

use super::canvas::{self, Decor};
use super::painted::Painted;
use super::{actor, rect, Delegate};
use motif_export::Format;
use motif_model::ObjectId;
use motif_render::Scene;
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSBitmapImageFileType, NSMenu,
    NSMenuItem, NSModalResponseOK, NSOpenPanel,
};
use objc2_foundation::{ns_string, NSDictionary, NSSize, NSString};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The Export menu's items: (title, tag). Tags below 10 are model formats
/// in [`Format::ALL`] order.
const VIEW_SVG: isize = 10;
const VIEW_PNG: isize = 11;
const VIEW_PDF: isize = 12;
const ALL_SVG: isize = 13;
const VIEW_BPMN: isize = 14;
const DOC_HTML: isize = 20;
const DOC_MD: isize = 21;
/// The whole model as one report: views explained, every matrix.
pub(super) const MODEL_REPORT: isize = 22;

/// Space round a view in a picture.
const MARGIN: f64 = 20.0;

/// File > Export, filled in with targets on the delegate.
pub(super) fn export_menu(
    mtm: objc2::MainThreadMarker,
    delegate: &Delegate,
) -> objc2::rc::Retained<NSMenuItem> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Export"));
    let add = |title: &str, tag: isize, key: &str| {
        // SAFETY: the action is a method the delegate defines.
        let i = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(objc2::sel!(exportAs:)),
                &NSString::from_str(key),
            )
        };
        i.setTag(tag);
        unsafe { i.setTarget(Some(delegate)) };
        menu.addItem(&i);
    };
    let heading = |title: &str| {
        // An item with no action shows greyed out, as a heading.
        let i = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                None,
                ns_string!(""),
            )
        };
        menu.addItem(&i);
    };
    heading("Model");
    for (n, f) in Format::ALL.iter().enumerate() {
        let title = format!("{}…", f.name());
        add(
            &title,
            n as isize,
            if *f == Format::Archi { "E" } else { "" },
        );
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    heading("Views");
    add("Current View as SVG…", VIEW_SVG, "");
    add("Current View as PNG…", VIEW_PNG, "");
    add("Current View as PDF…", VIEW_PDF, "");
    add("All Views as SVG…", ALL_SVG, "");
    add("Current View as BPMN 2.0…", VIEW_BPMN, "");
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    heading("Document");
    add("Document as HTML…", DOC_HTML, "");
    add("Document as Markdown…", DOC_MD, "");
    add(
        "Model Report (Views and Matrices) as HTML…",
        MODEL_REPORT,
        "",
    );
    // SAFETY: an item with no action, holding the submenu.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            ns_string!("Export"),
            None,
            ns_string!(""),
        )
    };
    item.setSubmenu(Some(&menu));
    item
}

fn safe_name(s: &str) -> String {
    motif_export::file_stem(s)
}

impl Delegate {
    /// Before the model in hand is replaced or closed: if it has unsaved
    /// changes, ask whether to save them. False means stop. `doing` says
    /// what is about to happen, for the question.
    pub(super) fn confirm_discard(&self, doing: &str) -> bool {
        let (dirty, name) = {
            let doc = self.ivars().doc.borrow();
            match doc.as_ref() {
                Some(d) => (d.is_dirty(), self.model_name()),
                None => (false, String::new()),
            }
        };
        // A scripted run has nobody to answer.
        if !dirty || std::env::var_os("MOTIF_SNAPSHOT").is_some() {
            return true;
        }
        self.finish_rename(true);
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(&format!(
            "Do you want to save the changes you made to “{name}”?"
        )));
        alert.setInformativeText(&NSString::from_str(&format!(
            "You are about to {doing}. Your changes will be lost if you don't save them."
        )));
        alert.addButtonWithTitle(ns_string!("Save"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let dont = alert.addButtonWithTitle(ns_string!("Don't Save"));
        dont.setKeyEquivalent(ns_string!("d"));
        dont.setKeyEquivalentModifierMask(objc2_app_kit::NSEventModifierFlags::Command);
        let answer = alert.runModal();
        if answer == NSAlertFirstButtonReturn {
            self.save();
            // Saving can be cancelled or fail; then nothing is replaced.
            !self
                .ivars()
                .doc
                .borrow()
                .as_ref()
                .is_some_and(|d| d.is_dirty())
        } else {
            answer != NSAlertSecondButtonReturn
        }
    }

    /// File > Export.
    pub(super) fn export_as(&self, tag: isize) {
        self.finish_rename(true);
        match tag {
            VIEW_SVG | VIEW_PNG | VIEW_PDF => self.export_view(tag),
            ALL_SVG => self.export_all_views(),
            VIEW_BPMN => self.export_bpmn(),
            DOC_HTML => self.export_html(),
            DOC_MD => self.export_markdown(),
            MODEL_REPORT => self.export_model_report(),
            n => {
                if let Some(f) = usize::try_from(n).ok().and_then(|i| Format::ALL.get(i)) {
                    self.export_model(*f);
                }
            }
        }
    }

    fn export_model(&self, format: Format) {
        let written = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            motif_export::export(doc.model(), &actor(), format)
        };
        let (files, report) = match written {
            Ok(x) => x,
            Err(e) => {
                self.alert(
                    &format!("The {} could not be made", format.name()),
                    &e.to_string(),
                );
                return;
            }
        };
        let name = self.model_name();
        let message = format!(
            "Write the model as {}. Motif keeps saving to its own folder.",
            format.name()
        );
        let result = if format.is_folder() {
            let Some(dir) = self.ask_path(&message, &name, "Export") else {
                return;
            };
            std::fs::create_dir_all(&dir).and_then(|_| {
                for f in &files {
                    std::fs::write(dir.join(&f.name), &f.bytes)?;
                }
                Ok(())
            })
        } else {
            let suggested = format!("{name}.{}", format.extension());
            let Some(mut path) = self.ask_path(&message, &suggested, "Export") else {
                return;
            };
            if path.extension().is_none_or_not(format.extension()) {
                path.set_extension(format.extension());
            }
            std::fs::write(&path, &files[0].bytes)
        };
        match result {
            Err(e) => self.alert("The export could not be written", &e.to_string()),
            Ok(()) if !report.is_exact() => self.alert(
                &format!("Exported as {}", format.name()),
                &format!(
                    "{} cannot hold everything a Motif model says:\n\n{}",
                    format.name(),
                    report.lines().join("\n")
                ),
            ),
            Ok(()) => {}
        }
    }

    /// The view on the canvas, as a scene and its decoration.
    fn shown_scene(&self) -> Option<(Scene, HashMap<ObjectId, Decor>)> {
        let c = self.ivars().canvas.borrow();
        c.scene.clone().map(|s| (s, c.decor.clone()))
    }

    fn export_view(&self, tag: isize) {
        let Some((scene, decor)) = self.shown_scene() else {
            self.alert(
                "There is no view to export",
                "Open a view in Model first, then export it.",
            );
            return;
        };
        let ext = match tag {
            VIEW_PNG => "png",
            VIEW_PDF => "pdf",
            _ => "svg",
        };
        let name = format!("{}.{ext}", safe_name(&scene.title));
        let Some(mut path) = self.ask_path("Export the view on the canvas.", &name, "Export")
        else {
            return;
        };
        if path.extension().is_none_or_not(ext) {
            path.set_extension(ext);
        }
        let ok = match tag {
            VIEW_SVG => std::fs::write(&path, motif_render::svg(&scene)).is_ok(),
            _ => self.draw_scene(&scene, decor, &path, tag == VIEW_PDF),
        };
        if !ok {
            self.alert("The view could not be written", &path.display().to_string());
        }
    }

    /// The view on the canvas as BPMN 2.0 XML, with its drawing, for
    /// Camunda Modeler, bpmn.io and other BPMN tools.
    fn export_bpmn(&self) {
        let Some(view) = self.current_view() else {
            self.alert(
                "There is no view to export",
                "Open a view in Model first, then export it.",
            );
            return;
        };
        let written = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let name = doc
                .model()
                .visible_views(&actor())
                .find(|v| v.id == view)
                .map(|v| v.name.clone())
                .unwrap_or_default();
            motif_graffle::bpmn::export(doc.model(), &actor(), &view).map(|x| (name, x))
        };
        let (name, (xml, left)) = match written {
            Ok(x) => x,
            Err(e) => {
                self.alert("The BPMN file could not be made", &e);
                return;
            }
        };
        let Some(mut path) = self.ask_path(
            "Write the view as a BPMN 2.0 process. Motif keeps saving to its own folder.",
            &format!("{}.bpmn", safe_name(&name)),
            "Export",
        ) else {
            return;
        };
        if path.extension().is_none_or_not("bpmn") {
            path.set_extension("bpmn");
        }
        if std::fs::write(&path, xml).is_err() {
            self.alert("The view could not be written", &path.display().to_string());
        } else if !left.is_empty() {
            self.alert(
                "Written; BPMN has no place for some elements",
                &format!("Left out: {}.", left.join(", ")),
            );
        }
    }

    /// Draw a scene off screen into a PDF (vector) or a PNG (at twice
    /// screen size, so it stays sharp).
    fn draw_scene(
        &self,
        scene: &Scene,
        decor: HashMap<ObjectId, Decor>,
        path: &Path,
        pdf: bool,
    ) -> bool {
        let scale = if pdf { 1.0 } else { 2.0 };
        let w = (scene.bounds.w + 2.0 * MARGIN) * scale;
        let h = (scene.bounds.h + 2.0 * MARGIN) * scale;
        let shown = scene.clone();
        let view = Painted::new(
            self.mtm(),
            Box::new(move |_, _| canvas::paint_plain(&shown, &decor, scale, MARGIN)),
        );
        view.setFrameSize(NSSize::new(w, h));
        let bounds = rect(0.0, 0.0, w, h);
        let out = NSString::from_str(&path.to_string_lossy());
        if pdf {
            return view
                .dataWithPDFInsideRect(bounds)
                .writeToFile_atomically(&out, true);
        }
        let Some(rep) = view.bitmapImageRepForCachingDisplayInRect(bounds) else {
            return false;
        };
        view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
        let png = unsafe {
            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        };
        png.is_some_and(|data| data.writeToFile_atomically(&out, true))
    }

    /// A scene drawn off screen as PNG bytes at `scale` (2 keeps it sharp
    /// in print), with its size in points.
    pub(super) fn scene_png(
        &self,
        scene: &Scene,
        decor: HashMap<ObjectId, Decor>,
        scale: f64,
    ) -> Option<(Vec<u8>, f64, f64)> {
        let (pw, ph) = (scene.bounds.w + 2.0 * MARGIN, scene.bounds.h + 2.0 * MARGIN);
        let (w, h) = (pw * scale, ph * scale);
        let shown = scene.clone();
        let view = Painted::new(
            self.mtm(),
            Box::new(move |_, _| canvas::paint_plain(&shown, &decor, scale, MARGIN)),
        );
        view.setFrameSize(NSSize::new(w, h));
        let bounds = rect(0.0, 0.0, w, h);
        let rep = view.bitmapImageRepForCachingDisplayInRect(bounds)?;
        view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
        let png = unsafe {
            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        }?;
        Some((png.to_vec(), pw, ph))
    }

    fn export_all_views(&self) {
        let Some(dir) = self.ask_folder() else {
            return;
        };
        let a = actor();
        let result: Result<usize, String> = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let model = doc.model();
            let mut used: HashMap<String, usize> = HashMap::new();
            let mut n = 0;
            let mut err = None;
            for v in model.visible_views(&a) {
                let Ok(scene) = motif_render::scene(model, &a, &v.id) else {
                    continue;
                };
                let base = safe_name(&v.name);
                let k = used.entry(base.clone()).or_insert(0);
                *k += 1;
                let file = if *k == 1 {
                    format!("{base}.svg")
                } else {
                    format!("{base} {k}.svg")
                };
                if let Err(e) = std::fs::write(dir.join(file), motif_render::svg(&scene)) {
                    err = Some(e.to_string());
                    break;
                }
                n += 1;
            }
            err.map_or(Ok(n), Err)
        };
        if let Err(e) = result {
            self.alert("The views could not be written", &e);
        }
    }

    /// File > Publish Model: every view drawn as it shows on the canvas
    /// (pictures included), with words that say what it shows, and every
    /// matrix the model gives. One page, no other files.
    fn export_model_report(&self) {
        let (html, name, views, matrices) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else {
                drop(doc);
                self.alert(
                    "There is no model to publish",
                    "Open or start a model first, then publish it.",
                );
                return;
            };
            let model = doc.model();
            let a = actor();
            let images = self.ivars().images.borrow();
            let report = motif_report::publish(model, &a, &motif_report::Options::default());
            let figure = |v: &ObjectId| {
                motif_render::scene_with(model, &a, v, &images)
                    .ok()
                    .map(|s| motif_render::svg(&s))
            };
            let name = self.model_name();
            let html = report.to_html(&figure, &format!("Published by Motif from {name}"));
            (html, name, report.views.len(), report.matrices.len())
        };
        let Some(mut path) = self.ask_path(
            &format!(
                "Publish the model as one web page: {views} views, each with words that say what it shows, and {matrices} matrices. It opens in any browser and prints to PDF."
            ),
            &format!("{} report.html", safe_name(&name)),
            "Publish",
        ) else {
            return;
        };
        if path.extension().is_none_or_not("html") {
            path.set_extension("html");
        }
        if let Err(e) = std::fs::write(&path, html) {
            self.alert("The report could not be written", &e.to_string());
        }
    }

    /// The published document as one HTML page with its figures drawn in.
    fn export_html(&self) {
        let (html, name) = {
            let s = self.ivars().guide.borrow();
            let Some(doc) = s.doc.as_ref() else {
                drop(s);
                self.alert(
                    "There is no document yet",
                    "Start a design with File > New Design, then export its document.",
                );
                return;
            };
            let name = s
                .design
                .as_ref()
                .map(|d| d.title.clone())
                .unwrap_or_else(|| "Design".into());
            let figure = |v: &ObjectId| s.figures.get(v).map(|d| motif_render::svg(&d.scene));
            (doc.to_html(&figure), name)
        };
        let Some(mut path) = self.ask_path(
            "Write the document as one web page. It opens in any browser, prints to PDF, and opens in Word.",
            &format!("{}.html", safe_name(&name)),
            "Export",
        ) else {
            return;
        };
        if path.extension().is_none_or_not("html") {
            path.set_extension("html");
        }
        if let Err(e) = std::fs::write(&path, html) {
            self.alert("The document could not be written", &e.to_string());
        }
    }
}

impl Delegate {
    /// A folder for the views' pictures.
    fn ask_folder(&self) -> Option<PathBuf> {
        if let Some(to) = std::env::var_os("MOTIF_EXPORT_TO") {
            let dir = PathBuf::from(to);
            std::fs::create_dir_all(&dir).ok()?;
            return Some(dir);
        }
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(false);
        panel.setCanChooseDirectories(true);
        panel.setCanCreateDirectories(true);
        panel.setPrompt(Some(ns_string!("Export")));
        panel.setMessage(Some(ns_string!(
            "Choose a folder. Motif writes one SVG picture for each view."
        )));
        if panel.runModal() != NSModalResponseOK {
            return None;
        }
        let dir = panel.URL().and_then(|u| u.path())?;
        Some(PathBuf::from(dir.to_string()))
    }
}

/// Whether a path's extension is missing or different.
trait ExtCheck {
    fn is_none_or_not(&self, ext: &str) -> bool;
}

impl ExtCheck for Option<&std::ffi::OsStr> {
    fn is_none_or_not(&self, ext: &str) -> bool {
        !self.is_some_and(|e| e.eq_ignore_ascii_case(ext))
    }
}
