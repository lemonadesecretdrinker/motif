//! Nesting stands for a relationship, as in Archi. Putting an element
//! inside another (placing it there, or dragging it in) asks how the two
//! relate, offering the relationships ArchiMate allows; the inspector says
//! what a nested element's nesting means, and offers to relate any view's
//! nested elements that nothing in the model relates yet.

use super::panels::Block;
use super::{actor, display_name, rect, theme, Delegate};
use motif_edit::nesting::{self, Nested, Tie};
use motif_meta::TypeRef;
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Model, ObjectId};
use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAutoresizingMaskOptions, NSScrollView, NSTextView,
};
use objc2_foundation::{ns_string, NSString};

fn name(model: &Model, a: &Actor, id: &ObjectId) -> String {
    model
        .get(a, id)
        .map(|c| display_name(&c.name).to_string())
        .unwrap_or_default()
}

/// What nesting by `ty` says, in words.
pub fn says(ty: &TypeRef, parent: &str, child: &str) -> String {
    match ty.local_name() {
        "CompositionRelationship" => format!("{parent} is made of {child}"),
        "AggregationRelationship" => format!("{parent} groups {child}"),
        "AccessRelationship" => format!("{parent} uses {child}"),
        "AssignmentRelationship" => format!("{parent} is assigned to {child}"),
        "RealizationRelationship" => format!("{parent} realises {child}"),
        "SpecializationRelationship" => format!("{parent} is a kind of {child}"),
        other => format!(
            "{parent} \u{2014} {} \u{2014} {child}",
            theme::relation_label(other).to_lowercase()
        ),
    }
}

/// The inspector's "Inside" section for a selected shape nested in an
/// element: what holds it and what that means in the model.
pub fn shape_section(b: &mut Vec<Block>, model: &Model, a: &Actor, v: &View, shape: &ObjectId) {
    let Some(n) = nesting::nested(model, a, v)
        .into_iter()
        .find(|n| &n.child_shape == shape)
    else {
        return;
    };
    let (parent, child) = (name(model, a, &n.parent), name(model, a, &n.child));
    b.push(Block::Section("Inside".into()));
    b.push(Block::Field("Held by".into(), parent.clone()));
    match nesting::tie(model, a, &n.parent, &n.child) {
        Tie::Related(r) => {
            if let Ok(r) = model.get(a, &r) {
                let e = r.endpoints.as_ref();
                let (p, c) = match e {
                    Some(e) if e.source == n.child => (&child, &parent),
                    _ => (&parent, &child),
                };
                b.push(Block::Field(
                    "Means".into(),
                    theme::relation_label(r.ty.local_name()),
                ));
                b.push(Block::Muted(says(&r.ty, p, c)));
            }
        }
        Tie::Unrelated(_) => {
            b.push(Block::Muted(format!(
                "Nothing in the model says how {parent} and {child} relate, so the nesting means nothing outside this view."
            )));
            b.push(Block::Button {
                label: format!("Relate to {parent}\u{2026}"),
                key: format!("nest:{shape}"),
                primary: true,
            });
        }
        Tie::Unrelatable => b.push(Block::Muted(format!(
            "ArchiMate has no relationship for {child} inside {parent}. Consider moving it out."
        ))),
    }
}

/// The view inspector's note on nested elements nothing relates.
pub fn view_section(b: &mut Vec<Block>, model: &Model, a: &Actor, v: &View) {
    let loose = nesting::unrelated(model, a, v).len();
    if loose == 0 {
        return;
    }
    b.push(Block::Section("Nesting".into()));
    b.push(Block::Muted(if loose == 1 {
        "One element sits inside another with nothing in the model to say how they relate.".into()
    } else {
        format!(
            "{loose} elements sit inside others with nothing in the model to say how they relate."
        )
    }));
    b.push(Block::Button {
        label: "Relate Nested Elements\u{2026}".into(),
        key: "nest-all".into(),
        primary: false,
    });
}

impl Delegate {
    /// Nested pairs on the current view whose child is one of `shapes` and
    /// that nothing relates yet.
    pub(super) fn unrelated_children(&self, shapes: &[ObjectId]) -> Vec<Nested> {
        let Some(view) = self.current_view() else {
            return vec![];
        };
        let doc = self.ivars().doc.borrow();
        let Some(doc) = doc.as_ref() else {
            return vec![];
        };
        let (m, a) = (doc.model(), actor());
        let Ok(v) = m.view(&a, &view) else {
            return vec![];
        };
        nesting::unrelated(m, &a, v)
            .into_iter()
            .map(|(n, _)| n)
            .filter(|n| shapes.contains(&n.child_shape))
            .collect()
    }

