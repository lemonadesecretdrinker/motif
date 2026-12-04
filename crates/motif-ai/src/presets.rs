//! Ready-made patterns for attaching a language model or an MCP server.
//!
//! Each preset fills in everything known about a kind of provider (protocol,
//! address, where its API lives, whether it needs a key, where the data goes)
//! so the user picks one and fills in only what is theirs: a key, a host
//! name, a model. They are grouped by where the model runs:
//!
//! * **This Mac** — a model server on the same computer (Ollama, LM Studio,
//!   llama.cpp, MLX). Nothing leaves the machine.
//! * **Private network** — servers the organisation runs (a GPU box running
//!   Ollama or vLLM, a company AI gateway).
//! * **Frontier** — hosted model companies. Claude is the default.

use crate::config::{
    DataCeiling, Hosting, McpServerConfig, McpTransport, Protocol, ProviderConfig, SecretRef,
    CLAUDE_MODEL, CLAUDE_MODELS,
};
use serde::Serialize;

/// The Keychain service every Motif key is filed under; the account is the
/// provider id (or `mcp:<name>` for an MCP server).
pub const KEYCHAIN_SERVICE: &str = "motif.ai";

/// The Keychain item for a provider's key.
pub fn keychain_ref(provider_id: &str) -> SecretRef {
    SecretRef::Keychain {
        service: KEYCHAIN_SERVICE.into(),
        account: provider_id.to_string(),
    }
}

/// Where a model runs, as the settings window groups them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    ThisMac,
    PrivateNetwork,
    Frontier,
}

impl Placement {
    pub const ALL: [Placement; 3] = [
        Placement::ThisMac,
        Placement::PrivateNetwork,
        Placement::Frontier,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Placement::ThisMac => "On this Mac",
            Placement::PrivateNetwork => "On your private network",
            Placement::Frontier => "Frontier providers",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Placement::ThisMac => "This Mac",
            Placement::PrivateNetwork => "Private network",
            Placement::Frontier => "Frontier",
        }
    }
}

/// Whether a provider needs an API key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyNeed {
    None,
    Optional,
    Required,
}

/// A pattern for one kind of model provider.
#[derive(Clone, Debug, Serialize)]
pub struct Preset {
    /// Also the id of the first provider made from it.
    pub id: &'static str,
    pub name: &'static str,
    pub placement: Placement,
    /// Whether data stays inside the organisation. A gateway that forwards
    /// to a frontier model is still frontier hosting.
    pub hosting: Hosting,
    pub protocol: Protocol,
    /// Empty when the user must supply it (a host on their network).
    pub base_url: &'static str,
    /// Example shown in an empty address field.
    pub url_hint: &'static str,
    /// API path when it is not `/v1`.
    pub api_path: Option<&'static str>,
    pub key: KeyNeed,
    /// Model chosen when the provider is made; empty means "pick one".
    pub model: &'static str,
    /// Models offered in the picker before the server has been asked.
    pub models: &'static [&'static str],
    /// One or two sentences for the settings window.
    pub help: &'static str,
}

impl Preset {
    /// A provider made from this pattern, enabled, with a required key
    /// expected in the Keychain under `motif.ai` / `id`.
    pub fn provider(&self, id: &str) -> ProviderConfig {
        ProviderConfig {
            id: id.to_string(),
            display_name: self.name.to_string(),
            hosting: self.hosting,
            protocol: self.protocol,
            base_url: self.base_url.to_string(),
            api_path: self.api_path.map(str::to_string),
            model: self.model.to_string(),
            // An optional key starts as none; saving one points this at
            // the Keychain (see [`keychain_ref`]).
            api_key: match self.key {
                KeyNeed::None | KeyNeed::Optional => SecretRef::None,
                KeyNeed::Required => keychain_ref(id),
            },
            enabled: true,
            data_ceiling: DataCeiling::UnlabelledOnly,
            preset: Some(self.id.to_string()),
        }
    }
}

const NO_MODELS: &[&str] = &[];

