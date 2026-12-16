use motif_meta::TypeRef;
use motif_model::security::Actor;
use motif_model::view::{View, ViewObject};
use motif_model::{Command, Concept, Model, ObjectId};
use motif_test::{run, Layer, Options, RulePack, Severity};
use std::sync::Arc;

fn actor() -> Actor {
    Actor::person("tester")
}

fn t(n: &str) -> TypeRef {
    TypeRef::new("archimate", n)
}

fn empty() -> Model {
    Model::new(Arc::new(motif_archimate::registry()))
}

fn add(m: &mut Model, c: Concept) -> ObjectId {
    let id = c.id.clone();
    m.apply(&actor(), vec![Command::Create(Box::new(c))])
        .unwrap();
    id
}

fn shape(id: &str, concept: &ObjectId) -> ViewObject {
    serde_json::from_value(serde_json::json!({
        "id": id, "type": "archimate:DiagramObject", "concept": concept.0,
        "bounds": {"x": 0, "y": 0, "width": 120, "height": 55}
    }))
    .unwrap()
}

fn archisurance() -> Model {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../motif-archi/tests/data/Archisurance.archimate"
    ))
    .unwrap();
    motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &actor()).unwrap()
}

#[test]
fn archisurance_is_legal_but_has_loose_nesting_and_gaps() {
    let m = archisurance();
    let r = run(&m, &actor(), &Options::default());
    assert_eq!(r.count(Severity::Error), 0, "{:#?}", r.findings);
    assert!(r.of_rule("consistency.nesting").count() > 30);
    assert!(r
        .of_rule("consistency.duplicate")
        .any(|f| f.title.contains("\"LAN\"")));
    assert!(r
        .of_rule("practice.process-assigned")
        .any(|f| f.title.contains("Close Contract")));
    // Every rule that ran is listed; the ones with no findings passed.
    assert!(r.passed() > 0 && r.passed() < r.rules.len());
    assert!(r.passes(Severity::Error));
    assert!(!r.passes(Severity::Gap));
    // Findings come ordered by layer.
    let layers: Vec<Layer> = r.findings.iter().map(|f| f.layer).collect();
    let mut sorted = layers.clone();
    sorted.sort();
    assert_eq!(layers, sorted);
}

#[test]
fn whole_part_loops_are_errors() {
    let mut m = empty();
    let a = add(
        &mut m,
        Concept::element(t("ApplicationComponent"), "Portal"),
    );
    let b = add(&mut m, Concept::element(t("ApplicationComponent"), "Pages"));
    add(
        &mut m,
        Concept::relationship(t("CompositionRelationship"), a.clone(), b.clone()),
    );
    let only = Options {
        layers: vec![Layer::Consistency],
        ..Default::default()
    };
    assert_eq!(
        run(&m, &actor(), &only)
            .of_rule("consistency.whole-part-loop")
            .count(),
        0
    );
    add(
        &mut m,
        Concept::relationship(t("AggregationRelationship"), b, a),
    );
    let r = run(&m, &actor(), &only);
    let loops: Vec<_> = r.of_rule("consistency.whole-part-loop").collect();
    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0].severity, Severity::Error);
    let t = &loops[0].title;
    assert!(
        t.starts_with("Portal → Pages → Portal") || t.starts_with("Pages → Portal → Pages"),
        "{t}"
    );
    // Only the asked layer ran.
    assert!(r.rules.iter().all(|x| x.layer == Layer::Consistency));
}

#[test]
fn views_keep_to_their_viewpoint() {
    let mut m = empty();
    let actor_id = add(&mut m, Concept::element(t("BusinessActor"), "Customer"));
    let node = add(&mut m, Concept::element(t("Node"), "Server"));
    let mut v = View::new("v1", t("ArchimateDiagramModel"), "Organisation");
    v.viewpoint = Some("organization".into());
    v.children = vec![shape("s1", &actor_id), shape("s2", &node)];
    m.apply(&actor(), vec![Command::CreateView(Box::new(v))])
        .unwrap();
    let r = run(&m, &actor(), &Options::default());
    let off: Vec<_> = r.of_rule("legal.viewpoint").collect();
    assert_eq!(off.len(), 1, "{off:#?}");
    assert_eq!(off[0].element.as_ref(), Some(&node));
    assert_eq!(off[0].view.as_ref(), Some(&ObjectId::from("v1")));
}

