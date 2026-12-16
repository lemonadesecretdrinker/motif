//! The partner's model work in the window: the front door reads a
//! description into a scope, and "Draft it" writes a section's words for
//! review. Both run on the provider chosen in Settings, in the background;
//! without one, the front door reads the words with plain rules.

use super::edit::KeychainSecrets;
use super::guided::Hit;
use super::{actor, Delegate};
use motif_guide::design::{self, Design};
use motif_guide::partner::{self, Intent};
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, DefinedClass};
use objc2_foundation::NSString;
use std::sync::mpsc::{channel, Receiver};

/// What a background job sends back.
pub enum PartnerMsg {
    Intent(Result<Intent, String>, String),
    Prose(String, Result<String, String>),
}

/// The job running, if any.
#[derive(Default)]
pub struct PartnerJob(pub Option<Receiver<PartnerMsg>>);

/// The provider chosen in Settings, connected, with its name.
fn provider() -> Option<(Box<dyn motif_ai::ChatProvider>, String)> {
    let config = motif_ai::store::load().config;
    let cfg = config.default_provider()?.clone();
    let p = motif_ai::connect(&cfg, &KeychainSecrets).ok()?;
    Some((p, cfg.display_name.clone()))
}

/// The name of the provider chosen in Settings, if it can be called: on,
/// and with its key saved where it needs one.
pub fn provider_name() -> Option<String> {
    provider().map(|(_, name)| name)
}

impl Delegate {
    pub(super) fn partner_hit(&self, hit: Hit) {
        match hit {
            Hit::Suggest => self.suggest_scope(false),
            Hit::DraftProse(section) => self.draft_prose(&section),
            Hit::KeepDraft => {
                let proposal = self.ivars().guide.borrow_mut().proposal.take();
                if let Some((section, text)) = proposal {
                    let command = {
                        let doc = self.ivars().doc.borrow();
                        let Some(doc) = doc.as_ref() else { return };
                        design::section_view(doc.model(), &actor(), &section)
                            .map(|v| design::set_prose(v, &text))
                    };
                    if let Some(c) = command {
                        self.apply_edit(vec![c], None);
                    }
                }
                self.fit_guide();
            }
            Hit::DiscardDraft => {
                self.ivars().guide.borrow_mut().proposal = None;
                self.fit_guide();
            }
            _ => {}
        }
    }

    /// Read the front door's words into a scope. `rules_only` skips the
    /// provider (for snapshots).
    pub(super) fn suggest_scope(&self, rules_only: bool) {
        let text = match self.ivars().gui.borrow().as_ref() {
            Some(g) => g.door_field.stringValue().to_string().trim().to_string(),
            None => return,
        };
        if text.is_empty() || self.ivars().partner_job.borrow().0.is_some() {
            return;
        }
        let ready = if rules_only { None } else { provider() };
        match ready {
            Some((p, name)) => {
                let (catalogue, packs) = {
                    let s = self.ivars().guide.borrow();
                    (s.gallery.catalogue.clone(), s.gallery.packs.clone())
                };
                let (tx, rx) = channel();
                let words = text.clone();
                std::thread::spawn(move || {
                    let r = partner::ask_intent(p.as_ref(), &words, &catalogue, &packs)
                        .map_err(|e| e.to_string());
                    let _ = tx.send(PartnerMsg::Intent(r, words));
                });
                self.ivars().partner_job.borrow_mut().0 = Some(rx);
                self.ivars().guide.borrow_mut().gallery.note =
                    Some(format!("{name} is reading it…"));
                self.fit_guide();
                self.schedule_guide_poll();
            }
            None => {
                let intent = {
                    let s = self.ivars().guide.borrow();
                    partner::guess_intent(&text, &s.gallery.catalogue)
                };
                self.apply_intent(intent, &text, "from the words you used");
            }
        }
    }