static PRESETS: [Preset; 12] = [
    // ------------------------------------------------------------ Frontier
    Preset {
        id: "claude",
        name: "Claude (Anthropic)",
        placement: Placement::Frontier,
        hosting: Hosting::Frontier,
        protocol: Protocol::AnthropicMessages,
        base_url: "https://api.anthropic.com",
        url_hint: "https://api.anthropic.com",
        api_path: None,
        key: KeyNeed::Required,
        model: CLAUDE_MODEL,
        models: &CLAUDE_MODELS,
        help: "Motif's default. Create an API key in the Claude Console and paste it here; Motif keeps it in your Keychain.",
    },
    Preset {
        id: "openai",
        name: "OpenAI",
        placement: Placement::Frontier,
        hosting: Hosting::Frontier,
        protocol: Protocol::OpenAiChat,
        base_url: "https://api.openai.com",
        url_hint: "https://api.openai.com",
        api_path: None,
        key: KeyNeed::Required,
        model: "",
        models: NO_MODELS,
        help: "Paste an OpenAI API key, then Check to list the models your key can use.",
    },
    Preset {
        id: "gemini",
        name: "Google Gemini",
        placement: Placement::Frontier,
        hosting: Hosting::Frontier,
        protocol: Protocol::OpenAiChat,
        base_url: "https://generativelanguage.googleapis.com",
        url_hint: "https://generativelanguage.googleapis.com",
        api_path: Some("/v1beta/openai"),
        key: KeyNeed::Required,
        model: "",
        models: NO_MODELS,
        help: "Uses Gemini's OpenAI-compatible API. Paste a Gemini API key, then Check to list models.",
    },
    Preset {
        id: "mistral",
        name: "Mistral AI",
        placement: Placement::Frontier,
        hosting: Hosting::Frontier,
        protocol: Protocol::OpenAiChat,
        base_url: "https://api.mistral.ai",
        url_hint: "https://api.mistral.ai",
        api_path: None,
        key: KeyNeed::Required,
        model: "",
        models: NO_MODELS,
        help: "Paste a Mistral API key, then Check to list models.",
    },
    Preset {
        id: "openrouter",
        name: "OpenRouter",
        placement: Placement::Frontier,
        hosting: Hosting::Frontier,
        protocol: Protocol::OpenAiChat,
        base_url: "https://openrouter.ai",
        url_hint: "https://openrouter.ai",
        api_path: Some("/api/v1"),
        key: KeyNeed::Required,
        model: "",
        models: NO_MODELS,
        help: "One key for many hosted models. Model names look like vendor/model.",
    },
    // ------------------------------------------------------------ This Mac
    Preset {
        id: "ollama",
        name: "Ollama (this Mac)",
        placement: Placement::ThisMac,
        hosting: Hosting::OnPremises,
        protocol: Protocol::OpenAiChat,
        base_url: "http://localhost:11434",
        url_hint: "http://localhost:11434",
        api_path: None,
        key: KeyNeed::None,
        model: "",
        models: NO_MODELS,
        help: "Start Ollama and pull a model (ollama pull <model>), then Check to list what is installed. Nothing leaves this Mac.",
    },
    Preset {
        id: "lm-studio",
        name: "LM Studio (this Mac)",
        placement: Placement::ThisMac,
        hosting: Hosting::OnPremises,
        protocol: Protocol::OpenAiChat,
        base_url: "http://localhost:1234",
        url_hint: "http://localhost:1234",
        api_path: None,
        key: KeyNeed::None,
        model: "",
        models: NO_MODELS,
        help: "Load a model in LM Studio and start its local server (Developer tab), then Check. Nothing leaves this Mac.",
    },
    Preset {
        id: "llama-cpp",
        name: "llama.cpp server (this Mac)",
        placement: Placement::ThisMac,
        hosting: Hosting::OnPremises,
        protocol: Protocol::OpenAiChat,
        base_url: "http://localhost:8080",
        url_hint: "http://localhost:8080",
        api_path: None,
        key: KeyNeed::None,
        model: "",
        models: NO_MODELS,
        help: "Run llama-server with a GGUF model (add --jinja for tool use), then Check. Nothing leaves this Mac.",
    },
    Preset {
        id: "mlx",
        name: "MLX server (this Mac)",
        placement: Placement::ThisMac,
        hosting: Hosting::OnPremises,
        protocol: Protocol::OpenAiChat,
        base_url: "http://localhost:8080",
        url_hint: "http://localhost:8080",
        api_path: None,
        key: KeyNeed::None,
        model: "",
        models: NO_MODELS,
        help: "Apple-silicon models through mlx_lm.server. Start it with a model, then Check. Nothing leaves this Mac.",
    },
    // ------------------------------------------------------------ Private network
    Preset {
        id: "ollama-server",
        name: "Ollama on your network",
        placement: Placement::PrivateNetwork,
        hosting: Hosting::OnPremises,
        protocol: Protocol::OpenAiChat,
        base_url: "",
        url_hint: "http://gpu-server.internal:11434",
        api_path: None,
        key: KeyNeed::Optional,
        model: "",
        models: NO_MODELS,
        help: "An Ollama server another machine in your organisation runs. Enter its address; add a key only if a proxy in front of it asks for one.",
    },
    Preset {
        id: "model-server",
        name: "Self-hosted model server (vLLM, TGI, SGLang)",
        placement: Placement::PrivateNetwork,
        hosting: Hosting::OnPremises,
        protocol: Protocol::OpenAiChat,
        base_url: "",
        url_hint: "https://llm.example.internal",
        api_path: None,
        key: KeyNeed::Optional,
        model: "",
        models: NO_MODELS,
        help: "Any server with an OpenAI-compatible API inside your boundary. If your security policy allows labelled content here, raise the data ceiling.",
    },
    Preset {
        id: "claude-gateway",
        name: "Claude via your gateway",
        placement: Placement::PrivateNetwork,
        hosting: Hosting::Frontier,
        protocol: Protocol::AnthropicMessages,
        base_url: "",
        url_hint: "https://ai-gateway.example.internal",
        api_path: None,
        key: KeyNeed::Required,
        model: CLAUDE_MODEL,
        models: &CLAUDE_MODELS,
        help: "A gateway (for example LiteLLM) that serves the Anthropic Messages API and forwards to Claude. For data rules it counts as frontier, because content still reaches the model company.",
    },
];

