//! Importing a document: Motif reads it by rule (and, if the architect
//! chooses, with Claude or the configured provider), then shows what it
//! proposes on new starter views, ghosted, for review. Selecting a
//! proposed element shows the passage it came from; Delete leaves it out.
//! Keep is one undo step and, for a model folder in Git, one commit.

use super::edit::{BarKey, KeychainSecrets};
use super::{actor, Delegate};
use motif_edit::Origin as DocOrigin;
use motif_ingest::{apply, IngestError, Origin, Proposal};
use motif_model::ObjectId;
use objc2::DefinedClass;
use objc2::MainThreadOnly;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSModalResponseOK, NSOpenPanel,
};
use objc2_foundation::{ns_string, NSArray, NSString, NSURL};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, TryRecvError};

/// Confidence below which "Leave out weak items" applies.
pub const WEAK: f32 = 0.6;

/// What a proposed concept is in the proposal.
#[derive(Clone, Debug, PartialEq)]
pub enum Proposed {
    /// A new element, by draft key.
    Element(String),
    /// A relationship, by its place in the draft.
    Relationship(usize),
}

/// An import under review.
pub struct Importing {
    pub proposal: Proposal,
    /// Proposed concepts on the model now, and what they are.
    pub concepts: HashMap<ObjectId, Proposed>,
    /// Whether a language model read the prose.
    pub used_model: bool,
    /// Why the language model was not used, if it was wanted.
    pub without_model: Option<String>,
    pub gaps: usize,
}

/// Messages from an import running in the background.
pub enum ImportMsg {
    Progress(String),
    Done(Box<Result<Proposal, String>>),
}

impl Delegate {
    /// Choose a document and import it.
    pub(super) fn import_document(&self) {
        let ivars = self.ivars();
        self.finish_rename(true);
        if ivars.edit.borrow().job.is_some()
            || ivars.edit.borrow().import_job.is_some()
            || ivars.lens.borrow().is_some()
        {
            return;
        }
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(false);
        panel.setMessage(Some(ns_string!(
            "Choose a document to read into the model: Markdown, Word (.docx), PDF or plain text"
        )));
        if panel.runModal() != NSModalResponseOK {
            return;
        }
        let urls: objc2::rc::Retained<NSArray<NSURL>> = panel.URLs();
        let Some(path) = urls.firstObject().and_then(|u| u.path()) else {
            return;
        };
        self.import_path(&PathBuf::from(path.to_string()), None);
    }

