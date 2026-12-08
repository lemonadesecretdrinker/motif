//! Translate a model from one modelling language to another through the Motif
//! core, and say what happened to every element and relationship.
//!
//! Each element goes source type → core concept (with level and mode) →
//! target type. Nothing is thrown away silently:
//!
//! - when the target can only hold a close or broader type, the element is a
//!   *stand-in* and the core concept, level and mode are written as
//!   `motif:core`, `motif:level` and `motif:mode` properties so the way back
//!   restores the original;
//! - attributes the target type does not have are kept as properties under
//!   the source prefix (`archimate:accessType`), and restored on the way back;
//! - a source element whose meaning depends on a hint it lacks (a SysML part
//!   with no `sysml:layer`) is translated with the default, and reported as
//!   needing a hint, with the options.
//!
//! Translation never touches the source model. It returns the new concepts
//! and a [`Report`]; the caller shows the report, then applies the concepts.

use motif_core::{CORE_KEY, GRAIN_KEY, LEVEL_KEY, MODE_KEY};
use motif_meta::mapping::{Condition, Grade, Grain, Level, MappingTable, Mode, TypeMapping};
use motif_meta::{ConceptKind, Registry, TypeRef, Value};
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model, ModelError, ObjectId, Property};
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;

/// What happened to one element or relationship.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// The meaning carried over exactly.
    Exact,
    /// A hint (a property such as `sysml:layer`, or a saved `motif:core`)
    /// decided the meaning.
    HintUsed { key: String, value: String },
    /// The source type is broader than any one target; the default was used.
    /// `options` lists the hints that would pin it down.
    NeedsHint {
        default: String,
        options: Vec<String>,
    },
    /// The target has no exact counterpart; a close one stands in, and the
    /// original meaning is saved in `motif:*` properties.
    StandIn { core: String, used: String },
    /// Attributes the target cannot hold, kept as prefixed properties.
    Residue { keys: Vec<String> },
    /// Not carried over, with the reason.
    NotShown { reason: String },
}

impl StepKind {
    pub fn label(&self) -> &'static str {
        match self {
            StepKind::Exact => "exact",
            StepKind::HintUsed { .. } => "hint used",
            StepKind::NeedsHint { .. } => "needs a hint",
            StepKind::StandIn { .. } => "stand-in",
            StepKind::Residue { .. } => "residue kept",
            StepKind::NotShown { .. } => "not shown",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub id: ObjectId,
    pub name: String,
    pub from: TypeRef,
    pub to: Option<TypeRef>,
    /// The core concept or relation family the step went through.
    pub core: Option<TypeRef>,
    pub kind: StepKind,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub source: Vec<String>,
    pub target: String,
    pub steps: Vec<Step>,
}

impl Report {
    /// How many steps of each kind, by label.
    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        let mut m = BTreeMap::new();
        for s in &self.steps {
            *m.entry(s.kind.label()).or_insert(0) += 1;
        }
        m
    }

    pub fn of_kind<'a>(&'a self, label: &'a str) -> impl Iterator<Item = &'a Step> + 'a {
        self.steps.iter().filter(move |s| s.kind.label() == label)
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{} → {}", self.source.join(", "), self.target)?;
        let counts: Vec<_> = self
            .counts()
            .into_iter()
            .map(|(k, v)| format!("{v} {k}"))
            .collect();
        writeln!(f, "{}", counts.join(", "))?;
        for s in &self.steps {
            let name = if s.name.is_empty() {
                s.id.0.as_str()
            } else {
                &s.name
            };
            let to =
                s.to.as_ref()
                    .map(|t| t.to_string())
                    .unwrap_or_else(|| "—".into());
            let core = s
                .core
                .as_ref()
                .map(|c| format!(" via {c}"))
                .unwrap_or_default();
            let detail = match &s.kind {
                StepKind::HintUsed { key, value } => format!(" ({key} = {value})"),
                StepKind::NeedsHint { default, options } => {
                    format!(" (took {default}; set one of: {})", options.join(", "))
                }
                StepKind::StandIn { core, used } => format!(" ({used} stands in for {core})"),
                StepKind::Residue { keys } => format!(" ({})", keys.join(", ")),
                StepKind::NotShown { reason } => format!(" ({reason})"),
                StepKind::Exact => String::new(),
            };
            writeln!(
                f,
                "  {:<12} {name}: {} → {to}{core}{detail}",
                s.kind.label(),
                s.from
            )?;
        }
        Ok(())
    }
}

/// The result of a translation: new concepts (same ids as the source) and
/// the report. Nothing is applied until [`Translation::into_model`] or
/// [`Translation::commands`] is used.
#[derive(Clone, Debug)]
pub struct Translation {
    pub concepts: Vec<Concept>,
    pub report: Report,
}

impl Translation {
    pub fn commands(&self) -> Vec<Command> {
        self.concepts
            .iter()
            .cloned()
            .map(|c| Command::Create(Box::new(c)))
            .collect()
    }

