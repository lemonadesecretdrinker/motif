//! The design frame kept in the model's details: the language underneath,
//! the domains whose words the design uses, and the vendors whose products
//! and symbols it draws with. The outputs are the design set's
//! (`motif:outputs`, in `motif-guide`).

use motif_model::view::ModelMeta;
use motif_model::{Model, Property};

pub const LANGUAGE: &str = "motif:language";
pub const DOMAINS: &str = "motif:domains";
pub const VENDORS: &str = "motif:vendors";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// `archimate` unless the design says otherwise.
    pub language: String,
    /// Domain ids, such as `net`.
    pub domains: Vec<String>,
    /// Symbol set ids, such as `cisco`.
    pub vendors: Vec<String>,
}

impl Default for Frame {
    fn default() -> Self {
        Frame {
            language: "archimate".into(),
            domains: vec![],
            vendors: vec![],
        }
    }
}

fn get<'a>(props: &'a [Property], key: &str) -> Option<&'a str> {
    props
        .iter()
        .find(|p| p.key == key)
        .map(|p| p.value.as_str())
}

fn list(s: Option<&str>) -> Vec<String> {
    s.unwrap_or_default()
        .split(',')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect()
}

impl Frame {
    pub fn read(model: &Model) -> Frame {
        Frame::from_meta(model.meta())
    }

    pub fn from_meta(meta: &ModelMeta) -> Frame {
        let p = &meta.properties;
        Frame {
            language: get(p, LANGUAGE)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("archimate")
                .to_string(),
            domains: list(get(p, DOMAINS)),
            vendors: list(get(p, VENDORS)),
        }
    }

    /// The model details with this frame written in. Empty lists are
    /// removed rather than stored blank.
    pub fn write(&self, meta: &ModelMeta) -> ModelMeta {
        let mut m = meta.clone();
        m.properties
            .retain(|p| p.key != LANGUAGE && p.key != DOMAINS && p.key != VENDORS);
        let mut put = |key: &str, value: String| {
            if !value.is_empty() {
                m.properties.push(Property {
                    key: key.into(),
                    value,
                });
            }
        };
        put(LANGUAGE, self.language.clone());
        put(DOMAINS, self.domains.join(","));
        put(VENDORS, self.vendors.join(","));
        m
    }

    /// The frame's domains that Motif knows.
    pub fn domains(&self) -> Vec<&'static crate::Domain> {
        self.domains
            .iter()
            .filter_map(|d| crate::domain(d))
            .collect()
    }

    pub fn has_domain(&self, id: &str) -> bool {
        self.domains.iter().any(|d| d == id)
    }

    pub fn has_vendor(&self, id: &str) -> bool {
        self.vendors.iter().any(|d| d == id)
    }

    /// Turn a domain on or off.
    pub fn toggle_domain(&mut self, id: &str) {
        toggle(&mut self.domains, id);
    }

    /// Turn a vendor on or off.
    pub fn toggle_vendor(&mut self, id: &str) {
        toggle(&mut self.vendors, id);
    }
}

fn toggle(list: &mut Vec<String>, id: &str) {
    if let Some(i) = list.iter().position(|x| x == id) {
        list.remove(i);
    } else {
        list.push(id.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_round_trips_through_the_model_details() {
        let meta = ModelMeta::default();
        assert_eq!(Frame::from_meta(&meta), Frame::default());
        let mut f = Frame::default();
        f.toggle_domain("net");
        f.toggle_vendor("cisco");
        let m = f.write(&meta);
        assert_eq!(Frame::from_meta(&m), f);
        f.toggle_vendor("cisco");
        let m = f.write(&m);
        assert!(m.properties.iter().all(|p| p.key != VENDORS));
    }
}