#[test]
fn unnamed_orphans_and_duplicates() {
    let mut m = empty();
    add(&mut m, Concept::element(t("Node"), ""));
    add(&mut m, Concept::element(t("Node"), "Web server"));
    add(&mut m, Concept::element(t("Node"), "web server "));
    add(&mut m, Concept::element(t("Junction"), ""));
    let r = run(&m, &actor(), &Options::default());
    assert_eq!(
        r.of_rule("consistency.unnamed").count(),
        1,
        "junctions need no name"
    );
    assert_eq!(r.of_rule("consistency.duplicate").count(), 1);
    assert_eq!(r.of_rule("consistency.orphan").count(), 4);
}

#[test]
fn rule_packs_ask_for_relationships_and_properties() {
    let pack = RulePack::from_json(
        r#"{ "id": "net", "name": "Network", "rules": [
          { "id": "net.uplinks", "layer": "domain", "severity": "gap",
            "summary": "Access switches have two uplinks",
            "title": "{name} needs two uplinks",
            "for": { "type": ["Device"], "specialisation": ["Access switch"] },
            "need": { "to": { "specialisation": ["Core switch"] }, "min": 2 } },
          { "id": "net.model", "layer": "domain", "severity": "error",
            "summary": "Devices state their model",
            "title": "{name} has no model",
            "for": { "type": ["Device"] }, "properties": ["Model"] } ] }"#,
    )
    .unwrap();
    let mut m = empty();
    let mut meta = m.meta().clone();
    for (id, name) in [("sp-acc", "Access switch"), ("sp-core", "Core switch")] {
        meta.specialisations
            .push(motif_model::view::Specialisation {
                id: id.into(),
                name: name.into(),
                concept_type: t("Device"),
                image_path: None,
                features: vec![],
            });
    }
    m.apply(&actor(), vec![Command::SetMeta(Box::new(meta))])
        .unwrap();
    let mut access = Concept::element(t("Device"), "AS1");
    access.specialisation = Some("sp-acc".into());
    access.properties.push(motif_model::Property {
        key: "Model".into(),
        value: "C9300".into(),
    });
    let access = add(&mut m, access);
    let mut core = Concept::element(t("Device"), "CS1");
    core.specialisation = Some("sp-core".into());
    let core = add(&mut m, core);
    add(
        &mut m,
        Concept::relationship(t("AssociationRelationship"), access.clone(), core.clone()),
    );
    let options = Options {
        packs: vec![pack],
        no_builtin_packs: true,
        ..Default::default()
    };
    let r = run(&m, &actor(), &options);
    let up: Vec<_> = r.of_rule("net.uplinks").collect();
    assert_eq!(up.len(), 1);
    assert_eq!(up[0].title, "AS1 needs two uplinks");
    let model: Vec<_> = r.of_rule("net.model").collect();
    assert_eq!(model.len(), 1, "only CS1 lacks a model");
    assert!(model[0].title.starts_with("CS1 has no model"));
    // A second uplink clears the gap.
    add(
        &mut m,
        Concept::relationship(t("AssociationRelationship"), access, core),
    );
    assert_eq!(
        run(&m, &actor(), &options).of_rule("net.uplinks").count(),
        0
    );
    // The built-in packs were left out.
    assert!(r.rules.iter().all(|x| !x.id.starts_with("practice.")));
}

#[test]
fn a_rule_must_ask_for_something() {
    let bad = r#"{ "id": "x", "name": "X", "rules": [
      { "id": "x.1", "layer": "domain", "severity": "gap", "summary": "s",
        "title": "t", "for": { "type": ["Node"] } } ] }"#;
    assert!(RulePack::from_json(bad).is_err());
}

#[test]
fn guided_designs_report_what_they_owe() {
    let a = actor();
    let m = motif_guide::sample::sample(Arc::new(motif_archimate::registry()), &a).unwrap();
    let r = run(&m, &a, &Options::default());
    let owed: Vec<_> = r
        .rules
        .iter()
        .filter(|x| x.layer == Layer::Completeness && x.id.starts_with("completeness."))
        .collect();
    assert!(!owed.is_empty(), "the sample's scope is tested");
}

