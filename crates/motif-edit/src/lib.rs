//! Editing sessions for Motif models.
//!
//! [`Document`] wraps a [`Model`] with where it came from, whether it has
//! unsaved changes, undo and redo, and saving. The [`view`] module builds
//! the commands for editing a view (placing typed elements, connecting
//! them with relationships the metamodel allows, moving, resizing and
//! removing) and [`palette`] lists what can be created. Everything goes
//! through `motif-model` commands, so nothing untyped or illegal can be
//! made on any path, and each edit is one undo step.

pub mod compare;
pub mod contain;
pub mod nesting;
pub mod palette;
pub mod view;

use motif_meta::Registry;
use motif_model::security::Actor;
use motif_model::{Command, Model, ModelError, ObjectId};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error(transparent)]
    Format(#[from] motif_format::FormatError),
    #[error(transparent)]
    Archi(#[from] motif_archi::ArchiError),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("ArchiMate does not allow {relation} from {source_type} to {target_type}")]
    NotAllowed {
        relation: String,
        source_type: String,
        target_type: String,
    },
    #[error("`{0}` is not an element type that can be created")]
    NotAnElementType(String),
    #[error("nothing with id `{0}` on this view")]
    NotOnView(ObjectId),
    #[error("this shape does not show an element")]
    NoElement,
    #[error("choose a folder to save to: the model was opened from {0}")]
    NeedsLocation(String),
    #[error("git: {0}")]
    Git(String),
    #[error("{0}")]
    Invalid(String),
}

/// Where a document was opened from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Not yet saved.
    New,
    /// A Motif model folder; Save writes back to it.
    Folder(PathBuf),
    /// An Archi `.archimate` file; Save needs a folder (Save As), and
    /// [`Document::export_archi`] writes Archi's format.
    Archi(PathBuf),
}

/// An open model and its editing state.
pub struct Document {
    model: Model,
    origin: Origin,
    /// One id per transaction in the model's history, so "unsaved" is
    /// exact even after undo then a different edit.
    done: Vec<u64>,
    undone: Vec<u64>,
    next: u64,
    /// The state id (top of `done`, or 0) when last saved or opened.
    saved: u64,
}

impl Document {
    /// A new, empty model with one empty ArchiMate view.
    pub fn new(registry: Arc<Registry>, actor: &Actor, name: &str) -> Result<Self, EditError> {
        Self::new_in(registry, actor, name, None)
    }

    /// A new model whose first view is drawn in `notation` (a view
    /// notation key such as `uml`), or in the model's own with `None`.
    pub fn new_in(
        registry: Arc<Registry>,
        actor: &Actor,
        name: &str,
        notation: Option<(&str, &str)>,
    ) -> Result<Self, EditError> {
        let mut model = Model::new(registry);
        let mut meta = model.meta().clone();
        meta.name = name.to_string();
        let mut first = motif_model::view::View::new(
            ObjectId::new(),
            motif_archimate::t("ArchimateDiagramModel"),
            notation.map_or("Default View".to_string(), |(_, label)| {
                format!("{label} View")
            }),
        );
        first.set_notation(notation.map(|(key, _)| key));
        model.apply(
            actor,
            vec![
                Command::SetMeta(Box::new(meta)),
                Command::CreateView(Box::new(first)),
            ],
        )?;
        model.clear_history();
        Ok(Document {
            model,
            origin: Origin::New,
            done: vec![],
            undone: vec![],
            next: 1,
            saved: 0,
        })
    }

