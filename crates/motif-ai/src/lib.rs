//! Language-model providers for Motif's agents.
//!
//! Agents talk to a neutral [`ChatProvider`]; which model answers is a user
//! choice in [`AiConfig`]: Claude (the default) or an on-premises model served
//! through an OpenAI-compatible API (Ollama, vLLM, LM Studio, llama.cpp).
//! Before any model content is sent, [`may_send`] checks it against the
//! provider's data ceiling, so labelled content never reaches a provider that
//! is not allowed to see it.

pub mod config;
mod keychain;
pub mod presets;
pub mod store;
mod wire;

pub use config::{
    AiConfig, DataCeiling, Hosting, McpServerConfig, McpTransport, Protocol, ProviderConfig,
    SecretRef,
};
pub use keychain::SystemSecrets;
use motif_model::security::SecurityLabel;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
}

/// One turn of conversation in provider-neutral form.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum Part {
    Text {
        text: String,
    },
    ToolCall {
        id: String,
        name: String,
        input: Json,
    },
    ToolResult {
        call_id: String,
        content: String,
        is_error: bool,
    },
    /// A provider-specific block (e.g. Claude's thinking blocks) that must be
    /// passed back unchanged on the next turn to the same provider. Other
    /// providers ignore it.
    Opaque {
        protocol: Protocol,
        raw: Json,
    },
}

impl Message {
    pub fn user(text: impl Into<String>) -> Self {
        Message {
            role: Role::User,
            content: vec![Part::Text { text: text.into() }],
        }
    }

    /// What the model said before, for a conversation sent again.
    pub fn assistant_text(text: impl Into<String>) -> Self {
        Message {
            role: Role::Assistant,
            content: vec![Part::Text { text: text.into() }],
        }
    }
}

