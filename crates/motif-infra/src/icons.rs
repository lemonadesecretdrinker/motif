//! VMware's diagram icons as a typed picture pack.
//!
//! [`Icons::builtin`] says, for every one of the 111 official icons (the
//! VMware Validated Design stencils, release 2020-11-20), which ArchiMate
//! type and specialisation it stands for, which infrastructure or VCF type
//! it draws, which technology catalogue entry it is, and the words in a
//! name that choose it. A switch is an ArchiMate Device ("Switch"), the
//! core's Equipment at the physical level, and the infrastructure
//! language's Switch; a virtual machine is a Node and
//! `infra:VirtualMachine`; vCenter is System Software, `vcf:VCenter` and
//! the `vcenter-9` catalogue entry.
//!
//! The icons are built into Motif as the `vmware` pack (in `motif-pack`'s
//! `packs/vmware`, with a NOTICE on where they come from). [`install`]
//! (the CLI's `motif vmware-icons`) rebuilds that pack from a copy of the
//! stencils: it cleans each SVG with [`motif_pack::svg::sanitise`], crops it
//! to its drawing and writes the pack. An icon missing from the copy is
//! reported and left out; an SVG the typing does not know is reported and
//! never added, so no picture is untyped.

use motif_pack::{Manifest, Provided, When};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const BUILTIN: &str = include_str!("../packs/vmware-icons.json");

/// The pack id the installed icons use.
pub const PACK_ID: &str = "vmware";

/// The property that names a technology catalogue entry by key.
pub const TECHNOLOGY: &str = "technology";

/// One official icon and what it means.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Icon {
    /// The SVG's name in the stencil set, without `.svg`.
    pub file: String,
    /// The name VMware's stencil gives it.
    pub caption: String,
    /// The ArchiMate element type it stands for, such as `Device`.
    pub archimate: String,
    /// The ArchiMate specialisation it stands for, such as `Switch`.
    pub specialisation: String,
    /// Types in other languages it is the picture for, such as
    /// `infra:Switch` or `vcf:VCenter`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// The technology catalogue entry it shows, by key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technology: Option<String>,
    /// Words in an element's name that choose it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
}

/// VMware's colour and box stencil: a box, line styles, text labels and
/// colours. None of them is a thing, so none becomes an element alone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kit {
    #[serde(default)]
    pub about: String,
    pub boxes: Vec<KitPart>,
    /// Each line style and the relationship it is.
    pub lines: Vec<KitPart>,
    /// Text labels: notes on a view, not elements.
    pub text: Vec<KitText>,
    /// VMware's palette: appearance only, never meaning.
    pub colours: Vec<Colour>,
}

/// A box or line style and the type it stands for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KitPart {
    /// Its name in the stencil.
    pub name: String,
    pub looks: String,
    /// A type with its language: `archimate:Grouping`, `infra:ConnectsTo`.
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KitText {
    pub name: String,
    pub is: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Colour {
    pub name: String,
    /// `#RRGGBB`.
    pub hex: String,
    /// `brand`, `tint` or `text`.
    pub r#use: String,
}

impl Colour {
    pub fn rgb(&self) -> Option<[u8; 3]> {
        let h = self.hex.strip_prefix('#')?;
        let n = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        Some([n(0)?, n(2)?, n(4)?])
    }
}

/// The typing for the whole icon set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Icons {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// Where the official SVGs come from.
    pub source: String,
    #[serde(default)]
    pub note: String,
    pub icons: Vec<Icon>,
    /// The colour and box stencil.
    #[serde(default)]
    pub kit: Kit,
}

impl Icons {
    pub fn builtin() -> Icons {
        serde_json::from_str(BUILTIN).expect("built-in VMware icon typing is valid")
    }

    pub fn get(&self, file: &str) -> Option<&Icon> {
        self.icons.iter().find(|i| i.file == file)
    }

    /// The icon whose words best match a name (the longest words found as
    /// whole words win), as a drawing's label says what a box is.
    pub fn by_name(&self, name: &str) -> Option<&Icon> {
        let low = name.to_lowercase();
        self.icons
            .iter()
            .filter_map(|i| {
                let score: usize = i
                    .words
                    .iter()
                    .filter(|w| has_words(&low, &w.to_lowercase()))
                    .map(String::len)
                    .sum();
                (score > 0).then_some((i, score))
            })
            .max_by_key(|(_, s)| *s)
            .map(|(i, _)| i)
    }

