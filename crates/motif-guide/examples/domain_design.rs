//! A new design for a domain output, saved as an Archi model, for trying
//! the domains in the app. `vcf-lld` also gets a VCF blueprint.
//! `sec-design` and `data-design` also get a small sample, and
//! `sec-design` is held to Cyber Essentials and CIS v8.1 with their
//! controls mapped.
//! `cargo run -p motif-guide --example domain_design -- <scope> <file.archimate>`
//! Scopes: net-lld, vcf-lld, k8s-lld, cloud-lld, ai-design, sec-design,
//! data-design, ml-design, hpc-design, app-design, devsecops-design, ops-design,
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
                ("sec", "Directory", "Active Directory"),
                ("sec", "Mfa", "Authenticator"),
                ("sec", "AccessRole", "Claims handler"),
                ("sec", "AccessReview", "Quarterly access review"),
                ("sec", "PrivilegedAccess", "Privileged access"),
                ("sec", "WorkloadIdentity", "Claims API identity"),
                ("sec", "PolicyDecisionPoint", "Conditional Access"),
                ("sec", "PolicyEnforcementPoint", "Private access proxy"),
                ("sec", "DevicePosture", "Intune device trust"),
                ("sec", "AccessPolicy", "Claims access policy"),
                ("sec", "KeyManagement", "Key Vault"),
                ("sec", "Hsm", "Managed HSM"),
                ("sec", "Secret", "Database password"),
                ("sec", "CertificateAuthority", "Internal CA"),
                ("sec", "Certificate", "Claims API certificate"),
                ("sec", "Encryption", "Encryption at rest"),
                ("sec", "TrustBoundary", "Internet to DMZ"),
                ("sec", "ThreatActor", "Organised fraudster"),
                ("sec", "Threat", "Spoofed sign-in"),
                ("sec", "Risk", "Account takeover"),
                ("sec", "Mitigation", "Phishing-resistant MFA"),
                ("sec", "SecurityMonitoring", "Sentinel"),
                ("sec", "SensitivityLabel", "OFFICIAL-SENSITIVE"),
                ("sec", "ProtectedObject", "Claim file"),
                ("sec", "KeyAccessServer", "Key access server"),
                ("netsec", "SecurityZone", "DMZ"),
                ("netsec", "SecurityZone", "Internal"),
                ("netsec", "Segment", "App subnet"),
                ("netsec", "Firewall", "Edge firewall"),
                ("netsec", "FirewallPolicy", "Edge policy"),
                ("netsec", "FirewallRule", "DMZ to app on 443"),
                ("netsec", "Bastion", "Admin bastion"),
                ("netsec", "Waf", "Front door WAF"),
                ("netsec", "DdosProtection", "DDoS protection"),
                ("netsec", "Proxy", "Web gateway"),
                ("netsec", "PrivateEndpoint", "Database private endpoint"),
            ],
            &[
                ("Entra ID", "Authenticator", "provides"),
                ("Active Directory", "Entra ID", "supplies accounts to"),
                ("Entra ID", "Claims handler", "assigns"),
                ("Quarterly access review", "Claims handler", "reviews"),
                ("Entra ID", "Claims API identity", "issues"),
                ("Conditional Access", "Private access proxy", "decides for"),
                ("Conditional Access", "Claims access policy", "applies"),
                ("Intune device trust", "Conditional Access", "informs"),
                ("Managed HSM", "Key Vault", "holds keys for"),
                ("Key Vault", "Encryption at rest", "keys"),
                ("Key Vault", "Database password", "holds"),
                ("Internal CA", "Claims API certificate", "issues"),
                ("Organised fraudster", "Spoofed sign-in", "poses"),
                ("Spoofed sign-in", "Internet to DMZ", "threatens"),
                ("Spoofed sign-in", "Account takeover", "raises"),
                ("Phishing-resistant MFA", "Spoofed sign-in", "lowers"),
                ("Authenticator", "Phishing-resistant MFA", "realises"),
                ("Sentinel", "Entra ID", "watches"),
                ("OFFICIAL-SENSITIVE", "Claim file", "labels"),
                ("Key access server", "Claim file", "releases keys for"),
                ("Key Vault", "Key access server", "backs"),
                ("Edge firewall", "DMZ", "guards"),
                ("Edge firewall", "Internal", "guards"),
                ("Edge firewall", "Edge policy", "enforces"),
                ("Edge policy", "DMZ to app on 443", "has"),
                ("Internal", "App subnet", "contains"),
                ("DMZ", "Internal", "may reach"),
                ("Admin bastion", "Internal", "gives admin access to"),
                ("DDoS protection", "Front door WAF", "protects"),
                ("Web gateway", "Internal", "filters egress for"),
                ("Database private endpoint", "App subnet", "sits in"),
            ],
            &["cyber-essentials", "cis-v8"],
        ),
        "data-design" => (
            &[
                ("data", "SourceSystem", "Policy admin"),
                ("data", "Ingestion", "CDC ingest"),
                ("data", "StreamingPlatform", "Kafka"),
                ("data", "Topic", "claim-events"),
                ("data", "Schema", "Claim event schema"),
                ("data", "Lakehouse", "Lakehouse"),
                ("data", "ProcessingEngine", "Spark"),
                ("data", "DataLayer", "Bronze"),
                ("data", "DataLayer", "Gold"),
                ("data", "Table", "claims_bronze"),
                ("data", "Table", "claims_gold"),
                ("data", "Pipeline", "Claims refresh"),
                ("data", "Transformation", "dbt claims model"),
                ("data", "WorkflowOrchestrator", "Airflow"),
                ("dgov", "DataCatalogue", "Purview"),
                ("dgov", "DataProduct", "Claims data product"),
                ("dgov", "DataContract", "Claims contract"),
                ("dgov", "DataOwner", "Head of claims"),
                ("dgov", "Classification", "Personal data"),
                ("dgov", "ProcessingActivity", "Claims handling"),
                (
                    "dgov",
                    "PrivacyRequirement",
                    "Contract basis (GDPR 6(1)(b))",
                ),
                ("dgov", "RetentionPolicy", "Keep 7 years"),
                ("dgov", "QualityRule", "Claim id is unique"),
                ("dgov", "QualityCheck", "Nightly checks"),
                ("bi", "SemanticModel", "Claims semantic model"),
                ("bi", "Metric", "Claims cycle time"),
                ("bi", "Dashboard", "Claims dashboard"),
                ("bi", "Audience", "Claims managers"),
            ],
            &[
                ("Policy admin", "CDC ingest", "flows to"),
                ("Policy admin", "claim-events", "publishes"),
                ("Kafka", "claim-events", "holds"),
                ("Claim event schema", "claim-events", "describes"),
                ("CDC ingest", "claims_bronze", "writes"),
                ("Bronze", "claims_bronze", "holds"),
                ("Gold", "claims_gold", "holds"),
                ("Bronze", "Gold", "feeds"),
                ("Lakehouse", "claims_bronze", "stores"),
                ("Lakehouse", "claims_gold", "stores"),
                ("Claims refresh", "dbt claims model", "includes"),
                ("Claims refresh", "claims_gold", "reads and writes"),
                ("Spark", "Claims refresh", "runs"),
                ("Airflow", "Claims refresh", "schedules"),
                ("claims_gold", "claims_bronze", "is derived from"),
                ("Purview", "Claims data product", "catalogues"),
                ("Claims data product", "claims_gold", "offers"),
                ("Claims data product", "Claims contract", "offers"),
                ("Claims contract", "Claim id is unique", "promises"),
                ("Nightly checks", "Claim id is unique", "runs"),
                ("Head of claims", "Claims data product", "owns"),
                ("Personal data", "claims_gold", "classifies"),
                ("Claims handling", "claims_gold", "uses"),
                (
                    "Contract basis (GDPR 6(1)(b))",
                    "Claims handling",
                    "applies to",
                ),
                ("Keep 7 years", "claims_gold", "applies to"),
                ("Claims semantic model", "Claims cycle time", "defines"),
                ("Claims semantic model", "Claims dashboard", "serves"),
                ("Claims cycle time", "claims_gold", "is computed from"),
                ("Claims dashboard", "Claims cycle time", "shows"),
                ("Claims dashboard", "Claims managers", "serves"),
            ],
            &[],
        ),
        "hpc-design" => (
            &[
                ("hpc", "Cluster", "Research cluster"),
                ("hpc", "HeadNode", "head01"),
                ("hpc", "LoginNode", "login01"),
                ("hpc", "ComputeNode", "CPU nodes (x128)"),
                ("hpc", "GpuNode", "GPU nodes (x16, 8x H100)"),
                ("hpc", "DataTransferNode", "dtn01"),
                ("hpc", "Interconnect", "InfiniBand NDR"),
                ("hpc", "ParallelFileSystem", "Lustre scratch"),
                ("hpc", "Scheduler", "Slurm"),
                ("hpc", "Partition", "gpu partition"),
                ("hpc", "Partition", "cpu partition"),
                ("hpc", "Job", "Climate model run"),
                ("hpc", "MpiLibrary", "Open MPI"),
                ("hpc", "ContainerRuntime", "Apptainer"),
                ("compute", "StorageArray", "Home and project storage"),
                ("compute", "TapeLibrary", "Archive tape"),
                ("compute", "ServerOs", "Rocky Linux 9"),
            ],
            &[
                ("Research cluster", "head01", "is made of"),
                ("Research cluster", "login01", "is made of"),
                ("Research cluster", "CPU nodes (x128)", "is made of"),
                ("Research cluster", "GPU nodes (x16, 8x H100)", "is made of"),
                ("Research cluster", "dtn01", "is made of"),
                ("head01", "Slurm", "runs"),
                ("Slurm", "Climate model run", "runs"),
                ("CPU nodes (x128)", "Climate model run", "executes"),
                ("cpu partition", "CPU nodes (x128)", "includes"),
                ("gpu partition", "GPU nodes (x16, 8x H100)", "includes"),
                ("Lustre scratch", "CPU nodes (x128)", "is mounted on"),
                (
                    "Lustre scratch",
                    "GPU nodes (x16, 8x H100)",
                    "is mounted on",
                ),
                ("Lustre scratch", "login01", "is mounted on"),
                ("InfiniBand NDR", "CPU nodes (x128)", "links"),
                ("InfiniBand NDR", "GPU nodes (x16, 8x H100)", "links"),
                ("InfiniBand NDR", "head01", "links"),
                ("Open MPI", "Climate model run", "serves"),
                ("Apptainer", "Climate model run", "serves"),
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
