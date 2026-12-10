//! A shape's own fill colour, chosen in the inspector. The choices are the
//! type's usual colour (no colour of its own) and VMware's palette, from the
//! VMware icon pack's kit. The colour is saved on the shape as Archi saves
//! it (`fillColor`), so it goes to Archi and OmniGraffle and back; it
//! changes how the shape looks, never what it is.

use super::panels::{Block, SwatchChoice};
use super::Delegate;
use motif_model::view::View;
use motif_model::{Command, ObjectId};
use motif_render::Colour;
use objc2::DefinedClass;

const KEY: &str = "fillColor";

/// The colours offered: none of its own first, then VMware's palette.
fn choices() -> Vec<(Option<String>, String)> {
    let mut out = vec![(None, "Usual colour for its type".to_string())];
    for c in motif_infra::icons::Icons::builtin().kit.colours {
        if c.r#use == "text" {
            continue;
        }
        let name = match c.name.as_str() {
            "Secondary Color1" => "Pale green".to_string(),
            "Secondary Color2" => "Pale blue".to_string(),
            n => n.to_string(),
        };
        out.push((Some(c.hex.to_lowercase()), format!("VMware {name}")));
    }
    out
}

/// The inspector's "Fill" section for a selected shape.
pub fn shape_section(b: &mut Vec<Block>, view: &View, shape: &ObjectId) {
    let Some(o) = view.objects().into_iter().find(|o| &o.id == shape) else {
        return;
    };
    let now = o.style.get(KEY).map(|c| c.to_lowercase());
    b.push(Block::Section("Fill".into()));
    let mut swatches: Vec<SwatchChoice> = choices()
        .into_iter()
        .map(|(hex, name)| SwatchChoice {
            colour: hex.as_deref().and_then(Colour::parse),
            chosen: hex == now,
            key: format!("fill:{}", hex.as_deref().unwrap_or("none")),
            name,
        })
        .collect();
    // A colour from elsewhere (Archi, OmniGraffle) is shown as chosen too.
    if let Some(hex) = now.as_deref() {
        if !swatches.iter().any(|s| s.chosen) {
            swatches.push(SwatchChoice {
                colour: Colour::parse(hex),
                name: format!("This shape's own colour ({hex})"),
                key: format!("fill:{hex}"),
                chosen: true,
            });
        }
    }
    b.push(Block::Swatches(swatches));
}

impl Delegate {
    /// Give the selected shape its own fill (`None`: the type's usual one).
    /// One undo step.
    pub(super) fn set_shape_fill(&self, hex: Option<&str>) {
        let Some(shape) = self.ivars().canvas.borrow().selected.clone() else {
            return;
        };
        let Some(id) = self.current_view() else {
            return;
        };
        let mut view = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else {
                return;
            };
            let Ok(v) = doc.model().view(&super::actor(), &id) else {
                return;
            };
            v.clone()
        };
        let Some(o) = view.object_mut(&shape) else {
            return;
        };
        let before = o.style.get(KEY).cloned();
        match hex {
            Some(h) => o.style.insert(KEY.into(), h.to_string()),
            None => o.style.remove(KEY),
        };
        if o.style.get(KEY) == before.as_ref() {
            return;
        }
        self.apply_edit(vec![Command::ReplaceView(Box::new(view))], Some(shape));
    }
}
