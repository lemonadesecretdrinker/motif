//! Motif ▸ Settings… (⌘,): attach language models and MCP servers.
//!
//! Providers are added from patterns grouped by where the model runs: on
//! this Mac, on the organisation's network, or a frontier provider. Claude
//! is set up out of the box and only needs a key. Keys go to the Keychain
//! when Save is pressed; the settings file only says where to find them.
//! When an administrator has installed managed settings, everything is shown
//! read-only.

use super::rect;
use motif_ai::presets::{self, KeyNeed, Placement};
use motif_ai::store::{self, Source};
use motif_ai::{
    AiConfig, Check, DataCeiling, Hosting, McpTransport, Protocol, SecretRef, SecretStore,
    SecretWriter, SystemSecrets,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSBox, NSBoxType, NSButton, NSColor, NSComboBox, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSMenuItem, NSPopUpButton, NSSecureTextField, NSTextAlignment,
    NSTextField, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{ns_string, NSObject, NSObjectProtocol, NSString};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const W: f64 = 640.0;
const H: f64 = 776.0;
const LABEL_X: f64 = 20.0;
const LABEL_W: f64 = 122.0;
const FIELD_X: f64 = 150.0;
const FIELD_W: f64 = 470.0;

type CheckResult = Arc<Mutex<Option<Result<Check, String>>>>;

struct Fields {
    window: Retained<NSWindow>,
    // Language models
    providers: Retained<NSPopUpButton>,
    add: Retained<NSPopUpButton>,
    remove: Retained<NSButton>,
    help: Retained<NSTextField>,
    name: Retained<NSTextField>,
    runs: Retained<NSTextField>,
    protocol: Retained<NSPopUpButton>,
    address: Retained<NSTextField>,
    path: Retained<NSTextField>,
    model: Retained<NSComboBox>,
    key: Retained<NSSecureTextField>,
    data: Retained<NSTextField>,
    enabled: Retained<NSButton>,
    default: Retained<NSButton>,
    check: Retained<NSButton>,
    check_note: Retained<NSTextField>,
    // MCP servers
    servers: Retained<NSPopUpButton>,
    add_server: Retained<NSPopUpButton>,
    remove_server: Retained<NSButton>,
    server_note: Retained<NSTextField>,
    server_name: Retained<NSTextField>,
    target_label: Retained<NSTextField>,
    target: Retained<NSTextField>,
    args_label: Retained<NSTextField>,
    args: Retained<NSTextField>,
    server_key: Retained<NSSecureTextField>,
    server_enabled: Retained<NSButton>,
    // Footer
    footer: Retained<NSTextField>,
    revert: Retained<NSButton>,
    save: Retained<NSButton>,
}

#[derive(Default)]
pub struct SettingsIvars {
    ui: RefCell<Option<Fields>>,
    config: RefCell<AiConfig>,
    source: RefCell<Option<Source>>,
    problem: RefCell<Option<String>>,
    /// Index of the provider on show.
    current: Cell<usize>,
    /// Index of the MCP server on show.
    server: Cell<usize>,
    /// Keys typed but not yet saved, by Keychain account.
    keys: RefCell<HashMap<String, String>>,
    /// Keychain items of removed providers, deleted on Save.
    forgotten: RefCell<Vec<SecretRef>>,
    /// A connection check running in the background.
    checking: RefCell<Option<(String, CheckResult)>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MotifSettingsController"]
    #[ivars = SettingsIvars]
    pub struct SettingsController;

    unsafe impl NSObjectProtocol for SettingsController {}

    impl SettingsController {
        #[unsafe(method(providerChosen:))]
        fn provider_chosen(&self, sender: &NSPopUpButton) {
            self.commit();
            self.ivars().current.set(sender.indexOfSelectedItem().max(0) as usize);
            self.refresh();
        }

        #[unsafe(method(addPreset:))]
        fn add_preset(&self, sender: &NSMenuItem) {
            self.commit();
            let Some(pr) = presets::presets().get(sender.tag() as usize) else {
                return;
            };
            let mut c = self.ivars().config.borrow_mut();
            c.add_from_preset(pr);
            let new = c.providers.len() - 1;
            // Off until it has what it needs; Check or Save switches it on.
            let p = &mut c.providers[new];
            p.enabled = !p.model.is_empty() && !p.base_url.is_empty();
            drop(c);
            self.ivars().current.set(new);
            self.refresh();
            self.note(&format!(
                "Added {}. Fill in the blanks, Check, then Save.",
                pr.name
            ));
        }

        #[unsafe(method(removeProvider:))]
        fn remove_provider(&self, _sender: Option<&AnyObject>) {
            self.commit();
            let ivars = self.ivars();
            let at = ivars.current.get();
            {
                let mut c = ivars.config.borrow_mut();
                if c.providers.len() <= 1 || at >= c.providers.len() {
                    return;
                }
                let gone = c.providers.remove(at);
                if let SecretRef::Keychain { account, .. } = &gone.api_key {
                    ivars.keys.borrow_mut().remove(account);
                }
                ivars.forgotten.borrow_mut().push(gone.api_key);
                if c.default_provider == gone.id {
                    // Hand the default to the first provider that is on.
                    let next = c
                        .providers
                        .iter()
                        .find(|p| p.enabled)
                        .unwrap_or(&c.providers[0])
                        .id
                        .clone();
                    c.default_provider = next;
                }
            }
            ivars.current.set(at.saturating_sub(1));
            self.refresh();
        }

        #[unsafe(method(controlChanged:))]
        fn control_changed(&self, _sender: Option<&AnyObject>) {
            self.commit();
            self.refresh();
        }

        #[unsafe(method(checkConnection:))]
        fn check_connection(&self, _sender: Option<&AnyObject>) {
            self.start_check();
        }

        #[unsafe(method(checkPoll:))]
        fn check_poll(&self, _sender: Option<&AnyObject>) {
            self.poll_check();
        }

        #[unsafe(method(serverChosen:))]
        fn server_chosen(&self, sender: &NSPopUpButton) {
            self.commit();
            self.ivars().server.set(sender.indexOfSelectedItem().max(0) as usize);
            self.refresh();
        }

        #[unsafe(method(addServer:))]
        fn add_server(&self, sender: &NSMenuItem) {
            self.commit();
            let Some(pr) = presets::mcp_presets().get(sender.tag() as usize) else {
                return;
            };
            let mut c = self.ivars().config.borrow_mut();
            let base = match pr.placement {
                Placement::ThisMac => "local-tools",
                Placement::PrivateNetwork => "network-tools",
                Placement::Frontier => "hosted-tools",
            };
            let name = (1..)
                .map(|n| if n == 1 { base.to_string() } else { format!("{base}-{n}") })
                .find(|n| !c.mcp_servers.iter().any(|s| &s.name == n))
                .expect("a free name");
            c.mcp_servers.push(pr.server(&name));
            let at = c.mcp_servers.len() - 1;
            drop(c);
            self.ivars().server.set(at);
            self.refresh();
        }

        #[unsafe(method(removeServer:))]
        fn remove_server(&self, _sender: Option<&AnyObject>) {
            self.commit();
            let ivars = self.ivars();
            let at = ivars.server.get();
            {
                let mut c = ivars.config.borrow_mut();
                if at >= c.mcp_servers.len() {
                    return;
                }
                let gone = c.mcp_servers.remove(at);
                if let McpTransport::Http { api_key, .. } = gone.transport {
                    ivars.forgotten.borrow_mut().push(api_key);
                }
            }
            ivars.server.set(at.saturating_sub(1));
            self.refresh();
        }

        #[unsafe(method(saveSettings:))]
        fn save_settings(&self, _sender: Option<&AnyObject>) {
            self.save();
        }

        #[unsafe(method(revertSettings:))]
        fn revert_settings(&self, _sender: Option<&AnyObject>) {
            self.reload();
            self.refresh();
            self.note("");
        }
    }
);

/// A secret store that answers with a key just typed, if any.
struct Typed(Option<String>);

impl SecretStore for Typed {
    fn resolve(&self, secret: &SecretRef) -> Result<Option<String>, String> {
        match &self.0 {
            Some(k) => Ok(Some(k.clone())),
            None => SystemSecrets.resolve(secret),
        }
    }
}

fn account(secret: &SecretRef) -> Option<&str> {
    match secret {
        SecretRef::Keychain { account, .. } => Some(account),
        _ => None,
    }
}

fn s(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

impl SettingsController {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(SettingsIvars::default());
        unsafe { msg_send![super(this), init] }
    }

    /// Open the window with the settings as saved.
    pub fn show(&self) {
        if self.ivars().ui.borrow().is_none() {
            self.build();
        }
        self.reload();
        self.refresh();
        self.note("");
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.window.makeKeyAndOrderFront(None);
            // Nothing selected until the person clicks a field.
            ui.window.makeFirstResponder(None);
        }
    }

    pub fn window(&self) -> Option<Retained<NSWindow>> {
        self.ivars()
            .ui
            .borrow()
            .as_ref()
            .map(|ui| ui.window.clone())
    }

    /// Show a provider by id (for scripted checks); `1` keeps the default.
    pub fn select(&self, id: &str) {
        let at = self
            .ivars()
            .config
            .borrow()
            .providers
            .iter()
            .position(|p| p.id == id);
        if let Some(at) = at {
            self.ivars().current.set(at);
            self.refresh();
        }
    }

    fn reload(&self) {
        let ivars = self.ivars();
        let loaded = store::load();
        let current = loaded
            .config
            .providers
            .iter()
            .position(|p| p.id == loaded.config.default_provider)
            .unwrap_or(0);
        *ivars.config.borrow_mut() = loaded.config;
        *ivars.source.borrow_mut() = Some(loaded.source);
        *ivars.problem.borrow_mut() = loaded.problem;
        ivars.current.set(current);
        ivars.server.set(0);
        ivars.keys.borrow_mut().clear();
        ivars.forgotten.borrow_mut().clear();
    }

    fn managed(&self) -> bool {
        self.ivars()
            .source
            .borrow()
            .as_ref()
            .is_some_and(Source::is_managed)
    }

    // -----------------------------------------------------------------------
    // Building the window

    fn build(&self) {
        let mtm = self.mtm();
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect(0.0, 0.0, W, H),
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(ns_string!("Motif Settings"));
        let root = window.contentView().expect("a window has a content view");
        let target: &AnyObject = self;

        // Positions are measured from the top of the window.
        let frame = |top: f64, x: f64, w: f64, h: f64| rect(x, H - top - h, w, h);
        let add = |v: &NSView| root.addSubview(v);
        let label = |text: &str, top: f64| {
            let l = NSTextField::labelWithString(&s(text), mtm);
            l.setFrame(frame(top + 3.0, LABEL_X, LABEL_W, 18.0));
            l.setAlignment(NSTextAlignment::Right);
            add(&l);
            l
        };
        let note = |top: f64, x: f64, w: f64, h: f64| {
            let l = NSTextField::wrappingLabelWithString(&s(""), mtm);
            l.setFrame(frame(top, x, w, h));
            l.setFont(Some(&NSFont::systemFontOfSize(11.5)));
            l.setTextColor(Some(&NSColor::secondaryLabelColor()));
            add(&l);
            l
        };
        let heading = |text: &str, top: f64| {
            let l = NSTextField::labelWithString(&s(text), mtm);
            l.setFrame(frame(top, LABEL_X, 400.0, 20.0));
            l.setFont(Some(&NSFont::boldSystemFontOfSize(14.0)));
            add(&l);
        };
        let field = |top: f64, placeholder: &str| {
            let f = NSTextField::initWithFrame(
                NSTextField::alloc(mtm),
                frame(top, FIELD_X, FIELD_W, 24.0),
            );
            f.setPlaceholderString(Some(&s(placeholder)));
            add(&f);
            f
        };
        let secure = |top: f64| {
            let f = NSSecureTextField::initWithFrame(
                NSSecureTextField::alloc(mtm),
                frame(top, FIELD_X, FIELD_W, 24.0),
            );
            add(&f);
            f
        };
        let popup = |top: f64, x: f64, w: f64, pulls: bool, action| {
            let p = NSPopUpButton::initWithFrame_pullsDown(
                NSPopUpButton::alloc(mtm),
                frame(top, x, w, 26.0),
                pulls,
            );
            unsafe {
                p.setTarget(Some(target));
                p.setAction(action);
            }
            if let Some(m) = p.menu() {
                m.setAutoenablesItems(false);
            }
            add(&p);
            p
        };
        let button = |title: &str, top: f64, x: f64, w: f64, action| {
            let b = unsafe {
                NSButton::buttonWithTitle_target_action(&s(title), Some(target), Some(action), mtm)
            };
            b.setFrame(frame(top, x, w, 28.0));
            add(&b);
            b
        };
        let checkbox = |title: &str, top: f64, x: f64, w: f64| {
            let b = unsafe {
                NSButton::checkboxWithTitle_target_action(
                    &s(title),
                    Some(target),
                    Some(sel!(controlChanged:)),
                    mtm,
                )
            };
            b.setFrame(frame(top, x, w, 20.0));
            add(&b);
            b
        };

        // ---- Language models
        heading("Language models", 16.0);
        label("Provider", 48.0);
        let providers = popup(48.0, FIELD_X, 306.0, false, Some(sel!(providerChosen:)));
        let add_menu = popup(48.0, FIELD_X + 310.0, 84.0, true, None);
        if let Some(menu) = add_menu.menu() {
            menu.addItem(&self.menu_item("Add…", None, -1)); // the pull-down's title
            for place in Placement::ALL {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
                let header = self.menu_item(place.label(), None, -1);
                header.setEnabled(false);
                menu.addItem(&header);
                for (i, pr) in presets::presets().iter().enumerate() {
                    if pr.placement == place {
                        let item = self.menu_item(pr.name, Some(sel!(addPreset:)), i as isize);
                        item.setIndentationLevel(1);
                        menu.addItem(&item);
                    }
                }
            }
        }
        let remove = button("Remove", 47.0, FIELD_X + 396.0, 74.0, sel!(removeProvider:));
        let help = note(80.0, FIELD_X, FIELD_W, 50.0);

        label("Name", 138.0);
        let name = field(138.0, "What Motif calls this provider");
        label("Runs", 170.0);
        let runs = NSTextField::labelWithString(&s(""), mtm);
        runs.setFrame(frame(173.0, FIELD_X, FIELD_W, 18.0));
        add(&runs);
        label("API", 198.0);
        let protocol = popup(198.0, FIELD_X, 308.0, false, Some(sel!(controlChanged:)));
        protocol.addItemWithTitle(ns_string!("Anthropic Messages API"));
        protocol.addItemWithTitle(ns_string!("OpenAI-compatible API"));
        label("Address", 232.0);
        let address = field(232.0, "https://");
        label("API path", 264.0);
        let path = field(264.0, "/v1");
        label("Model", 296.0);
        let model =
            NSComboBox::initWithFrame(NSComboBox::alloc(mtm), frame(296.0, FIELD_X, FIELD_W, 26.0));
        model.setCompletes(true);
        model.setPlaceholderString(Some(ns_string!(
            "Choose or type a model; Check lists what the server has"
        )));
        add(&model);
        label("API key", 330.0);
        let key = secure(330.0);
        label("Data allowed", 362.0);
        let data = NSTextField::labelWithString(&s(""), mtm);
        data.setFrame(frame(365.0, FIELD_X, FIELD_W, 18.0));
        add(&data);
        let enabled = checkbox("Switched on", 392.0, FIELD_X, 148.0);
        let default = checkbox(
            "Use when no provider is named (default)",
            392.0,
            FIELD_X + 158.0,
            328.0,
        );
        let check = button(
            "Check Connection",
            420.0,
            FIELD_X - 6.0,
            168.0,
            sel!(checkConnection:),
        );
        let check_note = note(424.0, FIELD_X + 170.0, FIELD_W - 170.0, 48.0);

        let line = NSBox::initWithFrame(
            NSBox::alloc(mtm),
            frame(464.0, LABEL_X, W - 2.0 * LABEL_X, 1.0),
        );
        line.setBoxType(NSBoxType::Separator);
        add(&line);

        // ---- MCP servers
        heading("MCP servers", 478.0);
        label("Server", 510.0);
        let servers = popup(510.0, FIELD_X, 306.0, false, Some(sel!(serverChosen:)));
        let add_server = popup(510.0, FIELD_X + 310.0, 84.0, true, None);
        if let Some(menu) = add_server.menu() {
            menu.addItem(&self.menu_item("Add…", None, -1));
            for (i, pr) in presets::mcp_presets().iter().enumerate() {
                menu.addItem(&self.menu_item(pr.name, Some(sel!(addServer:)), i as isize));
            }
        }
        let remove_server = button("Remove", 509.0, FIELD_X + 396.0, 74.0, sel!(removeServer:));
        let server_note = note(542.0, FIELD_X, FIELD_W, 32.0);
        label("Name", 580.0);
        let server_name = field(580.0, "A short name for these tools");
        let target_label = label("Command", 612.0);
        let target = field(612.0, "The command, or the server's URL");
        let args_label = label("Arguments", 644.0);
        let args = field(644.0, "Separated by spaces");
        let server_key = secure(644.0);
        let server_enabled = checkbox("Switched on", 676.0, FIELD_X, 140.0);

        // ---- Footer
        let footer = note(H - 52.0, LABEL_X, 380.0, 40.0);
        let revert = button("Revert", H - 50.0, W - 216.0, 96.0, sel!(revertSettings:));
        let save = button("Save", H - 50.0, W - 116.0, 96.0, sel!(saveSettings:));
        save.setKeyEquivalent(ns_string!("\r"));

        window.center();
        *self.ivars().ui.borrow_mut() = Some(Fields {
            window,
            providers,
            add: add_menu,
            remove,
            help,
            name,
            runs,
            protocol,
            address,
            path,
            model,
            key,
            data,
            enabled,
            default,
            check,
            check_note,
            servers,
            add_server,
            remove_server,
            server_note,
            server_name,
            target_label,
            target,
            args_label,
            args,
            server_key,
            server_enabled,
            footer,
            revert,
            save,
        });
    }

    fn menu_item(
        &self,
        title: &str,
        action: Option<objc2::runtime::Sel>,
        tag: isize,
    ) -> Retained<NSMenuItem> {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.mtm()),
                &s(title),
                action,
                ns_string!(""),
            )
        };
        if action.is_some() {
            unsafe { item.setTarget(Some(self)) };
        }
        item.setTag(tag);
        item
    }

    // -----------------------------------------------------------------------
    // Showing the settings

    fn refresh(&self) {
        let ivars = self.ivars();
        let ui = ivars.ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let c = ivars.config.borrow();
        let managed = self.managed();
        let mtm = self.mtm();

        // Provider list: default first marked with a star.
        ui.providers.removeAllItems();
        if let Some(menu) = ui.providers.menu() {
            for p in &c.providers {
                let star = if p.id == c.default_provider {
                    "★ "
                } else {
                    ""
                };
                let off = if p.enabled { "" } else { " (off)" };
                let title = format!(
                    "{star}{}{off} · {}",
                    p.display_name,
                    presets::placement(p).short()
                );
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &s(&title),
                        None,
                        ns_string!(""),
                    )
                };
                menu.addItem(&item);
            }
        }
        let at = ivars.current.get().min(c.providers.len().saturating_sub(1));
        ivars.current.set(at);
        ui.providers.selectItemAtIndex(at as isize);

        if let Some(p) = c.providers.get(at) {
            let preset = p.preset.as_deref().and_then(presets::preset);
            let place = presets::placement(p);
            ui.help.setStringValue(&s(preset.map(|pr| pr.help).unwrap_or(
                "A provider set up by hand. Any server speaking the Anthropic Messages API or the OpenAI-compatible chat API works.",
            )));
            ui.name.setStringValue(&s(&p.display_name));
            let runs = match (place, p.hosting) {
                (Placement::ThisMac, _) => "On this Mac. Nothing leaves this computer.".to_string(),
                (Placement::PrivateNetwork, Hosting::Frontier) => {
                    "Through a gateway on your network to a frontier model. Content leaves your organisation.".to_string()
                }
                (Placement::PrivateNetwork, Hosting::OnPremises) => {
                    "On your private network. Data stays inside your organisation.".to_string()
                }
                (_, Hosting::Frontier) => {
                    "By a frontier provider. Model content leaves your network.".to_string()
                }
                (Placement::Frontier, Hosting::OnPremises) => "On premises.".to_string(),
            };
            ui.runs.setStringValue(&s(&runs));
            ui.protocol.selectItemAtIndex(match p.protocol {
                Protocol::AnthropicMessages => 0,
                Protocol::OpenAiChat => 1,
            });
            ui.address.setStringValue(&s(&p.base_url));
            ui.address
                .setPlaceholderString(Some(&s(preset.map(|pr| pr.url_hint).unwrap_or("https://"))));
            ui.path
                .setStringValue(&s(p.api_path.as_deref().unwrap_or("")));
            ui.model.removeAllItems();
            for m in presets::suggested_models(p) {
                let m = s(m);
                unsafe { ui.model.addItemWithObjectValue(&m) };
            }
            ui.model.setStringValue(&s(&p.model));

            // The key: never shown, only whether one is saved.
            let need = preset.map(|pr| pr.key).unwrap_or(KeyNeed::Optional);
            let typed = account(&p.api_key)
                .and_then(|a| ivars.keys.borrow().get(a).cloned())
                .unwrap_or_default();
            ui.key.setStringValue(&s(&typed));
            let (placeholder, editable) = match (&p.api_key, need) {
                (SecretRef::Env { name }, _) => {
                    (format!("Read from the environment variable {name}"), false)
                }
                (SecretRef::None, KeyNeed::None) => ("Not needed".to_string(), false),
                (SecretRef::None, _) => (
                    "Optional: paste a key if the server asks for one".to_string(),
                    true,
                ),
                (k @ SecretRef::Keychain { .. }, _) if SystemSecrets.has(k) => (
                    "Saved in your Keychain. Type to replace it.".to_string(),
                    true,
                ),
                (SecretRef::Keychain { .. }, KeyNeed::Required) => {
                    ("Paste your API key".to_string(), true)
                }
                (SecretRef::Keychain { .. }, _) => (
                    "Optional: paste a key if the server asks for one".to_string(),
                    true,
                ),
            };
            ui.key.setPlaceholderString(Some(&s(&placeholder)));
            ui.key.setEditable(editable && !managed);
            ui.key.setEnabled(editable && !managed);

            ui.data.setStringValue(&s(match &p.data_ceiling {
                DataCeiling::UnlabelledOnly => {
                    "Unlabelled model content only. Labelled (marked) content is never sent."
                }
                DataCeiling::UpTo { .. } => {
                    "Labelled content too, as far as the label policy allows."
                }
            }));
            ui.enabled.setState(if p.enabled {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            let is_default = p.id == c.default_provider;
            ui.default.setState(if is_default {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            // The default stays on; unticking either is undone in `commit`
            // with a note, rather than greying the boxes out.
            ui.enabled.setEnabled(!managed);
            ui.default.setEnabled(!managed);
        }
        ui.remove.setEnabled(!managed && c.providers.len() > 1);

        // MCP servers.
        ui.servers.removeAllItems();
        if let Some(menu) = ui.servers.menu() {
            for m in &c.mcp_servers {
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &s(&format!(
                            "{}{}",
                            m.name,
                            if m.enabled { "" } else { " (off)" }
                        )),
                        None,
                        ns_string!(""),
                    )
                };
                menu.addItem(&item);
            }
        }
        let has_server = !c.mcp_servers.is_empty();
        let si = ivars
            .server
            .get()
            .min(c.mcp_servers.len().saturating_sub(1));
        ivars.server.set(si);
        for v in [&ui.server_name, &ui.target, &ui.args] {
            v.setEnabled(has_server && !managed);
            v.setEditable(has_server && !managed);
        }
        if !has_server {
            ui.servers.addItemWithTitle(ns_string!("None"));
        }
        ui.server_enabled.setEnabled(has_server && !managed);
        ui.remove_server.setEnabled(has_server && !managed);
        ui.servers.setEnabled(has_server);
        match c.mcp_servers.get(si) {
            None => {
                ui.server_note.setStringValue(ns_string!(
                    "None yet. MCP servers give Motif's agents extra tools (search, tickets, data). Add one to set it up."
                ));
                ui.server_name.setStringValue(ns_string!(""));
                ui.target.setStringValue(ns_string!(""));
                ui.args.setStringValue(ns_string!(""));
                ui.args.setHidden(false);
                ui.server_key.setHidden(true);
                ui.server_enabled.setState(NSControlStateValueOff);
            }
            Some(m) => {
                ui.servers.selectItemAtIndex(si as isize);
                ui.server_name.setStringValue(&s(&m.name));
                ui.server_enabled.setState(if m.enabled {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                let where_ = match m.hosting {
                    Hosting::OnPremises => "Inside your organisation.",
                    Hosting::Frontier => {
                        "Hosted outside your network: tool calls and results leave it."
                    }
                };
                match &m.transport {
                    McpTransport::Stdio { command, args } => {
                        ui.server_note.setStringValue(&s(&format!(
                            "Motif starts this server itself and talks to it over stdio. {where_}"
                        )));
                        ui.target_label.setStringValue(ns_string!("Command"));
                        ui.target.setPlaceholderString(Some(ns_string!(
                            "e.g. /usr/local/bin/my-mcp-server"
                        )));
                        ui.target.setStringValue(&s(command));
                        ui.args_label.setStringValue(ns_string!("Arguments"));
                        ui.args.setStringValue(&s(&args.join(" ")));
                        ui.args.setHidden(false);
                        ui.server_key.setHidden(true);
                    }
                    McpTransport::Http { url, api_key } => {
                        ui.server_note
                            .setStringValue(&s(&format!("A streamable-HTTP MCP server. {where_}")));
                        ui.target_label.setStringValue(ns_string!("URL"));
                        ui.target.setPlaceholderString(Some(ns_string!(
                            "https://tools.example.internal/mcp"
                        )));
                        ui.target.setStringValue(&s(url));
                        ui.args_label.setStringValue(ns_string!("Key"));
                        ui.args.setHidden(true);
                        ui.server_key.setHidden(false);
                        let typed = account(api_key)
                            .and_then(|a| ivars.keys.borrow().get(a).cloned())
                            .unwrap_or_default();
                        ui.server_key.setStringValue(&s(&typed));
                        ui.server_key.setPlaceholderString(Some(&s(
                            if SystemSecrets.has(api_key) {
                                "Saved in your Keychain. Type to replace it."
                            } else {
                                "Optional: a key if the server needs one"
                            },
                        )));
                        ui.server_key.setEnabled(!managed);
                    }
                }
            }
        }

        // Read-only when managed.
        for v in [&ui.name, &ui.address, &ui.path] {
            v.setEditable(!managed);
            v.setEnabled(!managed);
        }
        ui.model.setEnabled(!managed);
        ui.protocol.setEnabled(!managed);
        ui.add.setEnabled(!managed);
        ui.add_server.setEnabled(!managed);
        ui.save.setEnabled(!managed);
        ui.revert.setEnabled(!managed);

        let source = ivars.source.borrow();
        let mut footer = match source.as_ref() {
            Some(Source::Managed(p)) => format!(
                "Managed by your organisation ({}). Ask your administrator to change these.",
                p.display()
            ),
            Some(Source::User(p)) => format!("Settings file: {}", p.display()),
            _ => "Claude is set up by default. Paste your key and Save.".to_string(),
        };
        if let Some(problem) = ivars.problem.borrow().as_ref() {
            footer = format!("{problem}\n{footer}");
        }
        ui.footer.setStringValue(&s(&footer));
    }

    fn note(&self, text: &str) {
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.check_note.setStringValue(&s(text));
        }
    }

    /// Read the controls back into the settings being edited.
    fn commit(&self) {
        if self.managed() {
            return;
        }
        let ivars = self.ivars();
        let ui = ivars.ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let mut c = ivars.config.borrow_mut();
        let at = ivars.current.get();
        let mut make_default = None;
        let mut kept_default = false;
        let c_default = c.default_provider.clone();
        if let Some(p) = c.providers.get_mut(at) {
            let name = ui.name.stringValue().to_string();
            if !name.trim().is_empty() {
                p.display_name = name.trim().to_string();
            }
            p.protocol = if ui.protocol.indexOfSelectedItem() == 0 {
                Protocol::AnthropicMessages
            } else {
                Protocol::OpenAiChat
            };
            p.base_url = ui.address.stringValue().to_string().trim().to_string();
            let path = ui.path.stringValue().to_string().trim().to_string();
            p.api_path = (!path.is_empty()).then_some(path);
            p.model = ui.model.stringValue().to_string().trim().to_string();
            p.enabled = ui.enabled.state() == NSControlStateValueOn;
            let key = ui.key.stringValue().to_string().trim().to_string();
            if !key.is_empty() {
                if !matches!(p.api_key, SecretRef::Keychain { .. }) {
                    p.api_key = presets::keychain_ref(&p.id);
                }
                if let Some(a) = account(&p.api_key) {
                    ivars.keys.borrow_mut().insert(a.to_string(), key);
                }
            }
            if ui.default.state() == NSControlStateValueOn {
                p.enabled = true;
                make_default = Some(p.id.clone());
            } else if p.id == c_default {
                p.enabled = true;
                kept_default = true;
            }
        }
        if let Some(id) = make_default {
            c.default_provider = id;
        }
        if kept_default {
            ui.check_note.setStringValue(ns_string!(
                "This is the default, so it stays on. Tick \"default\" on another provider first."
            ));
        }
        let si = ivars.server.get();
        if let Some(m) = c.mcp_servers.get_mut(si) {
            let name = ui.server_name.stringValue().to_string().trim().to_string();
            if !name.is_empty() {
                m.name = name;
            }
            m.enabled = ui.server_enabled.state() == NSControlStateValueOn;
            let target = ui.target.stringValue().to_string().trim().to_string();
            match &mut m.transport {
                McpTransport::Stdio { command, args } => {
                    *command = target;
                    *args = ui
                        .args
                        .stringValue()
                        .to_string()
                        .split_whitespace()
                        .map(str::to_string)
                        .collect();
                }
                McpTransport::Http { url, api_key } => {
                    *url = target;
                    let key = ui.server_key.stringValue().to_string().trim().to_string();
                    if let (false, Some(a)) = (key.is_empty(), account(api_key)) {
                        ivars.keys.borrow_mut().insert(a.to_string(), key);
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Checking a connection

    fn start_check(&self) {
        self.commit();
        let ivars = self.ivars();
        if ivars.checking.borrow().is_some() {
            return;
        }
        let Some(p) = ivars
            .config
            .borrow()
            .providers
            .get(ivars.current.get())
            .cloned()
        else {
            return;
        };
        if p.base_url.is_empty() {
            self.note("Enter the server's address first.");
            return;
        }
        let typed = account(&p.api_key).and_then(|a| ivars.keys.borrow().get(a).cloned());
        let result: CheckResult = Arc::default();
        let out = result.clone();
        let probe = p.clone();
        std::thread::spawn(move || {
            let r = motif_ai::check(&probe, &Typed(typed)).map_err(|e| e.to_string());
            *out.lock().expect("check result") = Some(r);
        });
        *ivars.checking.borrow_mut() = Some((p.id.clone(), result));
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.check.setEnabled(false);
        }
        self.note(&format!("Reaching {}…", p.api_root()));
        self.schedule_poll();
    }

    fn schedule_poll(&self) {
        let none: Option<&AnyObject> = None;
        let delay: f64 = 0.25;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(checkPoll:),
                withObject: none,
                afterDelay: delay
            ];
        }
    }

    fn poll_check(&self) {
        let ivars = self.ivars();
        let done = {
            let checking = ivars.checking.borrow();
            let Some((id, result)) = checking.as_ref() else {
                return;
            };
            let got = result.lock().expect("check result").take();
            got.map(|r| (id.clone(), r))
        };
        let Some((id, result)) = done else {
            self.schedule_poll();
            return;
        };
        *ivars.checking.borrow_mut() = None;
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.check.setEnabled(true);
        }
        let text = match result {
            Err(e) => format!("Could not connect: {e}"),
            Ok(found) => {
                let mut c = ivars.config.borrow_mut();
                let Some(p) = c.providers.iter_mut().find(|p| p.id == id) else {
                    return;
                };
                let models = found.models.len();
                // Pick the first model if none was chosen, and switch on.
                if p.model.is_empty() {
                    if let Some(first) = found.models.first() {
                        p.model = first.clone();
                    }
                }
                if !p.model.is_empty() {
                    p.enabled = true;
                }
                let text = if found.model_found || models == 0 {
                    format!("Connected. {models} models available.")
                } else if p.model == *found.models.first().unwrap_or(&String::new()) {
                    format!("Connected. Chose {} of {models} models.", p.model)
                } else {
                    format!(
                        "Connected, but {} is not among its {models} models.",
                        p.model
                    )
                };
                let model = p.model.clone();
                drop(c);
                self.refresh();
                if let Some(ui) = ivars.ui.borrow().as_ref() {
                    ui.model.removeAllItems();
                    for m in &found.models {
                        let m = s(m);
                        unsafe { ui.model.addItemWithObjectValue(&m) };
                    }
                    ui.model.setStringValue(&s(&model));
                }
                format!("{text} Save to keep it.")
            }
        };
        self.note(&text);
    }

    // -----------------------------------------------------------------------
    // Saving

    fn save(&self) {
        self.commit();
        let ivars = self.ivars();
        let config = ivars.config.borrow().clone();
        if let Err(e) = config.validate() {
            self.note(&format!("Not saved: {e}."));
            return;
        }
        // Keys first, so the saved settings never point at a missing key.
        for p in &config.providers {
            if let Some(a) = account(&p.api_key) {
                if let Some(k) = ivars.keys.borrow().get(a) {
                    if let Err(e) = SystemSecrets.store(&p.api_key, k) {
                        self.note(&format!(
                            "Not saved: the Keychain refused the key for {}: {e}",
                            p.display_name
                        ));
                        return;
                    }
                }
            }
        }
        for m in &config.mcp_servers {
            if let McpTransport::Http { api_key, .. } = &m.transport {
                if let Some(k) = account(api_key).and_then(|a| ivars.keys.borrow().get(a).cloned())
                {
                    if let Err(e) = SystemSecrets.store(api_key, &k) {
                        self.note(&format!(
                            "Not saved: the Keychain refused the key for {}: {e}",
                            m.name
                        ));
                        return;
                    }
                }
            }
        }
        match store::save(&config) {
            Err(e) => self.note(&format!("Not saved: {e}")),
            Ok(_) => {
                // Forget keys of removed providers unless something still uses them.
                let in_use = |k: &SecretRef| {
                    config.providers.iter().any(|p| &p.api_key == k)
                        || config.mcp_servers.iter().any(|m| {
                            matches!(&m.transport, McpTransport::Http { api_key, .. } if api_key == k)
                        })
                };
                for k in ivars.forgotten.borrow().iter() {
                    if !in_use(k) {
                        let _ = SystemSecrets.forget(k);
                    }
                }
                let current = ivars.current.get();
                let server = ivars.server.get();
                self.reload();
                ivars.current.set(current);
                ivars.server.set(server);
                self.refresh();
                self.note("Saved. Motif uses these settings from the next request.");
            }
        }
    }
}
