//! New pictures for your own pack, drawn by the language model chosen in
//! Settings. Pick an element, describe the picture, look at what the model
//! drew, then keep it: it joins "My pictures" (in ArchiSense's format, so
//! ArchiSense uses it too), typed to the element's type and specialisation,
//! and every element of that kind shows it from then on.

use super::edit::{BarKey, KeychainSecrets};
use super::{actor, pictures, rect, Delegate};
use motif_meta::TypeRef;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, AnyThread, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSImage, NSImageView, NSTextField,
};
use objc2_foundation::{ns_string, NSData, NSString};
use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// What is being drawn, and the drawing under way.
struct Job {
    brief: motif_pack::art::Brief,
    caption: String,
    provider: String,
    rx: Receiver<Result<String, String>>,
}

thread_local! {
    static JOB: RefCell<Option<Job>> = const { RefCell::new(None) };
}

impl Delegate {
    /// Ask for a new picture for the selected element's type.
    pub(super) fn new_picture(&self) {
        if JOB.with(|j| j.borrow().is_some()) {
            return;
        }
        let Some(id) = self.selected_concept() else {
            self.alert(
                "Select an element first",
                "A new picture stands for an element type, and for a specialisation if the element has one. Select an element on the canvas, then choose New Picture\u{2026} again.",
            );
            return;
        };
        let (ty, spec, name, type_name) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let m = doc.model();
            let Ok(c) = m.get(&actor(), &id) else {
                return;
            };
            if m.registry()
                .instantiable(&c.ty, motif_meta::ConceptKind::Element)
                .is_err()
            {
                self.alert(
                    "Pictures stand for elements",
                    "Select an element rather than a relationship.",
                );
                return;
            }
            let type_name = m
                .registry()
                .concept(&c.ty)
                .map(|d| d.name.clone())
                .unwrap_or_else(|_| c.ty.local_name().to_string());
            (
                c.ty.clone(),
                c.specialisation.clone(),
                c.name.clone(),
                type_name,
            )
        };
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        let kind = match &spec {
            Some(s) => format!("{type_name} \u{201c}{s}\u{201d}"),
            None => type_name.clone(),
        };
        alert.setMessageText(&NSString::from_str(&format!("New picture for {kind}")));
        alert.setInformativeText(ns_string!(
            "Describe what it should show. The model chosen in Settings draws it in the house style; you see it before it is kept. Kept pictures go into My pictures and are used for every element of this kind."
        ));
        alert.addButtonWithTitle(ns_string!("Draw"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let field =
            NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(0.0, 0.0, 440.0, 66.0));
        field.setPlaceholderString(Some(ns_string!(
            "For example: a fuel tanker lorry, side on, olive green"
        )));
        field.setStringValue(&NSString::from_str(spec.as_deref().unwrap_or(&name)));
        alert.setAccessoryView(Some(&field));
        alert.window().setInitialFirstResponder(Some(&field));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let description = field.stringValue().to_string().trim().to_string();
        if description.is_empty() {
            return;
        }
        let caption = spec.clone().unwrap_or_else(|| name.clone());
        let brief = motif_pack::art::Brief {
            applies_to: ty,
            specialisation: spec,
            description,
        };
        self.draw_picture(brief, caption);
    }

