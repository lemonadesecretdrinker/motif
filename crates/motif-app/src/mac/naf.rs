//! NAF v4 in the app.
//!
//! View > NAF holds a submenu per grid row with its viewpoints. Picking one
//! builds that NAF view from the model (taxonomies as nested maps, the
//! operational concept as a scene) and shows it, governed by `naf:<code>`
//! so its palette and checks follow the viewpoint. The same menu shows the
//! grid (what the model holds for each viewpoint), the dictionary (NAF A1,
//! with checks and Simplified Technical English on definitions) and
//! exports the ontology as OWL and SKOS.

use super::{actor, Delegate};
use motif_model::Command;
use objc2::{sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSMenu, NSMenuItem};
use objc2_foundation::{ns_string, NSString};

/// Menu tags at or above this show a page rather than make a view.
const GRID: isize = 10_000;
const DICTIONARY: isize = 10_001;
const ONTOLOGY: isize = 10_002;
const INSTALL: isize = 10_003;

/// The View menu's NAF item.
pub(super) fn menu_item(
    mtm: objc2::MainThreadMarker,
    delegate: &Delegate,
) -> objc2::rc::Retained<NSMenuItem> {
    let f = motif_naf::framework();
    let item = |title: &str, tag: isize| {
        let i = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(sel!(nafAction:)),
                ns_string!(""),
            )
        };
        unsafe { i.setTarget(Some(delegate)) };
        i.setTag(tag);
        i
    };
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("NAF"));
    menu.addItem(&item("NAF Grid\u{2026}", GRID));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    for r in &f.rows {
        let sub = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(&r.name));
        for (tag, vp) in f.viewpoints.iter().enumerate() {
            if vp.row == r.code && vp.column.is_some() {
                sub.addItem(&item(&format!("{} {}", vp.code, vp.name), tag as isize));
            }
        }
        let holder = NSMenuItem::new(mtm);
        holder.setTitle(&NSString::from_str(&format!("{} {}", r.code, r.name)));
        holder.setSubmenu(Some(&sub));
        menu.addItem(&holder);
    }
    let maps = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Mapping"));
    for (tag, vp) in f.viewpoints.iter().enumerate() {
        if vp.column.is_none() {
            maps.addItem(&item(&format!("{} {}", vp.code, vp.name), tag as isize));
        }
    }
    let holder = NSMenuItem::new(mtm);
    holder.setTitle(ns_string!("Mapping Viewpoints"));
    holder.setSubmenu(Some(&maps));
    menu.addItem(&holder);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item("Dictionary\u{2026}", DICTIONARY));
    menu.addItem(&item("Export Ontology (OWL and SKOS)\u{2026}", ONTOLOGY));
    menu.addItem(&item("Add NAF Specialisations", INSTALL));
    let top = NSMenuItem::new(mtm);
    top.setTitle(ns_string!("NAF"));
    top.setSubmenu(Some(&menu));
    top
}

/// Write a page to a temporary file and open it in the default browser.
pub(super) fn show_page(name: &str, html: &str) -> std::io::Result<std::path::PathBuf> {
    let dir = std::env::temp_dir().join("motif-naf");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(name);
    std::fs::write(&path, html)?;
    if std::env::var_os("MOTIF_SNAPSHOT").is_none() {
        std::process::Command::new("open").arg(&path).spawn()?;
    }
    Ok(path)
}

impl Delegate {
    pub(super) fn naf_action(&self, tag: isize) {
        match tag {
            GRID => self.naf_grid(),
            DICTIONARY => self.naf_dictionary(),
            ONTOLOGY => self.naf_ontology(),
            INSTALL => self.naf_install(),
            t if t >= 0 => {
                let f = motif_naf::framework();
                if let Some(vp) = f.viewpoints.get(t as usize) {
                    self.make_naf_view(&vp.code.clone());
                }
            }
            _ => {}
        }
    }

