//! What changed in a model since a point to compare with: when it was
//! opened, or the last Git commit of its folder. The workspace's Changes
//! overlay marks these on the canvas.

use crate::{Document, EditError};
use motif_model::security::Actor;
use motif_model::{Concept, Model, ObjectId};
use std::collections::HashMap;
use std::path::Path;

/// The concepts of a model at one moment.
#[derive(Clone, Debug, Default)]
pub struct Baseline {
    concepts: HashMap<ObjectId, Concept>,
    /// What the moment was, in words: "since you opened it", "since commit
    /// 1a2b3c4".
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Changed,
}

impl Baseline {
    pub fn of(model: &Model, actor: &Actor, label: &str) -> Baseline {
        Baseline {
            concepts: model
                .visible(actor)
                .map(|c| (c.id.clone(), c.clone()))
                .collect(),
            label: label.to_string(),
        }
    }

    /// Concepts added or changed since the baseline, and how many were
    /// deleted.
    pub fn changes(&self, model: &Model, actor: &Actor) -> (HashMap<ObjectId, Change>, usize) {
        let mut out = HashMap::new();
        let mut seen = 0;
        for c in model.visible(actor) {
            match self.concepts.get(&c.id) {
                None => {
                    out.insert(c.id.clone(), Change::Added);
                }
                Some(old) => {
                    seen += 1;
                    if old != c {
                        out.insert(c.id.clone(), Change::Changed);
                    }
                }
            }
        }
        (out, self.concepts.len() - seen)
    }
}

impl Document {
    /// The model as last committed to Git, when its folder is in a Git
    /// work tree with a commit.
    pub fn committed(&self, actor: &Actor) -> Result<Option<Baseline>, EditError> {
        let Some(dir) = self.folder() else {
            return Ok(None);
        };
        let Some(repo) = motif_format::provenance::provenance(dir) else {
            return Ok(None);
        };
        let Some(commit) = repo.commit.clone() else {
            return Ok(None);
        };
        let tmp = std::env::temp_dir().join(format!(
            "motif-committed-{}-{}",
            std::process::id(),
            &commit[..commit.len().min(12)]
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).map_err(|e| EditError::Git(e.to_string()))?;
        let path = if repo.path.is_empty() {
            ".".to_string()
        } else {
            repo.path.clone()
        };
        let archive = std::process::Command::new("git")
            .arg("-C")
            .arg(&repo.repository)
            .args(["archive", "--format=tar", "HEAD", "--", &path])
            .output()
            .map_err(|e| EditError::Git(e.to_string()))?;
        if !archive.status.success() {
            return Err(EditError::Git(
                String::from_utf8_lossy(&archive.stderr).trim().to_string(),
            ));
        }
        untar(&archive.stdout, &tmp)?;
        let folder = if repo.path.is_empty() {
            tmp.clone()
        } else {
            tmp.join(&repo.path)
        };
        let mut model = Model::new(self.model().shared_registry());
        let loaded = motif_format::Store::default().load(&mut model, actor, &folder);
        let _ = std::fs::remove_dir_all(&tmp);
        loaded.map_err(|e| EditError::Git(e.to_string()))?;
        Ok(Some(Baseline::of(
            &model,
            actor,
            &format!("since commit {}", &commit[..commit.len().min(7)]),
        )))
    }
}

/// Unpack a plain tar archive (as `git archive` writes it) into `into`.
fn untar(bytes: &[u8], into: &Path) -> Result<(), EditError> {
    let bad = |m: &str| EditError::Git(format!("reading the committed model: {m}"));
    let mut at = 0;
    while at + 512 <= bytes.len() {
        let head = &bytes[at..at + 512];
        if head.iter().all(|b| *b == 0) {
            break;
        }
        let field = |from: usize, len: usize| {
            let f = &head[from..from + len];
            let end = f.iter().position(|b| *b == 0).unwrap_or(len);
            String::from_utf8_lossy(&f[..end]).to_string()
        };
        let name = field(0, 100);
        let prefix = field(345, 155);
        let size = usize::from_str_radix(field(124, 12).trim(), 8).map_err(|_| bad("size"))?;
        let kind = head[156];
        let full = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        at += 512;
        let body = bytes.get(at..at + size).ok_or_else(|| bad("short file"))?;
        at += size.div_ceil(512) * 512;
        if full.split('/').any(|p| p == "..") || full.starts_with('/') {
            return Err(bad("an unsafe path"));
        }
        let path = into.join(&full);
        match kind {
            b'0' | 0 => {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| bad(&e.to_string()))?;
                }
                std::fs::write(&path, body).map_err(|e| bad(&e.to_string()))?;
            }
            b'5' => std::fs::create_dir_all(&path).map_err(|e| bad(&e.to_string()))?,
            // Global headers and the like carry nothing we need.
            _ => {}
        }
    }
    Ok(())
}
