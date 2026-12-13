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
        "cisco" => &["net"],
        "vmware" => &["vmw"],
        "kubernetes" | "redhat" => &["kube"],
        "aws" | "azure" => &[
            "cloud", "sec", "netsec", "data", "dgov", "bi", "mlops", "integ", "devsec", "obs",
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
        for k in d.kinds.iter().filter(|k| !k.is_abstract) {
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
    e.properties.retain(|p| !p.key.ends_with(":type"));
    e.properties.push(Property {
        key: kind_key(&d.id),
        value: k.id.clone(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use motif_infra::icons::Icons;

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