    /// Send the brief to the default provider in the background.
    fn draw_picture(&self, brief: motif_pack::art::Brief, caption: String) {
        let config = motif_ai::store::load().config;
        let Some(cfg) = config.default_provider().cloned() else {
            self.alert(
                "No AI provider is set up",
                "Choose one in Motif \u{25b8} Settings\u{2026} (\u{2318},): a model on this Mac, on your network or a frontier model. Then try again.",
            );
            self.show_settings();
            return;
        };
        let provider = match motif_ai::connect(&cfg, &KeychainSecrets) {
            Ok(p) => p,
            Err(motif_ai::AiError::MissingKey { .. }) => {
                self.alert(
                    &format!("{} needs an API key", cfg.display_name),
                    "Paste it in Motif \u{25b8} Settings\u{2026} (\u{2318},) and Save. Then try again.",
                );
                self.show_settings();
                return;
            }
            Err(e) => {
                self.alert("Could not reach the AI provider", &e.to_string());
                return;
            }
        };
        let (system, user) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let example = style_example(&self.ivars().images.borrow(), &brief.applies_to);
            motif_pack::art::prompt(&brief, doc.model().registry(), example.as_deref())
        };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let got = provider
                .send(&motif_ai::ChatRequest {
                    system,
                    messages: vec![motif_ai::Message::user(user)],
                    tools: vec![],
                    max_tokens: 4000,
                })
                .map_err(|e| e.to_string())
                .and_then(|r| motif_pack::art::extract(&r.text()).map_err(|e| e.to_string()));
            let _ = tx.send(got);
        });
        self.set_bar(
            &format!(
                "Drawing \u{201c}{}\u{201d}\u{2026}",
                brief.description.chars().take(80).collect::<String>()
            ),
            &format!(
                "{} is drawing the picture. This can take a minute.",
                cfg.display_name
            ),
            vec![],
        );
        JOB.with(|j| {
            *j.borrow_mut() = Some(Job {
                brief,
                caption,
                provider: cfg.display_name.clone(),
                rx,
            })
        });
        self.schedule_art_poll();
    }

    fn schedule_art_poll(&self) {
        let none: Option<&AnyObject> = None;
        let delay: f64 = 0.4;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(artPoll:),
                withObject: none,
                afterDelay: delay
            ];
        }
    }

    /// Check on the drawing; when it is back, show it for keeping.
    pub(super) fn art_poll(&self) {
        let got = JOB.with(|j| match j.borrow().as_ref() {
            None => None,
            Some(job) => match job.rx.try_recv() {
                Err(TryRecvError::Empty) => Some(None),
                Err(TryRecvError::Disconnected) => {
                    Some(Some(Err("the request stopped".to_string())))
                }
                Ok(r) => Some(Some(r)),
            },
        });
        let got = match got {
            None => return,
            Some(None) => {
                self.schedule_art_poll();
                return;
            }
            Some(Some(r)) => r,
        };
        let Some(job) = JOB.with(|j| j.borrow_mut().take()) else {
            return;
        };
        self.show_draft_bar(false);
        match got {
            Err(e) => self.set_bar(
                "Could not draw that picture",
                &e,
                vec![("Close".into(), BarKey::Close)],
            ),
            Ok(svg) => self.review_picture(job, svg),
        }
    }

    /// Show the drawing; keep it, draw again, or let it go.
    fn review_picture(&self, job: Job, svg: String) {
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(ns_string!("Keep this picture?"));
        alert.setInformativeText(&NSString::from_str(&format!(
            "{} drew \u{201c}{}\u{201d}. Keeping it adds it to My pictures, where Motif and ArchiSense both find it.",
            job.provider, job.brief.description
        )));
        alert.addButtonWithTitle(ns_string!("Keep"));
        alert.addButtonWithTitle(ns_string!("Draw Again"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let view =
            NSImageView::initWithFrame(NSImageView::alloc(mtm), rect(0.0, 0.0, 200.0, 200.0));
        let data = NSData::with_bytes(svg.as_bytes());
        if let Some(img) = NSImage::initWithData(NSImage::alloc(), &data) {
            view.setImage(Some(&img));
        }
        alert.setAccessoryView(Some(&view));
        match alert.runModal() {
            r if r == NSAlertFirstButtonReturn => self.keep_picture(&job, &svg),
            r if r == NSAlertSecondButtonReturn => self.draw_picture(job.brief, job.caption),
            _ => {}
        }
    }

    /// Save the drawing into My pictures and draw with it.
    fn keep_picture(&self, job: &Job, svg: &str) {
        let Some(dir) = motif_pack::art::own_pack_dir() else {
            self.alert(
                "Could not find Motif's packs folder",
                "Set MOTIF_PACKS or HOME and try again.",
            );
            return;
        };
        let saved = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            motif_pack::art::add_picture(
                &dir,
                &motif_pack::art::NewPicture {
                    caption: &job.caption,
                    svg: svg.as_bytes(),
                    applies_to: &job.brief.applies_to,
                    specialisation: job.brief.specialisation.as_deref(),
                    affiliation: None,
                    prompt: Some(&job.brief.description),
                },
                doc.model().registry(),
            )
        };
        match saved {
            Err(e) => self.alert("Could not keep the picture", &e.to_string()),
            Ok(file) => {
                self.reload_pictures();
                self.set_bar(
                    "Picture kept",
                    &format!(
                        "Added to My pictures as {file}. Show the view as pictures to see it on the canvas."
                    ),
                    vec![("Close".into(), BarKey::Close)],
                );
            }
        }
    }

    /// Load the packs again (after one changed) and redraw.
    pub(super) fn reload_pictures(&self) {
        let ivars = self.ivars();
        {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let images = pictures::images_for(doc);
            pictures::index(doc.model(), &images);
            *ivars.images.borrow_mut() = images;
        }
        self.after_edit(None);
    }

    /// `MOTIF_ART=<description>` draws a new picture for the selected (or
    /// first) element and shows it for keeping, for checking the flow.
    pub(super) fn scripted_art(&self) {
        let Ok(description) = std::env::var("MOTIF_ART") else {
            return;
        };
        let target = self.selected_concept().or_else(|| {
            let doc = self.ivars().doc.borrow();
            let m = doc.as_ref()?.model();
            let first = m
                .visible(&actor())
                .find(|c| {
                    m.registry()
                        .instantiable(&c.ty, motif_meta::ConceptKind::Element)
                        .is_ok()
                })
                .map(|c| c.id.clone());
            first
        });
        let Some(id) = target else { return };
        let (ty, spec, name) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let Ok(c) = doc.model().get(&actor(), &id) else {
                return;
            };
            (c.ty.clone(), c.specialisation.clone(), c.name.clone())
        };
        let brief = motif_pack::art::Brief {
            applies_to: ty,
            specialisation: spec.clone(),
            description,
        };
        self.draw_picture(brief, spec.unwrap_or(name));
    }
}

/// An Everyday picture for the type, shown to the model as the house style.
fn style_example(images: &motif_pack::Images, ty: &TypeRef) -> Option<String> {
    let rule = images.picture(
        &["everyday".into()],
        &motif_pack::Query {
            ty,
            specialisation: None,
            properties: &[],
            name: "",
        },
    )?;
    images
        .file(rule.pack, rule.file)
        .map(|b| String::from_utf8_lossy(b).to_string())
}