    /// Read `path` and start importing it. `ai` answers whether to use the
    /// language model without asking (for scripted runs).
    pub(super) fn import_path(&self, path: &Path, ai: Option<bool>) {
        let ivars = self.ivars();
        let source = match motif_ingest::source::read(path) {
            Ok(s) => s,
            Err(e) => {
                self.alert("Motif could not read that document", &e.to_string());
                return;
            }
        };
        if ivars.doc.borrow().is_none() {
            self.new_document();
        }
        self.settle_review(true);

        let config = motif_ai::AiConfig::default();
        let provider_cfg = config.default_provider().cloned();
        let marked_out = match (&source.marking, &provider_cfg) {
            (Some(m), Some(cfg)) => {
                motif_ai::may_send(cfg, &[Some(&motif_ingest::llm::marking_label(m))])
                    .is_err()
                    .then(|| m.clone())
            }
            _ => None,
        };
        let provider_name = provider_cfg
            .as_ref()
            .map(|c| c.display_name.clone())
            .unwrap_or_else(|| "Claude".into());

        let use_model = match ai {
            Some(a) => a && marked_out.is_none(),
            None => {
                let alert = NSAlert::new(self.mtm());
                alert.setMessageText(&NSString::from_str(&format!(
                    "Import \u{201c}{}\u{201d}",
                    source.name
                )));
                let info = match &marked_out {
                    Some(m) => format!(
                        "Motif reads its tables, lists and sentences by rule. The document is marked {m}, so it stays on this Mac: {provider_name} won't read it. You review everything before it is kept."
                    ),
                    None => format!(
                        "Motif reads its tables, lists and sentences by rule. {provider_name} can also read the prose; everything it proposes must quote the document. You review everything before it is kept."
                    ),
                };
                alert.setInformativeText(&NSString::from_str(&info));
                if marked_out.is_none() && provider_cfg.is_some() {
                    alert.addButtonWithTitle(&NSString::from_str(&format!(
                        "Rules and {provider_name}"
                    )));
                }
                alert.addButtonWithTitle(ns_string!("Rules Only"));
                alert.addButtonWithTitle(ns_string!("Cancel"));
                let answer = alert.runModal();
                let two = marked_out.is_none() && provider_cfg.is_some();
                match (two, answer) {
                    (true, a) if a == NSAlertFirstButtonReturn => true,
                    (true, a) if a == NSAlertSecondButtonReturn => false,
                    (false, a) if a == NSAlertFirstButtonReturn => false,
                    _ => return,
                }
            }
        };

        // Connect if asked; without a key, carry on by rule and say why.
        let mut without_model = None;
        let provider = if use_model {
            let cfg = provider_cfg.clone().expect("a provider was offered");
            match motif_ai::connect(&cfg, &KeychainSecrets) {
                Ok(p) => Some((cfg, p)),
                Err(motif_ai::AiError::MissingKey { .. }) => {
                    without_model = Some(format!(
                        "{provider_name} was not used: Motif needs an API key (security add-generic-password -s motif.ai -a claude -w KEY)"
                    ));
                    None
                }
                Err(e) => {
                    without_model = Some(format!("{provider_name} was not used: {e}"));
                    None
                }
            }
        } else {
            None
        };
        let prepared = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            motif_ingest::prepare(
                source,
                doc.model(),
                &actor(),
                HashMap::new(),
                provider.as_ref().map(|(c, _)| c),
            )
        };
        let job = match prepared {
            Ok(j) => j,
            Err(e) => {
                self.alert("Motif could not import that document", &e.to_string());
                return;
            }
        };
        let name = job.source().name.clone();
        let used_model = provider.is_some();
        let (tx, rx) = channel();
        let scripted = ai.is_some();
        let work = move || {
            let tx2 = tx.clone();
            let mut progress = move |s: &str| {
                let _ = tx2.send(ImportMsg::Progress(s.to_string()));
            };
            let result = job
                .run(provider.as_ref().map(|(_, p)| p.as_ref()), &mut progress)
                .map_err(|e| match e {
                    IngestError::Nothing => "Motif found no typed elements in it. Tables need a header naming a type (such as Application or Capability); lists need a heading that names one.".to_string(),
                    e => e.to_string(),
                });
            let _ = tx.send(ImportMsg::Done(Box::new(result)));
        };
        {
            let mut e = ivars.edit.borrow_mut();
            e.import_job = Some(rx);
            e.import_note = without_model;
            e.import_model = used_model;
        }
        if scripted {
            work();
            self.import_poll();
            return;
        }
        std::thread::spawn(work);
        self.set_bar(
            &format!("Reading \u{201c}{name}\u{201d}\u{2026}"),
            if used_model {
                "Tables and lists first, then the prose. This can take a minute or two for a long document."
            } else {
                "Reading tables, lists and sentences."
            },
            vec![("Cancel".into(), BarKey::Cancel)],
        );
        self.schedule_poll();
    }

    /// Check on a running import. True while it is still running.
    pub(super) fn import_poll(&self) -> bool {
        let ivars = self.ivars();
        loop {
            let got = {
                let e = ivars.edit.borrow();
                match e.import_job.as_ref() {
                    None => return false,
                    Some(rx) => rx.try_recv(),
                }
            };
            match got {
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => {
                    ivars.edit.borrow_mut().import_job = None;
                    self.set_bar(
                        "The import stopped",
                        "It ended without a result.",
                        vec![("Close".into(), BarKey::Close)],
                    );
                    return false;
                }
                Ok(ImportMsg::Progress(p)) => {
                    let title = ivars.bar.borrow().title.clone();
                    self.set_bar(
                        &title,
                        &format!("{p}\u{2026}"),
                        vec![("Cancel".into(), BarKey::Cancel)],
                    );
                }
                Ok(ImportMsg::Done(result)) => {
                    let (used_model, note) = {
                        let mut e = ivars.edit.borrow_mut();
                        e.import_job = None;
                        (e.import_model, e.import_note.take())
                    };
                    match *result {
                        Ok(p) => self.review_import(Importing {
                            proposal: p,
                            concepts: HashMap::new(),
                            used_model,
                            without_model: note,
                            gaps: 0,
                        }),
                        Err(e) => self.set_bar(
                            "Could not import that document",
                            &e,
                            vec![("Close".into(), BarKey::Close)],
                        ),
                    }
                    return false;
                }
            }
        }
    }

    /// Put a proposal on the model, on its starter views, for review.
    fn review_import(&self, mut im: Importing) {
        let ivars = self.ivars();
        let built = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            apply::preview(doc.model(), &actor(), &im.proposal)
        };
        let applied = match built {
            Ok(a) => a,
            Err(e) => {
                self.set_bar(
                    "Could not place the import",
                    &e.to_string(),
                    vec![("Close".into(), BarKey::Close)],
                );
                return;
            }
        };
        let result = {
            let mut doc = ivars.doc.borrow_mut();
            let Some(doc) = doc.as_mut() else { return };
            doc.apply(&actor(), applied.commands)
        };
        if let Err(e) = result {
            self.set_bar(
                "Could not place the import",
                &e.to_string(),
                vec![("Close".into(), BarKey::Close)],
            );
            return;
        }
        im.concepts.clear();
        for (k, id) in &applied.elements {
            im.concepts.insert(id.clone(), Proposed::Element(k.clone()));
        }
        for (i, id) in applied.relationship_of.iter().enumerate() {
            if applied.relationships.contains(id) {
                im.concepts.insert(id.clone(), Proposed::Relationship(i));
            }
        }
        im.gaps = applied.gaps.len();
        {
            let mut e = ivars.edit.borrow_mut();
            e.review = true;
            e.importing = Some(im);
        }
        // Only what is proposed is drawn as proposed; elements already in
        // the model look as they always do.
        let ghost: Vec<ObjectId> = {
            let doc = ivars.doc.borrow();
            let e = ivars.edit.borrow();
            let concepts = &e.importing.as_ref().expect("just set").concepts;
            doc.as_ref()
                .map(|d| {
                    applied
                        .views
                        .iter()
                        .filter_map(|v| d.model().view(&actor(), v).ok())
                        .flat_map(|v| {
                            let shapes = v
                                .objects()
                                .into_iter()
                                .filter(|o| {
                                    o.concept.as_ref().is_some_and(|c| concepts.contains_key(c))
                                })
                                .map(|o| o.id.clone());
                            let lines = v
                                .connections()
                                .into_iter()
                                .filter(|l| {
                                    l.relationship
                                        .as_ref()
                                        .is_some_and(|c| concepts.contains_key(c))
                                })
                                .map(|l| l.id.clone());
                            shapes.chain(lines).collect::<Vec<_>>()
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        ivars.canvas.borrow_mut().ghost = ghost.into_iter().collect();
        self.sync_views();
        let overview = applied
            .views
            .first()
            .and_then(|v| ivars.views.borrow().iter().position(|x| x == v));
        match overview {
            Some(i) => self.show_view(i),
            None => self.after_edit(None),
        }
        self.show_import_bar();
    }

    fn show_import_bar(&self) {
        let (title, detail, weak) = {
            let e = self.ivars().edit.borrow();
            let Some(im) = e.importing.as_ref() else {
                return;
            };
            let p = &im.proposal;
            let n_e = p.draft.elements.len();
            let n_r = p.draft.relationships.len();
            let title = format!(
                "From {}: {n_e} element{}, {n_r} relationship{}",
                p.source,
                if n_e == 1 { "" } else { "s" },
                if n_r == 1 { "" } else { "s" }
            );
            let count = |o: &[Origin]| {
                p.elements
                    .values()
                    .chain(&p.relationships)
                    .filter(|i| i.origins.iter().any(|x| o.contains(x)))
                    .count()
            };
            let mut parts = vec![format!(
                "{} by rule",
                count(&[Origin::Table, Origin::List, Origin::Sentence])
            )];
            if im.used_model {
                parts.push(format!("{} by the model", count(&[Origin::Model])));
            }
            if !p.matched.is_empty() {
                parts.push(format!("{} matched", p.matched.len()));
            }
            if im.gaps > 0 {
                parts.push(format!("{} gaps in view notes", im.gaps));
            }
            let mut detail = parts.join(" \u{b7} ");
            if let Some(note) = &im.without_model {
                detail = format!("{note}. {detail}");
            } else if p.matched.is_empty() {
                detail.push_str(". Click an item for its source.");
            }
            let weak = p.lowest().is_some_and(|l| l < WEAK);
            (title, detail, weak)
        };
        let mut buttons = vec![("Discard".into(), BarKey::Discard)];
        if weak {
            buttons.push((
                format!("Leave Out Under {:.0}%", WEAK * 100.0),
                BarKey::DropWeak,
            ));
        }
        buttons.push(("Keep".into(), BarKey::Keep));
        self.set_bar(&title, &detail, buttons);
    }

    /// What a concept is in the import under review, if it is proposed.
    pub(super) fn proposed(&self, concept: &ObjectId) -> Option<Proposed> {
        self.ivars()
            .edit
            .borrow()
            .importing
            .as_ref()
            .and_then(|im| im.concepts.get(concept).cloned())
    }

    /// Change the proposal under review: take it off the model, change it,
    /// and put it back. Ends the review if nothing is left.
    fn revise_import(&self, change: impl FnOnce(&mut Proposal)) {
        let ivars = self.ivars();
        let Some(mut im) = ivars.edit.borrow_mut().importing.take() else {
            return;
        };
        ivars.edit.borrow_mut().review = false;
        ivars.canvas.borrow_mut().ghost.clear();
        let undone = {
            let mut doc = ivars.doc.borrow_mut();
            doc.as_mut().map(|d| d.undo(&actor()))
        };
        if let Some(Err(e)) = undone {
            self.alert("The import could not be changed", &e.to_string());
            return;
        }
        change(&mut im.proposal);
        if im.proposal.is_empty() {
            self.show_draft_bar(false);
            self.after_edit(None);
            return;
        }
        self.review_import(im);
    }

    /// Leave a proposed element (and its relationships) or relationship out.
    pub(super) fn leave_out(&self, concept: &ObjectId) -> bool {
        let Some(what) = self.proposed(concept) else {
            return false;
        };
        self.revise_import(|p| match what {
            Proposed::Element(k) => p.without(&[k]),
            Proposed::Relationship(i) => p.without_relationship(i),
        });
        true
    }

    pub(super) fn leave_out_weak(&self) {
        self.revise_import(|p| {
            p.keep_confident(WEAK);
        });
    }

    /// After an import is kept: save and commit if the model is a folder in
    /// Git, and say what happened.
    pub(super) fn kept_import(&self, im: Importing) {
        let ivars = self.ivars();
        let p = &im.proposal;
        let what = format!(
            "{} element{} and {} relationship{} from {}",
            p.draft.elements.len(),
            if p.draft.elements.len() == 1 { "" } else { "s" },
            p.draft.relationships.len(),
            if p.draft.relationships.len() == 1 {
                ""
            } else {
                "s"
            },
            p.source
        );
        let message = format!("Import {what}");
        let result = {
            let mut doc = ivars.doc.borrow_mut();
            let Some(doc) = doc.as_mut() else { return };
            match doc.origin() {
                DocOrigin::Folder(_) => Some(doc.commit(&actor(), &message)),
                _ => None,
            }
        };
        self.show_location();
        let detail = match result {
            Some(Ok(Some(commit))) => format!("Saved and committed as {commit}."),
            Some(Ok(None)) => {
                "Saved. The model folder is not in a Git repository, so nothing was committed."
                    .into()
            }
            Some(Err(e)) => format!("Kept, but not committed: {e}"),
            None => "Save the model to a folder (in a Git repository) to commit it.".into(),
        };
        self.set_bar(
            &format!("Kept {what}"),
            &detail,
            vec![("Close".into(), BarKey::Close)],
        );
    }

    /// `MOTIF_IMPORT=<document>` imports without asking (by rule, or with
    /// the language model too when `MOTIF_IMPORT_AI=1`) and shows the
    /// review; `MOTIF_IMPORT_OUT=<name>` then leaves that element out, and
    /// `MOTIF_IMPORT_KEEP=1` keeps the import.
    pub(super) fn scripted_import(&self) {
        let Ok(path) = std::env::var("MOTIF_IMPORT") else {
            return;
        };
        let ai = std::env::var("MOTIF_IMPORT_AI").is_ok_and(|v| v == "1");
        self.import_path(Path::new(&path), Some(ai));
        if let Some(n) = self.ivars().edit.borrow().importing.as_ref().map(|im| {
            let p = &im.proposal;
            format!(
                "Motif: proposed {} elements, {} relationships; {} matched; notes: {:?}",
                p.draft.elements.len(),
                p.draft.relationships.len(),
                p.matched.len(),
                p.notes
            )
        }) {
            eprintln!("{n}");
        }
        if let Ok(name) = std::env::var("MOTIF_IMPORT_OUT") {
            let id = {
                let e = self.ivars().edit.borrow();
                let doc = self.ivars().doc.borrow();
                e.importing.as_ref().and_then(|im| {
                    let doc = doc.as_ref()?;
                    im.concepts
                        .keys()
                        .find(|id| {
                            doc.model()
                                .get(&actor(), id)
                                .is_ok_and(|c| c.name.eq_ignore_ascii_case(&name))
                        })
                        .cloned()
                })
            };
            match id {
                Some(id) => {
                    self.leave_out(&id);
                }
                None => eprintln!("Motif: MOTIF_IMPORT_OUT: nothing proposed is named {name:?}"),
            }
        }
        if std::env::var("MOTIF_IMPORT_KEEP").is_ok_and(|v| v == "1") {
            self.bar_key(BarKey::Keep);
        }
    }
}
