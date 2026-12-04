//! HTTP clients for the two supported protocols. Request bodies and response
//! parsing are plain functions so they can be tested without a network.

use crate::{
    AiError, ChatProvider, ChatRequest, ChatResponse, Hosting, Message, Part, Protocol,
    ProviderConfig, Role, StopReason,
};
use serde_json::{json, Value as Json};
use std::time::Duration;

const ANTHROPIC_VERSION: &str = "2026-10-21";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Models that accept server-side refusal fallbacks.
const FALLBACK_MODELS: [&str; 4] = [
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-fable-5",
    "claude-sonnet-5-5",
];

fn agent() -> ureq::Agent {
    // Long timeout: agent turns on large models can run for minutes.
    let builder = ureq::AgentBuilder::new().timeout(Duration::from_secs(600));
    #[cfg(target_os = "macos")]
    let builder = match native_tls::TlsConnector::new() {
        Ok(tls) => builder.tls_connector(std::sync::Arc::new(tls)),
        Err(_) => builder,
    };
    builder.build()
}

fn post(provider: &str, req: ureq::Request, body: &Json) -> Result<Json, AiError> {
    match req.send_json(body) {
        Ok(resp) => resp.into_json::<Json>().map_err(|e| AiError::BadResponse {
            provider: provider.into(),
            reason: e.to_string(),
        }),
        Err(ureq::Error::Status(status, resp)) => Err(AiError::Http {
            provider: provider.into(),
            status,
            body: resp.into_string().unwrap_or_default(),
        }),
        Err(e) => Err(AiError::Transport {
            provider: provider.into(),
            reason: e.to_string(),
        }),
    }
}

/// Ask a provider which models it serves (`GET <api root>/models`). Both
/// the Anthropic API and OpenAI-compatible servers (Ollama, LM Studio,
/// llama.cpp, vLLM...) answer with `{"data": [{"id": ...}, ...]}`. Costs no
/// tokens, so the settings window uses it to check a connection.
pub fn list_models(config: &ProviderConfig, key: Option<&str>) -> Result<Vec<String>, AiError> {
    let provider = config.id.as_str();
    let mut req = agent()
        .get(&format!("{}/models", config.api_root()))
        .timeout(Duration::from_secs(20));
    match (config.protocol, key) {
        (Protocol::AnthropicMessages, Some(k)) => {
            req = req
                .set("x-api-key", k)
                .set("anthropic-version", ANTHROPIC_VERSION)
                .query("limit", "1000");
        }
        (Protocol::AnthropicMessages, None) => {
            req = req.set("anthropic-version", ANTHROPIC_VERSION);
        }
        (Protocol::OpenAiChat, Some(k)) => req = req.set("authorization", &format!("Bearer {k}")),
        (Protocol::OpenAiChat, None) => {}
    }
    let v: Json = match req.call() {
        Ok(resp) => resp.into_json().map_err(|e| AiError::BadResponse {
            provider: provider.into(),
            reason: e.to_string(),
        })?,
        Err(ureq::Error::Status(status, resp)) => {
            return Err(AiError::Http {
                provider: provider.into(),
                status,
                body: resp.into_string().unwrap_or_default(),
            })
        }
        Err(e) => {
            return Err(AiError::Transport {
                provider: provider.into(),
                reason: e.to_string(),
            })
        }
    };
    parse_model_list(provider, &v)
}

pub fn parse_model_list(provider: &str, v: &Json) -> Result<Vec<String>, AiError> {
    let list = v["data"]
        .as_array()
        .or_else(|| v["models"].as_array())
        .ok_or_else(|| AiError::BadResponse {
            provider: provider.into(),
            reason: "no model list in the reply".into(),
        })?;
    let mut ids: Vec<String> = list
        .iter()
        .filter_map(|m| m["id"].as_str().or_else(|| m["name"].as_str()))
        .map(|s| s.trim_start_matches("models/").to_string())
        .collect();
    ids.dedup();
    Ok(ids)
}

// ---------------------------------------------------------------- Anthropic

pub struct Anthropic {
    config: ProviderConfig,
    key: String,
}

impl Anthropic {
    pub fn new(config: ProviderConfig, key: String) -> Self {
        Anthropic { config, key }
    }
}

fn uses_fallbacks(model: &str) -> bool {
    FALLBACK_MODELS
        .iter()
        .any(|m| model == *m || model.starts_with(&format!("{m}-")))
}