#[test]
fn infrastructure_rules_follow_the_kind_an_element_stands_for() {
    let a = actor();
    let mut m = empty();
    let idd = motif_guide::pack::scope_pack("idd").unwrap();
    let start = motif_guide::design::start(&m, &a, &idd, "Platform", "A private cloud", &[]);
    m.apply(&a, start).unwrap();
    let add_bp = motif_guide::blueprints::add_to_design(&m, &a, "vcf-single-site").unwrap();
    m.apply(&a, add_bp).unwrap();
    let r = run(&m, &a, &Options::default());
    for id in [
        "infra.host-in-cluster",
        "infra.cluster-has-hosts",
        "infra.vm-hosted",
    ] {
        assert!(r.rules.iter().any(|x| x.id == id), "{id} ran");
    }
    assert!(r.passes(Severity::Error), "{}", motif_test::text(&r));
    // A vendor's type counts as the domain type it specialises: the vSAN
    // datastores (vcf:VsanDatastore) are infrastructure datastores.
    let datastore = motif_test::Selector {
        kind: vec!["infra:Datastore".into()],
        ..Default::default()
    };
    let vsan: Vec<_> = m
        .visible(&a)
        .filter(|c| datastore.matches(&m, c))
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(vsan.len(), 2, "{vsan:?}");
    // The blueprint's elements are VMware domain kinds, so the VMware rules
    // test them; clusters state their host count, which the host rules
    // accept in place of drawn hosts.
    for id in [
        "vmw.domain-vcenter",
        "vmw.cluster-hosts",
        "vmw.cluster-storage",
    ] {
        assert!(r.rules.iter().any(|x| x.id == id), "{id} ran");
    }
    for id in [
        "vmw.cluster-hosts",
        "infra.cluster-has-hosts",
        "vmw.domain-vcenter",
    ] {
        assert_eq!(r.of_rule(id).count(), 0, "{id}: {}", motif_test::text(&r));
    }
    // The design owes sections, so it fails a gate that asks for a
    // complete design.
    assert!(r.of_rule("completeness.idd").count() > 0);
    assert!(!r.passes(Severity::Gap));
}

#[test]
fn junit_marks_failing_rules() {
    let m = archisurance();
    let r = run(&m, &actor(), &Options::default());
    let gate_error = motif_test::junit(&r, "Archisurance", Severity::Error);
    assert!(gate_error.contains("failures=\"0\""));
    let gate_gap = motif_test::junit(&r, "Archisurance", Severity::Gap);
    assert!(gate_gap.contains("<failure message="));
    assert!(gate_gap.contains("practice.process-assigned"));
}

#[test]
fn network_rules_test_elements_by_their_kind() {
    let a = actor();
    let mut m = empty();
    let net = motif_domain::domain("net").unwrap();
    let make = |m: &mut Model, kind: &str, name: &str| -> motif_model::Concept {
        let (cmds, id) = motif_domain::create(m, net, net.kind(kind).unwrap(), name);
        m.apply(&a, cmds).unwrap();
        m.get(&a, &id).unwrap().clone()
    };
    let site = make(&mut m, "Site", "Site A");
    let core = make(&mut m, "CoreSwitch", "CS1");
    let access = make(&mut m, "AccessSwitch", "AS1");
    let vlan = make(&mut m, "Vlan", "Users");
    let join = |m: &mut Model, x: &motif_model::Concept, y: &motif_model::Concept, verb: &str| {
        let motif_domain::connect::Answer::Joins(o) = motif_domain::connect::between(m, x, y)
        else {
            panic!("{verb}")
        };
        let o = o.iter().find(|o| o.join.verb == verb).unwrap();
        let r = o.relationship(x, y);
        m.apply(&actor(), vec![Command::Create(Box::new(r))])
            .unwrap();
    };
    join(&mut m, &site, &core, "holds");
    join(&mut m, &access, &core, "uplinks to");
    let r = run(&m, &a, &Options::default());
    let titles: Vec<&str> = r.findings.iter().map(|f| f.title.as_str()).collect();
    // The access switch has one uplink and is in no site; the core is.
    assert_eq!(r.of_rule("net.access-uplinks").count(), 1, "{titles:#?}");
    let unplaced: Vec<_> = r.of_rule("net.device-placed").collect();
    assert_eq!(unplaced.len(), 1, "{titles:#?}");
    assert_eq!(unplaced[0].element.as_ref(), Some(&access.id));
    // The VLAN states no number and carries no subnet.
    assert!(r
        .of_rule("net.vlan-id")
        .any(|f| f.element.as_ref() == Some(&vlan.id)));
    assert!(r.of_rule("net.vlan-subnet").count() == 1);
    join(&mut m, &access, &core, "uplinks to");
    join(&mut m, &site, &access, "holds");
    let r = run(&m, &a, &Options::default());
    assert_eq!(r.of_rule("net.access-uplinks").count(), 0);
    assert_eq!(r.of_rule("net.device-placed").count(), 0);
}