    /// Build the NAF view for `code` from the model and show it.
    pub(super) fn make_naf_view(&self, code: &str) -> bool {
        let f = motif_naf::framework();
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else {
                return false;
            };
            let mut cmds = vec![];
            let mut meta = doc.model().meta().clone();
            if f.install(&mut meta) > 0 {
                cmds.push(Command::SetMeta(Box::new(meta)));
            }
            motif_naf::view(&f, doc.model(), &actor(), code).map(|v| (cmds, v))
        };
        let (mut cmds, view) = match made {
            Ok(m) => m,
            Err(e) => {
                let vp = f.viewpoint(code);
                let what = vp
                    .map(|v| {
                        let names: Vec<String> = v
                            .concepts
                            .iter()
                            .filter_map(|c| f.concept(c))
                            .map(|c| c.name().to_string())
                            .collect();
                        format!(
                            "{e}. {} {} shows {}.",
                            v.code,
                            v.name,
                            if names.is_empty() {
                                "correspondences between views".into()
                            } else {
                                names.join(", ")
                            }
                        )
                    })
                    .unwrap_or_else(|| e.to_string());
                self.alert("That NAF view could not be made", &what);
                return false;
            }
        };
        let id = view.id.clone();
        let form = f.viewpoint(code).map(|v| v.form);
        cmds.push(Command::CreateView(Box::new(view)));
        if !self.apply_edit(cmds, None) {
            return false;
        }
        // Parts inside their wholes, where the model says so.
        if !matches!(
            form,
            Some(
                motif_framework::Form::Scene
                    | motif_framework::Form::Roadmap
                    | motif_framework::Form::Taxonomy
            )
        ) {
            let nesting = {
                let doc = self.ivars().doc.borrow();
                doc.as_ref()
                    .and_then(|d| motif_naf::nest(d.model(), &actor(), &id).ok())
                    .unwrap_or_default()
            };
            if !nesting.is_empty() {
                self.apply_edit(nesting, None);
            }
        }
        let index = self.ivars().views.borrow().iter().position(|v| *v == id);
        if let Some(i) = index {
            self.show_view(i);
            self.zoom(super::ZoomAction::Fit);
        }
        true
    }

    fn naf_grid(&self) {
        let page = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let f = motif_naf::framework();
            let cells = motif_naf::coverage(&f, doc.model(), &actor());
            motif_naf::grid_html(&f, &cells, &doc.model().meta().name)
        };
        if let Err(e) = show_page("naf-grid.html", &page) {
            self.alert("The NAF grid could not be shown", &e.to_string());
        }
    }

    fn naf_dictionary(&self) {
        let page = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let mut d = motif_naf::dictionary(doc.model(), &actor());
            motif_naf::check_definitions(&mut d, motif_naf::ste_strength(doc.model()));
            d.findings.sort_by_key(|f| f.severity);
            d.html()
        };
        if let Err(e) = show_page("dictionary.html", &page) {
            self.alert("The dictionary could not be shown", &e.to_string());
        }
    }

    fn naf_ontology(&self) {
        let (name, text) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let lex = motif_onto::Lexicon::default();
            let (text, _) = motif_onto::owl::write(doc.model(), &actor(), &lex, |_| true);
            (format!("{}.ttl", self.model_name()), text)
        };
        let Some(path) = self.ask_path(
            "The model as an OWL 2 ontology with a SKOS vocabulary. Every class sits under its Motif core concept.",
            &name,
            "Export",
        ) else {
            return;
        };
        if let Err(e) = std::fs::write(&path, text) {
            self.alert("The ontology could not be written", &e.to_string());
        }
    }

    fn naf_install(&self) {
        let cmds = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            motif_naf::stamp(&motif_naf::framework(), doc.model(), &actor())
        };
        if cmds.is_empty() {
            self.alert(
                "Nothing to add",
                "The model already has the NAF specialisations, and every NAF element's core meaning is saved.",
            );
            return;
        }
        self.apply_edit(cmds, None);
    }

    /// `MOTIF_NAF=<code>[,<code>...]` makes NAF views for snapshots;
    /// `MOTIF_NAF=grid` or `dictionary` writes that page instead.
    pub(super) fn scripted_naf(&self) {
        let Ok(spec) = std::env::var("MOTIF_NAF") else {
            return;
        };
        for code in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            match code {
                "grid" => self.naf_grid(),
                "dictionary" => self.naf_dictionary(),
                c => {
                    self.make_naf_view(c);
                }
            }
        }
    }
}