/// Every provider pattern, frontier first with Claude at the top.
pub fn presets() -> &'static [Preset] {
    &PRESETS
}

pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

/// The patterns for one placement, in display order.
pub fn presets_in(placement: Placement) -> impl Iterator<Item = &'static Preset> {
    PRESETS.iter().filter(move |p| p.placement == placement)
}

/// Where a configured provider runs: from its pattern when it has one,
/// otherwise from its hosting and address.
pub fn placement(p: &ProviderConfig) -> Placement {
    if let Some(pr) = p.preset.as_deref().and_then(preset) {
        return pr.placement;
    }
    match p.hosting {
        Hosting::Frontier => Placement::Frontier,
        Hosting::OnPremises if is_local(&p.base_url) => Placement::ThisMac,
        Hosting::OnPremises => Placement::PrivateNetwork,
    }
}

/// A short label for where a provider runs, as lists show it. A gateway on
/// the private network that forwards to a frontier model says so.
pub fn where_label(p: &ProviderConfig) -> &'static str {
    match (placement(p), p.hosting) {
        (Placement::PrivateNetwork, Hosting::Frontier) => "Private gateway",
        (place, _) => place.short(),
    }
}

fn is_local(url: &str) -> bool {
    let rest = url.split("://").nth(1).unwrap_or(url);
    if rest.starts_with("[::1]") {
        return true;
    }
    let host = rest.split(['/', ':']).next().unwrap_or("");
    matches!(host, "localhost" | "127.0.0.1") || host.ends_with(".localhost")
}

/// Models worth offering for a provider before its server has been asked.
pub fn suggested_models(p: &ProviderConfig) -> &'static [&'static str] {
    match p.preset.as_deref().and_then(preset) {
        Some(pr) => pr.models,
        None if p.protocol == Protocol::AnthropicMessages => &CLAUDE_MODELS,
        None => NO_MODELS,
    }
}

/// A pattern for an MCP server whose tools Motif's agents may use.
#[derive(Clone, Debug, Serialize)]
pub struct McpPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub placement: Placement,
    pub help: &'static str,
}

static MCP_PRESETS: [McpPreset; 3] = [
    McpPreset {
        id: "mcp-local",
        name: "MCP server on this Mac (command)",
        placement: Placement::ThisMac,
        help: "Motif starts the server itself and talks to it over stdio. Enter the command and its arguments.",
    },
    McpPreset {
        id: "mcp-private",
        name: "MCP server on your network (HTTP)",
        placement: Placement::PrivateNetwork,
        help: "A streamable-HTTP MCP server your organisation runs. Enter its URL and a key if it needs one.",
    },
    McpPreset {
        id: "mcp-hosted",
        name: "Hosted MCP server (HTTP)",
        placement: Placement::Frontier,
        help: "A third-party MCP server on the internet. Tool calls and their results leave your network.",
    },
];

