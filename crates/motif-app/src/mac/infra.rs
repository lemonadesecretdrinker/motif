//! Infrastructure design in the app: Edit > Add VCF Blueprint adds one of
//! the VMware Cloud Foundation 9 design blueprints to the model as typed
//! ArchiMate (each element keeps the infrastructure type it stands for).
//! The new elements feed the infrastructure design scope's sections, as
//! anything in the model does.

use super::{actor, Delegate};
use objc2::{sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSMenu, NSMenuItem};
use objc2_foundation::{ns_string, NSString};

/// The Edit menu's blueprint submenu.
pub(super) fn menu_item(
    mtm: objc2::MainThreadMarker,
    delegate: &Delegate,
) -> objc2::rc::Retained<NSMenuItem> {
    let sub = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Add VCF Blueprint"));
    for (tag, p) in motif_guide::blueprints::patterns().iter().enumerate() {
        let i = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(p.name),
                Some(sel!(addBlueprint:)),
                ns_string!(""),
            )
        };
        unsafe { i.setTarget(Some(delegate)) };
        i.setTag(tag as isize);
        i.setToolTip(Some(&NSString::from_str(p.trade_off)));
        sub.addItem(&i);
    }
    let item = NSMenuItem::new(mtm);
    item.setTitle(ns_string!("Add VCF Blueprint"));
    item.setSubmenu(Some(&sub));
    item
}

impl Delegate {
    /// Add blueprint number `tag` to the model, as one undo step.
    pub(super) fn add_blueprint(&self, tag: usize) {
        let Some(p) = motif_guide::blueprints::patterns().into_iter().nth(tag) else {
            return;
        };
        self.add_blueprint_id(p.id);
    }

    fn add_blueprint_id(&self, id: &str) {
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            motif_guide::blueprints::add_to_design(doc.model(), &actor(), id)
        };
        match made {
            Ok(commands) => {
                if !self.apply_edit(commands, None) {
                    return;
                }
                // Then onto the section diagrams, so it is seen at once.
                let placed = {
                    let doc = self.ivars().doc.borrow();
                    let Some(doc) = doc.as_ref() else { return };
                    motif_guide::blueprints::place_all(doc.model(), &actor())
                };
                self.apply_edit(placed, None);
                self.refresh_guide();
            }
            Err(e) => self.alert("The blueprint could not be added", &e.to_string()),
        }
    }

    /// `MOTIF_BLUEPRINT=<id>` adds a blueprint for snapshots, e.g.
    /// `vcf-multi-site-one-region`.
    pub(super) fn scripted_blueprint(&self) {
        if let Ok(id) = std::env::var("MOTIF_BLUEPRINT") {
            self.add_blueprint_id(id.trim());
        }
    }
}
