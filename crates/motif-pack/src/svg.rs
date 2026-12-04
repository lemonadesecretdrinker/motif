//! Cleaning SVG pictures before they join a pack.
//!
//! A picture is data, never code. Only drawing elements and attributes are
//! kept: scripts, event handlers, styles that load things, links to other
//! files or sites and entity tricks are removed, as ArchiSense does for its
//! packs (`archisense/scenes/assets.py`), so the same picture is accepted by
//! both. Pictures written by a language model go through here before they
//! are saved.

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, Writer};

/// The largest picture accepted, in bytes.
pub const MAX_BYTES: usize = 2_000_000;

const ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "text",
    "tspan",
    "defs",
    "lineargradient",
    "radialgradient",
    "stop",
    "clippath",
    "mask",
    "use",
    "symbol",
    "title",
    "desc",
    "pattern",
    "image",
    "marker",
];

const ATTRS: &[&str] = &[
    "id",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "width",
    "height",
    "d",
    "points",
    "transform",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-miterlimit",
    "opacity",
    "style",
    "class",
    "offset",
    "stop-color",
    "stop-opacity",
    "gradientunits",
    "gradienttransform",
    "spreadmethod",
    "fx",
    "fy",
    "clip-path",
    "clip-rule",
    "clippathunits",
    "mask",
    "maskunits",
    "maskcontentunits",
    "href",
    "xlink:href",
    "viewbox",
    "preserveaspectratio",
    "font-family",
    "font-size",
    "font-weight",
    "font-style",
    "text-anchor",
    "dominant-baseline",
    "letter-spacing",
    "dx",
    "dy",
    "visibility",
    "display",
    "patternunits",
    "patterncontentunits",
    "patterntransform",
    "markerwidth",
    "markerheight",
    "refx",
    "refy",
    "orient",
    "marker-start",
    "marker-mid",
    "marker-end",
    "vector-effect",
    "paint-order",
    "xmlns",
    "xmlns:xlink",
];

/// Why a picture was refused.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SvgError {
    #[error("the picture is larger than {MAX_BYTES} bytes")]
    TooLarge,
    #[error("the picture is not SVG: {0}")]
    NotSvg(String),
    #[error("the picture declares a document type or entities, which are not allowed")]
    Doctype,
    #[error("the picture draws nothing")]
    Empty,
}

fn allowed_link(v: &str) -> bool {
    let v = v.trim();
    v.starts_with('#')
        || ["png", "jpeg", "jpg", "gif", "webp"]
            .iter()
            .any(|t| v.starts_with(&format!("data:image/{t};base64,")))
}

