//! Vendor symbols typed to domain kinds. A Cisco router icon places a
//! Network domain router: ArchiMate Device «Router» with `net:type =
//! Router`, drawn with the icon, its caption kept as the product.

use crate::{kind_key, specialisation, Domain, Kind};
use motif_infra::icons::{Icon, Symbol};
use motif_model::view::ModelMeta;
use motif_model::Property;

/// The property that keeps the product a symbol showed.
pub const PRODUCT: &str = "Product";

/// Which domains a vendor's symbols are typed to.
pub fn domains_for(set: &str) -> &'static [&'static str] {
    match set {
        "cisco" => &["net", "euc"],
        "vmware" => &["vmw", "euc", "compute", "net"],
        "kubernetes" => &["kube"],
        "redhat" => &["kube", "euc", "compute", "hpc", "net"],
        "aws" | "azure" => &[
            "cloud", "sec", "netsec", "data", "dgov", "bi", "mlops", "integ", "devsec", "obs",
            "euc", "hpc", "compute", "net",
        ],
        "brands" => &[
            "sec", "netsec", "data", "dgov", "bi", "mlops", "integ", "devsec", "obs", "agent",
        ],
        "hashicorp" => &["platform", "sec"],
        "agentic" => &["agent"],
        _ => &[],
    }
}

