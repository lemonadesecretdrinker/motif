//! `motif icons`: the vendors' own diagram symbols (Cisco, VMware, Azure,
//! AWS, Kubernetes, Red Hat, HashiCorp, Linux and technology logos, agentic
//! AI), each typed against the metamodel, and where each can appear.

use crate::Result;
use clap::Subcommand;
use motif_infra::icons::{Icon, Icons, Placement};
use std::fmt::Write as _;
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum IconsCommand {
    /// List the symbol sets: how many icons, their terms, and whether views
    /// use them without being asked.
    List,
    /// Show one set's icons and what each means: ArchiMate type and
    /// specialisation, core concept, and the infrastructure, Kubernetes or
    /// agentic AI type it draws.
    Show {
        set: String,
        /// Only icons whose caption, type or group holds this text.
        #[arg(long)]
        find: Option<String>,
    },
    /// Say what one icon means and every ArchiMate, NAF and TOGAF viewpoint
    /// it can appear in. Name it as `set/file` (`cisco/router`) or by words
    /// (`--set cisco "core router"`).
    Where {
        icon: String,
        #[arg(long)]
        set: Option<String>,
    },
    /// List the icons a viewpoint allows (`togaf:D7`, `naf:P2`,
    /// `archimate:technology`), from every set or one.
    Viewpoint {
        viewpoint: String,
        #[arg(long)]
        set: Option<String>,
    },
    /// Rebuild a set's pack from a copy of the vendor's set: each icon is
    /// cleaned, cropped and typed. The sets are built in; use this when a
    /// vendor publishes new icons.
    Install {
        set: String,
        /// The copy of the set (see the set's note for which folder).
        source: PathBuf,
        /// The packs folder to write into (Motif's own packs folder if not
        /// given).
        #[arg(long)]
        into: Option<PathBuf>,
    },
    /// Write a sample model drawn with vendor symbols (a hybrid platform
    /// with Cisco, VMware, OpenShift, Azure, AWS, HashiCorp, Linux and an
    /// agentic AI service), with the same view again in ArchiMate: one
    /// model, two looks (a folder, or an .archimate file).
    Sample { out: PathBuf },
    /// Write a page showing every icon of the sets with what it means and
    /// where it can appear, searchable and filterable by viewpoint.
    Sheet {
        out: PathBuf,
        /// Sets to show (repeatable); every set if none.
        #[arg(long = "set")]
        sets: Vec<String>,
        /// At most this many icons per set (all if not given).
        #[arg(long)]
        limit: Option<usize>,
    },
}

fn set(id: &str) -> Result<Icons> {
    Icons::set(id).ok_or_else(|| {
        format!(
            "no icon set `{id}`; the sets are {}",
            Icons::ids().join(", ")
        )
    })
}

fn describe(i: &Icon) -> String {
    let mut s = format!("{} [{}", i.caption, i.archimate);
    if i.specialisation != i.caption {
        let _ = write!(s, " \"{}\"", i.specialisation);
    }
    s.push(']');
    if !i.also.is_empty() {
        let _ = write!(s, " also {}", i.also.join(", "));
    }
    s
}