pub fn mcp_presets() -> &'static [McpPreset] {
    &MCP_PRESETS
}

impl McpPreset {
    /// A server made from this pattern, switched off until its command or
    /// URL is filled in.
    pub fn server(&self, name: &str) -> McpServerConfig {
        let transport = match self.placement {
            Placement::ThisMac => McpTransport::Stdio {
                command: String::new(),
                args: vec![],
            },
            _ => McpTransport::Http {
                url: String::new(),
                api_key: SecretRef::Keychain {
                    service: KEYCHAIN_SERVICE.into(),
                    account: format!("mcp:{name}"),
                },
            },
        };
        McpServerConfig {
            name: name.to_string(),
            hosting: match self.placement {
                Placement::Frontier => Hosting::Frontier,
                _ => Hosting::OnPremises,
            },
            transport,
            enabled: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AiConfig;

    #[test]
    fn every_preset_makes_a_valid_provider_once_its_blanks_are_filled() {
        for pr in presets() {
            let mut p = pr.provider(pr.id);
            if p.base_url.is_empty() {
                p.base_url = pr.url_hint.to_string();
            }
            if p.model.is_empty() {
                p.model = "some-model".into();
            }
            let c = AiConfig {
                default_provider: p.id.clone(),
                providers: vec![p.clone()],
                mcp_servers: vec![],
            };
            c.validate().unwrap_or_else(|e| panic!("{}: {e}", pr.id));
            assert_eq!(placement(&p), pr.placement, "{}", pr.id);
            // Keys only ever come from the Keychain, never the config file.
            match pr.key {
                KeyNeed::None | KeyNeed::Optional => assert_eq!(p.api_key, SecretRef::None),
                KeyNeed::Required => assert_eq!(p.api_key, keychain_ref(pr.id)),
            }
            // On-premises patterns never say frontier, and vice versa.
            if pr.placement == Placement::ThisMac {
                assert_eq!(pr.hosting, Hosting::OnPremises);
            }
            if pr.placement == Placement::Frontier {
                assert_eq!(pr.hosting, Hosting::Frontier);
            }
        }
    }

    #[test]
    fn claude_heads_the_list_with_the_current_models() {
        let first = &presets()[0];
        assert_eq!(first.id, "claude");
        assert_eq!(first.model, "claude-opus-5-5");
        assert_eq!(
            first.models,
            ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"]
        );
        for place in Placement::ALL {
            assert!(presets_in(place).count() >= 3, "{place:?}");
        }
    }

    #[test]
    fn api_roots_follow_each_service() {
        let root = |id: &str| preset(id).unwrap().provider(id).api_root();
        assert_eq!(root("claude"), "https://api.anthropic.com/v1");
        assert_eq!(
            root("gemini"),
            "https://generativelanguage.googleapis.com/v1beta/openai"
        );
        assert_eq!(root("openrouter"), "https://openrouter.ai/api/v1");
        assert_eq!(root("ollama"), "http://localhost:11434/v1");
    }

    #[test]
    fn adding_a_preset_twice_gives_distinct_ids_and_keychain_items() {
        let mut c = AiConfig::default();
        let a = c.add_from_preset(preset("openai").unwrap());
        let b = c.add_from_preset(preset("openai").unwrap());
        assert_eq!((a.as_str(), b.as_str()), ("openai", "openai-2"));
        let keys: Vec<_> = c
            .providers
            .iter()
            .filter(|p| p.preset.as_deref() == Some("openai"))
            .map(|p| p.api_key.clone())
            .collect();
        assert_ne!(keys[0], keys[1]);
        // The second Ollama pattern on a default config does not clash
        // with the built-in disabled `ollama` entry.
        assert_eq!(c.add_from_preset(preset("ollama").unwrap()), "ollama-2");
    }

    #[test]
    fn unknown_providers_are_placed_by_address() {
        let mut p = preset("model-server").unwrap().provider("x");
        p.preset = None;
        p.base_url = "http://127.0.0.1:9000".into();
        assert_eq!(placement(&p), Placement::ThisMac);
        p.base_url = "https://llm.corp".into();
        assert_eq!(placement(&p), Placement::PrivateNetwork);
    }

    #[test]
    fn mcp_patterns_start_switched_off() {
        for m in mcp_presets() {
            let s = m.server("tools");
            assert!(!s.enabled);
            assert_eq!(
                s.hosting == Hosting::Frontier,
                m.placement == Placement::Frontier
            );
        }
    }
}
