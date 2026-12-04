//! Where the provider settings live.
//!
//! * The user's settings: `~/Library/Application Support/Motif/ai.json` on
//!   macOS (`$XDG_CONFIG_HOME/motif/ai.json` elsewhere), or the file named by
//!   `MOTIF_AI_CONFIG`.
//! * Managed settings: an administrator can place
//!   `/Library/Application Support/Motif/ai.json` (or name one with
//!   `MOTIF_AI_MANAGED`). When present it wins and the settings window shows
//!   it read-only, so an organisation can pin people to its own models.
//!
//! API keys are never in either file: they are [`crate::SecretRef`]s that
//! point at the Keychain or an environment variable.

use crate::config::{AiConfig, ConfigError};
use std::path::{Path, PathBuf};

/// Where the settings in use came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// No settings file yet: the built-in defaults (Claude).
    Defaults,
    User(PathBuf),
    Managed(PathBuf),
}

impl Source {
    pub fn is_managed(&self) -> bool {
        matches!(self, Source::Managed(_))
    }
}

#[derive(Clone, Debug)]
pub struct Loaded {
    pub config: AiConfig,
    pub source: Source,
    /// Something wrong with the file. The config is then the defaults (when
    /// the file could not be read) or the file as written (when it does not
    /// validate), and the settings window shows the problem.
    pub problem: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Invalid(#[from] ConfigError),
    #[error("the settings are managed by your organisation ({0})")]
    Managed(PathBuf),
    #[error("no place to keep settings: HOME is not set")]
    NoHome,
    #[error("could not write {path}: {reason}")]
    Io { path: PathBuf, reason: String },
}

/// The user's settings file.
pub fn user_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("MOTIF_AI_CONFIG") {
        return Some(PathBuf::from(p));
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|h| h.join("Library/Application Support/Motif/ai.json"));
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.map(|h| h.join(".config")))
        .map(|d| d.join("motif/ai.json"))
}

/// The administrator's settings file, if one is installed.
pub fn managed_path() -> Option<PathBuf> {
    let p = match std::env::var_os("MOTIF_AI_MANAGED") {
        Some(p) => PathBuf::from(p),
        None if cfg!(target_os = "macos") => {
            PathBuf::from("/Library/Application Support/Motif/ai.json")
        }
        None => PathBuf::from("/etc/motif/ai.json"),
    };
    p.is_file().then_some(p)
}

/// The settings to use now: managed, else the user's, else the defaults.
pub fn load() -> Loaded {
    if let Some(p) = managed_path() {
        return load_from(&p, Source::Managed(p.clone()));
    }
    match user_path() {
        Some(p) if p.is_file() => load_from(&p, Source::User(p.clone())),
        _ => Loaded {
            config: AiConfig::default(),
            source: Source::Defaults,
            problem: None,
        },
    }
}

fn load_from(path: &Path, source: Source) -> Loaded {
    let parsed = std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<AiConfig>(&text).map_err(|e| e.to_string()));
    match parsed {
        Ok(config) => {
            let problem = config.validate().err().map(|e| e.to_string());
            Loaded {
                config,
                source,
                problem,
            }
        }
        Err(e) => Loaded {
            config: AiConfig::default(),
            source,
            problem: Some(format!("{} could not be read: {e}", path.display())),
        },
    }
}

/// Validate and write the user's settings. Refused while managed settings
/// are installed, since they would hide the change.
pub fn save(config: &AiConfig) -> Result<PathBuf, StoreError> {
    if let Some(p) = managed_path() {
        return Err(StoreError::Managed(p));
    }
    let path = user_path().ok_or(StoreError::NoHome)?;
    save_to(config, &path)?;
    Ok(path)
}

/// Validate and write settings to a given file, atomically.
pub fn save_to(config: &AiConfig, path: &Path) -> Result<(), StoreError> {
    config.validate()?;
    let io = |e: std::io::Error| StoreError::Io {
        path: path.to_path_buf(),
        reason: e.to_string(),
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut text = serde_json::to_string_pretty(config).expect("settings serialise");
    text.push('\n');
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, path).map_err(io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::preset;

    #[test]
    fn settings_round_trip_through_a_file() {
        let dir = std::env::temp_dir().join(format!("motif-ai-store-{}", std::process::id()));
        let path = dir.join("nested/ai.json");
        let mut c = AiConfig::default();
        let id = c.add_from_preset(preset("lm-studio").unwrap());
        c.providers.last_mut().unwrap().model = "qwen3".into();
        c.default_provider = id;
        save_to(&c, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        // No secret values, only where to find them.
        assert!(text.contains("\"from\": \"keychain\""));
        let back = load_from(&path, Source::User(path.clone()));
        assert_eq!(back.config, c);
        assert!(back.problem.is_none());

        // An invalid config is refused on save and reported on load.
        let mut bad = c.clone();
        bad.default_provider = "missing".into();
        assert!(matches!(save_to(&bad, &path), Err(StoreError::Invalid(_))));
        std::fs::write(&path, serde_json::to_string(&bad).unwrap()).unwrap();
        let back = load_from(&path, Source::User(path.clone()));
        assert!(back.problem.unwrap().contains("missing"));

        // An unreadable file falls back to the defaults, with the reason.
        std::fs::write(&path, "{ not json").unwrap();
        let back = load_from(&path, Source::User(path.clone()));
        assert_eq!(back.config, AiConfig::default());
        assert!(back.problem.is_some());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn older_settings_files_without_new_fields_still_load() {
        let old = r#"{
          "default_provider": "claude",
          "providers": [{
            "id": "claude", "display_name": "Claude (Anthropic)", "hosting": "frontier",
            "protocol": "anthropic_messages", "base_url": "https://api.anthropic.com",
            "model": "claude-opus-5-5",
            "api_key": {"from": "keychain", "service": "motif.ai", "account": "claude"},
            "enabled": true, "data_ceiling": {"allow": "unlabelled_only"}
          }]
        }"#;
        let c: AiConfig = serde_json::from_str(old).unwrap();
        c.validate().unwrap();
        assert_eq!(c.providers[0].api_root(), "https://api.anthropic.com/v1");
        assert_eq!(c.providers[0].preset, None);
    }
}
