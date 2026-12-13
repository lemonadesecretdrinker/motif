//! New pictures, drawn by a language model and kept in a pack of your own.
//!
//! Packs grow as they are needed, as ArchiSense's do: describe a picture,
//! the chosen model (on this Mac, on a private network or a frontier model)
//! writes it as SVG in the house style, the picture is cleaned
//! ([`crate::svg::sanitise`]), and once accepted it is saved into the user's
//! own pack, tied to an ArchiMate type and, optionally, a specialisation.
//! The pack is written in ArchiSense's format, so ArchiSense draws with the
//! new pictures too.
//!
//! This module holds no network code: [`prompt`] builds the request and
//! [`extract`] reads the reply, and the caller sends it with its provider.

use crate::svg::{sanitise, SvgError};
use crate::{PackError, MANIFEST};
use motif_meta::{ConceptKind, Registry, TypeRef};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// The id of the user's own pack, and the folder it lives in.
pub const OWN_PACK: &str = "my-pictures";

/// What to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brief {
    /// The element type it stands for, such as `archimate:Equipment`.
    pub applies_to: TypeRef,
    /// Narrowed to elements with this specialisation, such as "Tank".
    pub specialisation: Option<String>,
    /// What it should show, in the user's words.
    pub description: String,
}

/// The house style, shared by Motif Everyday and ArchiSense's pictures.
const STYLE: &str = "\
You draw small pictures for architecture diagrams, as one SVG document and nothing else.
House style:
- viewBox=\"0 0 64 64\", no width or height, transparent background.
- Flat infographic drawing: simple filled shapes, rounded joins, at most five colours, no outlines thicker than 3.
- A soft ground shadow: <ellipse cx=\"32\" cy=\"58\" rx=\"19\" ry=\"3.2\" fill=\"#000\" opacity=\".13\"/>.
- No text, no logos or national markings unless asked, no gradients unless they help, no filters.
- Only svg, g, path, rect, circle, ellipse, line, polyline, polygon, defs, linearGradient and stop elements.
- No scripts, styles, links, images, fonts or anything loaded from elsewhere.
- Recognisable at 32 pixels: one clear subject, filling most of the box.
Reply with the SVG only, starting <svg and ending </svg>.";

/// The system and user prompts for a picture. `example` is a picture in
/// the house style (an Everyday one, say), shown to the model as a guide.
pub fn prompt(brief: &Brief, registry: &Registry, example: Option<&str>) -> (String, String) {
    let ty = registry
        .concept(&brief.applies_to)
        .map(|c| c.name.clone())
        .unwrap_or_else(|_| brief.applies_to.local_name().to_string());
    let mut user = format!(
        "Draw: {}\nIt stands for an ArchiMate {ty}",
        brief.description.trim()
    );
    if let Some(s) = &brief.specialisation {
        user.push_str(&format!(" specialised as \"{s}\""));
    }
    user.push_str(".\n");
    if let Some(e) = example {
        user.push_str("\nA picture in the house style, for reference only:\n");
        user.push_str(e.trim());
        user.push('\n');
    }
    (STYLE.to_string(), user)
}

/// The picture in a model's reply, cleaned. The reply may wrap it in prose
/// or a code fence.
pub fn extract(reply: &str) -> Result<String, SvgError> {
    let start = reply
        .find("<svg")
        .ok_or_else(|| SvgError::NotSvg("the reply has no <svg>".into()))?;
    let end = reply[start..]
        .rfind("</svg>")
        .map(|e| start + e + "</svg>".len())
        .ok_or_else(|| SvgError::NotSvg("the reply's <svg> is not finished".into()))?;
    sanitise(&reply.as_bytes()[start..end])
}

/// Where the user's own pack lives: in Motif's own packs folder.
pub fn own_pack_dir() -> Option<PathBuf> {
    crate::own_packs_dir().map(|d| d.join(OWN_PACK))
}