    /// Ask how a parent relates to what was just put inside it, and add
    /// the relationship chosen. Nothing is asked when ArchiMate allows no
    /// nesting relationship, as in Archi.
    pub(super) fn offer_nesting(&self, pairs: Vec<Nested>) {
        let Some(first) = pairs.first().cloned() else {
            return;
        };
        let Some(view) = self.current_view() else {
            return;
        };
        let (choices, parent, child) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let (m, a) = (doc.model(), actor());
            let mut choices: Vec<TypeRef> = vec![];
            for n in &pairs {
                for t in nesting::choices(m, &a, &n.parent, &n.child) {
                    if !choices.contains(&t) {
                        choices.push(t);
                    }
                }
            }
            let child = if pairs.len() == 1 {
                name(m, &a, &first.child)
            } else {
                format!("these {} elements", pairs.len())
            };
            (choices, name(m, &a, &first.parent), child)
        };
        if choices.is_empty() {
            return;
        }
        // Keep the order ArchiMate's nesting relationships are offered in.
        let order: Vec<TypeRef> = nesting::NESTING_TYPES
            .iter()
            .map(|t| motif_archimate::t(t))
            .filter(|t| choices.contains(t))
            .collect();
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(&format!(
            "How does {parent} relate to {child}?"
        )));
        alert.setInformativeText(&NSString::from_str(&format!(
            "{} now inside {parent}. Nesting stands for a relationship in the model, so it means the same in every view, in Lens and in Archi. The line is hidden while {} inside.",
            if pairs.len() == 1 {
                format!("{child} is")
            } else {
                format!("{} elements are", pairs.len())
            },
            if pairs.len() == 1 { "it stays" } else { "they stay" },
        )));
        for t in &order {
            let sample = if pairs.len() == 1 {
                child.as_str()
            } else {
                "it"
            };
            alert.addButtonWithTitle(&NSString::from_str(&format!(
                "{}: {}",
                theme::relation_label(t.local_name()),
                says(t, &parent, sample)
            )));
        }
        alert.addButtonWithTitle(ns_string!("No Relationship"));
        let picked = (alert.runModal() - NSAlertFirstButtonReturn) as usize;
        let Some(ty) = order.get(picked).cloned() else {
            return;
        };
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let (m, a) = (doc.model(), actor());
            let chosen: Vec<(Nested, TypeRef)> = pairs
                .into_iter()
                .filter(|n| nesting::choices(m, &a, &n.parent, &n.child).contains(&ty))
                .map(|n| (n, ty.clone()))
                .collect();
            nesting::relate(m, &a, &view, &chosen)
        };
        match made {
            Ok(cmds) => {
                self.apply_edit(cmds, None);
            }
            Err(e) => self.alert("That relationship could not be added", &e.to_string()),
        }
    }

    /// The inspector's "Relate to …" for one nested shape.
    pub(super) fn relate_nested_shape(&self, shape: &ObjectId) {
        let pairs = self.unrelated_children(std::slice::from_ref(shape));
        self.offer_nesting(pairs);
    }

    /// Relate every nested element on the view that nothing relates, each
    /// by the first relationship ArchiMate allows, after showing the list.
    pub(super) fn relate_all_nested(&self) {
        let Some(view) = self.current_view() else {
            return;
        };
        let (pairs, list) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let (m, a) = (doc.model(), actor());
            let Ok(v) = m.view(&a, &view) else { return };
            let pairs = nesting::unrelated(m, &a, v);
            let list: Vec<String> = pairs
                .iter()
                .map(|(n, t)| {
                    format!(
                        "\u{2022} {} ({})",
                        says(t, &name(m, &a, &n.parent), &name(m, &a, &n.child)),
                        theme::relation_label(t.local_name()).to_lowercase()
                    )
                })
                .collect();
            (pairs, list)
        };
        if pairs.is_empty() {
            return;
        }
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&format!(
            "Relate {} nested element{}?",
            pairs.len(),
            if pairs.len() == 1 { "" } else { "s" }
        )));
        alert.setInformativeText(ns_string!(
            "Each pair gets the first relationship ArchiMate allows for nesting, as Archi suggests. Check the list; you can change any of them later by selecting the element and its relationship."
        ));
        alert.addButtonWithTitle(&NSString::from_str(&format!(
            "Add {} Relationship{}",
            pairs.len(),
            if pairs.len() == 1 { "" } else { "s" }
        )));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let scroll =
            NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect(0.0, 0.0, 480.0, 220.0));
        scroll.setHasVerticalScroller(true);
        scroll.setBorderType(objc2_app_kit::NSBorderType::BezelBorder);
        let text = NSTextView::initWithFrame(NSTextView::alloc(mtm), rect(0.0, 0.0, 476.0, 220.0));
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
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            nesting::relate(doc.model(), &actor(), &view, &pairs)
        };
        match made {
            Ok(cmds) => {
                self.apply_edit(cmds, None);
            }
            Err(e) => self.alert("Those relationships could not be added", &e.to_string()),
        }
    }
}