/// The kind an icon stands for: one its `also` list names, else the kind
/// whose words fit its caption best (the longest word wins, so "access
/// switch" beats "switch").
pub fn kind_for(set: &str, icon: &Icon) -> Option<(&'static Domain, &'static Kind)> {
    let domains: Vec<&'static Domain> = domains_for(set)
        .iter()
        .filter_map(|d| crate::domain(d))
        .collect();
    // A kind the icon names outright wins, in the set's domain order.
    for d in &domains {
        if let Some(k) = icon.also.iter().find_map(|a| {
            a.strip_prefix(&format!("{}:", d.id))
                .and_then(|k| d.kind(k))
                .or_else(|| d.kinds.iter().find(|k| k.is.iter().any(|i| i == a)))
                .filter(|k| !k.is_abstract)
        }) {
            return Some((d, k));
        }
    }
    let words: String = format!("{} {}", icon.caption, icon.specialisation)
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let text = format!(
        " {} ",
        words.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    // Else the longest word of any of the set's domains; on a tie the
    // earlier domain (the set's own) wins.
    let mut best: Option<(&'static Domain, &'static Kind, usize)> = None;
    for d in &domains {
        for k in d.kinds.iter().filter(|k| {
            !k.is_abstract
                    && same_sort(&icon.archimate, &k.archimate)
                    && borrowable(set, &d.id, &k.id)
                    // A virtual server is no physical device.
                    && !(k.archimate == "Device"
                        && icon.caption.to_lowercase().contains("virtual"))
        }) {
            for w in &k.words {
                if text.contains(&format!(" {w} "))
                    && !matches!(best, Some((_, _, n)) if n >= w.len())
                {
                    best = Some((d, k, w.len()));
                }
            }
        }
    }
    best.map(|(d, k, _)| (d, k))
}

/// Whether a set that only borrows a domain (VMware's or AWS's icons on
/// the network shelf) may type to this kind: only the kinds that are
/// unmistakably that domain's (a router, a switch, a firewall), not its
/// broad ones (a server, storage, a gateway) that would catch anything.
fn borrowable(set: &str, domain: &str, kind: &str) -> bool {
    if domain != "net" || set == "cisco" {
        return true;
    }
    matches!(
        kind,
        "Router"
            | "Switch"
            | "CoreSwitch"
            | "DistributionSwitch"
            | "AccessSwitch"
            | "Firewall"
            | "LoadBalancer"
            | "WirelessController"
            | "AccessPoint"
            | "Vlan"
            | "Subnet"
            | "WanCircuit"
    )
}

/// Whether an icon of one ArchiMate type may stand for a kind of another
/// by its words: a physical device only for a physical kind (a "Mobile
/// Engagement" service is no smartphone), a person only for people.
fn same_sort(icon: &str, kind: &str) -> bool {
    let physical = |t: &str| matches!(t, "Device" | "Equipment" | "Node");
    let people = |t: &str| matches!(t, "BusinessActor" | "BusinessRole" | "Stakeholder");
    let device = |t: &str| matches!(t, "Device" | "Equipment");
    if device(kind) && !physical(icon) || device(icon) && !physical(kind) {
        return false;
    }
    people(icon) == people(kind)
}

/// The symbol a vendor set draws a kind with: the icon named like the kind
/// ("Router"), else the first icon typed to it.
pub fn icon_for(set: &str, domain: &str, kind: &str) -> Option<Icon> {
    let icons = motif_infra::icons::Icons::set(set)?;
    let d = crate::domain(domain)?;
    let k = d.kind(kind)?;
    let typed: Vec<&Icon> = icons
        .icons
        .iter()
        .filter(|i| kind_for(set, i).is_some_and(|(dd, kk)| dd.id == d.id && kk.id == k.id))
        .collect();
    typed
        .iter()
        .find(|i| i.caption.eq_ignore_ascii_case(&k.name))
        .or_else(|| typed.first())
        .map(|i| (*i).clone())
}

/// Retype a placed symbol to its domain kind, if it has one: the kind's
/// type and specialisation, the kind property, and the caption as the
/// product. Returns whether it changed.
pub fn type_symbol(meta: &ModelMeta, set: &str, icon: &Icon, symbol: &mut Symbol) -> bool {
    let Some((d, k)) = kind_for(set, icon) else {
        return false;
    };
    let base = symbol.meta.clone().unwrap_or_else(|| meta.clone());
    let ty = k.ty();
    let (spec, added) = specialisation(&base, &ty, &k.specialisation);
    let e = &mut symbol.element;
    e.ty = ty;
    e.specialisation = Some(spec);
    e.properties
        .retain(|p| !p.key.ends_with(":type") && p.key != motif_core::DOMAIN_KEY);
    e.properties.push(Property {
        key: kind_key(&d.id),
        value: k.id.clone(),
    });
    e.properties.push(Property {
        key: motif_core::DOMAIN_KEY.into(),
        value: d.id.clone(),
    });
    if !icon.caption.is_empty() {
        e.properties.push(Property {
            key: PRODUCT.into(),
            value: icon.caption.clone(),
        });
    }
    if added.is_some() {
        symbol.meta = added;
    }
    true
}

/// What adding a picture from a palette puts in a model: building a model
/// from pictures alone. Every picture makes a typed element. A vendor or
/// domain symbol makes its icon's element, retyped to its domain kind
/// where it has one (a Cisco router is a Network domain router); any other
/// picture makes an element of the type its rule draws, with the rule's
/// specialisation and property. Either way the element keeps the picture
/// as its identity (`motif:icon = pack/file`), so it shows as that picture
/// wherever the view ticks its pack, and in its notation figure otherwise.
/// The returned shape picture is the pin earlier versions placed: leave it
/// off the shape, as the identity draws it.
pub fn from_picture(meta: &ModelMeta, entry: &motif_pack::PaletteEntry) -> Symbol {
    use motif_infra::icons::{Icons, ICON_KEY};
    use motif_model::view::PictureChoice;
    let stem = entry
        .file
        .strip_prefix("images/")
        .unwrap_or(entry.file)
        .trim_end_matches(".svg")
        .to_string();
    if let Some(set) = Icons::set(entry.pack) {
        if let Some(icon) = set.get(&stem) {
            let mut sym = set.symbol(meta, icon);
            type_symbol(meta, entry.pack, icon, &mut sym);
            return sym;
        }
    }
    let ty = entry.ty.clone();
    let caption = entry.label();
    let mut element = motif_model::Concept::element(ty.clone(), &caption);
    let mut changed = None;
    if let Some(name) = entry.specialisation {
        let (id, added) = specialisation(meta, &ty, name);
        element.specialisation = Some(id);
        changed = added;
    }
    if let Some(w) = entry.when {
        element.properties.push(Property {
            key: w.property.clone(),
            value: w.equals.clone(),
        });
    }
    element.properties.push(Property {
        key: ICON_KEY.into(),
        value: format!("{}/{stem}", entry.pack),
    });
    Symbol {
        set: entry.pack.to_string(),
        file: stem,
        caption,
        element,
        meta: changed,
        picture: PictureChoice::PackImage {
            pack: entry.pack.to_string(),
            file: entry.file.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_infra::icons::Icons;

    #[test]
    fn every_ticked_picture_makes_a_typed_element() {
        let reg = motif_archimate::registry();
        let images = motif_pack::Images::new(motif_pack::builtin(&reg));
        let meta = ModelMeta::default();
        let ticked = ["everyday".to_string(), "cisco".to_string()];
        let palette = images.palette(&ticked);
        assert!(palette.iter().any(|e| e.pack == "everyday"));
        assert!(palette.iter().any(|e| e.pack == "cisco" && e.specialised));
        // General packs come first in the palette.
        let first_cisco = palette.iter().position(|e| e.pack == "cisco").unwrap();
        assert!(palette[..first_cisco].iter().all(|e| !e.specialised));
        for e in &palette {
            let sym = from_picture(&meta, e);
            assert!(
                reg.concept(&sym.element.ty).is_ok(),
                "{}: {} is not a known type",
                e.file,
                sym.element.ty
            );
            assert!(sym
                .element
                .properties
                .iter()
                .any(|p| p.key == motif_infra::icons::ICON_KEY));
        }
        // An everyday person is a business actor.
        let person = palette
            .iter()
            .find(|e| e.pack == "everyday" && e.ty.local_name() == "BusinessActor")
            .unwrap();
        let sym = from_picture(&meta, person);
        assert_eq!(sym.element.ty.local_name(), "BusinessActor");
        // A Cisco router is a Network domain router.
        let router = palette
            .iter()
            .find(|e| e.pack == "cisco" && e.file == "images/router.svg")
            .unwrap();
        let sym = from_picture(&meta, router);
        assert!(sym
            .element
            .properties
            .iter()
            .any(|p| p.key == kind_key("net") && p.value == "Router"));
    }

    #[test]
    fn cisco_symbols_are_typed_to_network_kinds() {
        let cisco = Icons::set("cisco").unwrap();
        let mut typed = 0;
        let mut by: std::collections::BTreeMap<String, usize> = Default::default();
        for i in &cisco.icons {
            if let Some((_, k)) = kind_for("cisco", i) {
                typed += 1;
                *by.entry(k.id.clone()).or_default() += 1;
            }
        }
        eprintln!("{typed} {by:?}");
        assert!(typed > 120, "{typed} of {}: {by:?}", cisco.icons.len());
        for k in ["Router", "Switch", "Firewall", "AccessPoint", "Server"] {
            assert!(by.contains_key(k), "{k}: {by:?}");
        }
        let router = cisco
            .icons
            .iter()
            .find(|i| i.caption.eq_ignore_ascii_case("router"))
            .unwrap();
        let mut s = cisco.symbol(&ModelMeta::default(), router);
        assert!(type_symbol(&ModelMeta::default(), "cisco", router, &mut s));
        assert!(s
            .element
            .properties
            .iter()
            .any(|p| p.key == "net:type" && p.value == "Router"));
        let meta = s.meta.unwrap();
        let spec = meta
            .specialisations
            .iter()
            .find(|x| Some(&x.id) == s.element.specialisation.as_ref())
            .unwrap();
        assert_eq!(spec.name, "Router");
        assert_eq!(
            icon_for("cisco", "net", "Router").unwrap().caption,
            "Router"
        );
        assert!(icon_for("cisco", "net", "AccessSwitch").is_some());
    }

    #[test]
    fn vmware_symbols_are_typed_to_vcf_kinds() {
        let set = Icons::set("vmware").unwrap();
        let typed: Vec<(String, String)> = set
            .icons
            .iter()
            .filter_map(|i| kind_for("vmware", i).map(|(_, k)| (i.file.clone(), k.id.clone())))
            .collect();
        eprintln!("{} of {}: {typed:?}", typed.len(), set.icons.len());
        let of = |file: &str| {
            typed
                .iter()
                .find(|(f, _)| f == file)
                .map(|(_, k)| k.as_str())
        };
        assert_eq!(of("vm-server"), Some("EsxiHost"));
        assert_eq!(of("vcenter-server"), Some("VCenter"));
        assert_eq!(of("vm"), Some("VirtualMachine"));
        assert_eq!(of("servers"), Some("VsphereCluster"));
        assert_eq!(of("vxlan"), Some("NsxSegment"));
        assert!(typed.len() >= 30);
        assert!(icon_for("vmware", "vmw", "EsxiHost").is_some());
    }

    #[test]
    fn kubernetes_and_red_hat_symbols_are_typed_to_kubernetes_kinds() {
        for (set, at_least) in [("kubernetes", 28), ("redhat", 8)] {
            let icons = Icons::set(set).unwrap();
            let typed: Vec<(String, String)> = icons
                .icons
                .iter()
                .filter_map(|i| kind_for(set, i).map(|(_, k)| (i.file.clone(), k.id.clone())))
                .collect();
            eprintln!("{set}: {} of {}: {typed:?}", typed.len(), icons.icons.len());
            assert!(typed.len() >= at_least, "{set}");
        }
        assert_eq!(icon_for("kubernetes", "kube", "Pod").unwrap().file, "pod");
        assert!(icon_for("redhat", "kube", "Container").is_some());
    }

    #[test]
    fn cloud_symbols_are_typed_to_cloud_kinds() {
        for set in ["aws", "azure"] {
            let icons = Icons::set(set).unwrap();
            let mut by: std::collections::BTreeMap<String, Vec<String>> = Default::default();
            for i in &icons.icons {
                if let Some((_, k)) = kind_for(set, i) {
                    by.entry(k.id.clone()).or_default().push(i.caption.clone());
                }
            }
            let n: usize = by.values().map(Vec::len).sum();
            eprintln!("{set}: {n} of {}", icons.icons.len());
            for (k, v) in &by {
                eprintln!("  {k}: {v:?}");
            }
            for k in [
                "VirtualMachine",
                "Database",
                "LoadBalancer",
                "Subnet",
                "Function",
            ] {
                assert!(by.contains_key(k), "{set}: {k}");
            }
        }
    }

    #[test]
    fn hashicorp_and_agentic_symbols_are_typed() {
        for (set, at_least) in [("hashicorp", 8), ("agentic", 22)] {
            let icons = Icons::set(set).unwrap();
            let typed: Vec<(String, String)> = icons
                .icons
                .iter()
                .filter_map(|i| kind_for(set, i).map(|(_, k)| (i.caption.clone(), k.id.clone())))
                .collect();
            eprintln!("{set}: {} of {}: {typed:?}", typed.len(), icons.icons.len());
            assert!(typed.len() >= at_least, "{set}");
        }
    }

    #[test]
    fn product_symbols_are_typed_to_the_new_domains() {
        let typed = |set: &str, caption: &str| -> String {
            let icons = Icons::set(set).unwrap();
            let i = icons
                .icons
                .iter()
                .find(|i| i.caption == caption)
                .unwrap_or_else(|| panic!("{set}: no {caption}"));
            kind_for(set, i)
                .map(|(d, k)| format!("{}:{}", d.id, k.id))
                .unwrap_or_default()
        };
        for (set, caption, want) in [
            ("brands", "Okta", "sec:IdentityProvider"),
            ("brands", "Duo", "sec:Mfa"),
            ("brands", "Apache Kafka", "data:StreamingPlatform"),
            ("brands", "Prometheus", "obs:MetricsStore"),
            ("brands", "Open Policy Agent", "devsec:PolicyEngine"),
            ("brands", "JFrog Artifactory", "devsec:ArtifactRegistry"),
            ("azure", "Private Endpoint", "netsec:PrivateEndpoint"),
            ("azure", "Azure Machine Learning", "mlops:MlPlatform"),
            ("azure", "Conditional Access", "sec:PolicyDecisionPoint"),
            ("azure", "Azure Sentinel", "sec:SecurityMonitoring"),
            ("aws", "AWS Backup", "obs:BackupVault"),
            ("aws", "Amazon Sage Maker", "mlops:MlPlatform"),
            ("aws", "AWS Glue Data Catalog", "dgov:DataCatalogue"),
            // A cloud product the cloud domain already names stays there.
            ("aws", "AWS Key Management Service", "cloud:KeyVault"),
        ] {
            assert_eq!(typed(set, caption), want, "{set}: {caption}");
        }
    }
}

/// A vendor symbol filed where the add menu shows it: under the ArchiMate
/// type it makes, then its domain's shelf ("Networking"), then its vendor.
#[derive(Clone, Debug, PartialEq)]
pub struct Filed {
    /// The ArchiMate type a placed symbol has (its kind's, when typed).
    pub archimate: String,
    /// The domain it is typed to (or the set's own), by id.
    pub domain: &'static str,
    /// The shelf's label, such as "Networking" or "Virtualisation".
    pub shelf: String,
    /// The vendor, such as "Cisco"; for a logo, the brand itself.
    pub vendor: String,
    pub set: String,
    pub file: String,
    pub caption: String,
    /// The vendor's own group for it ("Compute"), for long vendor lists.
    pub group: String,
    /// The domain kind it is typed to ("Router"), or empty.
    pub kind: String,
}

/// The shelf a domain's symbols sit on in the add menu: the core
/// metamodel's word for the technology domain.
pub fn shelf(domain: &str) -> String {
    motif_core::tech_domain(domain)
        .map(|d| d.shelf.to_string())
        .or_else(|| crate::domain(domain).map(|x| x.name.clone()))
        .unwrap_or_else(|| "General".into())
}

/// The vendor a set's symbols are filed under.
pub fn vendor(set: &str, icon: &Icon) -> String {
    match set {
        "cisco" => "Cisco".into(),
        "vmware" => "VMware".into(),
        "azure" => "Microsoft Azure".into(),
        "aws" => "AWS".into(),
        "kubernetes" => "Kubernetes".into(),
        "redhat" => "Red Hat".into(),
        "hashicorp" => "HashiCorp".into(),
        "agentic" => "Agentic AI".into(),
        // Logos: each brand is its own vendor.
        "brands" => icon.caption.clone(),
        other => motif_infra::icons::Icons::set(other)
            .map(|s| s.name)
            .unwrap_or_else(|| other.to_string()),
    }
}

/// Every built-in vendor symbol, filed by ArchiMate type, shelf and
/// vendor. Built once.
pub fn filed() -> &'static [Filed] {
    static FILED: std::sync::OnceLock<Vec<Filed>> = std::sync::OnceLock::new();
    FILED.get_or_init(|| {
        let mut out = vec![];
        for set in motif_infra::icons::Icons::sets() {
            for icon in &set.icons {
                let kind = kind_for(&set.id, icon)
                    .map(|(_, k)| k.name.clone())
                    .unwrap_or_default();
                // A symbol typed to a domain kind sits on that domain's
                // shelf. One that names no kind is the vendor's general
                // symbol (a person, a page, a key): it stays under its own
                // type on the General shelf, never on a domain it does not
                // belong to. A logo naming no kind is a company.
                let (archimate, domain, shelf_label) = match kind_for(&set.id, icon) {
                    Some((d, k)) => (k.archimate.clone(), d.id.as_str(), shelf(&d.id)),
                    None if set.id == "brands" => (icon.archimate.clone(), "", "Logos".to_string()),
                    // Not known to be any domain's kind (a person, a page, a
                    // generic client): the vendor's general symbols, on no
                    // domain's shelf.
                    // A virtual server is a node, whatever its picture says.
                    None if icon.archimate == "Device"
                        && icon.caption.to_lowercase().contains("virtual") =>
                    {
                        ("Node".to_string(), "", "General".to_string())
                    }
                    None => (icon.archimate.clone(), "", "General".to_string()),
                };
                out.push(Filed {
                    archimate,
                    domain,
                    shelf: shelf_label,
                    vendor: vendor(&set.id, icon),
                    set: set.id.clone(),
                    file: icon.file.clone(),
                    caption: icon.caption.clone(),
                    group: icon.group.clone(),
                    kind,
                });
            }
        }
        // One entry per picture name under a type: some sets ship the
        // same icon twice.
        let mut seen = std::collections::HashSet::new();
        out.retain(|f| seen.insert((f.set.clone(), f.caption.clone(), f.archimate.clone())));
        out
    })
}

#[cfg(test)]
mod filed_tests {
    use super::*;

    #[test]
    fn symbols_are_filed_by_type_then_shelf_then_vendor() {
        let all = filed();
        assert!(all.len() > 500, "{}", all.len());
        let router = all
            .iter()
            .find(|f| f.set == "cisco" && f.caption.eq_ignore_ascii_case("router"))
            .expect("a Cisco router");
        assert_eq!(router.shelf, "Networking");
        assert_eq!(router.vendor, "Cisco");
        assert_eq!(router.archimate, "Device");
        // A symbol naming no kind and no technology is the vendor's
        // general one, never on a domain shelf: Cisco's people are not
        // networking.
        for f in all.iter().filter(|f| f.domain.is_empty()) {
            assert!(
                f.shelf == "General" || f.shelf == "Logos",
                "{} {}",
                f.caption,
                f.shelf
            );
        }
        assert!(all
            .iter()
            .filter(|f| f.archimate == "BusinessActor" && f.set == "cisco")
            .all(|f| f.shelf != "Networking"));
        // A virtual server is never filed as a device, and no picture twice.
        assert!(!all.iter().any(
            |f| f.archimate == "Device" && f.caption.to_lowercase().contains("virtual server")
        ));
        let mut keys = std::collections::HashSet::new();
        assert!(all
            .iter()
            .all(|f| keys.insert((&f.set, &f.caption, &f.archimate))));
        // Only a symbol of a domain's kind sits on that domain's shelf.
        assert!(all.iter().all(|f| f.domain.is_empty() == f.kind.is_empty()));
        // People's devices are end-user computing, whoever draws them.
        let laptops: Vec<_> = all.iter().filter(|f| f.caption == "Laptop").collect();
        assert!(laptops.len() >= 2);
        for f in &laptops {
            assert_eq!(
                f.shelf, "End-user computing",
                "{} {} {}",
                f.set, f.archimate, f.kind
            );
        }
        // HPC clusters and parallel file systems from the cloud vendors.
        assert!(all
            .iter()
            .any(|f| f.caption == "AWS Parallel Cluster" && f.kind == "HPC cluster"));
        assert!(
            all.iter()
                .any(|f| f.caption == "Amazon FSx for Lustre"
                    && f.shelf == "High performance compute")
        );
        // A service named "mobile" is no smartphone.
        assert!(all
            .iter()
            .filter(|f| f.kind == "Smartphone")
            .all(|f| matches!(f.archimate.as_str(), "Device")));
        // VMware's symbols sit on the virtualisation shelf.
        assert!(all
            .iter()
            .any(|f| f.set == "vmware" && f.shelf == "Virtualisation"));
        // Every symbol is filed under a real ArchiMate element type.
        let reg = motif_archimate::registry();
        for f in all {
            assert!(
                reg.instantiable(
                    &motif_archimate::t(&f.archimate),
                    motif_meta::ConceptKind::Element
                )
                .is_ok(),
                "{} {}: {}",
                f.set,
                f.caption,
                f.archimate
            );
        }
    }
}