pub fn run(cmd: IconsCommand) -> Result<()> {
    match cmd {
        IconsCommand::List => {
            for s in Icons::sets() {
                println!(
                    "{:<11} {:>4} icons  {}{}",
                    s.id,
                    s.icons.len(),
                    s.name,
                    if s.by_default {
                        "  (on by default)"
                    } else {
                        ""
                    }
                );
                if !s.licence.is_empty() {
                    println!("{:<18}{}", "", s.licence);
                }
            }
        }
        IconsCommand::Show { set: id, find } => {
            let s = set(&id)?;
            let find = find.map(|f| f.to_lowercase());
            let mut group = String::new();
            for i in &s.icons {
                if let Some(f) = &find {
                    let hay = format!(
                        "{} {} {} {}",
                        i.caption,
                        i.archimate,
                        i.group,
                        i.also.join(" ")
                    )
                    .to_lowercase();
                    if !hay.contains(f) {
                        continue;
                    }
                }
                if i.group != group {
                    group = i.group.clone();
                    if !group.is_empty() {
                        println!("{group}");
                    }
                }
                let p = i.placement();
                println!("  {:<40} core {}  {}", i.file, p.core, describe(i));
            }
        }
        IconsCommand::Where { icon, set: sid } => {
            let (s, i) = find_icon(&icon, sid.as_deref())?;
            let p = i.placement();
            println!("{}/{}: {}", s.id, i.file, describe(&i));
            println!(
                "core concept {}{}",
                p.core,
                p.level
                    .as_deref()
                    .map(|l| format!(", {l} level"))
                    .unwrap_or_default()
            );
            for (title, list) in [
                ("ArchiMate viewpoints", &p.archimate),
                ("NAF v4 viewpoints", &p.naf),
                ("TOGAF 10 artefacts", &p.togaf),
            ] {
                println!("{title} ({}):", list.len());
                for (_, name) in list {
                    println!("  {name}");
                }
            }
        }
        IconsCommand::Viewpoint {
            viewpoint,
            set: sid,
        } => {
            let sets = match sid {
                Some(id) => vec![set(&id)?],
                None => Icons::sets(),
            };
            let mut n = 0;
            for s in sets {
                let hits: Vec<&Icon> = s
                    .icons
                    .iter()
                    .filter(|i| in_viewpoint(&i.placement(), &viewpoint))
                    .collect();
                if hits.is_empty() {
                    continue;
                }
                println!("{} ({})", s.name, hits.len());
                for i in hits {
                    println!("  {:<40} {}", i.file, describe(i));
                    n += 1;
                }
            }
            if n == 0 {
                return Err(format!("no icons for viewpoint `{viewpoint}` (try togaf:D7, naf:P2 or archimate:technology)"));
            }
        }
        IconsCommand::Install {
            set: id,
            source,
            into,
        } => {
            let into = into
                .or_else(motif_pack::own_packs_dir)
                .ok_or("no packs folder: give --into")?;
            let s = set(&id)?;
            let done =
                motif_infra::icons::install_set(&s, &source, &into).map_err(|e| e.to_string())?;
            println!(
                "{} icons from {} typed and installed in {}",
                done.icons.len(),
                s.name,
                done.dir.display()
            );
            if !done.missing.is_empty() {
                println!("not in the copy: {}", done.missing.join(", "));
            }
            if !done.untyped.is_empty() {
                println!(
                    "left out, no typing for them yet: {}",
                    done.untyped.join(", ")
                );
            }
            for (f, why) in &done.refused {
                println!("refused {f}: {why}");
            }
        }
        IconsCommand::Sample { out } => {
            let m = sample()?;
            crate::naf::save(&m, &out)?;
            println!("wrote {}", out.display());
        }
        IconsCommand::Sheet { out, sets, limit } => {
            let sets = if sets.is_empty() {
                Icons::sets()
            } else {
                sets.iter().map(|id| set(id)).collect::<Result<_>>()?
            };
            let html = crate::icons_sheet::page(&sets, limit);
            std::fs::write(&out, html).map_err(|e| format!("{}: {e}", out.display()))?;
            println!("wrote {}", out.display());
        }
    }
    Ok(())
}

/// Whether a placement includes a viewpoint id (case does not matter; the
/// framework prefix may be left out when the code is unique).
pub fn in_viewpoint(p: &Placement, id: &str) -> bool {
    let want = id.to_lowercase();
    p.all().any(|(qid, _)| {
        let q = qid.to_lowercase();
        q == want || q.split_once(':').is_some_and(|(_, c)| c == want)
    })
}

fn find_icon(name: &str, set_id: Option<&str>) -> Result<(Icons, Icon)> {
    if let Some((sid, file)) = name.split_once('/') {
        if let Some(s) = Icons::set(sid) {
            if let Some(i) = s.get(file).cloned() {
                return Ok((s, i));
            }
        }
    }
    let sets = match set_id {
        Some(id) => vec![set(id)?],
        None => Icons::sets(),
    };
    for s in sets {
        if let Some(i) = s.get(name).or_else(|| s.by_name(name)).cloned() {
            return Ok((s, i));
        }
    }
    Err(format!("no icon `{name}`"))
}