    /// A fresh model holding the translated concepts.
    pub fn into_model(&self, registry: Arc<Registry>, actor: &Actor) -> Result<Model, ModelError> {
        let mut m = Model::new(registry);
        m.apply(actor, self.commands())?;
        Ok(m)
    }
}

/// Where an element sits on the three axes.
#[derive(Clone, Debug, PartialEq)]
struct Placement {
    core: TypeRef,
    level: Option<Level>,
    mode: Option<Mode>,
    grain: Option<Grain>,
}

/// What the way back gives: core concept, level, mode and grain.
type Back = (TypeRef, Option<Level>, Option<Mode>, Option<Grain>);

/// A placement, how sure it is, and the hint keys it used up; or why not.
type Placed = Result<(Placement, Option<StepKind>, Vec<String>), String>;

pub struct Translator {
    registry: Arc<Registry>,
    tables: HashMap<String, MappingTable>,
}

fn prop<'a>(props: &'a [Property], key: &str) -> Option<&'a str> {
    props
        .iter()
        .find(|p| p.key == key)
        .map(|p| p.value.as_str())
}

fn matches(when: &Option<Condition>, props: &[Property]) -> bool {
    match when {
        None => true,
        Some(c) => prop(props, &c.key) == Some(c.value.as_str()),
    }
}

fn exactish(g: Grade) -> bool {
    matches!(g, Grade::Exact | Grade::Narrower)
}

fn value_text(v: &Value) -> String {
    match v {
        Value::Boolean(b) => b.to_string(),
        Value::Integer(i) => i.to_string(),
        Value::String(s) => s.clone(),
    }
}

fn parse_value(s: &str) -> Value {
    match s {
        "true" => Value::Boolean(true),
        "false" => Value::Boolean(false),
        _ => s
            .parse()
            .map(Value::Integer)
            .unwrap_or_else(|_| Value::String(s.into())),
    }
}

impl Translator {
    /// `registry` must hold the core and every language involved.
    pub fn new(registry: Arc<Registry>, tables: impl IntoIterator<Item = MappingTable>) -> Self {
        Translator {
            registry,
            tables: tables
                .into_iter()
                .map(|t| (t.language.clone(), t))
                .collect(),
        }
    }

    pub fn registry(&self) -> &Arc<Registry> {
        &self.registry
    }

    /// Source element → core placement, plus how sure we are.
    fn place(&self, c: &Concept) -> Placed {
        let lang = c.ty.package();
        // A saved placement from an earlier translation wins.
        let saved_core = prop(&c.properties, CORE_KEY).and_then(|s| TypeRef::parse(s).ok());
        let saved_level = prop(&c.properties, LEVEL_KEY).and_then(Level::parse);
        let saved_mode = prop(&c.properties, MODE_KEY).and_then(Mode::parse);
        let saved_grain = prop(&c.properties, GRAIN_KEY).and_then(Grain::parse);
        if lang == motif_core::PREFIX {
            let p = Placement {
                core: c.ty.clone(),
                level: saved_level,
                mode: saved_mode,
                grain: saved_grain,
            };
            return Ok((p, None, vec![]));
        }
        let table = self
            .tables
            .get(lang)
            .ok_or_else(|| format!("no mapping for {lang}"))?;
        if let Some(core) = saved_core {
            let p = Placement {
                core: core.clone(),
                level: saved_level,
                mode: saved_mode,
                grain: saved_grain,
            };
            let hint = StepKind::HintUsed {
                key: CORE_KEY.into(),
                value: core.to_string(),
            };
            return Ok((p, Some(hint), vec![]));
        }
        let out = table.outbound(&c.ty);
        let Some(m) = out.iter().find(|m| matches(&m.when, &c.properties)) else {
            let why = table
                .unmapped
                .iter()
                .find(|(t, _)| t == &c.ty)
                .map(|(_, r)| r.clone())
                .unwrap_or_else(|| format!("{} has no core concept", c.ty));
            return Err(why);
        };
        let p = Placement {
            core: m.core.clone(),
            level: saved_level.or(m.level),
            mode: saved_mode.or(m.mode),
            grain: saved_grain.or(m.grain),
        };
        let mut consumed = vec![];
        let note = if let Some(w) = &m.when {
            consumed.push(w.key.clone());
            Some(StepKind::HintUsed {
                key: w.key.clone(),
                value: w.value.clone(),
            })
        } else if m.grade == Grade::Broader {
            let options = out
                .iter()
                .filter_map(|o| {
                    o.when
                        .as_ref()
                        .map(|w| format!("{} = {} ({})", w.key, w.value, o.core.local_name()))
                })
                .collect();
            Some(StepKind::NeedsHint {
                default: m.core.local_name().into(),
                options,
            })
        } else if m.grade == Grade::Close {
            // The source type is only close to the core concept (a C4 person
            // is near enough a role).
            Some(StepKind::StandIn {
                core: m.core.local_name().into(),
                used: c.ty.local_name().into(),
            })
        } else {
            None
        };
        Ok((p, note, consumed))
    }

