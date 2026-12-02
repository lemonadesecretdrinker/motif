//! Where models come from. A user (or an administrator, through a managed
//! config file) lists providers, picks a default, and lists MCP servers the
//! agents may use. Claude is the default; on-premises servers such as Ollama,
//! vLLM, LM Studio or llama.cpp are added through their OpenAI-compatible API.

use motif_model::security::SecurityLabel;
use serde::{Deserialize, Serialize};

/// Whether a provider runs inside the user's boundary or is a hosted frontier service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hosting {
    /// Hosted by a frontier model company (e.g. Anthropic). Data leaves the network.
    Frontier,
    /// Runs on infrastructure the organisation controls.
    OnPremises,
}

/// The wire protocol a provider speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    /// Anthropic's Messages API (`POST /v1/messages`).
    AnthropicMessages,
    /// The OpenAI-compatible chat completions API (`POST /v1/chat/completions`),
    /// served by Ollama, vLLM, LM Studio, llama.cpp and many hosted services.
    OpenAiChat,
}

/// Where an API key comes from. Keys are never stored in the config file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "from")]
pub enum SecretRef {
    /// No key needed (typical for a local Ollama).
    None,
    /// An environment variable.
    Env { name: String },
    /// A macOS Keychain generic password.
    Keychain { service: String, account: String },
}

/// What data a provider may be sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "allow")]
pub enum DataCeiling {
    /// Only unlabelled model content.
    UnlabelledOnly,
    /// Labelled content too, up to what the label policy permits for this
    /// provider. The policy decision point makes the final call per object.
    UpTo { label: SecurityLabel },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// Stable id used to refer to this provider, e.g. `claude`.
    pub id: String,
    pub display_name: String,
    pub hosting: Hosting,
    pub protocol: Protocol,
    /// Base URL without the API path, e.g. `https://api.anthropic.com`.
    pub base_url: String,
    pub model: String,
    pub api_key: SecretRef,
    pub enabled: bool,
    pub data_ceiling: DataCeiling,
}

/// How Motif reaches an MCP server whose tools agents may use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "transport")]
pub enum McpTransport {
    /// A local process speaking MCP over stdio.
    Stdio { command: String, args: Vec<String> },
    /// A remote server speaking streamable HTTP.
    Http { url: String, api_key: SecretRef },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub name: String,
    pub hosting: Hosting,
    pub transport: McpTransport,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiConfig {
    /// Id of the provider used when none is chosen explicitly.
    pub default_provider: String,
    pub providers: Vec<ProviderConfig>,
    #[serde(default)]
    pub mcp_servers: Vec<McpServerConfig>,
}

pub const CLAUDE_MODEL: &str = "claude-opus-5-5";

impl Default for AiConfig {
    /// Claude first, enabled. A local Ollama entry is included but disabled,
    /// as a template for on-premises use.
    fn default() -> Self {
        AiConfig {
            default_provider: "claude".into(),
            providers: vec![
                ProviderConfig {
                    id: "claude".into(),
                    display_name: "Claude (Anthropic)".into(),
                    hosting: Hosting::Frontier,
                    protocol: Protocol::AnthropicMessages,
                    base_url: "https://api.anthropic.com".into(),
                    model: CLAUDE_MODEL.into(),
                    api_key: SecretRef::Keychain {
                        service: "motif.ai".into(),
                        account: "claude".into(),
                    },
                    enabled: true,
                    data_ceiling: DataCeiling::UnlabelledOnly,
                },
                ProviderConfig {
                    id: "ollama".into(),
                    display_name: "Ollama (this Mac or your network)".into(),
                    hosting: Hosting::OnPremises,
                    protocol: Protocol::OpenAiChat,
                    base_url: "http://localhost:11434".into(),
                    model: String::new(),
                    api_key: SecretRef::None,
                    enabled: false,
                    data_ceiling: DataCeiling::UnlabelledOnly,
                },
            ],
            mcp_servers: vec![],
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ConfigError {
    #[error("default provider `{0}` is not configured")]
    UnknownDefault(String),
    #[error("default provider `{0}` is disabled")]
    DefaultDisabled(String),
    #[error("provider id `{0}` is used more than once")]
    DuplicateId(String),
    #[error("provider `{0}` has no model selected")]
    NoModel(String),
}

impl AiConfig {
    pub fn provider(&self, id: &str) -> Option<&ProviderConfig> {
        self.providers.iter().find(|p| p.id == id)
    }

    pub fn default_provider(&self) -> Option<&ProviderConfig> {
        self.provider(&self.default_provider)
    }

    /// Providers that may be used, optionally limited to on-premises ones
    /// (for air-gapped or classified work).
    pub fn usable(&self, on_premises_only: bool) -> impl Iterator<Item = &ProviderConfig> {
        self.providers
            .iter()
            .filter(move |p| p.enabled && (!on_premises_only || p.hosting == Hosting::OnPremises))
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        for (i, p) in self.providers.iter().enumerate() {
            if self.providers[..i].iter().any(|q| q.id == p.id) {
                return Err(ConfigError::DuplicateId(p.id.clone()));
            }
            if p.enabled && p.model.trim().is_empty() {
                return Err(ConfigError::NoModel(p.id.clone()));
            }
        }
        match self.default_provider() {
            None => Err(ConfigError::UnknownDefault(self.default_provider.clone())),
            Some(p) if !p.enabled => Err(ConfigError::DefaultDisabled(p.id.clone())),
            Some(_) => Ok(()),
        }
    }
}