/// A tool an agent offers the model (a model query, a change proposal...).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// JSON Schema for the tool's input.
    pub input_schema: Json,
    /// Ask the provider to guarantee the input matches the schema
    /// (Claude's strict tool use). The schema must then set
    /// `additionalProperties: false` and list every property as required.
    /// Callers still validate: other providers ignore the flag.
    #[serde(default)]
    pub strict: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatRequest {
    pub system: String,
    pub messages: Vec<Message>,
    pub tools: Vec<ToolSpec>,
    pub max_tokens: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    EndTurn,
    ToolUse,
    MaxTokens,
    /// The provider declined the request (e.g. a safety classifier).
    Refusal,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatResponse {
    pub content: Vec<Part>,
    pub stop: StopReason,
    pub model: String,
}

impl ChatResponse {
    pub fn text(&self) -> String {
        self.content
            .iter()
            .filter_map(|p| match p {
                Part::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("")
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AiError {
    #[error("provider `{0}` is not configured")]
    UnknownProvider(String),
    #[error("provider `{0}` is disabled")]
    Disabled(String),
    #[error("no API key for provider `{provider}`: {reason}")]
    MissingKey { provider: String, reason: String },
    #[error("provider `{provider}` may not receive this content: {reason}")]
    NotPermitted { provider: String, reason: String },
    #[error("HTTP {status} from `{provider}`: {body}")]
    Http {
        provider: String,
        status: u16,
        body: String,
    },
    #[error("could not reach `{provider}`: {reason}")]
    Transport { provider: String, reason: String },
    #[error("unexpected response from `{provider}`: {reason}")]
    BadResponse { provider: String, reason: String },
}

/// Something that answers chat requests.
pub trait ChatProvider: Send + Sync {
    fn id(&self) -> &str;
    fn hosting(&self) -> Hosting;
    fn send(&self, request: &ChatRequest) -> Result<ChatResponse, AiError>;
}

/// Resolves [`SecretRef`]s. The macOS app supplies a Keychain-backed store;
/// tests and the CLI use [`EnvSecrets`].
pub trait SecretStore: Send + Sync {
    fn resolve(&self, secret: &SecretRef) -> Result<Option<String>, String>;
}

/// A [`SecretStore`] that can also file keys away (the settings window's
/// Keychain store). Only [`SecretRef::Keychain`] items can be written.
pub trait SecretWriter: SecretStore {
    fn store(&self, secret: &SecretRef, value: &str) -> Result<(), String>;
    fn forget(&self, secret: &SecretRef) -> Result<(), String>;
}

/// What a connection check found.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    /// The models the provider serves, as it named them.
    pub models: Vec<String>,
    /// Whether the configured model is among them.
    pub model_found: bool,
}

/// Check a provider can be reached with its key, without spending tokens:
/// list its models and look for the configured one. Works on disabled
/// providers too, so a new one can be tried before it is switched on.
pub fn check(config: &ProviderConfig, secrets: &dyn SecretStore) -> Result<Check, AiError> {
    let key = secrets
        .resolve(&config.api_key)
        .map_err(|reason| AiError::MissingKey {
            provider: config.id.clone(),
            reason,
        })?;
    let models = wire::list_models(config, key.as_deref())?;
    let want = config.model.trim();
    // Ollama names carry a tag (`llama3.3:latest`); accept the bare name.
    let model_found = !want.is_empty()
        && models
            .iter()
            .any(|m| m == want || m.strip_suffix(":latest") == Some(want));
    Ok(Check {
        models,
        model_found,
    })
}

/// Reads environment variables; Keychain references are not available.
#[derive(Clone, Copy, Debug, Default)]
pub struct EnvSecrets;

impl SecretStore for EnvSecrets {
    fn resolve(&self, secret: &SecretRef) -> Result<Option<String>, String> {
        match secret {
            SecretRef::None => Ok(None),
            SecretRef::Env { name } => std::env::var(name)
                .map(Some)
                .map_err(|_| format!("{name} is not set")),
            SecretRef::Keychain { service, account } => {
                // Convenience for development: ANTHROPIC_API_KEY stands in for the
                // default Claude keychain item when no keychain is available.
                if service == "motif.ai" && account == "claude" {
                    if let Ok(k) = std::env::var("ANTHROPIC_API_KEY") {
                        return Ok(Some(k));
                    }
                }
                Err(if service == "motif.ai" && account == "claude" {
                    "set ANTHROPIC_API_KEY, or add the key to the keychain as motif.ai/claude"
                        .to_string()
                } else {
                    format!("keychain item {service}/{account} needs the macOS keychain store")
                })
            }
        }
    }
}

/// Whether content carrying these labels may be sent to a provider.
/// Unlabelled content may go anywhere enabled; labelled content only to a
/// provider whose ceiling allows labels. Comparing a label against the
/// ceiling is the policy layer's job and arrives with the STANAG 4774 crate;
/// until then, any labelled content needs an explicit ceiling.
pub fn may_send(
    provider: &ProviderConfig,
    labels: &[Option<&SecurityLabel>],
) -> Result<(), AiError> {
    if !provider.enabled {
        return Err(AiError::Disabled(provider.id.clone()));
    }
    let labelled = labels.iter().any(|l| l.is_some());
    match (&provider.data_ceiling, labelled) {
        (_, false) => Ok(()),
        (DataCeiling::UnlabelledOnly, true) => Err(AiError::NotPermitted {
            provider: provider.id.clone(),
            reason: "the content carries security labels and this provider accepts unlabelled content only".into(),
        }),
        (DataCeiling::UpTo { .. }, true) => Ok(()),
    }
}

/// Build a provider client from configuration.
pub fn connect(
    config: &ProviderConfig,
    secrets: &dyn SecretStore,
) -> Result<Box<dyn ChatProvider>, AiError> {
    if !config.enabled {
        return Err(AiError::Disabled(config.id.clone()));
    }
    let key = secrets
        .resolve(&config.api_key)
        .map_err(|reason| AiError::MissingKey {
            provider: config.id.clone(),
            reason,
        })?;
    Ok(match config.protocol {
        Protocol::AnthropicMessages => {
            let key = key.ok_or_else(|| AiError::MissingKey {
                provider: config.id.clone(),
                reason: "the Anthropic API needs a key".into(),
            })?;
            Box::new(wire::Anthropic::new(config.clone(), key))
        }
        Protocol::OpenAiChat => Box::new(wire::OpenAiChat::new(config.clone(), key)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_is_the_default_and_the_config_round_trips() {
        let c = AiConfig::default();
        c.validate().unwrap();
        let p = c.default_provider().unwrap();
        assert_eq!(p.id, "claude");
        assert_eq!(p.protocol, Protocol::AnthropicMessages);
        assert_eq!(p.hosting, Hosting::Frontier);
        assert_eq!(p.model, config::CLAUDE_MODEL);
        let json = serde_json::to_string_pretty(&c).unwrap();
        assert_eq!(serde_json::from_str::<AiConfig>(&json).unwrap(), c);
        // Only Claude is usable out of the box; nothing is on-premises yet.
        assert_eq!(c.usable(false).count(), 1);
        assert_eq!(c.usable(true).count(), 0);
    }

    #[test]
    fn config_validation_catches_mistakes() {
        let mut c = AiConfig::default();
        c.providers[1].enabled = true;
        assert_eq!(
            c.validate(),
            Err(config::ConfigError::NoModel("ollama".into()))
        );
        c.providers[1].model = "llama3.3".into();
        c.default_provider = "ollama".into();
        c.validate().unwrap();
        assert_eq!(c.usable(true).count(), 1);
        c.default_provider = "nope".into();
        assert!(c.validate().is_err());
    }

    #[test]
    fn labelled_content_needs_an_explicit_ceiling() {
        let c = AiConfig::default();
        let claude = c.provider("claude").unwrap();
        let label = SecurityLabel {
            policy_id: "NATO".into(),
            classification: Some("RESTRICTED".into()),
            ..Default::default()
        };
        assert!(may_send(claude, &[None, None]).is_ok());
        assert!(matches!(
            may_send(claude, &[None, Some(&label)]),
            Err(AiError::NotPermitted { .. })
        ));
        let mut onprem = c.provider("ollama").unwrap().clone();
        onprem.enabled = true;
        onprem.data_ceiling = DataCeiling::UpTo {
            label: label.clone(),
        };
        assert!(may_send(&onprem, &[Some(&label)]).is_ok());
        onprem.enabled = false;
        assert!(matches!(
            may_send(&onprem, &[None]),
            Err(AiError::Disabled(_))
        ));
    }
}