pub fn anthropic_body(model: &str, req: &ChatRequest) -> Json {
    let messages: Vec<Json> = req
        .messages
        .iter()
        .map(|m| {
            let content: Vec<Json> = m
                .content
                .iter()
                .filter_map(|p| match p {
                    Part::Text { text } => Some(json!({"type": "text", "text": text})),
                    Part::ToolCall { id, name, input } => {
                        Some(json!({"type": "tool_use", "id": id, "name": name, "input": input}))
                    }
                    Part::ToolResult { call_id, content, is_error } => Some(json!({
                        "type": "tool_result", "tool_use_id": call_id, "content": content, "is_error": is_error
                    })),
                    Part::Opaque { protocol: Protocol::AnthropicMessages, raw } => Some(raw.clone()),
                    Part::Opaque { .. } => None,
                })
                .collect();
            json!({"role": role(m.role), "content": content})
        })
        .collect();
    let mut body = json!({
        "model": model,
        "max_tokens": req.max_tokens,
        "thinking": {"type": "adaptive"},
        "messages": messages,
    });
    if !req.system.is_empty() {
        body["system"] = json!(req.system);
    }
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| {
                let mut tool = json!({"name": t.name, "description": t.description, "input_schema": t.input_schema});
                if t.strict {
                    tool["strict"] = json!(true);
                }
                tool
            })
            .collect();
    }
    if uses_fallbacks(model) {
        body["fallbacks"] = json!("default");
    }
    body
}

pub fn anthropic_parse(provider: &str, v: &Json) -> Result<ChatResponse, AiError> {
    let bad = |reason: &str| AiError::BadResponse {
        provider: provider.into(),
        reason: reason.into(),
    };
    let blocks = v["content"]
        .as_array()
        .ok_or_else(|| bad("no content array"))?;
    let content = blocks
        .iter()
        .map(|b| match b["type"].as_str() {
            Some("text") => Part::Text {
                text: b["text"].as_str().unwrap_or_default().into(),
            },
            Some("tool_use") => Part::ToolCall {
                id: b["id"].as_str().unwrap_or_default().into(),
                name: b["name"].as_str().unwrap_or_default().into(),
                input: b["input"].clone(),
            },
            // Thinking and any future block types go back unchanged.
            _ => Part::Opaque {
                protocol: Protocol::AnthropicMessages,
                raw: b.clone(),
            },
        })
        .collect();
    let stop = match v["stop_reason"].as_str() {
        Some("end_turn") | Some("stop_sequence") => StopReason::EndTurn,
        Some("tool_use") => StopReason::ToolUse,
        Some("max_tokens") => StopReason::MaxTokens,
        Some("refusal") => StopReason::Refusal,
        _ => StopReason::Other,
    };
    Ok(ChatResponse {
        content,
        stop,
        model: v["model"].as_str().unwrap_or_default().into(),
    })
}

impl ChatProvider for Anthropic {
    fn id(&self) -> &str {
        &self.config.id
    }
    fn hosting(&self) -> Hosting {
        self.config.hosting
    }
    fn send(&self, request: &ChatRequest) -> Result<ChatResponse, AiError> {
        let body = anthropic_body(&self.config.model, request);
        let mut req = agent()
            .post(&format!("{}/messages", self.config.api_root()))
            .set("x-api-key", &self.key)
            .set("anthropic-version", ANTHROPIC_VERSION)
            .set("content-type", "application/json");
        if body.get("fallbacks").is_some() {
            req = req.set("anthropic-beta", FALLBACK_BETA);
        }
        anthropic_parse(&self.config.id, &post(&self.config.id, req, &body)?)
    }
}

// ---------------------------------------------------------------- OpenAI-compatible

pub struct OpenAiChat {
    config: ProviderConfig,
    key: Option<String>,
}

impl OpenAiChat {
    pub fn new(config: ProviderConfig, key: Option<String>) -> Self {
        OpenAiChat { config, key }
    }
}

fn role(r: Role) -> &'static str {
    match r {
        Role::User => "user",
        Role::Assistant => "assistant",
    }
}

pub fn openai_body(model: &str, req: &ChatRequest) -> Json {
    let mut messages = Vec::new();
    if !req.system.is_empty() {
        messages.push(json!({"role": "system", "content": req.system}));
    }
    for m in &req.messages {
        let text: String = m
            .content
            .iter()
            .filter_map(|p| match p {
                Part::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("");
        let calls: Vec<Json> = m
            .content
            .iter()
            .filter_map(|p| match p {
                Part::ToolCall { id, name, input } => Some(json!({
                    "id": id, "type": "function",
                    "function": {"name": name, "arguments": input.to_string()}
                })),
                _ => None,
            })
            .collect();
        // Tool results are separate `tool` messages in this protocol.
        for p in &m.content {
            if let Part::ToolResult {
                call_id, content, ..
            } = p
            {
                messages.push(json!({"role": "tool", "tool_call_id": call_id, "content": content}));
            }
        }
        if !text.is_empty() || !calls.is_empty() {
            let mut msg = json!({"role": role(m.role), "content": if text.is_empty() { Json::Null } else { json!(text) }});
            if !calls.is_empty() {
                msg["tool_calls"] = json!(calls);
            }
            messages.push(msg);
        }
    }
    let mut body = json!({"model": model, "max_tokens": req.max_tokens, "messages": messages});
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| {
                json!({"type": "function", "function": {
                    "name": t.name, "description": t.description, "parameters": t.input_schema
                }})
            })
            .collect();
    }
    body
}