/// A new picture for the user's own pack.
#[derive(Clone, Debug)]
pub struct NewPicture<'a> {
    /// What it shows, for legends and palettes ("Tank").
    pub caption: &'a str,
    pub svg: &'a [u8],
    pub applies_to: &'a TypeRef,
    pub specialisation: Option<&'a str>,
    /// Hostile, Neutral or Unknown, for a symbol chosen by `Affiliation`.
    pub affiliation: Option<&'a str>,
    /// The description it was drawn from, kept so it can be drawn again.
    pub prompt: Option<&'a str>,
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "picture".into()
    } else {
        out
    }
}

/// Add a picture to the pack in `dir`, creating the pack if needed. The
/// picture is cleaned and must stand for an element type the metamodel
/// has. Returns the picture's file, relative to the pack.
pub fn add_picture(dir: &Path, p: &NewPicture, registry: &Registry) -> Result<String, PackError> {
    let bad = |message: String| PackError::Invalid {
        pack: OWN_PACK.into(),
        message,
    };
    registry
        .instantiable(p.applies_to, ConceptKind::Element)
        .map_err(|e| bad(format!("a picture must stand for an element type: {e}")))?;
    let svg = sanitise(p.svg).map_err(|e| bad(e.to_string()))?;
    let io = |path: &Path, e: std::io::Error| PackError::Io(path.to_path_buf(), e);
    let assets = dir.join("assets");
    std::fs::create_dir_all(&assets).map_err(|e| io(&assets, e))?;
    let manifest_path = dir.join(MANIFEST);
    let mut manifest: Value = match std::fs::read(&manifest_path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| PackError::Json(manifest_path.display().to_string(), e))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({
            "id": OWN_PACK,
            "title": "My pictures",
            "version": "1.0",
            "description": "Pictures added in Motif, drawn with a language model or by hand. Pictures only, no code.",
            "requires": ["core"],
            "kits": [],
            "assets": {}
        }),
        Err(e) => return Err(io(&manifest_path, e)),
    };
    let entries = manifest
        .as_object_mut()
        .ok_or_else(|| bad("pack.json is not an object".into()))?
        .entry("assets")
        .or_insert_with(|| Value::Object(Map::new()));
    if !entries.is_object() {
        *entries = Value::Object(Map::new());
    }
    let entries = entries.as_object_mut().expect("just made an object");
    let base = slug(&match p.specialisation {
        Some(s) => format!("{s} {}", p.affiliation.unwrap_or("")),
        None => format!("{} {}", p.caption, p.affiliation.unwrap_or("")),
    });
    let mut name = base.clone();
    let mut n = 2;
    while entries.contains_key(&format!("mine_{}", name.replace('-', "_")))
        || assets.join(format!("{name}.svg")).exists()
    {
        name = format!("{base}-{n}");
        n += 1;
    }
    let file = format!("assets/{name}.svg");
    let path = dir.join(&file);
    std::fs::write(&path, svg).map_err(|e| io(&path, e))?;
    let mut hint = Map::new();
    hint.insert("type".into(), p.applies_to.local_name().into());
    if let Some(s) = p.specialisation {
        hint.insert("specialisation".into(), s.into());
    }
    let mut entry = Map::new();
    entry.insert("file".into(), file.clone().into());
    entry.insert("width".into(), 80.into());
    entry.insert("anchor".into(), "centre".into());
    entry.insert("description".into(), p.caption.into());
    entry.insert("group".into(), "Added in Motif".into());
    entry.insert("archimate".into(), Value::Array(vec![Value::Object(hint)]));
    if let Some(a) = p.affiliation {
        entry.insert("affiliation".into(), a.into());
    }
    if let Some(q) = p.prompt {
        entry.insert("prompt".into(), q.into());
    }
    entries.insert(
        format!("mine_{}", name.replace('-', "_")),
        Value::Object(entry),
    );
    let text = serde_json::to_string_pretty(&manifest)
        .map_err(|e| PackError::Json(manifest_path.display().to_string(), e))?;
    std::fs::write(&manifest_path, text + "\n").map_err(|e| io(&manifest_path, e))?;
    Ok(file)
}

