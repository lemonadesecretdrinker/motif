//! `motif ai`: the language-model provider settings, from the command line.
//! The Mac app's Settings window edits the same file.

use clap::Subcommand;
use motif_ai::presets::{self, Placement};
use motif_ai::{store, AiConfig, SecretRef, SecretWriter, SystemSecrets};

#[derive(Subcommand)]
pub enum AiCommand {
    /// List the provider patterns: on this Mac, on your network, frontier.
    Presets,
    /// Show the providers set up now and where the settings live.
    List,
    /// Add a provider from a pattern (see `motif ai presets`).
    Add {
        preset: String,
        /// Id for the new provider (default: the pattern's id).
        #[arg(long)]
        id: Option<String>,
        /// Server address, e.g. http://gpu-server.internal:11434.
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        model: Option<String>,
        /// Use it when no provider is named.
        #[arg(long)]
        default: bool,
    },
    /// Remove a provider (and its Keychain item).
    Remove { id: String },
    /// Make a provider the default.
    Default { id: String },
    /// Choose the model a provider uses.
    Model { id: String, model: String },
    /// Save a provider's API key in the Keychain, read from standard input.
    Key { id: String },
    /// Reach a provider (the default if none is named) and list its models.
    /// Spends no tokens.
    Check { id: Option<String> },
}

type Result<T> = std::result::Result<T, String>;

pub fn run(cmd: AiCommand) -> Result<()> {
    match cmd {
        AiCommand::Presets => {
            for place in Placement::ALL {
                println!("{}:", place.label());
                for p in presets::presets_in(place) {
                    println!("  {:<15} {}", p.id, p.name);
                }
            }
            println!("\nMCP servers:");
            for m in presets::mcp_presets() {
                println!("  {:<15} {}", m.id, m.name);
            }
            Ok(())
        }
        AiCommand::List => {
            let loaded = store::load();
            match &loaded.source {
                store::Source::Defaults => println!(
                    "built-in defaults (saved to {} on first change)",
                    store::user_path()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "nowhere: HOME is not set".into())
                ),
                store::Source::User(p) => println!("settings: {}", p.display()),
                store::Source::Managed(p) => {
                    println!("settings managed by your organisation: {}", p.display())
                }
            }
            if let Some(problem) = &loaded.problem {
                println!("problem: {problem}");
            }
            let c = &loaded.config;
            for p in &c.providers {
                let key = match &p.api_key {
                    SecretRef::None => "no key".to_string(),
                    k if SystemSecrets.has(k) => "key saved".to_string(),
                    SecretRef::Keychain { .. } => "no key yet".to_string(),
                    SecretRef::Env { name } => format!("key from ${name}"),
                };
                println!(
                    "{} {:<15} {:<16} {:<28} {} [{}{}]",
                    if p.id == c.default_provider { "*" } else { " " },
                    p.id,
                    presets::placement(p).short(),
                    if p.model.is_empty() {
                        "(no model)"
                    } else {
                        &p.model
                    },
                    p.api_root(),
                    key,
                    if p.enabled { "" } else { ", off" },
                );
            }
            Ok(())
        }
        AiCommand::Add {
            preset,
            id,
            url,
            model,
            default,
        } => edit(|c| {
            let pr = presets::preset(&preset)
                .ok_or_else(|| format!("no pattern `{preset}`; see `motif ai presets`"))?;
            let id = c.free_id(id.as_deref().unwrap_or(pr.id));
            let mut p = pr.provider(&id);
            if let Some(u) = url {
                p.base_url = u;
            }
            if let Some(m) = model {
                p.model = m;
            }
            if p.base_url.is_empty() {
                return Err(format!(
                    "`{preset}` needs the server's address, e.g. --url {}",
                    pr.url_hint
                ));
            }
            if p.model.is_empty() {
                // Kept but off until a model is chosen.
                p.enabled = false;
                println!("added `{id}` switched off: choose a model with `motif ai model {id} <model>` (`motif ai check {id}` lists them)");
            } else {
                println!("added `{id}`");
            }
            c.providers.push(p);
            if default {
                c.default_provider = id;
            }
            Ok(())
        }),
        AiCommand::Remove { id } => edit(|c| {
            let at = c
                .providers
                .iter()
                .position(|p| p.id == id)
                .ok_or_else(|| format!("no provider `{id}`"))?;
            if c.default_provider == id {
                return Err(format!(
                    "`{id}` is the default; make another provider the default first"
                ));
            }
            let p = c.providers.remove(at);
            SystemSecrets.forget(&p.api_key)?;
            Ok(())
        }),
        AiCommand::Default { id } => edit(|c| {
            let p = c
                .providers
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| format!("no provider `{id}`"))?;
            p.enabled = true;
            c.default_provider = id;
            Ok(())
        }),
        AiCommand::Model { id, model } => edit(|c| {
            let p = c
                .providers
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| format!("no provider `{id}`"))?;
            p.model = model;
            p.enabled = true;
            Ok(())
        }),
        AiCommand::Key { id } => {
            let mut key = String::new();
            std::io::stdin()
                .read_line(&mut key)
                .map_err(|e| e.to_string())?;
            if key.trim().is_empty() {
                return Err("no key on standard input".into());
            }
            edit(|c| {
                let p = c
                    .providers
                    .iter_mut()
                    .find(|p| p.id == id)
                    .ok_or_else(|| format!("no provider `{id}`"))?;
                // A provider whose key was optional now has one.
                if !matches!(p.api_key, SecretRef::Keychain { .. }) {
                    p.api_key = presets::keychain_ref(&p.id);
                }
                SystemSecrets.store(&p.api_key, &key)?;
                println!("saved the key for `{id}` in the Keychain");
                Ok(())
            })
        }
        AiCommand::Check { id } => {
            let c = store::load().config;
            let p = match &id {
                Some(id) => c.provider(id),
                None => c.default_provider(),
            }
            .ok_or("no such provider")?;
            let found = motif_ai::check(p, &SystemSecrets).map_err(|e| e.to_string())?;
            println!("reached `{}` at {}", p.id, p.api_root());
            for m in &found.models {
                println!("  {m}");
            }
            if !p.model.is_empty() && !found.model_found {
                println!("note: the chosen model `{}` is not in that list", p.model);
            }
            Ok(())
        }
    }
}

/// Change the user's settings and save them.
fn edit(change: impl FnOnce(&mut AiConfig) -> Result<()>) -> Result<()> {
    let loaded = store::load();
    if let store::Source::Managed(p) = &loaded.source {
        return Err(format!(
            "the settings are managed by your organisation ({})",
            p.display()
        ));
    }
    let mut c = loaded.config;
    change(&mut c)?;
    let path = store::save(&c).map_err(|e| e.to_string())?;
    println!("saved {}", path.display());
    Ok(())
}
