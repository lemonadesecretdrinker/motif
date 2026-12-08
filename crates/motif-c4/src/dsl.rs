//! Print a C4 model as a Structurizr DSL workspace, with the six C4 views.

use crate::{keyword, tag, viewpoints, PREFIX};
use motif_meta::Value;
use motif_model::{fill::fill, security::Actor, Concept, Model, ObjectId};
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;

pub(crate) fn ident(id: &ObjectId) -> String {
    let s: String =
        id.0.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
    if s.chars().next().is_none_or(|c| c.is_ascii_digit()) {
        format!("e{s}")
    } else {
        s
    }
}

fn q(s: &str) -> String {
    format!(
        "\"{}\"",
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', " ")
    )
}

fn attr<'a>(c: &'a Concept, k: &str) -> Option<&'a str> {
    match c.attributes.get(k) {
        Some(Value::String(s)) => Some(s.as_str()),
        _ => None,
    }
}

struct Tree<'a> {
    elements: BTreeMap<&'a ObjectId, &'a Concept>,
    /// Contains and Groups, parent to children, in model order.
    children: BTreeMap<&'a ObjectId, Vec<&'a ObjectId>>,
    /// Deploys: node to what it hosts.
    hosts: BTreeMap<&'a ObjectId, Vec<&'a ObjectId>>,
    /// InstanceOf: instance to its type.
    instance_of: BTreeMap<&'a ObjectId, &'a ObjectId>,
    placed: HashSet<&'a ObjectId>,
}

