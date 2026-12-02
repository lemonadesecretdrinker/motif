//! Packs: folders of extra content described by a `pack.json` manifest.
//!
//! One manifest format serves every kind of pack, so image packs (how a
//! type looks, e.g. a Location drawn as a tent or a vehicle) and report
//! templates install, version and validate the same way. Packs change
//! appearance and output only: they never add types or alter meaning.
//!
//! ```json
//! {
//!   "format": 1,
//!   "id": "field-locations",
//!   "name": "Field locations",
//!   "version": "1.0.0",
//!   "provides": [
//!     { "kind": "image", "applies_to": "archimate:Location",
//!       "specialisation": "Forward base", "file": "images/tent.svg" },
//!     { "kind": "report_template", "id": "catalogue", "name": "Catalogue",
//!       "file": "templates/catalogue.html" }
//!   ]
//! }
//! ```

use motif_meta::{Registry, TypeRef};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

pub const MANIFEST: &str = "pack.json";
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    /// Stable id, e.g. `field-locations`.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    pub provides: Vec<Provided>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Provided {
    /// A picture drawn in place of a type's usual figure.
    Image {
        applies_to: TypeRef,
        /// Only for concepts with this specialisation, by name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        specialisation: Option<String>,
        file: String,
    },
    /// A report template; its format belongs to the report generator.
    ReportTemplate {
        id: String,
        name: String,
        file: String,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("{0}: {1}")]
    Json(PathBuf, serde_json::Error),
    #[error("pack format {0} is newer than this build supports ({FORMAT})")]
    TooNew(u32),
    #[error("pack `{pack}`: {message}")]
    Invalid { pack: String, message: String },
}

/// A loaded, checked pack.
#[derive(Clone, Debug, PartialEq)]
pub struct Pack {
    pub manifest: Manifest,
    pub dir: PathBuf,
}

const IMAGE_TYPES: &[&str] = &["svg", "png", "jpg", "jpeg"];

impl Pack {
    /// Load a pack folder and check it against the loaded metamodels: every
    /// image must apply to a known type, and every file must exist inside
    /// the pack.
    pub fn load(dir: &Path, registry: &Registry) -> Result<Pack, PackError> {
        let path = dir.join(MANIFEST);
        let bytes = std::fs::read(&path).map_err(|e| PackError::Io(path.clone(), e))?;
        let manifest: Manifest =
            serde_json::from_slice(&bytes).map_err(|e| PackError::Json(path.clone(), e))?;
        if manifest.format > FORMAT {
            return Err(PackError::TooNew(manifest.format));
        }
        let bad = |message: String| PackError::Invalid {
            pack: manifest.id.clone(),
            message,
        };
        for p in &manifest.provides {
            let file = match p {
                Provided::Image {
                    applies_to, file, ..
                } => {
                    registry
                        .concept(applies_to)
                        .map_err(|e| bad(e.to_string()))?;
                    let ext = Path::new(file)
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(str::to_ascii_lowercase)
                        .unwrap_or_default();
                    if !IMAGE_TYPES.contains(&ext.as_str()) {
                        return Err(bad(format!("`{file}` is not an SVG, PNG or JPEG image")));
                    }
                    file
                }
                Provided::ReportTemplate { file, .. } => file,
            };
            if !inside(file) {
                return Err(bad(format!(
                    "`{file}` must be a relative path inside the pack"
                )));
            }
            if !dir.join(file).is_file() {
                return Err(bad(format!("`{file}` is missing")));
            }
        }
        Ok(Pack {
            manifest,
            dir: dir.to_path_buf(),
        })
    }
}

fn inside(file: &str) -> bool {
    let p = Path::new(file);
    !file.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Finds the picture for a concept across installed packs. Later packs win,
/// and a match on specialisation beats a match on type alone.
#[derive(Clone, Debug, Default)]
pub struct Images {
    packs: Vec<Pack>,
}

impl Images {
    pub fn new(packs: Vec<Pack>) -> Self {
        Images { packs }
    }

    pub fn image_for(&self, ty: &TypeRef, specialisation: Option<&str>) -> Option<PathBuf> {
        let mut by_type = None;
        for pack in self.packs.iter().rev() {
            for p in &pack.manifest.provides {
                if let Provided::Image {
                    applies_to,
                    specialisation: s,
                    file,
                } = p
                {
                    if applies_to != ty {
                        continue;
                    }
                    match (s.as_deref(), specialisation) {
                        (Some(a), Some(b)) if a == b => return Some(pack.dir.join(file)),
                        (None, _) if by_type.is_none() => by_type = Some(pack.dir.join(file)),
                        _ => {}
                    }
                }
            }
        }
        by_type
    }

    /// The picture as a `data:` URI, for self-contained output such as SVG.
    pub fn data_uri(&self, ty: &TypeRef, specialisation: Option<&str>) -> Option<String> {
        let path = self.image_for(ty, specialisation)?;
        let bytes = std::fs::read(&path).ok()?;
        let mime = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "svg" => "image/svg+xml",
            "png" => "image/png",
            _ => "image/jpeg",
        };
        Some(format!("data:{mime};base64,{}", base64(&bytes)))
    }
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_pack(dir: &Path, manifest: &str) {
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("images/tent.svg"), "<svg/>").unwrap();
        std::fs::write(dir.join("images/site.png"), [1, 2, 3]).unwrap();
        std::fs::write(dir.join(MANIFEST), manifest).unwrap();
    }

    #[test]
    fn images_resolve_by_specialisation_then_type() {
        let t = tempfile::tempdir().unwrap();
        write_pack(
            t.path(),
            r#"{"format":1,"id":"field","name":"Field","version":"1.0.0","provides":[
              {"kind":"image","applies_to":"archimate:Location","file":"images/site.png"},
              {"kind":"image","applies_to":"archimate:Location","specialisation":"Forward base","file":"images/tent.svg"}]}"#,
        );
        let r = motif_archimate::registry();
        let images = Images::new(vec![Pack::load(t.path(), &r).unwrap()]);
        let loc = motif_archimate::t("Location");
        assert!(images
            .image_for(&loc, Some("Forward base"))
            .unwrap()
            .ends_with("tent.svg"));
        assert!(images.image_for(&loc, None).unwrap().ends_with("site.png"));
        assert!(images
            .image_for(&motif_archimate::t("Node"), None)
            .is_none());
        assert_eq!(
            images.data_uri(&loc, Some("Forward base")).unwrap(),
            "data:image/svg+xml;base64,PHN2Zy8+"
        );
    }

    #[test]
    fn packs_are_checked() {
        let r = motif_archimate::registry();
        for (bad, why) in [
            (
                r#"{"kind":"image","applies_to":"archimate:Tent","file":"images/tent.svg"}"#,
                "unknown type",
            ),
            (
                r#"{"kind":"image","applies_to":"archimate:Location","file":"../x.svg"}"#,
                "outside",
            ),
            (
                r#"{"kind":"image","applies_to":"archimate:Location","file":"images/none.svg"}"#,
                "missing",
            ),
            (
                r#"{"kind":"image","applies_to":"archimate:Location","file":"pack.json"}"#,
                "not an image",
            ),
        ] {
            let t = tempfile::tempdir().unwrap();
            write_pack(
                t.path(),
                &format!(r#"{{"format":1,"id":"p","name":"P","version":"1","provides":[{bad}]}}"#),
            );
            assert!(Pack::load(t.path(), &r).is_err(), "{why}");
        }
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