fn clean_style(v: &str) -> String {
    v.split(';')
        .filter_map(|decl| {
            let (k, val) = decl.split_once(':')?;
            let (k, val) = (k.trim(), val.trim());
            let low = format!("{k}:{val}").to_ascii_lowercase();
            let bad = [
                "expression",
                "behavior",
                "behaviour",
                "@import",
                "javascript:",
                "-moz-binding",
            ]
            .iter()
            .any(|b| low.contains(b));
            let foreign_url = low.contains("url(")
                && !low
                    .split("url(")
                    .skip(1)
                    .all(|u| u.trim_start_matches(['"', '\'', ' ']).starts_with('#'));
            let kept = ATTRS.contains(&k.to_ascii_lowercase().as_str())
                || ["font", "stroke", "fill", "stop-", "text-"]
                    .iter()
                    .any(|p| k.to_ascii_lowercase().starts_with(p));
            (!bad && !foreign_url && kept).then(|| format!("{k}:{val}"))
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn clean_start(e: &BytesStart) -> Result<Option<BytesStart<'static>>, SvgError> {
    let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
    let local = name
        .rsplit(':')
        .next()
        .unwrap_or(&name)
        .to_ascii_lowercase();
    if !ELEMENTS.contains(&local.as_str()) {
        return Ok(None);
    }
    let mut out = BytesStart::new(name.clone());
    for a in e.attributes().with_checks(false) {
        let a = a.map_err(|e| SvgError::NotSvg(e.to_string()))?;
        let key = String::from_utf8_lossy(a.key.as_ref()).to_string();
        let low = key.to_ascii_lowercase();
        if !ATTRS.contains(&low.as_str()) {
            continue;
        }
        let value = a
            .unescape_value()
            .map_err(|e| SvgError::NotSvg(e.to_string()))?
            .to_string();
        let value = match low.as_str() {
            "href" | "xlink:href" if !allowed_link(&value) => continue,
            "style" => clean_style(&value),
            _ if value.to_ascii_lowercase().contains("url(") => {
                // fill="url(#g)" is fine; anything else is a link out.
                if !value.replace(' ', "").contains("url(#") {
                    continue;
                }
                value
            }
            _ => value,
        };
        out.push_attribute((key.as_str(), value.as_str()));
    }
    Ok(Some(out))
}

/// The picture with everything but drawing removed. It must be an `<svg>`
/// document that draws something, with no document type.
pub fn sanitise(bytes: &[u8]) -> Result<String, SvgError> {
    if bytes.len() > MAX_BYTES {
        return Err(SvgError::TooLarge);
    }
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().trim_text(false);
    let mut writer = Writer::new(Vec::new());
    // Depth inside an element that is being dropped, with its children.
    let mut skipping = 0usize;
    let mut seen_svg = false;
    let mut drawn = 0usize;
    let mut buf = Vec::new();
    loop {
        let ev = reader
            .read_event_into(&mut buf)
            .map_err(|e| SvgError::NotSvg(e.to_string()))?;
        let write = |w: &mut Writer<Vec<u8>>, ev: Event| {
            w.write_event(ev)
                .map_err(|e| SvgError::NotSvg(e.to_string()))
        };
        match ev {
            Event::Eof => break,
            Event::DocType(_) => return Err(SvgError::Doctype),
            Event::Start(e) => {
                if skipping > 0 {
                    skipping += 1;
                    continue;
                }
                match clean_start(&e)? {
                    Some(s) => {
                        let local = s.local_name().as_ref().to_ascii_lowercase();
                        if !seen_svg {
                            if local != b"svg" {
                                return Err(SvgError::NotSvg(
                                    "it does not start with <svg>".into(),
                                ));
                            }
                            seen_svg = true;
                        } else if !matches!(&local[..], b"g" | b"defs" | b"title" | b"desc") {
                            drawn += 1;
                        }
                        write(&mut writer, Event::Start(s))?;
                    }
                    None => skipping = 1,
                }
            }
            Event::Empty(e) => {
                if skipping > 0 {
                    continue;
                }
                if let Some(s) = clean_start(&e)? {
                    if !seen_svg {
                        return Err(SvgError::Empty);
                    }
                    drawn += 1;
                    write(&mut writer, Event::Empty(s))?;
                }
            }
            Event::End(e) => {
                if skipping > 0 {
                    skipping -= 1;
                    continue;
                }
                write(&mut writer, Event::End(e.into_owned()))?;
            }
            Event::Text(t) if skipping == 0 && seen_svg => {
                write(&mut writer, Event::Text(t.into_owned()))?;
            }
            // Only the predefined entities and character references: a
            // picture cannot declare its own.
            Event::GeneralRef(r) if skipping == 0 && seen_svg => {
                let name = String::from_utf8_lossy(&r).to_string();
                let known = ["amp", "lt", "gt", "quot", "apos"].contains(&name.as_str())
                    || name.starts_with('#');
                if known {
                    write(&mut writer, Event::GeneralRef(r.into_owned()))?;
                }
            }
            // Declarations, comments, processing instructions and CDATA
            // (where a style sheet or script would hide) are dropped.
            _ => {}
        }
        buf.clear();
    }
    if !seen_svg {
        return Err(SvgError::NotSvg("there is no <svg> element".into()));
    }
    if drawn == 0 {
        return Err(SvgError::Empty);
    }
    String::from_utf8(writer.into_inner()).map_err(|e| SvgError::NotSvg(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_is_kept_and_code_is_removed() {
        let dirty = r##"<?xml version="1.0"?><!-- made by hand -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96" onload="alert(1)">
  <script>alert(1)</script>
  <style>circle{fill:url(http://x)}</style>
  <defs><linearGradient id="g"><stop offset="0" stop-color="#fff"/></linearGradient></defs>
  <circle cx="48" cy="48" r="30" fill="url(#g)" onclick="x()" style="stroke:#000;background:url(http://x)"/>
  <image href="http://evil/x.png" width="10" height="10"/>
  <use href="#g"/>
  <foreignObject><div>hi</div></foreignObject>
  <a href="http://x"><rect width="5" height="5"/></a>
  <text x="1" y="2">Hi &amp; bye</text>
</svg>"##;
        let clean = sanitise(dirty.as_bytes()).unwrap();
        for gone in [
            "script",
            "onload",
            "onclick",
            "style>",
            "http://x",
            "http://evil",
            "foreignObject",
            "<a ",
            "<rect",
        ] {
            assert!(!clean.contains(gone), "{gone} in {clean}");
        }
        for kept in [
            r##"viewBox="0 0 96 96""##,
            r##"fill="url(#g)""##,
            r##"style="stroke:#000""##,
            r##"<use href="#g"/>"##,
            "Hi &amp; bye",
            "<linearGradient",
        ] {
            assert!(clean.contains(kept), "{kept} not in {clean}");
        }
    }

    #[test]
    fn bad_pictures_are_refused() {
        assert_eq!(
            sanitise(br#"<!DOCTYPE svg [<!ENTITY x "y">]><svg><circle r="1"/></svg>"#),
            Err(SvgError::Doctype)
        );
        assert_eq!(
            sanitise(br#"<svg viewBox="0 0 1 1"></svg>"#),
            Err(SvgError::Empty)
        );
        assert!(matches!(
            sanitise(b"<html/>"),
            Err(SvgError::NotSvg(_)) | Err(SvgError::Empty)
        ));
        assert!(matches!(
            sanitise(b"not xml at all"),
            Err(SvgError::NotSvg(_))
        ));
        assert_eq!(
            sanitise(&vec![b' '; MAX_BYTES + 1]),
            Err(SvgError::TooLarge)
        );
    }
}