    fn apply_intent(&self, intent: Intent, text: &str, how: &str) {
        let card = {
            let mut s = self.ivars().guide.borrow_mut();
            let g = &mut s.gallery;
            // With several scopes chosen, a suggestion joins them.
            if g.chosen.len() > 1 && !g.chosen.contains(&intent.scope) {
                g.choose(&intent.scope);
            } else {
                g.click(&intent.scope);
            }
            if g.packs.iter().any(|p| p.id == intent.scope) {
                g.ticked = intent.triggers.clone();
            }
            g.catalogue
                .scopes
                .iter()
                .find(|c| c.id == intent.scope)
                .map(|c| c.name.clone())
                .unwrap_or_default()
        };
        if let Some(g) = self.ivars().gui.borrow().as_ref() {
            if g.name_field.stringValue().to_string().trim().is_empty() {
                g.name_field
                    .setStringValue(&NSString::from_str(&intent.name));
            }
            if g.brief_field.stringValue().to_string().trim().is_empty() {
                g.brief_field.setStringValue(&NSString::from_str(text));
            }
        }
        let why = if intent.why.is_empty() {
            String::new()
        } else {
            format!(" {}", intent.why)
        };
        self.ivars().guide.borrow_mut().gallery.note = Some(format!(
            "✦ Suggested {card}, {how}, with what to tick.{why} Change anything before you build."
        ));
        self.fit_guide();
    }

    /// Draft section `section`'s words with the provider, for review.
    pub(super) fn draft_prose(&self, section: &str) {
        if self.ivars().partner_job.borrow().0.is_some() {
            return;
        }
        let Some((p, name)) = provider() else {
            self.alert(
                "Choose a model to draft with",
                "Motif drafts with the provider you choose in Settings: one on this Mac, on your network or a frontier model. Nothing is sent until you choose.",
            );
            self.show_settings();
            return;
        };
        let request = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let model = doc.model();
            let a = actor();
            let Some(d) = Design::read(model) else { return };
            let Some((d, pack, _)) = design::locate(&d, section) else {
                return;
            };
            let secs = design::sections(model, &a, &pack, &d);
            partner::prose_request(model, &d, &secs, section).map(|r| (r, d.rules()))
        };
        let Some((request, rules)) = request else {
            return;
        };
        let (tx, rx) = channel();
        let sec = section.to_string();
        std::thread::spawn(move || {
            // The draft keeps to the design's STE words before anyone sees it.
            let r = partner::ask_prose(p.as_ref(), &request)
                .map(|t| rules.simplify(&t))
                .map_err(|e| e.to_string());
            let _ = tx.send(PartnerMsg::Prose(sec, r));
        });
        self.ivars().partner_job.borrow_mut().0 = Some(rx);
        let title = self
            .ivars()
            .guide
            .borrow()
            .section(section)
            .map(|s| s.title.clone())
            .unwrap_or_default();
        {
            let mut s = self.ivars().guide.borrow_mut();
            s.busy = Some(format!("{name} is drafting {title} from its elements…"));
            s.proposal = None;
        }
        self.fit_guide();
        self.schedule_guide_poll();
    }

    pub(super) fn schedule_guide_poll(&self) {
        let none: Option<&AnyObject> = None;
        let delay: f64 = 0.3;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(guidePoll:),
                withObject: none,
                afterDelay: delay
            ];
        }
    }

    pub(super) fn guide_poll(&self) {
        let msg = {
            let job = self.ivars().partner_job.borrow();
            let Some(rx) = job.0.as_ref() else { return };
            match rx.try_recv() {
                Ok(m) => Some(m),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(PartnerMsg::Prose(
                    String::new(),
                    Err("the job stopped".into()),
                )),
            }
        };
        let Some(msg) = msg else {
            self.schedule_guide_poll();
            return;
        };
        self.ivars().partner_job.borrow_mut().0 = None;
        self.ivars().guide.borrow_mut().busy = None;
        match msg {
            PartnerMsg::Intent(Ok(intent), text) => {
                let how = match provider_name() {
                    Some(p) => format!("read by {p}"),
                    None => "from your words".into(),
                };
                self.apply_intent(intent, &text, &how);
            }
            PartnerMsg::Intent(Err(e), text) => {
                // Fall back to the rules, and say why.
                let intent = {
                    let s = self.ivars().guide.borrow();
                    partner::guess_intent(&text, &s.gallery.catalogue)
                };
                self.apply_intent(intent, &text, &format!("from your words ({e})"));
            }
            PartnerMsg::Prose(section, Ok(text)) => {
                self.ivars().guide.borrow_mut().proposal = Some((section, text));
                self.fit_guide();
            }
            PartnerMsg::Prose(_, Err(e)) => {
                self.fit_guide();
                self.alert("The partner could not draft that", &e);
            }
        }
    }
}
