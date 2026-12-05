//! Fewer lines on a view: "made of", "groups" and "assigned to" lines
//! drawn as nesting instead (always on relationships the model has), and
//! automatic layout for what is left. Each is one undo step.

use super::panels::Block;
use super::{actor, display_name, rect, Delegate};
use motif_edit::contain;
use motif_layout::LayoutEngine;
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Command, Model};
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAutoresizingMaskOptions, NSScrollView, NSTextView,
};
use objc2_foundation::{ns_string, NSString};

/// The view inspector's "Fewer lines" section.
pub fn view_section(b: &mut Vec<Block>, model: &Model, a: &Actor, v: &View) {
    let n = contain::candidates(model, a, v).len();
    let lines = v.connections().len();
    if lines == 0 && n == 0 {
        return;
    }
    b.push(Block::Section("Fewer lines".into()));
    if n > 0 {
        b.push(Block::Muted(format!(
            "{n} of the {lines} lines say one element is made of, groups or is assigned to another. They can be drawn as one inside the other instead."
        )));
        b.push(Block::Button {
            label: format!("Draw {n} as Nesting\u{2026}"),
            key: "contain".into(),
            primary: true,
        });
    }
    b.push(Block::Button {
        label: "Arrange Automatically".into(),
        key: "arrange".into(),
        primary: false,
    });
}

impl Delegate {
    /// Show what would nest, then nest it.
    pub(super) fn contain_view(&self, ask: bool) {
        let Some(view) = self.current_view() else {
            return;
        };
        let (chosen, list) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let (m, a) = (doc.model(), actor());
            let Ok(v) = m.view(&a, &view) else { return };
            let chosen = contain::candidates(m, &a, v);
            let name = |id| {
                m.get(&a, id)
                    .map(|c| display_name(&c.name).to_string())
                    .unwrap_or_default()
            };
            let list: Vec<String> = chosen
                .iter()
                .map(|c| format!("\u{2022} {} inside {}", name(&c.child), name(&c.parent)))
                .collect();
            (chosen, list)
        };
        if chosen.is_empty() {
            return;
        }
        if ask {
            let mtm = self.mtm();
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str(&format!(
                "Draw {} line{} as nesting?",
                chosen.len(),
                if chosen.len() == 1 { "" } else { "s" }
            )));
            alert.setInformativeText(ns_string!(
                "Each element goes inside the one it belongs to, and the line is hidden while it is there. The relationships stay in the model, in Lens and in Archi. Shapes beside and below move along to make room. Undo puts it all back."
            ));
            alert.addButtonWithTitle(ns_string!("Draw as Nesting"));
            alert.addButtonWithTitle(ns_string!("Cancel"));
            let scroll =
                NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect(0.0, 0.0, 460.0, 200.0));
            scroll.setHasVerticalScroller(true);
            scroll.setBorderType(objc2_app_kit::NSBorderType::BezelBorder);
            let text =
                NSTextView::initWithFrame(NSTextView::alloc(mtm), rect(0.0, 0.0, 456.0, 200.0));
            text.setString(&NSString::from_str(&list.join("\n")));
            text.setEditable(false);
            text.setRichText(false);
            text.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(13.0)));
            text.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
            scroll.setDocumentView(Some(&text));
            alert.setAccessoryView(Some(&scroll));
            if alert.runModal() != NSAlertFirstButtonReturn {
                return;
            }
        }
        let plan = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            contain::contain(doc.model(), &actor(), &view, chosen)
        };
        match plan {
            Ok(p) => {
                self.apply_edit(p.commands, None);
            }
            Err(e) => self.alert("The view could not be changed", &e.to_string()),
        }
    }

    /// Lay the view out automatically: flow left to right, nesting kept.
    pub(super) fn arrange_view(&self) {
        let Some(view) = self.current_view() else {
            return;
        };
        let made: Result<Vec<Command>, String> = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let Ok(v) = doc.model().view(&actor(), &view) else {
                return;
            };
            let mut options = motif_layout::LayoutOptions::new();
            options.insert(motif_layout::options::DIRECTION.into(), "RIGHT".into());
            motif_layout::Layered
                .layout(&motif_layout::graph_of(v), &options)
                .map(|p| vec![Command::ReplaceView(Box::new(motif_layout::apply(v, &p)))])
                .map_err(|e| e.to_string())
        };
        match made {
            Ok(c) => {
                self.apply_edit(c, None);
                self.zoom(super::panels::ZoomAction::Fit);
            }
            Err(e) => self.alert("The view could not be arranged", &e),
        }
    }

    /// `MOTIF_CONTAIN=1` draws the view's nesting lines as nesting, and
    /// `MOTIF_ARRANGE=1` lays it out, without asking, for screenshots.
    pub(super) fn scripted_tidy(&self) {
        if std::env::var("MOTIF_CONTAIN").is_ok() {
            self.contain_view(false);
        }
        if std::env::var("MOTIF_ARRANGE").is_ok() {
            self.arrange_view();
        }
    }
}