pub fn openai_parse(provider: &str, v: &Json) -> Result<ChatResponse, AiError> {
    let choice = &v["choices"][0];
    let msg = choice.get("message").ok_or_else(|| AiError::BadResponse {
        provider: provider.into(),
        reason: "no choices[0].message".into(),
    })?;
    let mut content = Vec::new();
    if let Some(t) = msg["content"].as_str().filter(|t| !t.is_empty()) {
        content.push(Part::Text { text: t.into() });
    }
    for c in msg["tool_calls"].as_array().into_iter().flatten() {
        let args = c["function"]["arguments"].as_str().unwrap_or("{}");
        content.push(Part::ToolCall {
            id: c["id"].as_str().unwrap_or_default().into(),
            name: c["function"]["name"].as_str().unwrap_or_default().into(),
            input: serde_json::from_str(args).unwrap_or(Json::Null),
        });
    }
    let stop = match choice["finish_reason"].as_str() {
        Some("stop") => StopReason::EndTurn,
        Some("tool_calls") => StopReason::ToolUse,
        Some("length") => StopReason::MaxTokens,
        Some("content_filter") => StopReason::Refusal,
        _ => StopReason::Other,
    };
    Ok(ChatResponse {
        content,
        stop,
        model: v["model"].as_str().unwrap_or_default().into(),
    })
}

impl ChatProvider for OpenAiChat {
    fn id(&self) -> &str {
        &self.config.id
    }
    fn hosting(&self) -> Hosting {
        self.config.hosting
    }
    fn send(&self, request: &ChatRequest) -> Result<ChatResponse, AiError> {
        let body = openai_body(&self.config.model, request);
        let mut req = agent()
            .post(&format!("{}/chat/completions", self.config.api_root()))
            .set("content-type", "application/json");
        if let Some(k) = &self.key {
            req = req.set("authorization", &format!("Bearer {k}"));
        }
        openai_parse(&self.config.id, &post(&self.config.id, req, &body)?)
    }
}

impl Message {
    pub fn assistant(content: Vec<Part>) -> Self {
        Message {
            role: Role::Assistant,
            content,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{connect, AiConfig, EnvSecrets, ToolSpec};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    fn request() -> ChatRequest {
        ChatRequest {
            system: "You help architects model.".into(),
            messages: vec![
                Message::user("Which applications use the CRM?"),
                Message::assistant(vec![
                    Part::Opaque {
                        protocol: Protocol::AnthropicMessages,
                        raw: json!({"type": "thinking", "thinking": "", "signature": "sig"}),
                    },
                    Part::ToolCall {
                        id: "c1".into(),
                        name: "query".into(),
                        input: json!({"type": "ApplicationComponent"}),
                    },
                ]),
                Message {
                    role: Role::User,
                    content: vec![Part::ToolResult {
                        call_id: "c1".into(),
                        content: "CRM, Billing".into(),
                        is_error: false,
                    }],
                },
            ],
            tools: vec![ToolSpec {
                name: "query".into(),
                description: "Query the model".into(),
                input_schema: json!({"type": "object", "properties": {"type": {"type": "string"}}, "required": ["type"]}),
                strict: true,
            }],
            max_tokens: 16000,
        }
    }

    #[test]
    fn anthropic_body_matches_the_messages_api() {
        let b = anthropic_body("claude-opus-5-5", &request());
        assert_eq!(b["model"], "claude-opus-5-5");
        assert_eq!(b["thinking"]["type"], "adaptive");
        assert_eq!(b["fallbacks"], "default");
        assert!(b.get("temperature").is_none());
        assert_eq!(b["system"], "You help architects model.");
        // Thinking block replayed unchanged, before the tool call.
        assert_eq!(b["messages"][1]["content"][0]["type"], "thinking");
        assert_eq!(b["messages"][1]["content"][1]["type"], "tool_use");
        assert_eq!(b["messages"][2]["content"][0]["tool_use_id"], "c1");
        assert_eq!(b["tools"][0]["input_schema"]["required"][0], "type");
        assert_eq!(b["tools"][0]["strict"], true);
        assert!(anthropic_body("claude-haiku-5-5", &request())
            .get("fallbacks")
            .is_none());
    }

    #[test]
    fn anthropic_responses_parse_including_refusals() {
        let v = json!({"model": "claude-opus-5-5", "stop_reason": "tool_use", "content": [
            {"type": "thinking", "thinking": "", "signature": "s"},
            {"type": "text", "text": "Let me look."},
            {"type": "tool_use", "id": "t1", "name": "query", "input": {"type": "Node"}}
        ]});
        let r = anthropic_parse("claude", &v).unwrap();
        assert_eq!(r.stop, StopReason::ToolUse);
        assert_eq!(r.text(), "Let me look.");
        assert!(matches!(r.content[0], Part::Opaque { .. }));
        let refused =
            anthropic_parse("claude", &json!({"stop_reason": "refusal", "content": []})).unwrap();
        assert_eq!(refused.stop, StopReason::Refusal);
    }

    #[test]
    fn openai_body_maps_tools_and_drops_claude_only_blocks() {
        let b = openai_body("llama3.3", &request());
        let msgs = b["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[2]["tool_calls"][0]["function"]["name"], "query");
        assert_eq!(
            msgs[2]["tool_calls"][0]["function"]["arguments"],
            "{\"type\":\"ApplicationComponent\"}"
        );
        assert_eq!(msgs[3]["role"], "tool");
        assert_eq!(msgs[3]["tool_call_id"], "c1");
        assert_eq!(b["tools"][0]["function"]["parameters"]["type"], "object");
        assert!(!b.to_string().contains("thinking"));
    }

    /// Serve one canned HTTP response and return the request body it received.
    fn serve_once(response: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut len = 0usize;
            let mut head = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                head.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{}",
                response.len(),
                response
            )
            .unwrap();
            head + &String::from_utf8(body).unwrap()
        });
        (url, handle)
    }

