//! Read a Structurizr DSL workspace into a typed C4 model.
//!
//! Covers the model block: people, software systems, containers and
//! components (with their kinds from tags), groups, relationships (explicit,
//! implicit `-> x` inside an element, and `this`), deployment environments,
//! deployment and infrastructure nodes, and container and software system
//! instances. Views, styles, themes and `!` directives are skipped: Motif's
//! C4 views fill themselves from the model. Anything else is reported, not
//! guessed, because every element must be typed.

use crate::{t, PREFIX};
use motif_meta::{Registry, Value};
use motif_model::{security::Actor, Command, Concept, Model, ModelError, ObjectId};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum DslError {
    #[error("line {line}: {msg}")]
    Syntax { line: usize, msg: String },
    #[error(transparent)]
    Model(#[from] ModelError),
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Word(String),
    Str(String),
    Open,
    Close,
    Arrow,
    Eq,
}

fn tokenise(src: &str) -> Result<Vec<(usize, Vec<Tok>)>, DslError> {
    let mut lines = vec![];
    let mut in_comment = false;
    for (n, raw) in src.lines().enumerate() {
        let line = n + 1;
        let mut toks = vec![];
        let mut chars = raw.chars().peekable();
        while let Some(c) = chars.next() {
            if in_comment {
                if c == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    in_comment = false;
                }
                continue;
            }
            match c {
                c if c.is_whitespace() => {}
                '/' if chars.peek() == Some(&'/') => break,
                '/' if chars.peek() == Some(&'*') => {
                    chars.next();
                    in_comment = true;
                }
                '#' if toks.is_empty() => break,
                '{' => toks.push(Tok::Open),
                '}' => toks.push(Tok::Close),
                '=' => toks.push(Tok::Eq),
                '-' if chars.peek() == Some(&'>') => {
                    chars.next();
                    toks.push(Tok::Arrow);
                }
                '"' => {
                    let mut s = String::new();
                    let mut closed = false;
                    while let Some(c) = chars.next() {
                        match c {
                            '\\' => {
                                if let Some(n) = chars.next() {
                                    s.push(n);
                                }
                            }
                            '"' => {
                                closed = true;
                                break;
                            }
                            c => s.push(c),
                        }
                    }
                    if !closed {
                        return Err(DslError::Syntax {
                            line,
                            msg: "unclosed string".into(),
                        });
                    }
                    toks.push(Tok::Str(s));
                }
                c => {
                    let mut w = String::from(c);
                    while let Some(&n) = chars.peek() {
                        if n.is_whitespace() || matches!(n, '{' | '}' | '"' | '=') {
                            break;
                        }
                        if n == '-' {
                            let mut look = chars.clone();
                            look.next();
                            if look.peek() == Some(&'>') {
                                break;
                            }
                        }
                        w.push(n);
                        chars.next();
                    }
                    toks.push(Tok::Word(w));
                }
            }
        }
        if !toks.is_empty() {
            lines.push((line, toks));
        }
    }
    Ok(lines)
}

/// What the import kept and what it skipped.
#[derive(Debug, Default)]
pub struct Imported {
    pub model: Option<Model>,
    pub name: String,
    pub elements: usize,
    pub relationships: usize,
    /// Lines that hold something C4 has no type for, with the reason.
    pub skipped: Vec<(usize, String)>,
}

struct Reader {
    lines: Vec<(usize, Vec<Tok>)>,
    pos: usize,
    concepts: Vec<Concept>,
    /// DSL identifier to object id.
    ids: HashMap<String, ObjectId>,
    /// Relationships waiting for both ends: (line, source ident, target ident, desc, tech).
    rels: Vec<(usize, String, String, String, Option<String>)>,
    /// (line, node, instance ident, of ident)
    instances: Vec<(usize, ObjectId, ObjectId, String)>,
    skipped: Vec<(usize, String)>,
    counter: usize,
    /// A group defined inside a system or container: group to that element.
    group_in: HashMap<ObjectId, ObjectId>,
}

