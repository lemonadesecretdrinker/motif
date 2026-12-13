//! A new design for a domain output, saved as an Archi model, for trying
//! the domains in the app. `vcf-lld` also gets a VCF blueprint.
//! `sec-design` and `data-design` also get a small sample, and
//! `sec-design` is held to Cyber Essentials with its controls mapped.
//! `cargo run -p motif-guide --example domain_design -- <scope> <file.archimate>`
//! Scopes: net-lld, vcf-lld, k8s-lld, cloud-lld, ai-design, sec-design,
//! data-design, ml-design, app-design, devsecops-design, ops-design,
//! control-statement.

use motif_guide::{blueprints, design, scope_pack};
use motif_model::security::Actor;
use motif_model::{Command, Model, ObjectId};
use std::sync::Arc;

fn main() {
    let mut args = std::env::args().skip(1);
    let scope = args.next().unwrap_or_else(|| "net-lld".into());
    let out = args.next().unwrap_or_else(|| format!("{scope}.archimate"));
    let actor = Actor::person("example");
    let pack = scope_pack(&scope).expect("a built-in scope");
    // Every trigger, so every section is owed.
    let triggers: Vec<String> = pack.triggers.iter().map(|t| t.id.clone()).collect();
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    let start = design::start(&m, &actor, &pack, &pack.name, &pack.summary, &triggers);
    m.apply(&actor, start).unwrap();
    if scope == "vcf-lld" {
        let add = blueprints::add_to_design(&m, &actor, "vcf-single-site").unwrap();
        m.apply(&actor, add).unwrap();
        m.apply(&actor, blueprints::place_all(&m, &actor)).unwrap();
    }
    type Triple<'a> = &'a [(&'a str, &'a str, &'a str)];
    let (kinds, joins, controls): (Triple, Triple, &[&str]) = match scope.as_str() {
        "sec-design" => (
            &[
                ("sec", "IdentityProvider", "Entra ID"),
                ("sec", "Mfa", "Authenticator"),
                ("sec", "AccessRole", "Claims handler"),
                ("sec", "AccessReview", "Quarterly access review"),
                ("sec", "TrustBoundary", "Internet to DMZ"),
                ("sec", "Threat", "Spoofed sign-in"),
                ("sec", "Mitigation", "Phishing-resistant MFA"),
                ("netsec", "SecurityZone", "DMZ"),
                ("netsec", "SecurityZone", "Internal"),
                ("netsec", "Firewall", "Edge firewall"),
                ("netsec", "FirewallPolicy", "Edge policy"),
                ("netsec", "Waf", "Front door WAF"),
            ],
            &[
                ("Entra ID", "Authenticator", "provides"),
                ("Entra ID", "Claims handler", "assigns"),
                ("Quarterly access review", "Claims handler", "reviews"),
                ("Spoofed sign-in", "Internet to DMZ", "threatens"),
                ("Phishing-resistant MFA", "Spoofed sign-in", "lowers"),
                ("Authenticator", "Phishing-resistant MFA", "realises"),
                ("Edge firewall", "DMZ", "guards"),
                ("Edge firewall", "Internal", "guards"),
                ("Edge firewall", "Edge policy", "enforces"),
                ("DMZ", "Internal", "may reach"),
            ],
            &["cyber-essentials"],
        ),
        "data-design" => (
            &[
                ("data", "SourceSystem", "Policy admin"),
                ("data", "Ingestion", "CDC ingest"),
                ("data", "Lakehouse", "Lakehouse"),
                ("data", "Table", "claims_bronze"),
                ("data", "Table", "claims_gold"),
                ("data", "Pipeline", "Claims refresh"),
                ("data", "WorkflowOrchestrator", "Airflow"),
                ("dgov", "DataProduct", "Claims data product"),
                ("dgov", "DataOwner", "Head of claims"),
                ("bi", "Metric", "Claims cycle time"),
                ("bi", "Dashboard", "Claims dashboard"),
            ],
            &[
                ("Policy admin", "CDC ingest", "flows to"),
                ("CDC ingest", "claims_bronze", "writes"),
                ("Lakehouse", "claims_bronze", "stores"),
                ("Lakehouse", "claims_gold", "stores"),
                ("Claims refresh", "claims_gold", "reads and writes"),
                ("Airflow", "Claims refresh", "schedules"),
                ("claims_gold", "claims_bronze", "is derived from"),
                ("Claims data product", "claims_gold", "offers"),
                ("Head of claims", "Claims data product", "owns"),
                ("Claims cycle time", "claims_gold", "is computed from"),
                ("Claims dashboard", "Claims cycle time", "shows"),
            ],
            &[],
        ),
        _ => (&[], &[], &[]),
    };
    seed(&mut m, &actor, kinds, joins);
    if !controls.is_empty() {
        let mut f = motif_domain::frame::Frame::read(&m);
        for c in controls {
            f.toggle_controls(c);
        }
        m.apply(&actor, vec![Command::SetMeta(Box::new(f.write(m.meta())))])
            .unwrap();
        for c in controls {
            let cat = motif_domain::controls::catalogue(c).unwrap();
            let cmds = motif_domain::controls::map(&m, &actor, cat);
            m.apply(&actor, cmds).unwrap();
        }
    }
    if !kinds.is_empty() {
        m.apply(&actor, blueprints::place_all(&m, &actor)).unwrap();
    }
    std::fs::write(&out, motif_archi::export(&m, &actor).unwrap()).unwrap();
    println!("{out}");
}

/// Add sample elements of domain kinds and join them by the domain's verbs.
fn seed(m: &mut Model, a: &Actor, kinds: &[(&str, &str, &str)], joins: &[(&str, &str, &str)]) {
    let mut ids: Vec<(&str, ObjectId)> = vec![];
    for (d, k, name) in kinds {
        let dom = motif_domain::domain(d).unwrap();
        let (cmds, id) = motif_domain::create(m, dom, dom.kind(k).unwrap(), name);
        m.apply(a, cmds).unwrap();
        ids.push((name, id));
    }
    let get = |m: &Model, n: &str| {
        let id = &ids.iter().find(|(x, _)| *x == n).unwrap().1;
        m.get(a, id).unwrap().clone()
    };
    for (x, y, verb) in joins {
        let (s, t) = (get(m, x), get(m, y));
        let motif_domain::connect::Answer::Joins(o) = motif_domain::connect::between(m, &s, &t)
        else {
            panic!("{x} {verb} {y}")
        };
        let o = o
            .iter()
            .find(|o| o.join.verb == *verb)
            .unwrap_or_else(|| panic!("{x} {verb} {y}"));
        let r = o.relationship(&s, &t);
        m.apply(a, vec![Command::Create(Box::new(r))]).unwrap();
    }
}