/// How a scene kit is written, for the model drafting one. The same
/// format as ArchiSense's kits (see `docs/scene-kits.md`).
const KIT_STYLE: &str = "\
You design scene kits for operational concept (OV-1) pictures of enterprise architecture models. \
A kit is JSON data, not code: a side-on illustrated scene of a real place, made only from the named \
pictures listed below, with the zones, journey stations and paths that model elements are placed on. \
Reply with one JSON object only.";

/// The system and user prompts for a new scene kit for `domain`.
/// `pictures` lists the pictures it may use as "name: what it shows
/// (natural width)"; `example` is a working kit to copy the shape of;
/// `elements` are names from the view it is for, if any, so its keywords
/// match them.
pub fn kit_prompt(
    domain: &str,
    pictures: &[String],
    example: &Value,
    elements: &[String],
) -> (String, String) {
    let c = example.get("canvas").cloned().unwrap_or(Value::Null);
    let num = |k: &str, d: f64| c.get(k).and_then(Value::as_f64).unwrap_or(d);
    let (w, h, horizon, top) = (
        num("width", 1600.0),
        num("height", 640.0),
        num("horizon", 450.0),
        num("top", 40.0),
    );
    let mut ex = example.clone();
    if let Some(items) = ex.get_mut("items").and_then(Value::as_array_mut) {
        items.truncate(24);
    }
    let mut user = format!(
        "Domain to design: {domain}\n\n\
Rules:\n\
- \"style\": \"ov1\". Canvas {w} x {h}; things on the ground stand at y={ground}; foreground things at y about {front}; \
round inset views (\"inset\": true, \"r\": 52) in the sky between y=120 and y=170. Leave the top {top} pixels clear.\n\
- Lay the place out left to right in the order the journey goes through it.\n\
- 4 to 6 \"surface\" zones covering the width without gaps (x1, x2), and exactly one \"core\" zone (no x range) for shared data, \
applications and hosting. Each zone has 8 to 15 lower-case keywords.\n\
- One station per main step of the journey (5 to 9), each with \"at\" on the path, a \"zone\", a short \"label\" and keywords that are \
verbs and phrases from process names. One path, \"main\", through the stations' points in order.\n\
- 8 to 16 items with \"id\", \"zone\", \"label_at\" (30 above the item) and 4 to 10 keywords, so named actors, systems, \
equipment and places bind to them. Add trees (\"tree\") and people (\"person\") without ids to make the scene busy.\n\
- \"needline\" items (x1, y1, x2, y2, \"style\": \"dash\", \"colour\", \"bend\", \"arrow\": true, \"with\": [two item ids]) for the main exchanges.\n\
- \"detect\": 15 to 30 lower-case words and phrases that would appear in models of this domain.\n\
- \"backdrops\": each with picture, setting, time (day, dusk or night), title and keywords; set \"backdrop\" to the day one.\n\
- Use only these pictures in \"p\" and \"picture\" (name: what it shows (natural width)):\n{}\n\n\
A working kit to copy the shape of (items cut short):\n{}",
        pictures.join("\n"),
        serde_json::to_string(&ex).unwrap_or_default(),
        ground = horizon + 1.0,
        front = h - 50.0,
    );
    if !elements.is_empty() {
        user.push_str(&format!(
            "\n\nThe kit is first for a view with these elements; make keywords that match them:\n{}",
            elements.join("; ")
        ));
    }
    (KIT_STYLE.to_string(), user)
}

/// The kit in a model's reply: the outermost JSON object in it.
pub fn extract_kit(reply: &str) -> Result<Value, String> {
    let (Some(a), Some(b)) = (reply.find('{'), reply.rfind('}')) else {
        return Err("the reply holds no JSON object".into());
    };
    let kit: Value = serde_json::from_str(&reply[a..=b])
        .map_err(|e| format!("the reply is not valid JSON: {e}"))?;
    if !kit.is_object() {
        return Err("the reply is not a JSON object".into());
    }
    Ok(kit)
}