#[test]
fn control_catalogues_flag_uncovered_controls() {
    let a = actor();
    let mut m = empty();
    let make = |m: &mut Model, dom: &str, kind: &str, name: &str| -> ObjectId {
        let d = motif_domain::domain(dom).unwrap();
        let (cmds, id) = motif_domain::create(m, d, d.kind(kind).unwrap(), name);
        m.apply(&a, cmds).unwrap();
        id
    };
    let fw = make(&mut m, "netsec", "Firewall", "Edge firewall");
    make(&mut m, "sec", "IdentityProvider", "Entra ID");
    make(&mut m, "sec", "Mfa", "Authenticator");
    let mut frame = motif_domain::frame::Frame::read(&m);
    frame.toggle_controls("cyber-essentials");
    let meta = frame.write(m.meta());
    m.apply(&a, vec![Command::SetMeta(Box::new(meta))]).unwrap();

    let r = run(&m, &a, &Options::default());
    let ce = |r: &motif_test::Report, n: u8| -> Vec<String> {
        r.of_rule(&format!("controls.cyber-essentials.CE.{n}"))
            .map(|f| f.title.clone())
            .collect()
    };
    // Five controls, each a rule; the firewall could cover CE.1 but is not
    // mapped yet; nothing covers malware protection.
    assert_eq!(
        r.rules
            .iter()
            .filter(|x| x.source == "cyber-essentials")
            .count(),
        5
    );
    assert!(
        ce(&r, 1)[0].contains("Edge firewall could implement it"),
        "{:?}",
        ce(&r, 1)
    );
    assert!(ce(&r, 5)[0].contains("nothing in the design covers it"));

    let cat = motif_domain::controls::catalogue("cyber-essentials").unwrap();
    let cmds = motif_domain::controls::map(&m, &a, cat);
    m.apply(&a, cmds).unwrap();
    let r = run(&m, &a, &Options::default());
    assert!(ce(&r, 1).is_empty(), "{:?}", ce(&r, 1));
    assert!(ce(&r, 4).is_empty(), "the identity provider covers CE.4");
    assert!(ce(&r, 5)[0].contains("mapped, but nothing implements it"));
    // The mapped but unimplemented controls are domain gaps too.
    assert_eq!(r.of_rule("comply.control-implemented").count(), 3);
    assert!(r
        .findings
        .iter()
        .all(|f| f.element.as_ref() != Some(&fw) || !f.rule.starts_with("controls.")));
}

#[test]
fn cardinality_reads_fits_and_is_kept() {
    use motif_model::cardinality::{self, Cardinality, Ends, Kind};
    use motif_model::Property;
    let mut m = empty();
    let el = |n: &str| Concept::element(t("ApplicationComponent"), n);
    let (a, b, c) = (
        add(&mut m, el("A")),
        add(&mut m, el("B")),
        add(&mut m, el("C")),
    );
    // C is part of two wholes: ArchiMate's composition says one only.
    add(
        &mut m,
        Concept::relationship(t("CompositionRelationship"), a.clone(), c.clone()),
    );
    add(
        &mut m,
        Concept::relationship(t("CompositionRelationship"), b.clone(), c.clone()),
    );
    // A serves B and C, but says it serves exactly one.
    let mut serving = Concept::relationship(t("ServingRelationship"), a.clone(), b.clone());
    serving.properties = cardinality::with_ends(&[], Ends::new(None, Some(Cardinality::ONE)));
    add(&mut m, serving);
    add(
        &mut m,
        Concept::relationship(t("ServingRelationship"), a.clone(), c.clone()),
    );
    // A flow with a cardinality Motif cannot read.
    let mut flow = Concept::relationship(t("FlowRelationship"), b.clone(), a.clone());
    flow.properties = vec![Property {
        key: cardinality::TARGET.into(),
        value: "lots".into(),
    }];
    add(&mut m, flow);
    let mut ok = Concept::relationship(t("FlowRelationship"), c.clone(), a.clone());
    ok.properties = cardinality::with_ends(&[], Ends::of_kind(Kind::ManyToMany));
    add(&mut m, ok);

    let r = run(&m, &actor(), &Options::default());
    let legal: Vec<_> = r.of_rule("legal.cardinality").collect();
    assert_eq!(legal.len(), 1, "{legal:#?}");
    assert!(legal[0].title.contains("\"lots\""));
    let kept: Vec<_> = r
        .of_rule("consistency.cardinality")
        .map(|f| &f.title)
        .collect();
    assert_eq!(kept.len(), 2, "{kept:#?}");
    assert!(
        kept.iter()
            .any(|t| t.starts_with("C: a composition comes from 2")),
        "{kept:?}"
    );
    assert!(
        kept.iter().any(|t| t.starts_with("A: a serving goes to 2")),
        "{kept:?}"
    );
}
