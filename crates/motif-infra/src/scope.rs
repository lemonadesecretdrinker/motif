//! The infrastructure design scope pack and the VCF blueprint pattern pack,
//! as data for the guided design window. The scope has the same shape as
//! the HLA and TOM scopes, with types written in full (`infra:Cluster`,
//! `core:Risk`) because it spans languages.

use crate::vcf::Blueprint;
use motif_meta::{Registry, TypeRef};
use serde_json::{json, Value};

pub const INFRA_DESIGN: &str = include_str!("../packs/scopes/infra-design.json");

/// The scope pack.
pub fn infra_design() -> Value {
    serde_json::from_str(INFRA_DESIGN).expect("scope pack is valid JSON")
}

/// The VCF blueprints as a pattern pack: what the front door proposes, with
/// the trade-off it states, and the blueprint that builds the typed model.
pub fn vcf_patterns() -> Value {
    json!({
        "id": "vcf-blueprints",
        "name": "VMware Cloud Foundation 9 design blueprints",
        "source": "VCF 9 Design Guide blueprints, built as typed Motif models; sizes are starting values",
        "patterns": Blueprint::ALL.iter().map(|b| json!({
            "id": b.id(),
            "name": b.name(),
            "trade_off": b.trade_off(),
            "builds": b.id(),
        })).collect::<Vec<_>>(),
    })
}

/// Types and viewpoints the scope names that the registry does not know.
pub fn unknown_names(scope: &Value, registry: &Registry) -> Vec<String> {
    let mut out = vec![];
    let mut check_types = |v: &Value| {
        for k in ["types", "feed"] {
            for t in v[k].as_array().into_iter().flatten() {
                let name = t.as_str().unwrap_or_default();
                match TypeRef::parse(name) {
                    Ok(ty) if registry.concept(&ty).is_ok() => {}
                    _ => out.push(name.to_string()),
                }
            }
        }
        if let Some(vp) = v["viewpoint"].as_str() {
            let known = vp
                .split_once(':')
                .is_some_and(|(p, id)| registry.viewpoint(p, id).is_some());
            if !known {
                out.push(vp.to_string());
            }
        }
    };
    for s in scope["sections"].as_array().into_iter().flatten() {
        check_types(s);
        for i in s["items"].as_array().into_iter().flatten() {
            check_types(i);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_and_view_the_scope_names_exists() {
        let mut r = Registry::new();
        r.register(motif_core::package()).unwrap();
        r.register(crate::package()).unwrap();
        r.register(crate::vcf::package()).unwrap();
        let scope = infra_design();
        assert_eq!(unknown_names(&scope, &r), Vec::<String>::new());
        assert_eq!(scope["sections"].as_array().unwrap().len(), 6);
        assert_eq!(vcf_patterns()["patterns"].as_array().unwrap().len(), 5);
    }
}