    /// The pack manifest for the icons in `present` (by file name), most
    /// general rules first: the ArchiMate type and specialisation, words in
    /// the name, the other languages' types, then the technology entry,
    /// which picks the icon whatever the element's type.
    pub fn manifest(&self, present: &[&str]) -> Manifest {
        let mut provides = vec![];
        let have = |i: &&Icon| present.contains(&i.file.as_str());
        let image = |i: &Icon| format!("images/{}.svg", i.file);
        for i in self.icons.iter().filter(have) {
            provides.push(Provided::Image {
                applies_to: Some(motif_meta::TypeRef::new("archimate", &i.archimate)),
                specialisation: Some(i.specialisation.clone()),
                when: None,
                name_has: vec![],
                file: image(i),
                caption: Some(i.caption.clone()),
            });
        }
        for i in self
            .icons
            .iter()
            .filter(have)
            .filter(|i| !i.words.is_empty())
        {
            provides.push(Provided::Image {
                applies_to: Some(motif_meta::TypeRef::new("archimate", &i.archimate)),
                specialisation: None,
                when: None,
                name_has: i.words.clone(),
                file: image(i),
                caption: Some(i.caption.clone()),
            });
        }
        for i in self.icons.iter().filter(have) {
            for t in &i.also {
                let (pkg, name) = t.split_once(':').unwrap_or(("infra", t));
                provides.push(Provided::Image {
                    applies_to: Some(motif_meta::TypeRef::new(pkg, name)),
                    specialisation: None,
                    when: None,
                    name_has: vec![],
                    file: image(i),
                    caption: Some(i.caption.clone()),
                });
            }
        }
        for i in self.icons.iter().filter(have) {
            if let Some(key) = &i.technology {
                provides.push(Provided::Image {
                    applies_to: None,
                    specialisation: None,
                    when: Some(When {
                        property: TECHNOLOGY.into(),
                        equals: key.clone(),
                    }),
                    name_has: vec![],
                    file: image(i),
                    caption: Some(i.caption.clone()),
                });
            }
        }
        Manifest {
            format: motif_pack::FORMAT,
            id: PACK_ID.into(),
            name: self.name.clone(),
            version: self.version.clone(),
            description: self.description.clone(),
            provides,
        }
    }
}

/// Whether `text` holds `words` as whole words.
fn has_words(text: &str, words: &str) -> bool {
    text.match_indices(words).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + words.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// What [`install`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Installed {
    /// The pack folder written.
    pub dir: PathBuf,
    /// Icons installed, by file name.
    pub icons: Vec<String>,
    /// Official icons not found in the copy.
    pub missing: Vec<String>,
    /// SVGs in the copy that the typing does not know: not installed.
    pub untyped: Vec<String>,
    /// Icons refused by the cleaner, with the reason.
    pub refused: Vec<(String, String)>,
}

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("no VMware SVG icons found in {0} (give the stencil repository or its svg folder)")]
    NoIcons(PathBuf),
}

/// The folder holding the SVGs: `source` itself, or its `svg` folder.
fn svg_dir(source: &Path) -> PathBuf {
    let sub = source.join("svg");
    if sub.is_dir() {
        sub
    } else {
        source.to_path_buf()
    }
}

/// Read the icons from the user's copy at `source`, clean them, and write
/// the `vmware` pack into `packs` (a packs folder, such as Motif's own).
/// The pack folder is replaced if it is there already.
pub fn install(source: &Path, packs: &Path) -> Result<Installed, InstallError> {
    let icons = Icons::builtin();
    let from = svg_dir(source);
    let io = |p: &Path| {
        let p = p.to_path_buf();
        move |e| InstallError::Io(p, e)
    };
    let mut found: Vec<String> = std::fs::read_dir(&from)
        .map_err(io(&from))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
        })
        .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
        .collect();
    found.sort();
    let mut out = Installed {
        dir: packs.join(PACK_ID),
        ..Installed::default()
    };
    out.untyped = found
        .iter()
        .filter(|f| icons.get(f).is_none())
        .cloned()
        .collect();
    if found.len() == out.untyped.len() {
        return Err(InstallError::NoIcons(from));
    }
    let mut cleaned = vec![];
    for icon in &icons.icons {
        if !found.contains(&icon.file) {
            out.missing.push(icon.file.clone());
            continue;
        }
        let p = from.join(format!("{}.svg", icon.file));
        let bytes = std::fs::read(&p).map_err(io(&p))?;
        match motif_pack::svg::sanitise(&bytes) {
            Ok(svg) => cleaned.push((icon.file.clone(), tidy(&bytes, &svg))),
            Err(e) => out.refused.push((icon.file.clone(), e.to_string())),
        }
    }
    let dir = &out.dir;
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(io(dir))?;
    }
    let images = dir.join("images");
    std::fs::create_dir_all(&images).map_err(io(&images))?;
    for (file, svg) in &cleaned {
        let p = images.join(format!("{file}.svg"));
        std::fs::write(&p, svg).map_err(io(&p))?;
        out.icons.push(file.clone());
    }
    let present: Vec<&str> = out.icons.iter().map(String::as_str).collect();
    let manifest = serde_json::to_string_pretty(&icons.manifest(&present))
        .expect("a manifest always serialises");
    let p = dir.join(motif_pack::MANIFEST);
    std::fs::write(&p, manifest).map_err(io(&p))?;
    Ok(out)
}