impl<'a> Tree<'a> {
    fn new(all: &[&'a Concept]) -> Self {
        let elements: BTreeMap<&ObjectId, &Concept> = all
            .iter()
            .filter(|c| c.endpoints.is_none())
            .map(|c| (&c.id, *c))
            .collect();
        let mut t = Tree {
            elements,
            children: BTreeMap::new(),
            hosts: BTreeMap::new(),
            instance_of: BTreeMap::new(),
            placed: HashSet::new(),
        };
        let mut groups = vec![];
        for c in all {
            let Some(e) = &c.endpoints else { continue };
            if !t.elements.contains_key(&e.source) || !t.elements.contains_key(&e.target) {
                continue;
            }
            match c.ty.local_name() {
                "Groups" if t.elements[&e.source].ty.local_name() == "Group" => {
                    groups.push((&e.source, &e.target));
                }
                "Contains" | "Groups" if !t.placed.contains(&e.target) => {
                    t.children.entry(&e.source).or_default().push(&e.target);
                    t.placed.insert(&e.target);
                }
                "Deploys" => {
                    t.hosts.entry(&e.source).or_default().push(&e.target);
                    if t.elements[&e.target].ty.local_name().ends_with("Instance") {
                        t.placed.insert(&e.target);
                    }
                }
                "InstanceOf" => {
                    t.instance_of.insert(&e.source, &e.target);
                }
                _ => {}
            }
        }
        // A group goes where its members are: inside their common parent,
        // or at the top. Its members move from the parent into the group.
        for (g, m) in groups {
            if t.placed.contains(m) {
                let parent = t
                    .children
                    .iter()
                    .find(|(_, kids)| kids.contains(&m))
                    .map(|(p, _)| *p);
                let Some(p) = parent else { continue };
                if p == g {
                    continue;
                }
                t.children.get_mut(p).unwrap().retain(|k| *k != m);
                if !t.placed.contains(g) {
                    t.children.get_mut(p).unwrap().push(g);
                    t.placed.insert(g);
                }
            } else {
                t.placed.insert(m);
            }
            t.children.entry(g).or_default().push(m);
        }
        t
    }

    fn el(&self, out: &mut String, id: &ObjectId, depth: usize) {
        let c = self.elements[id];
        let pad = "    ".repeat(depth);
        let local = c.ty.local_name();
        let kw = keyword(&c.ty).unwrap_or("element");
        match local {
            "SoftwareSystemInstance" | "ContainerInstance" => {
                // Written where its node hosts it.
                return;
            }
            "Group" | "DeploymentEnvironment" => {
                let _ = write!(out, "{pad}{} = {kw} {}", ident(id), q(&c.name));
            }
            _ => {
                let _ = write!(out, "{pad}{} = {kw} {}", ident(id), q(&c.name));
                let tech = attr(c, "technology");
                if !c.documentation.is_empty() || tech.is_some() {
                    let _ = write!(out, " {}", q(&c.documentation));
                }
                if let Some(t) = tech {
                    let _ = write!(out, " {}", q(t));
                }
                if let Some(Value::Integer(n)) = c.attributes.get("instances") {
                    let _ = write!(out, " {n}");
                }
            }
        }
        let kids = self.children.get(id).cloned().unwrap_or_default();
        let hosted = self.hosts.get(id).cloned().unwrap_or_default();
        let mut tags = vec![];
        if let Some(t) = tag(&c.ty) {
            tags.push(t);
        }
        if matches!(c.attributes.get("external"), Some(Value::Boolean(true))) {
            tags.push("External");
        }
        if kids.is_empty() && hosted.is_empty() && tags.is_empty() {
            out.push('\n');
            return;
        }
        out.push_str(" {\n");
        if !tags.is_empty() {
            let _ = writeln!(out, "{pad}    tags {}", q(&tags.join(",")));
        }
        for k in kids {
            self.el(out, k, depth + 1);
        }
        for h in hosted {
            let hc = self.elements[h];
            let (kw, of) = match hc.ty.local_name() {
                "SoftwareSystemInstance" => {
                    ("softwareSystemInstance", self.instance_of.get(h).copied())
                }
                "ContainerInstance" => ("containerInstance", self.instance_of.get(h).copied()),
                "SoftwareSystem" => ("softwareSystemInstance", Some(h)),
                _ => ("containerInstance", Some(h)),
            };
            if let Some(of) = of {
                if hc.ty.local_name().ends_with("Instance") {
                    let _ = writeln!(out, "{pad}    {} = {kw} {}", ident(h), ident(of));
                } else {
                    let _ = writeln!(out, "{pad}    {kw} {}", ident(of));
                }
            }
        }
        let _ = writeln!(out, "{pad}}}");
    }
}

/// The C4 part of `model` as a Structurizr DSL workspace named `name`, with
/// a landscape view, a context and container view per software system, a
/// component view per container that has components, and a deployment view
/// per environment.
pub fn to_dsl(model: &Model, actor: &Actor) -> String {
    to_dsl_named(model, actor, "")
}

pub fn to_dsl_named(model: &Model, actor: &Actor, name: &str) -> String {
    let all: Vec<&Concept> = model
        .visible(actor)
        .filter(|c| c.ty.package() == PREFIX)
        .collect();
    let tree = Tree::new(&all);
    let mut out = if name.is_empty() {
        String::from("workspace {\n")
    } else {
        format!("workspace {} {{\n", q(name))
    };
    out.push_str("    model {\n");
    let roots: Vec<&ObjectId> = tree
        .elements
        .keys()
        .copied()
        .filter(|id| !tree.placed.contains(id))
        .collect();
    let in_deployment = |c: &Concept| {
        matches!(
            c.ty.local_name(),
            "DeploymentEnvironment" | "DeploymentNode" | "InfrastructureNode"
        )
    };
    let (deploy, model_roots): (Vec<_>, Vec<_>) = roots
        .into_iter()
        .partition(|id| in_deployment(tree.elements[id]));
    for id in &model_roots {
        tree.el(&mut out, id, 2);
    }
    for u in all.iter().filter(|c| c.ty.local_name() == "Uses") {
        let e = u.endpoints.as_ref().unwrap();
        if !tree.elements.contains_key(&e.source) || !tree.elements.contains_key(&e.target) {
            continue;
        }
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
    // Nodes outside any environment go in a "Live" one.
    let (envs, loose): (Vec<_>, Vec<_>) = deploy
        .into_iter()
        .partition(|id| tree.elements[id].ty.local_name() == "DeploymentEnvironment");
    for id in &envs {
        tree.el(&mut out, id, 2);
    }
    if !loose.is_empty() {
        out.push_str("        live = deploymentEnvironment \"Live\" {\n");
        for id in &loose {
            tree.el(&mut out, id, 3);
        }
        out.push_str("        }\n");
    }
    out.push_str("    }\n\n    views {\n");
    let vps = viewpoints();
    let vp = |id: &str| vps.iter().find(|v| v.id == id).unwrap();
    let of_type = |n: &str| -> Vec<&Concept> {
        let want = crate::t(n);
        all.iter()
            .filter(|c| c.endpoints.is_none() && model.registry().is_a(&c.ty, &want))
            .copied()
            .collect()
    };
    if !model_roots.is_empty() {
        out.push_str("        systemLandscape \"landscape\" {\n            include *\n            autolayout lr\n        }\n");
    }
    for s in of_type("SoftwareSystem") {
        let key = ident(&s.id);
        let _ = writeln!(
            out,
            "        systemContext {key} \"context-{key}\" {{\n            include *\n            autolayout lr\n        }}"
        );
        let has_kids = fill(model, actor, vp("container"), Some(&s.id))
            .map(|f| !f.inside.is_empty())
            .unwrap_or(false);
        if has_kids {
            let _ = writeln!(
                out,
                "        container {key} \"containers-{key}\" {{\n            include *\n            autolayout lr\n        }}"
            );
        }
    }
    for c in of_type("Container") {
        let has_kids = fill(model, actor, vp("component"), Some(&c.id))
            .map(|f| !f.inside.is_empty())
            .unwrap_or(false);
        if has_kids {
            let key = ident(&c.id);
            let _ = writeln!(
                out,
                "        component {key} \"components-{key}\" {{\n            include *\n            autolayout lr\n        }}"
            );
        }
    }
    let env_names: Vec<String> = envs
        .iter()
        .map(|id| tree.elements[id].name.clone())
        .chain((!loose.is_empty()).then(|| "Live".to_string()))
        .collect();
    for (i, env) in env_names.iter().enumerate() {
        let _ = writeln!(
            out,
            "        deployment * {} \"deployment-{}\" {{\n            include *\n            autolayout lr\n        }}",
            q(env),
            i + 1
        );
    }
    out.push_str(
        "        styles {\n            element \"Person\" {\n                shape Person\n            }\n            element \"Database\" {\n                shape Cylinder\n            }\n            element \"Queue\" {\n                shape Pipe\n            }\n            element \"Web Browser\" {\n                shape WebBrowser\n            }\n            element \"External\" {\n                background #999999\n            }\n        }\n",
    );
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
            Concept::element(t("DataStore"), "Claims DB").with_id("db"),
            Concept::element(t("DeploymentEnvironment"), "Production").with_id("prod"),
            Concept::element(t("DeploymentNode"), "AWS").with_id("aws"),
            Concept::element(t("ContainerInstance"), "Web app").with_id("web1"),
            Concept::relationship(t("Contains"), "claims".into(), "web".into()),
            Concept::relationship(t("Contains"), "claims".into(), "db".into()),
            Concept::relationship(t("Uses"), "customer".into(), "web".into()),
            Concept::relationship(t("Groups"), "prod".into(), "aws".into()),
            Concept::relationship(t("InstanceOf"), "web1".into(), "web".into()),
            Concept::relationship(t("Deploys"), "aws".into(), "web1".into()),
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
        assert!(s.contains("tags \"Database\""), "{s}");
        assert!(s.contains("customer -> web \"\""), "{s}");
        assert!(
            s.contains("prod = deploymentEnvironment \"Production\" {"),
            "{s}"
        );
        assert!(s.contains("web1 = containerInstance web"), "{s}");
        assert!(s.contains("container claims \"containers-claims\""), "{s}");
        assert!(s.contains("deployment * \"Production\""), "{s}");
    }
}