/// The sample: rows from the edge to the AI service, each element placed
/// from a vendor symbol and joined by the first relationship ArchiMate
/// allows of those preferred.
pub fn sample() -> Result<motif_model::Model> {
    use motif_edit::view::{self as ev, Point};
    use motif_model::view::PictureChoice;
    use motif_model::Command;
    let actor = crate::actor();
    let mut m = motif_model::Model::new(crate::registry());
    let rows: &[&[(&str, &str, &str)]] = &[
        &[
            ("cisco", "cloud", "Internet"),
            ("cisco", "router", "Edge router"),
            ("cisco", "firewall", "Perimeter firewall"),
            ("cisco", "workgroup_switch", "Core switch"),
        ],
        &[
            ("vmware", "vcenter-server", "Management vCenter"),
            ("vmware", "server", "ESXi host 01"),
            ("brands", "redhatopenshift", "OpenShift cluster"),
            ("brands", "redhat", "RHEL 9 worker"),
        ],
        &[
            ("kubernetes", "ing", "Claims ingress"),
            ("kubernetes", "svc", "Claims API service"),
            ("kubernetes", "deploy", "Claims API"),
            ("kubernetes", "pod", "Claims API pod"),
        ],
        &[
            ("agentic", "bot", "Claims triage agent"),
            ("agentic", "plug", "Policy MCP server"),
            ("agentic", "brain-circuit", "Claude"),
            ("agentic", "database-zap", "Policy vector store"),
            ("agentic", "shield-check", "PII guardrail"),
        ],
        &[
            ("azure", "compute/Virtual_Machine", "Azure DR VM"),
            ("aws", "resource/AmazonEC2Instance", "AWS burst EC2"),
            ("hashicorp", "terraform", "Terraform"),
            ("hashicorp", "vault", "Vault"),
        ],
    ];
    let (cmd, view) = ev::new_view("Hybrid platform (vendor symbols)", Some("layered"));
    let (cmd2, plain) = ev::new_view("Hybrid platform (ArchiMate)", Some("layered"));
    m.apply(&actor, vec![cmd, cmd2])
        .map_err(|e| e.to_string())?;
    // Each element goes on both views: drawn with its symbol on the first,
    // in ArchiMate on the second.
    let mut shapes: Vec<Vec<(motif_model::ObjectId, motif_model::ObjectId)>> = vec![];
    for (r, row) in rows.iter().enumerate() {
        let mut ids = vec![];
        for (c, (set, file, name)) in row.iter().enumerate() {
            let icons = Icons::set(set).ok_or("no set")?;
            let icon = icons
                .get(file)
                .ok_or_else(|| format!("no icon {set}/{file}"))?;
            let mut sym = icons.symbol(m.meta(), icon);
            sym.element.name = (*name).into();
            let at = Point {
                x: 40.0 + 190.0 * c as f64,
                y: 40.0 + 150.0 * r as f64,
            };
            let mut cmds = vec![];
            if let Some(meta) = sym.meta.take() {
                cmds.push(Command::SetMeta(Box::new(meta)));
            }
            let mut pair = vec![];
            for (vid, look) in [
                (&view, sym.picture.clone()),
                (&plain, PictureChoice::Notation),
            ] {
                let mut v = m.view(&actor, vid).map_err(|e| e.to_string())?.clone();
                let shape = ev::put_shape(&mut v, &sym.element.id, at, (130, 100), None)
                    .map_err(|e| e.to_string())?;
                v.object_mut(&shape).unwrap().picture = Some(look);
                pair.push((v, shape));
            }
            cmds.push(Command::Create(Box::new(sym.element)));
            let (b, a) = (pair.pop().unwrap(), pair.pop().unwrap());
            cmds.push(Command::ReplaceView(Box::new(a.0)));
            cmds.push(Command::ReplaceView(Box::new(b.0)));
            m.apply(&actor, cmds).map_err(|e| e.to_string())?;
            ids.push((a.1, b.1));
        }
        shapes.push(ids);
    }
    // The first view shows pictures from every symbol set it uses (and no
    // general pack, so other elements keep their ArchiMate figures); the
    // second stays ArchiMate.
    {
        let mut v = m.view(&actor, &view).map_err(|e| e.to_string())?.clone();
        v.representation = motif_model::view::Representation::Pictures;
        let mut sets: Vec<String> = vec![];
        for (set, _, _) in rows.iter().flat_map(|r| r.iter()) {
            if !sets.iter().any(|s| s == set) {
                sets.push(set.to_string());
            }
        }
        v.packs = sets;
        m.apply(&actor, vec![Command::ReplaceView(Box::new(v))])
            .map_err(|e| e.to_string())?;
    }
    let prefer = [
        "AssignmentRelationship",
        "RealizationRelationship",
        "ServingRelationship",
        "AccessRelationship",
        "FlowRelationship",
        "InfluenceRelationship",
        "AssociationRelationship",
    ];
    type Pair = (motif_model::ObjectId, motif_model::ObjectId);
    let join = |m: &mut motif_model::Model, a: &Pair, b: &Pair| -> Result<()> {
        let legal =
            ev::legal_between_shapes(m, &actor, &view, &a.0, &b.0).map_err(|e| e.to_string())?;
        let Some(rel) = prefer
            .iter()
            .map(|p| motif_archimate::t(p))
            .find(|t| legal.contains(t))
        else {
            return Ok(());
        };
        let done = ev::connect(m, &actor, &view, &a.0, &b.0, &rel).map_err(|e| e.to_string())?;
        m.apply(&actor, done.commands).map_err(|e| e.to_string())?;
        // The same relationship, drawn on the ArchiMate view.
        let again = ev::connect(m, &actor, &plain, &a.1, &b.1, &rel).map_err(|e| e.to_string())?;
        m.apply(&actor, again.commands).map_err(|e| e.to_string())
    };
    // Along each row, then each row's first to the row above's first.
    for row in &shapes {
        for w in row.windows(2) {
            join(&mut m, &w[0], &w[1])?;
        }
    }
    for w in shapes.windows(2) {
        join(&mut m, &w[1][0], &w[0][0])?;
    }
    Ok(m)
}