/// Make a cleaned icon draw as VMware's does. The stencils are exported
/// from Illustrator with their colour in a style sheet (which cleaning
/// removes) and, for some, a whole page as the view box with the icon
/// clipped to a small rectangle in it: the icon's colour goes on the root
/// and the view box becomes that rectangle, so every icon fills its box.
fn tidy(raw: &[u8], cleaned: &str) -> String {
    let raw = String::from_utf8_lossy(raw);
    let mut svg = cleaned.to_string();
    let Some(open) = svg.find("<svg") else {
        return svg;
    };
    let Some(end) = svg[open..].find('>').map(|i| open + i) else {
        return svg;
    };
    let mut head = svg[open..end].to_string();
    if let Some(rect) = clip_rect(&raw) {
        let vb = format!("viewBox=\"{rect}\"");
        head = match attr_span(&head, "viewBox") {
            Some((a, b)) => format!("{}{vb}{}", &head[..a], &head[b..]),
            None => format!("{head} {vb}"),
        };
    }
    if !head.contains(" fill=") {
        let colour = if raw.contains("fill:#231E21") {
            "#231E21"
        } else {
            "#000000"
        };
        head.push_str(&format!(" fill=\"{colour}\""));
    }
    svg.replace_range(open..end, &head);
    svg
}

/// The clipping rectangle Illustrator writes as the icon's bounds:
/// `<rect id="SVGID_1_" x=… y=… width=… height=…/>`, as a view box value.
fn clip_rect(raw: &str) -> Option<String> {
    let at = raw.find("id=\"SVGID_1_\"")?;
    let start = raw[..at].rfind('<')?;
    let tag = &raw[start..start + raw[start..].find('>')?];
    if !tag.starts_with("<rect") {
        return None;
    }
    let num = |name: &str, default: Option<f64>| -> Option<f64> {
        match attr_value(tag, name) {
            Some(v) => v.trim_end_matches("px").parse().ok(),
            None => default,
        }
    };
    let (x, y) = (num("x", Some(0.0))?, num("y", Some(0.0))?);
    let (w, h) = (num("width", None)?, num("height", None)?);
    (w > 0.0 && h > 0.0).then(|| format!("{x} {y} {w} {h}"))
}

/// Where ` name="…"` sits in a tag, from the space to after the quote.
fn attr_span(tag: &str, name: &str) -> Option<(usize, usize)> {
    let pat = format!("{name}=\"");
    let mut from = 0;
    while let Some(i) = tag[from..].find(&pat).map(|i| from + i) {
        let before = tag[..i].chars().next_back();
        if before.is_some_and(char::is_whitespace) {
            let v = i + pat.len();
            let close = tag[v..].find('"')? + v + 1;
            return Some((i, close));
        }
        from = i + pat.len();
    }
    None
}