    /// Open a Motif folder or an Archi `.archimate` file.
    pub fn open(path: &Path, registry: Arc<Registry>, actor: &Actor) -> Result<Self, EditError> {
        let (model, origin) = if path.is_dir() {
            let mut m = Model::new(registry);
            motif_format::Store::default().load(&mut m, actor, path)?;
            (m, Origin::Folder(path.to_path_buf()))
        } else {
            let bytes = std::fs::read(path).map_err(|source| EditError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            let m = motif_archi::import(&bytes, registry, actor)?;
            (m, Origin::Archi(path.to_path_buf()))
        };
        Ok(Self::from_model(model, origin))
    }

    /// Wrap a model that is already loaded.
    pub fn from_model(mut model: Model, origin: Origin) -> Self {
        model.clear_history();
        Document {
            model,
            origin,
            done: vec![],
            undone: vec![],
            next: 1,
            saved: 0,
        }
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn origin(&self) -> &Origin {
        &self.origin
    }

    /// The folder Save writes to, if there is one.
    pub fn folder(&self) -> Option<&Path> {
        match &self.origin {
            Origin::Folder(p) => Some(p),
            _ => None,
        }
    }

    fn state(&self) -> u64 {
        self.done.last().copied().unwrap_or(0)
    }

    /// Whether there are changes since the model was opened or last saved.
    pub fn is_dirty(&self) -> bool {
        self.state() != self.saved
    }

    /// Apply one edit (a group of commands) as a single undo step.
    pub fn apply(&mut self, actor: &Actor, commands: Vec<Command>) -> Result<(), EditError> {
        if commands.is_empty() {
            return Ok(());
        }
        self.model.apply(actor, commands)?;
        self.done.push(self.next);
        self.next += 1;
        self.undone.clear();
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn undo(&mut self, actor: &Actor) -> Result<(), EditError> {
        self.model.undo(actor)?;
        if let Some(id) = self.done.pop() {
            self.undone.push(id);
        }
        Ok(())
    }

    pub fn redo(&mut self, actor: &Actor) -> Result<(), EditError> {
        self.model.redo(actor)?;
        if let Some(id) = self.undone.pop() {
            self.done.push(id);
        }
        Ok(())
    }

    /// Save to the folder the model came from. A model opened from an
    /// Archi file, or a new one, needs [`Document::save_as`] first.
    pub fn save(&mut self, actor: &Actor) -> Result<PathBuf, EditError> {
        let dir = match &self.origin {
            Origin::Folder(p) => p.clone(),
            Origin::Archi(p) => return Err(EditError::NeedsLocation(p.display().to_string())),
            Origin::New => return Err(EditError::NeedsLocation("nowhere yet".into())),
        };
        motif_format::Store::default().save(&self.model, actor, &dir)?;
        self.saved = self.state();
        Ok(dir)
    }

    /// Save as a Motif model folder, which later saves go to.
    pub fn save_as(&mut self, actor: &Actor, dir: &Path) -> Result<(), EditError> {
        std::fs::create_dir_all(dir).map_err(|source| EditError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        motif_format::Store::default().save(&self.model, actor, dir)?;
        self.origin = Origin::Folder(dir.to_path_buf());
        self.saved = self.state();
        Ok(())
    }

    /// Save, and commit the model folder to Git with `message` if it is in
    /// a Git work tree. Only the model folder is committed. Returns the new
    /// commit's short id, or `None` when the folder is not in Git or
    /// nothing changed.
    pub fn commit(&mut self, actor: &Actor, message: &str) -> Result<Option<String>, EditError> {
        let dir = self.save(actor)?;
        let Some(repo) = motif_format::provenance::provenance(&dir) else {
            return Ok(None);
        };
        let path = if repo.path.is_empty() {
            ".".to_string()
        } else {
            repo.path.clone()
        };
        let git = |args: &[&str]| -> Result<std::process::Output, EditError> {
            std::process::Command::new("git")
                .arg("-C")
                .arg(&repo.repository)
                .args(args)
                .output()
                .map_err(|e| EditError::Git(e.to_string()))
        };
        let added = git(&["add", "-A", "--", &path])?;
        if !added.status.success() {
            return Err(EditError::Git(
                String::from_utf8_lossy(&added.stderr).trim().to_string(),
            ));
        }
        let staged = git(&["diff", "--cached", "--quiet", "--", &path])?;
        if staged.status.success() {
            return Ok(None);
        }
        let done = git(&["commit", "-q", "-m", message, "--", &path])?;
        if !done.status.success() {
            let err = String::from_utf8_lossy(&done.stderr).trim().to_string();
            return Err(EditError::Git(if err.is_empty() {
                String::from_utf8_lossy(&done.stdout).trim().to_string()
            } else {
                err
            }));
        }
        let head = git(&["rev-parse", "--short", "HEAD"])?;
        Ok(Some(
            String::from_utf8_lossy(&head.stdout).trim().to_string(),
        ))
    }

    /// Write the model as an Archi `.archimate` file. This doesn't change
    /// where Save goes or whether the document counts as saved.
    pub fn export_archi(&self, actor: &Actor, file: &Path) -> Result<(), EditError> {
        let bytes = motif_archi::export(&self.model, actor)?;
        std::fs::write(file, bytes).map_err(|source| EditError::Io {
            path: file.to_path_buf(),
            source,
        })
    }
}
