//! What a view's palette offers.
//!
//! A view drawn for a domain viewpoint (`motif:domain-view = net:physical`)
//! offers that viewpoint's kinds. Otherwise, when the design's frame names
//! domains, the palette offers their kinds, group by group. With no domain
//! the palette is the language's own types, cut to the view's viewpoint
//! when it has one: the abstract way.

use crate::frame::Frame;
use crate::{Domain, DomainViewpoint, Kind};
use motif_meta::TypeRef;
use motif_model::view::View;
use motif_model::{Model, Property};

/// The view property naming the domain viewpoint a view is drawn for.
pub const DOMAIN_VIEW: &str = "motif:domain-view";

/// One thing the palette can make.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub label: String,
    /// One plain line on what it is.
    pub meaning: String,
    /// The language type it makes, such as `archimate:Device`.
    pub ty: TypeRef,
    /// The domain and kind, for a domain choice.
    pub kind: Option<(String, String)>,
    /// The specialisation name, for a domain choice.
    pub specialisation: Option<String>,
}

impl Choice {
    pub fn of(d: &Domain, k: &Kind) -> Choice {
        Choice {
            label: k.name.clone(),
            meaning: k.meaning.clone(),
            ty: k.ty(),
            kind: Some((d.id.clone(), k.id.clone())),
            specialisation: Some(k.specialisation.clone()),
        }
    }

    /// The kind this choice makes, if it is a domain choice.
    pub fn domain_kind(&self) -> Option<(&'static Domain, &'static Kind)> {
        let (d, k) = self.kind.as_ref()?;
        let d = crate::domain(d)?;
        Some((d, d.kind(k)?))
    }

    /// The words for Pro: the language type and specialisation.
    pub fn pro_label(&self) -> String {
        match &self.specialisation {
            Some(s) => format!("{} «{s}»", self.ty.local_name()),
            None => self.ty.local_name().to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub choices: Vec<Choice>,
}

/// The domain viewpoint a view is drawn for, if any.
pub fn domain_view(view: &View) -> Option<(&'static Domain, &'static DomainViewpoint)> {
    let v = view.properties.iter().find(|p| p.key == DOMAIN_VIEW)?;
    let (d, vp) = v.value.trim().split_once(':')?;
    let d = crate::domain(d)?;
    Some((d, d.viewpoint(vp)?))
}

/// Mark a view as drawn for domain viewpoint `id` (`net:physical`), or clear
/// the mark with `None`.
pub fn set_domain_view(view: &mut View, id: Option<&str>) {
    view.properties.retain(|p| p.key != DOMAIN_VIEW);
    if let Some(id) = id {
        view.properties.push(Property {
            key: DOMAIN_VIEW.into(),
            value: id.into(),
        });
    }
}

fn grouped(d: &Domain, kinds: impl IntoIterator<Item = &'static Kind>, prefix: bool) -> Vec<Group> {
    let mut groups: Vec<Group> = vec![];
    for k in kinds.into_iter().filter(|k| !k.is_abstract) {
        let name = if prefix {
            format!("{}: {}", d.name, k.group)
        } else {
            k.group.clone()
        };
        match groups.iter_mut().find(|g| g.name == name) {
            Some(g) => g.choices.push(Choice::of(d, k)),
            None => groups.push(Group {
                name,
                choices: vec![Choice::of(d, k)],
            }),
        }
    }
    groups
}

/// The domain palette for `view`, or `None` when the view should offer the
/// language's own types (see [`allows`]).
pub fn palette(view: Option<&View>, frame: &Frame) -> Option<Vec<Group>> {
    if let Some((d, vp)) = view.and_then(domain_view) {
        let kinds = vp.kinds.iter().filter_map(|k| d.kind(k));
        return Some(grouped(d, kinds, false));
    }
    let domains = frame.domains();
    if domains.is_empty() {
        return None;
    }
    let prefix = domains.len() > 1;
    Some(
        domains
            .into_iter()
            .flat_map(|d| grouped(d, d.kinds.iter(), prefix))
            .collect(),
    )
}

/// Whether the view's language viewpoint (an ArchiMate or framework
/// viewpoint) lets the palette offer `ty`. A view with no viewpoint takes
/// every type.
pub fn allows(model: &Model, view: Option<&View>, ty: &TypeRef) -> bool {
    let Some(v) = view else { return true };
    let Some(id) = &v.viewpoint else { return true };
    match model.registry().view_viewpoint(v.ty.package(), id) {
        Some(vp) => model.registry().viewpoint_allows(vp, ty),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::TypeRef;

    fn view() -> View {
        View::new(
            "v",
            TypeRef::new("archimate", "ArchimateDiagramModel"),
            "Site A",
        )
    }

    #[test]
    fn the_palette_follows_the_view_then_the_frame() {
        let mut f = Frame::default();
        let mut v = view();
        assert!(
            palette(Some(&v), &f).is_none(),
            "no domain: the language's types"
        );
        f.toggle_domain("net");
        let all = palette(Some(&v), &f).unwrap();
        let names: Vec<&str> = all.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Places", "Devices", "Networks", "Services"]);
        assert!(all
            .iter()
            .flat_map(|g| &g.choices)
            .all(|c| c.label != "Network device"));
        set_domain_view(&mut v, Some("net:logical"));
        let logical: Vec<String> = palette(Some(&v), &f)
            .unwrap()
            .into_iter()
            .flat_map(|g| g.choices)
            .map(|c| c.label)
            .collect();
        assert!(logical.contains(&"VLAN".to_string()));
        assert!(!logical.contains(&"Rack".to_string()));
        let c = palette(Some(&v), &f).unwrap()[0].choices[0].clone();
        assert_eq!(c.pro_label(), "Device «Router»");
    }
}