fn attr_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (a, b) = attr_span(tag, name)?;
    Some(&tag[a + name.len() + 2..b - 1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::{ConceptKind, Registry, TypeRef};

    fn reg() -> Registry {
        let mut r = motif_archimate::registry();
        r.register(motif_core::package()).unwrap();
        r.register(crate::package()).unwrap();
        r.register(crate::vcf::package()).unwrap();
        r
    }

    /// Every icon in VMware's set (release 2020-11-20, `svg` folder).
    const OFFICIAL: &[&str] = &[
        "alert",
        "alignment",
        "application",
        "blueprint",
        "book",
        "calendar",
        "car",
        "certificate-server",
        "cloud-native-apps",
        "cog",
        "consumption-plane",
        "cpu",
        "data-center",
        "data-protection",
        "database-server",
        "database",
        "datastore",
        "desktop",
        "directory-server",
        "discovery",
        "disk",
        "file",
        "firewall",
        "folder",
        "group",
        "hard-disk",
        "horizon",
        "identity",
        "inftrastructure",
        "key",
        "keyboard",
        "kubernetes",
        "laptop",
        "license",
        "load-balancer",
        "local-building",
        "mail-server",
        "memory",
        "mobile-tower",
        "mobile",
        "mouse",
        "network-port",
        "networking",
        "nsx-controller",
        "nsx-csm",
        "nsx-dlr-control",
        "nsx-gateway",
        "nsx-manager",
        "nsx",
        "physical-nic",
        "pivotal",
        "pks",
        "psc",
        "public-cloud",
        "rack-server",
        "rack-servers",
        "reservation",
        "router",
        "scsi-controller",
        "security",
        "self-service",
        "server",
        "servers",
        "service-provider",
        "site-container",
        "ssd",
        "switch",
        "template",
        "usb",
        "user",
        "vapp",
        "vcenter-server",
        "virtual-appliance",
        "virtual-switch",
        "vm-server",
        "vm",
        "vmc-dellemc",
        "vmc",
        "vmware-appdefense",
        "vmware-cloud-assembly",
        "vmware-cloud-director",
        "vmware-cloud-foundation",
        "vmware-cloud-pks",
        "vmware-cloud",
        "vmware-code-stream",
        "vmware-cost-insight",
        "vmware-hcx",
        "vmware-nsx",
        "vmware-nsxt",
        "vmware-nsxv",
        "vmware-pulse-iot",
        "vmware-secure-state",
        "vmware-service-catalog",
        "vmware-site-recovery",
        "vmware-vcloud-extender",
        "vmware-vrealize-automation",
        "vmware-vrealize-business",
        "vmware-vrealize-log-insight",
        "vmware-vrealize-network-insight",
        "vmware-vrealize-orchestraor",
        "vmware-vrealize-orchestrator",
        "vmware-vrealize-suite",
        "vmware-vsan",
        "vmware-vshield",
        "vmware-vsphere-replication",
        "vmware-workspace-one",
        "vpn",
        "vrops",
        "vxlan",
        "wavefront",
        "wi-fi",
    ];

    #[test]
    fn every_official_icon_is_typed_once() {
        let icons = Icons::builtin();
        assert_eq!(OFFICIAL.len(), 111);
        for f in OFFICIAL {
            assert_eq!(
                icons.icons.iter().filter(|i| i.file == *f).count(),
                1,
                "{f}"
            );
        }
        assert_eq!(icons.icons.len(), OFFICIAL.len());
    }

    #[test]
    fn every_type_is_a_real_element_type_with_a_core_meaning() {
        let r = reg();
        let archimate = motif_archimate::mapping();
        let infra = crate::mapping();
        let vcf = crate::vcf::mapping();
        let catalogue = crate::catalogue::Catalogue::builtin();
        for i in &Icons::builtin().icons {
            let t = TypeRef::new("archimate", &i.archimate);
            r.instantiable(&t, ConceptKind::Element)
                .unwrap_or_else(|e| panic!("{}: {e}", i.file));
            assert!(
                archimate
                    .elements
                    .iter()
                    .any(|m| m.language_type == t && !m.inbound_only),
                "{}: {} has no core meaning",
                i.file,
                i.archimate
            );
            assert!(!i.specialisation.is_empty(), "{}", i.file);
            for a in &i.also {
                let (p, n) = a.split_once(':').unwrap();
                let t = TypeRef::new(p, n);
                r.instantiable(&t, ConceptKind::Element)
                    .unwrap_or_else(|e| panic!("{}: {e}", i.file));
                let table = if p == "vcf" { &vcf } else { &infra };
                assert!(
                    table.elements.iter().any(|m| m.language_type == t),
                    "{}: {a} does not map to the core",
                    i.file
                );
            }
            if let Some(k) = &i.technology {
                assert!(
                    catalogue.get(k).is_some(),
                    "{}: no catalogue entry {k}",
                    i.file
                );
            }
        }
    }

    /// The physical things are physical devices, whatever else they are.
    #[test]
    fn physical_kit_is_typed_as_physical_devices() {
        let icons = Icons::builtin();
        for f in [
            "switch",
            "router",
            "server",
            "rack-server",
            "firewall",
            "load-balancer",
            "cpu",
            "memory",
            "ssd",
            "hard-disk",
            "physical-nic",
            "laptop",
            "mobile",
        ] {
            assert_eq!(icons.get(f).unwrap().archimate, "Device", "{f}");
        }
        let sw = icons.get("switch").unwrap();
        assert_eq!(sw.also, ["infra:Switch"]);
        let core = crate::infra_type("Switch").unwrap().core;
        assert_eq!(core, "Equipment");
        assert_eq!(icons.get("vm").unwrap().also, ["infra:VirtualMachine"]);
        assert_eq!(icons.get("vcenter-server").unwrap().also, ["vcf:VCenter"]);
    }

    /// One icon for each other-language type and each technology entry, so
    /// the choice never depends on rule order.
    #[test]
    fn each_type_and_technology_has_one_icon() {
        let icons = Icons::builtin();
        let mut seen = std::collections::BTreeSet::new();
        for i in &icons.icons {
            for a in i.also.iter().chain(&i.technology) {
                assert!(seen.insert(a.clone()), "{a} has two icons");
            }
        }
        let mut specs = std::collections::BTreeSet::new();
        for i in &icons.icons {
            assert!(
                specs.insert((i.archimate.clone(), i.specialisation.clone())),
                "{} {} twice",
                i.archimate,
                i.specialisation
            );
        }
    }

    fn sample(dir: &Path, name: &str, page: bool) {
        let vb = if page { "0 0 595.3 841.9" } else { "0 0 24 25" };
        let rect = if page {
            r#"x="282.5" y="407" width="31" height="27""#
        } else {
            r#"width="24" height="25""#
        };
        let svg = format!(
            r##"<?xml version="1.0" encoding="utf-8"?>
<svg version="1.1" id="Layer_1" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" x="0px" y="0px"
	 viewBox="{vb}" style="enable-background:new {vb};" xml:space="preserve">
<style type="text/css">
	.st0{{clip-path:url(#SVGID_2_);fill:#231E21;}}
</style>
<g>
	<defs>
		<rect id="SVGID_1_" {rect}/>
	</defs>
	<clipPath id="SVGID_2_">
		<use xlink:href="#SVGID_1_"  style="overflow:visible;"/>
	</clipPath>
	<path class="st0" d="M0,0h24v25H0z" onclick="alert(1)"/>
</g>
</svg>"##
        );
        std::fs::write(dir.join(format!("{name}.svg")), svg).unwrap();
    }

    #[test]
    fn installs_a_clean_typed_pack_from_a_copy() {
        let src = tempfile::tempdir().unwrap();
        let svg = src.path().join("svg");
        std::fs::create_dir(&svg).unwrap();
        for f in ["switch", "server", "vm", "vcenter-server"] {
            sample(&svg, f, false);
        }
        sample(&svg, "horizon", true);
        sample(&svg, "not-a-vmware-icon", false);
        let packs = tempfile::tempdir().unwrap();
        let done = install(src.path(), packs.path()).unwrap();
        assert_eq!(done.icons.len(), 5);
        assert_eq!(done.untyped, ["not-a-vmware-icon"]);
        assert_eq!(done.missing.len(), 111 - 5);
        assert!(!done.dir.join("images/not-a-vmware-icon.svg").exists());

        let horizon = std::fs::read_to_string(done.dir.join("images/horizon.svg")).unwrap();
        assert!(
            horizon.contains(r#"viewBox="282.5 407 31 27""#),
            "{horizon}"
        );
        assert!(horizon.contains(r##"fill="#231E21""##), "{horizon}");
        assert!(!horizon.contains("onclick") && !horizon.contains("<style"));

        let r = reg();
        let pack = motif_pack::Pack::load(&done.dir, &r).unwrap();
        let images = motif_pack::Images::new(vec![pack]);
        let pick = |ty: TypeRef, spec: Option<&str>, props: &[(&str, &str)], name: &str| {
            images
                .picture(
                    &[],
                    &motif_pack::Query {
                        ty: &ty,
                        specialisation: spec,
                        properties: props,
                        name,
                    },
                )
                .map(|r| r.file.to_string())
        };
        let a = |n: &str| TypeRef::new("archimate", n);
        assert_eq!(
            pick(a("Device"), Some("Switch"), &[], "Core 1").as_deref(),
            Some("images/switch.svg")
        );
        assert_eq!(
            pick(a("Device"), None, &[], "Top of rack switch A").as_deref(),
            Some("images/switch.svg")
        );
        assert_eq!(
            pick(TypeRef::new("infra", "Switch"), None, &[], "x").as_deref(),
            Some("images/switch.svg")
        );
        assert_eq!(
            pick(TypeRef::new("infra", "VirtualMachine"), None, &[], "web-01").as_deref(),
            Some("images/vm.svg")
        );
        assert_eq!(
            pick(a("Node"), None, &[(TECHNOLOGY, "vcenter-9")], "Mgmt").as_deref(),
            Some("images/vcenter-server.svg")
        );
        // Not a VMware thing: no picture from this pack.
        assert_eq!(pick(a("BusinessActor"), None, &[], "Customer"), None);
    }

    #[test]
    fn an_archimate_only_model_still_loads_the_pack() {
        let src = tempfile::tempdir().unwrap();
        for f in ["switch", "vm"] {
            sample(src.path(), f, false);
        }
        let packs = tempfile::tempdir().unwrap();
        let done = install(src.path(), packs.path()).unwrap();
        let only_archimate = motif_archimate::registry();
        let pack = motif_pack::Pack::load(&done.dir, &only_archimate).unwrap();
        assert!(pack
            .images()
            .filter_map(|r| r.applies_to)
            .all(|t| t.package() == "archimate"));
        assert!(pack.images().count() >= 4);
    }

    /// The built-in pack is the typing, as `install` writes it.
    #[test]
    fn the_built_in_pack_matches_the_typing() {
        let r = reg();
        let packs = motif_pack::builtin(&r);
        let pack = packs.iter().find(|p| p.id() == PACK_ID).expect("built in");
        let icons = Icons::builtin();
        let all: Vec<&str> = icons.icons.iter().map(|i| i.file.as_str()).collect();
        assert_eq!(pack.manifest, icons.manifest(&all));
        assert_eq!(pack.pictures().count(), 111);
        for f in pack.pictures() {
            let svg = std::str::from_utf8(pack.file(f).unwrap()).unwrap();
            assert!(motif_pack::svg::sanitise(svg.as_bytes()).is_ok(), "{f}");
            assert!(!svg.contains("<style") && !svg.contains("<script"), "{f}");
        }
    }

    /// The colour and box stencil: the box and every line style are typed
    /// with real types; colours are VMware's.
    #[test]
    fn the_colour_and_box_stencil_is_typed() {
        let r = reg();
        let kit = Icons::builtin().kit;
        let names: Vec<&str> = kit.lines.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "stroke",
                "Arrow",
                "Double Arrow",
                "Dash strok",
                "Dash arow",
                "Double Dash arow"
            ]
        );
        for l in &kit.lines {
            let t = TypeRef::parse(&l.ty).unwrap();
            r.instantiable(&t, ConceptKind::Relationship)
                .unwrap_or_else(|e| panic!("{}: {e}", l.name));
        }
        for b in &kit.boxes {
            let t = TypeRef::parse(&b.ty).unwrap();
            assert!(r.concept(&t).is_ok(), "{}", b.name);
        }
        assert_eq!(kit.colours.len(), 13);
        assert!(kit.colours.iter().all(|c| c.rgb().is_some()));
        let ocean = kit.colours.iter().find(|c| c.name == "Ocean").unwrap();
        assert_eq!(ocean.rgb(), Some([0x26, 0x8F, 0xCE]));
    }

    #[test]
    fn a_label_finds_its_icon() {
        let i = Icons::builtin();
        let f = |n: &str| i.by_name(n).map(|i| i.file.as_str());
        assert_eq!(f("Top of rack switch A"), Some("switch"));
        assert_eq!(f("Management vCenter"), Some("vcenter-server"));
        assert_eq!(f("NSX Manager 1"), Some("nsx-manager"));
        assert_eq!(f("Lunch menu"), None);
    }

    #[test]
    fn a_folder_with_no_icons_is_refused() {
        let src = tempfile::tempdir().unwrap();
        let packs = tempfile::tempdir().unwrap();
        assert!(matches!(
            install(src.path(), packs.path()),
            Err(InstallError::NoIcons(_))
        ));
    }
}