    /// Core placement → the best target mapping.
    fn choose<'t>(&self, table: &'t MappingTable, p: &Placement) -> Option<&'t TypeMapping> {
        self.choose_for(table, p, &[])
    }

    /// As [`Self::choose`], preferring a type whose implied values (a SysML
    /// fork node is an `and` junction) match the element's core values.
    fn choose_for<'t>(
        &self,
        table: &'t MappingTable,
        p: &Placement,
        values: &[(String, String)],
    ) -> Option<&'t TypeMapping> {
        let want_mode = p.mode.unwrap_or(Mode::Usage);
        let cands = table.inbound(&p.core);
        cands
            .into_iter()
            .enumerate()
            .min_by_key(|(i, m)| {
                let mode_miss = matches!(m.mode, Some(x) if x != want_mode) as u8;
                let level_miss = match (p.level, m.level) {
                    (Some(a), Some(b)) => a.distance(b),
                    (Some(_), None) | (None, Some(_)) => 1,
                    (None, None) => 0,
                };
                let grain_miss = match (p.grain, m.grain) {
                    (Some(a), Some(b)) => (a != b) as u8 * 2,
                    (Some(_), None) => 1,
                    _ => 0,
                };
                let implied_miss = table.implied(&m.language_type).any(|v| {
                    !values
                        .iter()
                        .any(|(a, b)| *a == v.core_attribute && *b == v.core_value)
                }) as u8;
                (mode_miss, grain_miss, implied_miss, level_miss, m.grade, *i)
            })
            .map(|(_, m)| m)
    }

    /// What the way back would give for a target element.
    fn reverse(&self, table: &MappingTable, ty: &TypeRef, props: &[Property]) -> Option<Back> {
        table
            .outbound(ty)
            .into_iter()
            .find(|m| matches(&m.when, props))
            .map(|m| (m.core.clone(), m.level, m.mode, m.grain))
    }

    /// Move attributes the target type lacks into prefixed properties, and
    /// bring back properties saved under the target's prefix.
    /// The core attribute values an element carries: mapped from its
    /// attributes, or implied by its type.
    fn core_values(&self, c: &Concept) -> Vec<(String, String)> {
        if c.ty.package() == motif_core::PREFIX {
            return c
                .attributes
                .iter()
                .map(|(k, v)| (k.clone(), value_text(v)))
                .collect();
        }
        let Some(t) = self.tables.get(c.ty.package()) else {
            return vec![];
        };
        let mut out: Vec<(String, String)> = c
            .attributes
            .iter()
            .filter_map(|(k, v)| t.value_outbound(&c.ty, k, &value_text(v)))
            .chain(t.implied(&c.ty))
            .map(|v| (v.core_attribute.clone(), v.core_value.clone()))
            .collect();
        out.dedup();
        out
    }

    /// Set a target attribute for each core value it can hold.
    fn values_into(&self, values: &[(String, String)], out: &mut Concept, target: &str) {
        for (ca, cv) in values {
            let (k, v) = if target == motif_core::PREFIX {
                (ca.clone(), cv.clone())
            } else if let Some(m) = self
                .tables
                .get(target)
                .and_then(|t| t.value_inbound(&out.ty, ca, cv))
            {
                (m.attribute.clone(), m.value.clone())
            } else {
                continue;
            };
            let v = Value::String(v);
            if self.registry.check_value(&out.ty, &k, &v).is_ok() {
                out.attributes.insert(k, v);
            }
        }
    }

    /// Would the way back give this attribute value again?
    fn value_survives(&self, src: &Concept, k: &str, v: &str, out: &Concept, target: &str) -> bool {
        let src_lang = src.ty.package();
        let to_src = |ca: &str, cv: &str| -> Option<String> {
            if src_lang == motif_core::PREFIX {
                return (ca == k).then(|| cv.to_string());
            }
            self.tables
                .get(src_lang)?
                .value_inbound(&src.ty, ca, cv)
                .map(|m| m.value.clone())
        };
        let core = if target == motif_core::PREFIX {
            out.attributes.iter().find_map(|(ca, cv)| {
                let cv = value_text(cv);
                (to_src(ca, &cv).as_deref() == Some(v)).then_some(())
            })
        } else {
            let Some(t) = self.tables.get(target) else {
                return false;
            };
            out.attributes.iter().find_map(|(ta, tv)| {
                let m = t.value_outbound(&out.ty, ta, &value_text(tv))?;
                (to_src(&m.core_attribute, &m.core_value).as_deref() == Some(v)).then_some(())
            })
        };
        core.is_some()
    }

    fn carry(&self, src: &Concept, out: &mut Concept, target: &str) -> Vec<String> {
        let values = self.core_values(src);
        self.values_into(&values, out, target);
        let value_mapped = |k: &str, v: &Value| {
            let vt = value_text(v);
            src.ty.package() == motif_core::PREFIX
                || self
                    .tables
                    .get(src.ty.package())
                    .and_then(|t| t.value_outbound(&src.ty, k, &vt))
                    .is_some()
        };
        let known: Vec<String> = self
            .registry
            .properties(&out.ty)
            .iter()
            .map(|p| p.name.clone())
            .collect();
        let mut residue = vec![];
        for (k, v) in &src.attributes {
            if value_mapped(k, v) && !out.attributes.contains_key(k) {
                // Carried by meaning; keep the original only if the way back
                // would not give it again.
                if !self.value_survives(src, k, &value_text(v), out, target) {
                    let key = format!("{}:{k}", src.ty.package());
                    out.properties.push(Property {
                        key: key.clone(),
                        value: value_text(v),
                    });
                    residue.push(key);
                }
            } else if known.contains(k) && self.registry.check_value(&out.ty, k, v).is_ok() {
                out.attributes.insert(k.clone(), v.clone());
            } else {
                let key = format!("{}:{k}", src.ty.package());
                out.properties.push(Property {
                    key: key.clone(),
                    value: value_text(v),
                });
                residue.push(key);
            }
        }
        let prefix = format!("{target}:");
        out.properties.retain(|p| {
            if let Some(name) = p.key.strip_prefix(&prefix) {
                let v = parse_value(&p.value);
                if known.iter().any(|k| k == name)
                    && self.registry.check_value(&out.ty, name, &v).is_ok()
                {
                    out.attributes.insert(name.into(), v);
                    return false;
                }
            }
            true
        });
        residue
    }

    fn base(src: &Concept, ty: TypeRef, drop: &[String]) -> Concept {
        let mut out = src.clone();
        out.ty = ty;
        out.attributes.clear();
        out.properties.retain(|p| {
            !drop.contains(&p.key)
                && p.key != CORE_KEY
                && p.key != LEVEL_KEY
                && p.key != MODE_KEY
                && p.key != GRAIN_KEY
        });
        out
    }

    /// The grain each software component would have from nesting alone.
    fn infer_grains(
        &self,
        all: &[&Concept],
        cores: &HashMap<ObjectId, TypeRef>,
    ) -> HashMap<ObjectId, Grain> {
        let component = motif_core::t("Component");
        let composition = motif_core::t("Composition");
        let is_comp = |id: &ObjectId| cores.get(id) == Some(&component);
        let nests: Vec<(&ObjectId, &ObjectId)> = all
            .iter()
            .filter(|r| self.relation_core(r).as_ref() == Some(&composition))
            .filter_map(|r| r.endpoints.as_ref().map(|e| (&e.source, &e.target)))
            .filter(|(s, t)| is_comp(s) && is_comp(t))
            .collect();
        let mut out: HashMap<ObjectId, Grain> = HashMap::new();
        let mut frontier: Vec<ObjectId> = all
            .iter()
            .filter(|c| c.endpoints.is_none() && is_comp(&c.id))
            .filter(|c| !nests.iter().any(|(_, t)| **t == c.id))
            .map(|c| c.id.clone())
            .collect();
        for id in &frontier {
            out.insert(id.clone(), Grain::System);
        }
        while !frontier.is_empty() {
            let mut next = vec![];
            for (s, t) in &nests {
                if frontier.contains(s) && !out.contains_key(*t) {
                    if let Some(f) = out[*s].finer() {
                        out.insert((*t).clone(), f);
                        next.push((*t).clone());
                    }
                }
            }
            frontier = next;
        }
        out
    }

    /// Translate every visible concept of `model` into the `target` language
    /// (a language prefix such as `sysml`, or `core`).
    pub fn translate(&self, model: &Model, actor: &Actor, target: &str) -> Translation {
        self.translate_into(model, actor, &[target])
    }

    /// Which of a stack of target languages an element goes to: the one an
    /// earlier trip saved its type for, else the first that has a type for
    /// it with the same grain and implied values, else the last.
    fn pick_target<'t>(&self, c: &Concept, p: &Placement, targets: &[&'t str]) -> &'t str {
        for t in targets {
            if prop(&c.properties, &format!("{t}:type")).is_some() {
                return t;
            }
        }
        let values = self.core_values(c);
        for t in targets {
            if *t == motif_core::PREFIX {
                return t;
            }
            let Some(table) = self.tables.get(*t) else {
                continue;
            };
            let Some(m) = self.choose_for(table, p, &values) else {
                continue;
            };
            let implied_ok = table.implied(&m.language_type).all(|v| {
                values
                    .iter()
                    .any(|(a, b)| *a == v.core_attribute && *b == v.core_value)
            });
            let grain_ok = m.grain.is_none() || p.grain.is_none() || m.grain == p.grain;
            if implied_ok && grain_ok {
                return t;
            }
        }
        targets.last().copied().unwrap_or(motif_core::PREFIX)
    }

    /// Translate into a stack of languages, such as a vendor pack, the
    /// language it extends and the core (`["vcf", "infra", "core"]`). Each
    /// element goes to the first language that fits it, and each
    /// relationship to the first whose rules allow it between its ends.
    pub fn translate_into(&self, model: &Model, actor: &Actor, targets: &[&str]) -> Translation {
        let mut report = Report {
            target: targets.join(" + "),
            ..Default::default()
        };
        let mut concepts: Vec<Concept> = vec![];
        let mut done: HashMap<ObjectId, TypeRef> = HashMap::new();
        // Model content only: views and their shapes are drawn again by
        // the target language's own viewpoints.
        let all: Vec<&Concept> = model
            .visible(actor)
            .filter(|c| {
                self.registry.concept(&c.ty).is_ok_and(|t| {
                    matches!(t.kind, ConceptKind::Element | ConceptKind::Relationship)
                })
            })
            .collect();
        for c in &all {
            let lang = c.ty.package().to_string();
            if !report.source.contains(&lang) {
                report.source.push(lang);
            }
        }

        let src_types: HashMap<ObjectId, TypeRef> =
            all.iter().map(|c| (c.id.clone(), c.ty.clone())).collect();
        let ttable = targets.iter().find_map(|t| self.tables.get(*t));
        // Place every element on the core first, so that an element with no
        // level of its own (a SysML action) can take one from what performs it.
        let mut placed: HashMap<&ObjectId, Placed> = all
            .iter()
            .filter(|c| c.endpoints.is_none() && !targets.contains(&c.ty.package()))
            .map(|c| (&c.id, self.place(c)))
            .collect();
        let assignment = motif_core::t("Assignment");
        for r in all.iter().filter(|c| c.endpoints.is_some()) {
            if self.relation_core(r).as_ref() != Some(&assignment) {
                continue;
            }
            let e = r.endpoints.as_ref().unwrap();
            // The performer's level, or the level its target type implies.
            let from = match placed.get(&e.source) {
                Some(Ok((p, ..))) => p
                    .level
                    .or_else(|| ttable.and_then(|t| self.choose(t, p)).and_then(|m| m.level)),
                _ => None,
            };
            if let (Some(l), Some(Ok((p, ..)))) = (from, placed.get_mut(&e.target)) {
                if p.level.is_none() {
                    p.level = Some(l);
                }
            }
        }

        // Grain from nesting: a software component in none is a system, and
        // one inside another is one grain finer (an application component
        // inside another is a C4 container). Used when the target tells
        // grains apart and the source does not say.
        let cores: HashMap<ObjectId, TypeRef> = placed
            .iter()
            .filter_map(|(id, p)| {
                p.as_ref()
                    .ok()
                    .map(|(p, ..)| ((*id).clone(), p.core.clone()))
            })
            .collect();
        let nested = self.infer_grains(&all, &cores);
        let component = motif_core::t("Component");
        let target_grains = targets.iter().filter_map(|t| self.tables.get(*t)).any(|t| {
            t.elements
                .iter()
                .any(|m| m.core == component && m.grain.is_some())
        });
        if target_grains {
            for (id, p) in placed.iter_mut() {
                if let (Ok((p, ..)), Some(g)) = (p, nested.get(*id)) {
                    if p.grain.is_none() {
                        p.grain = Some(*g);
                    }
                }
            }
        }

        for c in all.iter().filter(|c| c.endpoints.is_none()) {
            let step = |to: Option<TypeRef>, core: Option<TypeRef>, kind| Step {
                id: c.id.clone(),
                name: c.name.clone(),
                from: c.ty.clone(),
                to,
                core,
                kind,
            };
            if targets.contains(&c.ty.package()) {
                concepts.push((*c).clone());
                done.insert(c.id.clone(), c.ty.clone());
                report
                    .steps
                    .push(step(Some(c.ty.clone()), None, StepKind::Exact));
                continue;
            }
            let (p, note, consumed) = match placed.remove(&c.id).unwrap() {
                Ok(x) => x,
                Err(reason) => {
                    report
                        .steps
                        .push(step(None, None, StepKind::NotShown { reason }));
                    continue;
                }
            };
            // Keep the exact source type when the way back would pick a
            // different one for the same core concept (a Contract is also
            // business information; a C4 container is also a component).
            let target = self.pick_target(c, &p, targets);
            let to_core = target == motif_core::PREFIX;
            let ttable = self.tables.get(target);
            let src_table = self.tables.get(c.ty.package());
            let src_values = self.core_values(c);
            let keep_type = src_table.is_some_and(|t| {
                self.choose_for(t, &p, &src_values)
                    .map(|m| &m.language_type)
                    != Some(&c.ty)
            });
            let type_key = format!("{target}:type");
            let wanted = prop(&c.properties, &type_key).map(str::to_string);
            let mut consumed = consumed;
            consumed.push(type_key.clone());
            let (mut out, kind) = if to_core {
                let mut out = Self::base(c, p.core.clone(), &consumed);
                if let Some(l) = p.level {
                    out.properties.push(Property {
                        key: LEVEL_KEY.into(),
                        value: l.as_str().into(),
                    });
                }
                if let Some(m) = p.mode {
                    out.properties.push(Property {
                        key: MODE_KEY.into(),
                        value: m.as_str().into(),
                    });
                }
                if let Some(g) = p.grain {
                    out.properties.push(Property {
                        key: GRAIN_KEY.into(),
                        value: g.as_str().into(),
                    });
                }
                (out, note.unwrap_or(StepKind::Exact))
            } else {
                let Some(table) = ttable else {
                    report.steps.push(step(
                        None,
                        Some(p.core),
                        StepKind::NotShown {
                            reason: format!("no mapping for {target}"),
                        },
                    ));
                    continue;
                };
                let restored = wanted.as_deref().and_then(|w| {
                    table
                        .inbound(&p.core)
                        .into_iter()
                        .filter(|m| m.language_type.local_name() == w)
                        .find(|m| m.when.is_none() || matches(&m.when, &c.properties))
                        .or_else(|| {
                            table
                                .inbound(&p.core)
                                .into_iter()
                                .find(|m| m.language_type.local_name() == w)
                        })
                });
                let values = self.core_values(c);
                let Some(m) = restored.or_else(|| self.choose_for(table, &p, &values)) else {
                    let reason = format!("{target} has nothing for {}", p.core.local_name());
                    report
                        .steps
                        .push(step(None, Some(p.core), StepKind::NotShown { reason }));
                    continue;
                };
                let mut out = Self::base(c, m.language_type.clone(), &consumed);
                if let Some(w) = &m.when {
                    out.properties.retain(|q| q.key != w.key);
                    out.properties.push(Property {
                        key: w.key.clone(),
                        value: w.value.clone(),
                    });
                }
                // Save what the way back could not work out for itself.
                let back = self.reverse(table, &out.ty, &out.properties);
                // A broader target type reads back as ambiguous, so say what it was.
                let core_lost = back.as_ref().map(|b| b.0 != p.core).unwrap_or(true)
                    || m.grade == Grade::Broader;
                if core_lost {
                    out.properties.push(Property {
                        key: CORE_KEY.into(),
                        value: p.core.to_string(),
                    });
                }
                // The level only needs saving if, without it, the way back
                // would land on a different type (business vs application).
                let back_level = back.as_ref().and_then(|b| b.1);
                let same_without = !core_lost
                    && src_table.is_some_and(|t| {
                        let guess = Placement {
                            level: back_level,
                            ..p.clone()
                        };
                        self.choose(t, &guess).map(|m| &m.language_type) == Some(&c.ty)
                    });
                if let Some(l) = p.level.filter(|_| !same_without) {
                    if core_lost || back_level != Some(l) {
                        out.properties.push(Property {
                            key: LEVEL_KEY.into(),
                            value: l.as_str().into(),
                        });
                    }
                }
                // A grain that nesting gives is found again the same way.
                if let Some(g) = p.grain.filter(|g| nested.get(&c.id) != Some(g)) {
                    if back.as_ref().and_then(|b| b.3) != Some(g) {
                        out.properties.push(Property {
                            key: GRAIN_KEY.into(),
                            value: g.as_str().into(),
                        });
                    }
                }
                if let Some(md) = p.mode {
                    let back_mode = back.as_ref().and_then(|b| b.2).unwrap_or(Mode::Usage);
                    if back_mode != md {
                        out.properties.push(Property {
                            key: MODE_KEY.into(),
                            value: md.as_str().into(),
                        });
                    }
                }
                let kind = match note {
                    Some(k @ (StepKind::NeedsHint { .. } | StepKind::StandIn { .. })) => k,
                    _ if !exactish(m.grade) || core_lost => StepKind::StandIn {
                        core: p.core.local_name().into(),
                        used: m.language_type.local_name().into(),
                    },
                    Some(k) => k,
                    None => StepKind::Exact,
                };
                (out, kind)
            };
            // A type that implies core values (a VCF fleet is a grouping of
            // the management scope kind) is kept too when the target type
            // can hold neither the value nor a type that implies it.
            let values_lost = !to_core
                && src_table.is_some_and(|t| {
                    t.implied(&c.ty).any(|v| {
                        !ttable.is_some_and(|tt| {
                            tt.value_inbound(&out.ty, &v.core_attribute, &v.core_value)
                                .is_some()
                                || tt.implied(&out.ty).any(|w| {
                                    w.core_attribute == v.core_attribute
                                        && w.core_value == v.core_value
                                })
                        })
                    })
                });
            if keep_type || values_lost {
                let key = format!("{}:type", c.ty.package());
                out.properties.retain(|q| q.key != key);
                out.properties.push(Property {
                    key,
                    value: c.ty.local_name().into(),
                });
            }
            let residue = self.carry(c, &mut out, target);
            report
                .steps
                .push(step(Some(out.ty.clone()), Some(p.core.clone()), kind));
            if !residue.is_empty() {
                report.steps.push(step(
                    Some(out.ty.clone()),
                    Some(p.core),
                    StepKind::Residue { keys: residue },
                ));
            }
            done.insert(out.id.clone(), out.ty.clone());
            concepts.push(out);
        }

        // Relationships, possibly between relationships: keep going while
        // anything new resolves.
        let mut pending: Vec<&Concept> = all
            .iter()
            .copied()
            .filter(|c| c.endpoints.is_some())
            .collect();
        loop {
            let before = pending.len();
            let mut later = vec![];
            for c in pending {
                let e = c.endpoints.as_ref().unwrap();
                if done.contains_key(&e.source) && done.contains_key(&e.target) {
                    self.relation(
                        c,
                        targets,
                        &mut done,
                        &src_types,
                        &mut concepts,
                        &mut report,
                    );
                } else {
                    later.push(c);
                }
            }
            pending = later;
            if pending.is_empty() || pending.len() == before {
                break;
            }
        }
        for c in pending {
            report.steps.push(Step {
                id: c.id.clone(),
                name: c.name.clone(),
                from: c.ty.clone(),
                to: None,
                core: None,
                kind: StepKind::NotShown {
                    reason: "an end was not carried over".into(),
                },
            });
        }
        Translation { concepts, report }
    }

    /// The core relation family a relationship maps to, if any.
    fn relation_core(&self, c: &Concept) -> Option<TypeRef> {
        if let Some(s) = prop(&c.properties, CORE_KEY) {
            return TypeRef::parse(s).ok();
        }
        if c.ty.package() == motif_core::PREFIX {
            return Some(c.ty.clone());
        }
        self.tables
            .get(c.ty.package())?
            .relation_outbound(&c.ty)
            .into_iter()
            .find(|m| matches(&m.when, &c.properties))
            .map(|m| m.core.clone())
    }

    /// Translate a relationship into the first target whose rules allow it.
    fn relation(
        &self,
        c: &Concept,
        targets: &[&str],
        done: &mut HashMap<ObjectId, TypeRef>,
        src_types: &HashMap<ObjectId, TypeRef>,
        concepts: &mut Vec<Concept>,
        report: &mut Report,
    ) {
        for (i, t) in targets.iter().enumerate() {
            let mut d = done.clone();
            let mut cs = vec![];
            let mut r = Report::default();
            self.relation_one(c, t, &mut d, src_types, &mut cs, &mut r);
            let failed = r
                .steps
                .iter()
                .any(|s| matches!(s.kind, StepKind::NotShown { .. }));
            if !failed || i + 1 == targets.len() {
                *done = d;
                concepts.extend(cs);
                report.steps.extend(r.steps);
                return;
            }
        }
    }

    fn relation_one(
        &self,
        c: &Concept,
        target: &str,
        done: &mut HashMap<ObjectId, TypeRef>,
        src_types: &HashMap<ObjectId, TypeRef>,
        concepts: &mut Vec<Concept>,
        report: &mut Report,
    ) {
        let e = c.endpoints.as_ref().unwrap();
        let (s_ty, t_ty) = (done[&e.source].clone(), done[&e.target].clone());
        let mut step = Step {
            id: c.id.clone(),
            name: c.name.clone(),
            from: c.ty.clone(),
            to: None,
            core: None,
            kind: StepKind::Exact,
        };
        let ok = |ty: &TypeRef| self.registry.check_relationship(ty, &s_ty, &t_ty).is_ok();
        // Whether a type fits the ends, read the other way round when `swap`.
        let fits = |ty: &TypeRef, swap: bool| {
            let (a, b) = if swap { (&t_ty, &s_ty) } else { (&s_ty, &t_ty) };
            self.registry.check_relationship(ty, a, b).is_ok()
        };

        if c.ty.package() == target {
            if ok(&c.ty) {
                step.to = Some(c.ty.clone());
                done.insert(c.id.clone(), c.ty.clone());
                concepts.push(c.clone());
            } else {
                step.kind = StepKind::NotShown {
                    reason: "not allowed between the translated ends".into(),
                };
            }
            report.steps.push(step);
            return;
        }
        let lang = c.ty.package();
        let saved = prop(&c.properties, CORE_KEY).and_then(|s| TypeRef::parse(s).ok());
        let mut consumed = vec![];
        let core = if lang == motif_core::PREFIX {
            Some(c.ty.clone())
        } else if let Some(s) = saved.clone() {
            Some(s)
        } else {
            self.tables.get(lang).and_then(|t| {
                t.relation_outbound(&c.ty)
                    .into_iter()
                    .find(|m| matches(&m.when, &c.properties))
                    .map(|m| {
                        if let Some(w) = &m.when {
                            consumed.push(w.key.clone());
                        }
                        m.core.clone()
                    })
            })
        };
        let Some(core) = core else {
            step.kind = StepKind::NotShown {
                reason: format!("{} has no core relation", c.ty),
            };
            report.steps.push(step);
            return;
        };
        step.core = Some(core.clone());
        // Does the source language draw this relation against the core's direction?
        let rs = self
            .tables
            .get(lang)
            .and_then(|t| {
                t.relations
                    .iter()
                    .find(|m| m.language_type == c.ty && m.core == core)
                    .or_else(|| t.relation_outbound(&c.ty).into_iter().next())
                    .map(|m| m.reversed)
            })
            .unwrap_or(false);

        let mut out;
        let swap;
        if target == motif_core::PREFIX {
            swap = rs;
            out = Self::base(c, core.clone(), &consumed);
            if saved.is_some() {
                step.kind = StepKind::HintUsed {
                    key: CORE_KEY.into(),
                    value: core.to_string(),
                };
            }
        } else {
            let Some(table) = self.tables.get(target) else {
                step.kind = StepKind::NotShown {
                    reason: format!("no mapping for {target}"),
                };
                report.steps.push(step);
                return;
            };
            let association = motif_core::t("Association");
            let mut first = table.relation_inbound(&core);
            // A type saved on an earlier trip (`bpmn:type`) goes first.
            let type_key = format!("{target}:type");
            if let Some(w) = prop(&c.properties, &type_key) {
                first.sort_by_key(|m| m.language_type.local_name() != w);
            }
            consumed.push(type_key);
            let fallback = table.relation_inbound(&association);
            let pick = first
                .iter()
                .find(|m| fits(&m.language_type, rs ^ m.reversed))
                .map(|m| (*m, false))
                .or_else(|| {
                    fallback
                        .iter()
                        .find(|m| fits(&m.language_type, rs ^ m.reversed))
                        .map(|m| (*m, true))
                });
            let Some((m, stand_in)) = pick else {
                step.kind = StepKind::NotShown {
                    reason: format!(
                        "{target} allows no {} between {} and {}",
                        core.local_name(),
                        s_ty.local_name(),
                        t_ty.local_name()
                    ),
                };
                report.steps.push(step);
                return;
            };
            swap = rs ^ m.reversed;
            out = Self::base(c, m.language_type.clone(), &consumed);
            if let Some(w) = &m.when {
                out.properties.push(Property {
                    key: w.key.clone(),
                    value: w.value.clone(),
                });
            }
            let back = table
                .relation_outbound(&out.ty)
                .into_iter()
                .find(|b| matches(&b.when, &out.properties))
                .map(|b| b.core.clone());
            let lost = back.as_ref() != Some(&core);
            if lost {
                out.properties.push(Property {
                    key: CORE_KEY.into(),
                    value: core.to_string(),
                });
            }
            step.kind = if stand_in
                || lost
                || !exactish(m.grade)
                || first
                    .first()
                    .map(|f| f.language_type != m.language_type)
                    .unwrap_or(false)
            {
                StepKind::StandIn {
                    core: core.local_name().into(),
                    used: m.language_type.local_name().into(),
                }
            } else if saved.is_some() {
                StepKind::HintUsed {
                    key: CORE_KEY.into(),
                    value: core.to_string(),
                }
            } else {
                StepKind::Exact
            };
        }
        if self
            .registry
            .instantiable(&out.ty, ConceptKind::Relationship)
            .is_err()
            || !fits(&out.ty, swap)
        {
            step.kind = StepKind::NotShown {
                reason: format!("{} is not allowed between the translated ends", out.ty),
            };
            report.steps.push(step);
            return;
        }
        // Keep the exact source type when the way back would choose another
        // one (a BPMN data input and output are both access).
        // A stand-in written on an earlier trip carries `motif:core` instead.
        if let Some(t) = self.tables.get(lang).filter(|_| saved.is_none()) {
            let (sa, sb) = (&src_types[&e.source], &src_types[&e.target]);
            let back = t.relation_inbound(&core).into_iter().find(|m| {
                let (a, b) = if rs ^ m.reversed { (sb, sa) } else { (sa, sb) };
                self.registry
                    .check_relationship(&m.language_type, a, b)
                    .is_ok()
            });
            if back.is_some_and(|m| m.language_type != c.ty) {
                let key = format!("{lang}:type");
                out.properties.retain(|q| q.key != key);
                out.properties.push(Property {
                    key,
                    value: c.ty.local_name().into(),
                });
            }
        }
        if swap {
            if let Some(e) = out.endpoints.as_mut() {
                std::mem::swap(&mut e.source, &mut e.target);
            }
        }
        let residue = self.carry(c, &mut out, target);
        step.to = Some(out.ty.clone());
        let res_step = (!residue.is_empty()).then(|| Step {
            kind: StepKind::Residue { keys: residue },
            ..step.clone()
        });
        report.steps.push(step);
        report.steps.extend(res_step);
        done.insert(out.id.clone(), out.ty.clone());
        concepts.push(out);
    }
}