fn strs(toks: &[Tok]) -> Vec<String> {
    toks.iter()
        .filter_map(|t| match t {
            Tok::Str(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

impl Reader {
    fn fresh(&mut self, hint: &str) -> ObjectId {
        self.counter += 1;
        ObjectId(format!("{hint}{}", self.counter))
    }

    /// Skip a `{ ... }` block whose opening brace ends the current line.
    fn skip_block(&mut self) {
        let mut depth = 1;
        while depth > 0 && self.pos < self.lines.len() {
            for t in &self.lines[self.pos].1 {
                match t {
                    Tok::Open => depth += 1,
                    Tok::Close => depth -= 1,
                    _ => {}
                }
            }
            self.pos += 1;
        }
    }

    fn add(&mut self, ty: &str, ident: Option<&str>, args: &[String]) -> ObjectId {
        let id = match ident {
            Some(i) => ObjectId(i.to_string()),
            None => self.fresh(&ty.to_lowercase()),
        };
        let mut c =
            Concept::element(t(ty), args.first().cloned().unwrap_or_default()).with_id(id.clone());
        if let Some(d) = args.get(1).filter(|d| !d.is_empty()) {
            c.documentation = d.clone();
        }
        if let Some(tech) = args.get(2).filter(|d| !d.is_empty()) {
            c.attributes
                .insert("technology".into(), Value::String(tech.clone()));
        }
        if let Some(i) = ident {
            self.ids.insert(i.to_string(), id.clone());
        }
        self.concepts.push(c);
        id
    }

    fn concept(&mut self, id: &ObjectId) -> &mut Concept {
        self.concepts.iter_mut().find(|c| &c.id == id).unwrap()
    }

    fn link(&mut self, ty: &str, from: &ObjectId, to: &ObjectId) {
        let r = Concept::relationship(t(ty), from.clone(), to.clone());
        let r = r.with_id(self.fresh("r"));
        self.concepts.push(r);
    }

    /// Apply `tags` to an element: container kinds and External.
    fn tags(&mut self, id: &ObjectId, tags: &str) {
        for tag in tags.split(',').map(str::trim) {
            let kind = match tag {
                "Database" | "Data Store" | "DataStore" => Some("DataStore"),
                "Queue" | "Message Queue" | "Topic" => Some("MessageQueue"),
                "Web Browser" | "WebBrowser" | "Browser" => Some("WebApplication"),
                _ => None,
            };
            let c = self.concept(id);
            if let Some(k) = kind {
                if c.ty == t("Container") {
                    c.ty = t(k);
                }
            } else if tag.eq_ignore_ascii_case("External")
                && matches!(c.ty.local_name(), "Person" | "SoftwareSystem")
            {
                c.attributes.insert("external".into(), Value::Boolean(true));
            }
        }
    }

    /// Read statements until the closing brace of the current block.
    /// `owner` is the element whose body this is.
    fn block(&mut self, owner: Option<&ObjectId>) -> Result<(), DslError> {
        while self.pos < self.lines.len() {
            let (line, toks) = self.lines[self.pos].clone();
            self.pos += 1;
            if toks == [Tok::Close] {
                return Ok(());
            }
            let opens = toks.last() == Some(&Tok::Open);
            let body = if opens {
                &toks[..toks.len() - 1]
            } else {
                &toks[..]
            };
            // `ident = keyword ...` or `keyword ...`
            let (ident, rest) = match body {
                [Tok::Word(i), Tok::Eq, rest @ ..] => (Some(i.as_str()), rest),
                _ => (None, body),
            };
            // Relationships: `a -> b ...`, `-> b ...`, `this -> b ...`.
            let arrow = rest.iter().position(|t| *t == Tok::Arrow);
            if let Some(ai) = arrow {
                let src = match &rest[..ai] {
                    [] => owner.map(|o| o.0.clone()),
                    [Tok::Word(w)] if w == "this" => owner.map(|o| o.0.clone()),
                    [Tok::Word(w)] => Some(w.clone()),
                    _ => None,
                };
                let dst = match rest.get(ai + 1) {
                    Some(Tok::Word(w)) => Some(w.clone()),
                    _ => None,
                };
                let args = strs(&rest[ai + 1..]);
                match (src, dst) {
                    (Some(s), Some(d)) => self.rels.push((
                        line,
                        s,
                        d,
                        args.first().cloned().unwrap_or_default(),
                        args.get(1).cloned(),
                    )),
                    _ => self
                        .skipped
                        .push((line, "a relationship with no source".into())),
                }
                if opens {
                    self.skip_block();
                }
                continue;
            }
            let Some(Tok::Word(kw)) = rest.first() else {
                if opens {
                    self.skip_block();
                }
                continue;
            };
            let args = strs(&rest[1..]);
            let kw = kw.clone();
            let ty = match kw.as_str() {
                "person" => Some("Person"),
                "softwareSystem" | "softwaresystem" => Some("SoftwareSystem"),
                "container" => Some("Container"),
                "component" => Some("Component"),
                "group" => Some("Group"),
                "deploymentEnvironment" | "deploymentenvironment" => Some("DeploymentEnvironment"),
                "deploymentNode" | "deploymentnode" => Some("DeploymentNode"),
                "infrastructureNode" | "infrastructurenode" => Some("InfrastructureNode"),
                _ => None,
            };
            if let Some(ty) = ty {
                let id = self.add(ty, ident, &args);
                if ty == "DeploymentNode" {
                    let n = rest[1..].iter().find_map(|t| match t {
                        Tok::Word(w) => w.parse::<i64>().ok(),
                        Tok::Str(s) => s.parse::<i64>().ok().filter(|_| args.len() > 3),
                        _ => None,
                    });
                    if let Some(n) = n {
                        self.concept(&id)
                            .attributes
                            .insert("instances".into(), Value::Integer(n));
                    }
                }
                if let Some(o) = owner {
                    let o = o.clone();
                    let owner_ty = self.concept(&o).ty.local_name().to_string();
                    if ty == "Group" && owner_ty != "Group" {
                        self.group_in.insert(id.clone(), o.clone());
                    } else if ty == "Group" {
                        if let Some(outer) = self.group_owner(&o) {
                            self.group_in.insert(id.clone(), outer);
                        }
                    }
                    let rel = if matches!(ty, "Group") {
                        None
                    } else if self.concept(&o).ty.local_name() == "Group"
                        || self.concept(&o).ty.local_name() == "DeploymentEnvironment"
                    {
                        Some("Groups")
                    } else {
                        Some("Contains")
                    };
                    if let Some(rel) = rel {
                        self.link(rel, &o, &id);
                    }
                    // A group inside a system still nests its members in the system.
                    if self.concept(&o).ty.local_name() == "Group" {
                        if let Some(outer) = self.group_owner(&o) {
                            if ty != "Group" {
                                self.link("Contains", &outer, &id);
                            }
                        }
                    }
                }
                if opens {
                    self.block(Some(&id))?;
                }
                continue;
            }
            match kw.as_str() {
                "tags" | "tag" => {
                    if let Some(o) = owner {
                        let o = o.clone();
                        for s in args {
                            self.tags(&o, &s);
                        }
                    }
                }
                "description" => {
                    if let (Some(o), Some(d)) = (owner, args.first()) {
                        let o = o.clone();
                        self.concept(&o).documentation = d.clone();
                    }
                }
                "technology" => {
                    if let (Some(o), Some(d)) = (owner, args.first()) {
                        let o = o.clone();
                        self.concept(&o)
                            .attributes
                            .insert("technology".into(), Value::String(d.clone()));
                    }
                }
                "instances" => {
                    if let (Some(o), Some(Tok::Word(n))) = (owner, rest.get(1)) {
                        if let Ok(n) = n.parse::<i64>() {
                            let o = o.clone();
                            self.concept(&o)
                                .attributes
                                .insert("instances".into(), Value::Integer(n));
                        }
                    }
                }
                "containerInstance"
                | "softwareSystemInstance"
                | "containerinstance"
                | "softwaresysteminstance" => {
                    let of = match rest.get(1) {
                        Some(Tok::Word(w)) => w.clone(),
                        _ => {
                            self.skipped
                                .push((line, format!("{kw} without an element")));
                            continue;
                        }
                    };
                    let ty = if kw.to_lowercase().starts_with("container") {
                        "ContainerInstance"
                    } else {
                        "SoftwareSystemInstance"
                    };
                    let id = self.add(ty, ident, &[]);
                    if let Some(o) = owner {
                        self.instances.push((line, o.clone(), id.clone(), of));
                    }
                    if opens {
                        self.block(Some(&id))?;
                    }
                }
                "properties" | "perspectives" | "url" | "healthCheck" => {
                    if opens {
                        self.skip_block();
                    }
                }
                "model" | "enterprise" => {
                    if opens {
                        self.block(owner)?;
                    }
                }
                "views" | "configuration" | "styles" | "themes" | "branding" | "terminology"
                | "documentation" | "decisions" => {
                    if opens {
                        self.skip_block();
                    }
                }
                w if w.starts_with('!') => {
                    if opens {
                        self.skip_block();
                    }
                }
                other => {
                    self.skipped
                        .push((line, format!("`{other}` has no C4 type in Motif")));
                    if opens {
                        self.skip_block();
                    }
                }
            }
        }
        Ok(())
    }

    /// The system or container a group sits in, if any.
    fn group_owner(&self, group: &ObjectId) -> Option<ObjectId> {
        self.group_in.get(group).cloned()
    }
}

/// Read a Structurizr DSL workspace into a new C4 model. `registry` must
/// hold the C4 package.
pub fn from_dsl(src: &str, registry: Arc<Registry>, actor: &Actor) -> Result<Imported, DslError> {
    let lines = tokenise(src)?;
    let mut r = Reader {
        lines,
        pos: 0,
        concepts: vec![],
        ids: HashMap::new(),
        rels: vec![],
        instances: vec![],
        skipped: vec![],
        counter: 0,
        group_in: HashMap::new(),
    };
    let mut name = String::new();
    // workspace [name] [description] {
    while r.pos < r.lines.len() {
        let (_, toks) = r.lines[r.pos].clone();
        r.pos += 1;
        if let Some(Tok::Word(w)) = toks.first() {
            if w == "workspace" {
                name = strs(&toks).first().cloned().unwrap_or_default();
                if toks.last() == Some(&Tok::Open) {
                    r.block(None)?;
                }
                break;
            }
        }
    }
    for (line, node, inst, of) in std::mem::take(&mut r.instances) {
        match r.ids.get(&of).cloned() {
            Some(of_id) => {
                r.link("InstanceOf", &inst, &of_id);
                r.link("Deploys", &node, &inst);
            }
            None => r
                .skipped
                .push((line, format!("instance of unknown element `{of}`"))),
        }
    }
    for (line, s, d, desc, tech) in std::mem::take(&mut r.rels) {
        let (Some(s), Some(d)) = (r.ids.get(&s).cloned(), r.ids.get(&d).cloned()) else {
            r.skipped.push((
                line,
                format!("relationship `{s} -> {d}` names an unknown element"),
            ));
            continue;
        };
        let mut c = Concept::relationship(t("Uses"), s, d).with_id(r.fresh("r"));
        c.name = desc;
        if let Some(tech) = tech.filter(|t| !t.is_empty()) {
            c.attributes
                .insert("technology".into(), Value::String(tech));
        }
        r.concepts.push(c);
    }
    let elements = r.concepts.iter().filter(|c| c.endpoints.is_none()).count();
    let relationships = r.concepts.len() - elements;
    let mut model = Model::new(registry);
    // Elements first, then relationships, so every end exists.
    let (els, rels): (Vec<Concept>, Vec<Concept>) =
        r.concepts.into_iter().partition(|c| c.endpoints.is_none());
    model.apply(
        actor,
        els.into_iter()
            .chain(rels)
            .map(|c| Command::Create(Box::new(c)))
            .collect(),
    )?;
    debug_assert!(model.visible(actor).all(|c| c.ty.package() == PREFIX));
    Ok(Imported {
        model: Some(model),
        name,
        elements,
        relationships,
        skipped: r.skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{package, to_dsl};

    const BIG_BANK: &str = r#"
workspace "Big Bank" "An example" {
    !identifiers flat
    model {
        customer = person "Personal Banking Customer" "A customer of the bank." {
            tags "External"
        }
        group "Big Bank plc" {
            internet = softwareSystem "Internet Banking System" "Lets customers view accounts." {
                web = container "Web Application" "Delivers the SPA." "Java and Spring MVC"
                spa = container "Single-Page Application" "Banking in the browser." "JavaScript and Angular" {
                    tags "Web Browser"
                }
                api = container "API Application" "JSON over HTTPS." "Java and Spring MVC" {
                    signin = component "Sign In Controller" "Signs users in." "Spring MVC Rest Controller"
                    security = component "Security Component" "Passwords." "Spring Bean"
                    signin -> security "Uses"
                }
                db = container "Database" "Stores users." "Oracle Database Schema" {
                    tags "Database"
                }
            }
            mainframe = softwareSystem "Mainframe Banking System" "Core banking." {
                tags "External"
            }
        }
        /* a comment
           over lines */
        customer -> spa "Views account balances" // trailing comment
        spa -> api "Makes API calls to" "JSON/HTTPS"
        api -> db "Reads from and writes to" "JDBC"
        api -> mainframe "Uses" "XML/HTTPS"
        live = deploymentEnvironment "Live" {
            dc = deploymentNode "Big Bank plc" "" "Big Bank plc data center" {
                apiNode = deploymentNode "bigbank-api***" "" "Ubuntu 16.04 LTS" 8 {
                    deploymentNode "Apache Tomcat" "" "Apache Tomcat 8.x" {
                        containerInstance api
                    }
                }
                lb = infrastructureNode "Load Balancer" "" "F5"
            }
        }
        element "Custom thing"
    }
    views {
        systemContext internet {
            include *
            autolayout lr
        }
    }
}
"#;

    #[test]
    fn reads_the_big_bank_example() {
        let mut reg = Registry::new();
        reg.register(package()).unwrap();
        let a = Actor::person("t");
        let imp = from_dsl(BIG_BANK, Arc::new(reg), &a).unwrap();
        let m = imp.model.unwrap();
        assert_eq!(imp.name, "Big Bank");
        let ty = |id: &str| m.get(&a, &id.into()).unwrap().ty.local_name().to_string();
        assert_eq!(ty("customer"), "Person");
        assert_eq!(ty("spa"), "WebApplication");
        assert_eq!(ty("db"), "DataStore");
        assert_eq!(ty("signin"), "Component");
        assert_eq!(
            m.get(&a, &"mainframe".into())
                .unwrap()
                .attributes
                .get("external"),
            Some(&Value::Boolean(true))
        );
        assert_eq!(
            m.get(&a, &"apiNode".into())
                .unwrap()
                .attributes
                .get("instances"),
            Some(&Value::Integer(8))
        );
        let rels = |ty: &str| m.visible(&a).filter(|c| c.ty.local_name() == ty).count();
        assert_eq!(rels("Uses"), 5);
        assert_eq!(rels("InstanceOf"), 1);
        assert_eq!(rels("Deploys"), 1);
        assert!(rels("Groups") >= 3, "group members and the environment");
        assert_eq!(imp.skipped.len(), 1, "{:?}", imp.skipped);
        assert!(imp.skipped[0].1.contains("element"));
        // And out again.
        let out = to_dsl(&m, &a);
        assert!(
            out.contains("spa = container \"Single-Page Application\""),
            "{out}"
        );
        assert!(out.contains("tags \"Web Browser\""), "{out}");
        assert!(out.contains("containerInstance api"), "{out}");
    }

    #[test]
    fn round_trips_through_the_dsl() {
        let mut reg = Registry::new();
        reg.register(package()).unwrap();
        let reg = Arc::new(reg);
        let a = Actor::person("t");
        let m1 = from_dsl(BIG_BANK, reg.clone(), &a).unwrap().model.unwrap();
        let text = to_dsl(&m1, &a);
        let m2 = from_dsl(&text, reg, &a).unwrap().model.unwrap();
        let count = |m: &Model, ty: &str| m.visible(&a).filter(|c| c.ty.local_name() == ty).count();
        for ty in [
            "Person",
            "SoftwareSystem",
            "Container",
            "WebApplication",
            "DataStore",
            "Component",
            "DeploymentNode",
            "InfrastructureNode",
            "ContainerInstance",
            "Group",
            "Uses",
            "Contains",
            "Deploys",
        ] {
            assert_eq!(count(&m1, ty), count(&m2, ty), "{ty}\n{text}");
        }
    }
}
