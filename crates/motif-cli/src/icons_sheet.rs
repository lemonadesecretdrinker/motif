//! The icon sheet: one page with every icon of the chosen sets, what each
//! means and where it can appear, searchable and filterable by set,
//! ArchiMate type and viewpoint.

use motif_infra::icons::Icons;
use serde_json::json;
use std::collections::BTreeMap;

fn registry() -> motif_meta::Registry {
    let mut r = motif_archimate::registry();
    let _ = r.register(motif_core::package());
    for p in motif_infra::packages() {
        let _ = r.register(p);
    }
    r
}

pub fn page(sets: &[Icons], limit: Option<usize>) -> String {
    let packs = motif_pack::builtin(&registry());
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut data = vec![];
    for s in sets {
        let pack = packs.iter().find(|p| p.id() == s.id);
        let mut icons = vec![];
        for i in s.icons.iter().take(limit.unwrap_or(usize::MAX)) {
            let file = format!("images/{}.svg", i.file);
            let Some(bytes) = pack.and_then(|p| p.file(&file)) else {
                continue;
            };
            let p = i.placement();
            let mut vps = vec![];
            for (id, name) in p.all() {
                names.insert(id.clone(), name.clone());
                vps.push(id.clone());
            }
            icons.push(json!({
                "f": i.file, "c": i.caption, "a": i.archimate, "s": i.specialisation,
                "g": i.group, "x": i.also, "k": p.core, "l": p.level,
                "v": vps, "i": String::from_utf8_lossy(bytes),
            }));
        }
        data.push(json!({
            "id": s.id, "name": s.name, "licence": s.licence, "source": s.source,
            "on": s.by_default, "icons": icons,
        }));
    }
    let data = json!({ "sets": data, "viewpoints": names }).to_string();
    TEMPLATE.replace("/*DATA*/null", &data.replace("</", "<\\/"))
}

const TEMPLATE: &str = include_str!("icons_sheet.html");