    #[test]
    fn an_on_premises_openai_compatible_server_works_end_to_end() {
        let (url, server) = serve_once(
            r#"{"model":"llama3.3","choices":[{"finish_reason":"stop","message":{"role":"assistant","content":"Two applications."}}]}"#,
        );
        let mut cfg = AiConfig::default();
        let ollama = cfg.providers.iter_mut().find(|p| p.id == "ollama").unwrap();
        ollama.enabled = true;
        ollama.model = "llama3.3".into();
        ollama.base_url = url;
        let provider = connect(ollama, &EnvSecrets).unwrap();
        let reply = provider.send(&request()).unwrap();
        assert_eq!(reply.text(), "Two applications.");
        assert_eq!(reply.stop, StopReason::EndTurn);
        let seen = server.join().unwrap();
        assert!(seen.starts_with("POST /v1/chat/completions"));
        assert!(!seen.to_ascii_lowercase().contains("authorization"));
    }

    #[test]
    fn a_check_lists_models_without_spending_tokens() {
        let (url, server) =
            serve_once(r#"{"object":"list","data":[{"id":"llama3.3:latest"},{"id":"qwen3:8b"}]}"#);
        let mut p = crate::presets::preset("ollama").unwrap().provider("ollama");
        p.base_url = url;
        p.model = "llama3.3".into();
        p.enabled = false; // checking works before the provider is switched on
        let found = crate::check(&p, &EnvSecrets).unwrap();
        assert_eq!(found.models, ["llama3.3:latest", "qwen3:8b"]);
        assert!(found.model_found);
        let seen = server.join().unwrap();
        assert!(seen.starts_with("GET /v1/models"), "{seen}");

        // Gemini-style paths and `models/` prefixes.
        let (url, server) = serve_once(r#"{"data":[{"id":"models/gemini-x"}]}"#);
        let mut g = crate::presets::preset("gemini").unwrap().provider("gemini");
        g.base_url = url;
        g.api_key = crate::SecretRef::Env {
            name: "MOTIF_TEST_GEMINI_KEY".into(),
        };
        std::env::set_var("MOTIF_TEST_GEMINI_KEY", "k1");
        let found = crate::check(&g, &EnvSecrets).unwrap();
        assert_eq!(found.models, ["gemini-x"]);
        assert!(!found.model_found);
        let seen = server.join().unwrap().to_ascii_lowercase();
        assert!(seen.starts_with("get /v1beta/openai/models"), "{seen}");
        assert!(seen.contains("authorization: bearer k1"));
    }

    #[test]
    fn claude_requests_carry_the_right_headers() {
        let (url, server) = serve_once(
            r#"{"model":"claude-opus-5-5","stop_reason":"end_turn","content":[{"type":"text","text":"Hi"}]}"#,
        );
        let mut cfg = AiConfig::default().providers.remove(0);
        cfg.base_url = url;
        cfg.api_key = crate::SecretRef::None;
        let provider = Anthropic::new(cfg, "test-key".into());
        assert_eq!(provider.send(&request()).unwrap().text(), "Hi");
        let seen = server.join().unwrap().to_ascii_lowercase();
        assert!(seen.starts_with("post /v1/messages"));
        assert!(seen.contains("x-api-key: test-key"));
        assert!(seen.contains("anthropic-version: 2026-10-21"));
        assert!(seen.contains("anthropic-beta: server-side-fallback-2026-07-01"));
    }
}
