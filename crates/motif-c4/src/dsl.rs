//! Print a C4 model as Structurizr DSL.

use crate::{keyword, PREFIX};
use motif_meta::Value;
use motif_model::{security::Actor, Concept, Model, ObjectId};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

fn ident(id: &ObjectId) -> String {
    let s: String =
        id.0.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
    if s.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("e{s}")
    } else {
        s
    }
}

fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\\\""))
}

fn attr<'a>(c: &'a Concept, k: &str) -> Option<&'a str> {
    match c.attributes.get(k) {
        Some(Value::String(s)) => Some(s.as_str()),
        _ => None,
    }
}

/// The C4 part of `model` as a Structurizr DSL workspace.
pub fn to_dsl(model: &Model, actor: &Actor) -> String {
    let all: Vec<&Concept> = model
        .visible(actor)
        .filter(|c| c.ty.package() == PREFIX)
        .collect();
    let elements: BTreeMap<&ObjectId, &Concept> = all
        .iter()
        .filter(|c| c.endpoints.is_none())
        .map(|c| (&c.id, *c))
        .collect();
    let mut children: BTreeMap<&ObjectId, Vec<&ObjectId>> = BTreeMap::new();
    let mut nested: HashSet<&ObjectId> = HashSet::new();
    let mut uses = vec![];
    let mut deploys: BTreeMap<&ObjectId, Vec<&ObjectId>> = BTreeMap::new();
    for c in &all {
        let Some(e) = &c.endpoints else { continue };
        if !elements.contains_key(&e.source) || !elements.contains_key(&e.target) {
            continue;
        }
        match c.ty.local_name() {
            "Contains" if !nested.contains(&e.target) => {
                children.entry(&e.source).or_default().push(&e.target);
                nested.insert(&e.target);
            }
            "Uses" => uses.push(*c),
            "Deploys" => deploys.entry(&e.source).or_default().push(&e.target),
            _ => {}
        }
    }
    let mut out = String::from("workspace {\n    model {\n");
    struct Tree<'a> {
        elements: &'a BTreeMap<&'a ObjectId, &'a Concept>,
        children: &'a BTreeMap<&'a ObjectId, Vec<&'a ObjectId>>,
        deploys: &'a BTreeMap<&'a ObjectId, Vec<&'a ObjectId>>,
    }
    fn el(out: &mut String, id: &ObjectId, depth: usize, tree: &Tree) {
        let Tree {
            elements,
            children,
            deploys,
        } = tree;
        let c = elements[id];
        let pad = "    ".repeat(depth);
        let kw = keyword(&c.ty).unwrap_or("element");
        let _ = write!(out, "{pad}{} = {kw} {}", ident(id), q(&c.name));
        let tech = attr(c, "technology");
        if !c.documentation.is_empty() || tech.is_some() {
            let _ = write!(out, " {}", q(&c.documentation));
        }
        if let Some(t) = tech {
            let _ = write!(out, " {}", q(t));
        }
        let kids = children.get(id).cloned().unwrap_or_default();
        let hosted = deploys.get(id).cloned().unwrap_or_default();
        let external = matches!(c.attributes.get("external"), Some(Value::Boolean(true)));
        if kids.is_empty() && hosted.is_empty() && !external {
            out.push('\n');
            return;
        }
        out.push_str(" {\n");
        if external {
            let _ = writeln!(out, "{pad}    tags \"External\"");
        }
        for k in kids {
            el(out, k, depth + 1, tree);
        }
        for h in hosted {
            let kw = if elements[h].ty.local_name() == "SoftwareSystem" {
                "softwareSystemInstance"
            } else {
                "containerInstance"
            };
            let _ = writeln!(out, "{pad}    {kw} {}", ident(h));
        }
        let _ = writeln!(out, "{pad}}}");
    }
    // Deployment nodes go in a deployment environment, everything else in the model.
    let roots: Vec<&ObjectId> = elements
        .keys()
        .copied()
        .filter(|id| !nested.contains(id))
        .collect();
    let (deploy, model_roots): (Vec<_>, Vec<_>) = roots
        .into_iter()
        .partition(|id| elements[id].ty.local_name().ends_with("Node"));
    let tree = Tree {
        elements: &elements,
        children: &children,
        deploys: &deploys,
    };
    for id in model_roots {
        el(&mut out, id, 2, &tree);
    }
    for u in uses {
        let e = u.endpoints.as_ref().unwrap();
        let _ = write!(
            out,
            "        {} -> {} {}",
            ident(&e.source),
            ident(&e.target),
            q(&u.name)
        );
        if let Some(t) = attr(u, "technology") {
            let _ = write!(out, " {}", q(t));
        }
        out.push('\n');
    }
    if !deploy.is_empty() {
        out.push_str("        live = deploymentEnvironment \"Live\" {\n");
        for id in deploy {
            el(&mut out, id, 3, &tree);
        }
        out.push_str("        }\n");
    }
    out.push_str("    }\n}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{package, t};
    use motif_meta::Registry;
    use motif_model::Command;
    use std::sync::Arc;

    #[test]
    fn prints_a_structurizr_workspace() {
        let mut r = Registry::new();
        r.register(package()).unwrap();
        let mut m = Model::new(Arc::new(r));
        let a = Actor::person("t");
        let mut web = Concept::element(t("Container"), "Web app").with_id("web");
        web.attributes
            .insert("technology".into(), Value::String("React".into()));
        let items = vec![
            Concept::element(t("Person"), "Customer").with_id("customer"),
            Concept::element(t("SoftwareSystem"), "Claims").with_id("claims"),
            web,
            Concept::element(t("DeploymentNode"), "AWS").with_id("aws"),
            Concept::relationship(t("Contains"), "claims".into(), "web".into()),
            Concept::relationship(t("Uses"), "customer".into(), "web".into()),
            Concept::relationship(t("Deploys"), "aws".into(), "web".into()),
        ];
        m.apply(
            &a,
            items
                .into_iter()
                .map(|c| Command::Create(Box::new(c)))
                .collect(),
        )
        .unwrap();
        let s = to_dsl(&m, &a);
        assert!(s.contains("claims = softwareSystem \"Claims\" {"), "{s}");
        assert!(
            s.contains("web = container \"Web app\" \"\" \"React\""),
            "{s}"
        );
        assert!(s.contains("customer -> web \"\""), "{s}");
        assert!(s.contains("containerInstance web"), "{s}");
    }
}
