//! A new Network LLD design, saved as an Archi model, for trying the
//! Network domain in the app.
//! `cargo run -p motif-guide --example net_lld -- <file.archimate>`

use motif_guide::{design, scope_pack};
use motif_model::security::Actor;
use motif_model::Model;
use std::sync::Arc;

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "net-lld.archimate".into());
    let actor = Actor::person("example");
    let pack = scope_pack("net-lld").expect("built-in scope");
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    let start = design::start(
        &m,
        &actor,
        &pack,
        "Branch network refresh",
        "Refresh the branch LAN and WAN: two sites, wireless, a firewall at each edge.",
        &["refresh".into(), "multi-site".into(), "wireless".into()],
    );
    m.apply(&actor, start).unwrap();
    std::fs::write(&out, motif_archi::export(&m, &actor).unwrap()).unwrap();
    println!("{out}");
}