/// Add a scene kit to the pack in `dir` (the user's own, by default),
/// creating the pack if needed: `kits/<kit>.json`, listed in `pack.json`.
/// A kit of the same name is replaced. Returns the kit's file, relative
/// to the pack.
pub fn add_kit(dir: &Path, kit: &Value) -> Result<String, PackError> {
    let bad = |message: String| PackError::Invalid {
        pack: OWN_PACK.into(),
        message,
    };
    let name = slug(
        kit.get("kit")
            .and_then(Value::as_str)
            .ok_or_else(|| bad("the kit has no \"kit\" name".into()))?,
    );
    let io = |path: &Path, e: std::io::Error| PackError::Io(path.to_path_buf(), e);
    let kits = dir.join("kits");
    std::fs::create_dir_all(&kits).map_err(|e| io(&kits, e))?;
    let manifest_path = dir.join(MANIFEST);
    let mut manifest: Value = match std::fs::read(&manifest_path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| PackError::Json(manifest_path.display().to_string(), e))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({
            "id": OWN_PACK,
            "title": "My pictures",
            "version": "1.0",
            "description": "Pictures and scene kits added in Motif, drawn with a language model or by hand. Pictures only, no code.",
            "requires": ["core"],
            "kits": [],
            "assets": {}
        }),
        Err(e) => return Err(io(&manifest_path, e)),
    };
    let file = format!("kits/{name}.json");
    let path = dir.join(&file);
    let text = serde_json::to_string_pretty(kit)
        .map_err(|e| PackError::Json(path.display().to_string(), e))?;
    std::fs::write(&path, text + "\n").map_err(|e| io(&path, e))?;
    let list = manifest
        .as_object_mut()
        .ok_or_else(|| bad("pack.json is not an object".into()))?
        .entry("kits")
        .or_insert_with(|| Value::Array(vec![]));
    if !list.is_array() {
        *list = Value::Array(vec![]);
    }
    let list = list.as_array_mut().expect("just made an array");
    if !list.iter().any(|k| k.as_str() == Some(file.as_str())) {
        list.push(file.clone().into());
    }
    let text = serde_json::to_string_pretty(&manifest)
        .map_err(|e| PackError::Json(manifest_path.display().to_string(), e))?;
    std::fs::write(&manifest_path, text + "\n").map_err(|e| io(&manifest_path, e))?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Images, Pack, Query};

    const DRAWN: &str = r##"Here it is:
```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><ellipse cx="32" cy="58" rx="19" ry="3.2" fill="#000" opacity=".13"/><rect x="12" y="30" width="40" height="16" rx="4" fill="#6b7d4a"/><script>bad()</script></svg>
```"##;

    #[test]
    fn prompts_name_the_type_and_replies_are_cleaned() {
        let r = motif_archimate::registry();
        let brief = Brief {
            applies_to: motif_archimate::t("Equipment"),
            specialisation: Some("Bridge layer".into()),
            description: "an armoured bridge-laying vehicle".into(),
        };
        let (system, user) = prompt(&brief, &r, Some("<svg/>"));
        assert!(system.contains("viewBox=\"0 0 64 64\""));
        assert!(user.contains("ArchiMate Equipment specialised as \"Bridge layer\""));
        assert!(user.contains("<svg/>"));
        let svg = extract(DRAWN).unwrap();
        assert!(svg.starts_with("<svg") && svg.contains("<rect") && !svg.contains("script"));
        assert!(extract("I can't draw that.").is_err());
    }

    #[test]
    fn new_pictures_join_your_pack_typed_to_the_metamodel() {
        let r = motif_archimate::registry();
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join(OWN_PACK);
        let eq = motif_archimate::t("Equipment");
        let svg = extract(DRAWN).unwrap();
        let new = |spec, aff| NewPicture {
            caption: "Bridge layer",
            svg: svg.as_bytes(),
            applies_to: &eq,
            specialisation: spec,
            affiliation: aff,
            prompt: Some("an armoured bridge-laying vehicle"),
        };
        let first = add_picture(&dir, &new(Some("Bridge layer"), None), &r).unwrap();
        let hostile = add_picture(&dir, &new(Some("Bridge layer"), Some("Hostile")), &r).unwrap();
        let again = add_picture(&dir, &new(Some("Bridge layer"), None), &r).unwrap();
        assert_eq!(first, "assets/bridge-layer.svg");
        assert_eq!(hostile, "assets/bridge-layer-hostile.svg");
        assert_eq!(again, "assets/bridge-layer-2.svg");
        // Relationships and unknown types are refused.
        let rel = motif_archimate::t("ServingRelationship");
        assert!(add_picture(
            &dir,
            &NewPicture {
                applies_to: &rel,
                ..new(None, None)
            },
            &r
        )
        .is_err());
        assert!(add_picture(
            &dir,
            &NewPicture {
                svg: b"<html/>",
                ..new(None, None)
            },
            &r
        )
        .is_err());

        // The pack loads as an ArchiSense pack and chooses the new pictures.
        let pack = Pack::load(&dir, &r).unwrap();
        assert_eq!(pack.manifest.name, "My pictures");
        let images = Images::new(vec![pack]);
        let pic = |props: &[(&str, &str)]| {
            images
                .picture(
                    &[],
                    &Query {
                        ty: &eq,
                        specialisation: Some("Bridge layer"),
                        properties: props,
                        name: "",
                    },
                )
                .map(|r| r.file)
        };
        assert_eq!(pic(&[]), Some("assets/bridge-layer-2.svg"));
        assert_eq!(pic(&[("Affiliation", "Hostile")]), Some(hostile.as_str()));
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        assert!(text.contains("an armoured bridge-laying vehicle"));
    }

    #[test]
    fn drafted_kits_are_read_from_replies_and_kept_in_the_own_pack() {
        let reply = "Here is the kit:\n```json\n{\"kit\": \"ov1-Car Claims\", \"title\": \"Car claims\", \"items\": []}\n```";
        let kit = extract_kit(reply).unwrap();
        assert_eq!(kit["title"], "Car claims");
        assert!(extract_kit("no kit here").is_err());

        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join(OWN_PACK);
        let file = add_kit(&dir, &kit).unwrap();
        assert_eq!(file, "kits/ov1-car-claims.json");
        // Again: replaced, listed once.
        add_kit(&dir, &kit).unwrap();
        let manifest: Value =
            serde_json::from_slice(&std::fs::read(dir.join(MANIFEST)).unwrap()).unwrap();
        assert_eq!(manifest["kits"], json!(["kits/ov1-car-claims.json"]));
        // A pack of kits alone loads, and offers the kit.
        let r = motif_archimate::registry();
        let pack = Pack::load(&dir, &r).unwrap();
        assert!(pack.scenes.kits.contains_key("ov1-car-claims"));
        let images = Images::new(vec![pack]);
        assert_eq!(images.kits().len(), 1);
    }

    #[test]
    fn kit_prompts_list_the_pictures_and_the_view() {
        let example = json!({"kit": "x", "canvas": {"width": 1600, "height": 640, "horizon": 450, "top": 40}, "items": []});
        let (system, user) = kit_prompt(
            "a car insurance claim",
            &["ins_garage: Repair garage (150)".into()],
            &example,
            &["Handle Claim (BusinessProcess)".into()],
        );
        assert!(system.contains("JSON"));
        assert!(user.contains("a car insurance claim"));
        assert!(user.contains("ins_garage"));
        assert!(user.contains("Handle Claim"));
        assert!(user.contains("y=451"));
    }
}
