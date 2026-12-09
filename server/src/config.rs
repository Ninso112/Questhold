// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Configuration from environment variables (a `.env` file is loaded too).
//! All variables are documented in `server/.env.example`.

use std::{env, net::SocketAddr, path::PathBuf, time::Duration};

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: SocketAddr,
    pub database_url: String,
    pub jwt_secret: Vec<u8>,
    pub open_registration: bool,
    /// One-time code for the first account; only accepted while the server has no users.
    pub setup_code: Option<String>,
    /// Read the client IP from X-Forwarded-For (only behind a trusted reverse proxy).
    pub trust_proxy: bool,
    pub min_app_version_code: i64,
    pub ai: AiConfig,
    pub style: StyleConfig,
    /// Firebase service account JSON (content); push is off without it.
    pub fcm_credentials: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProviderKind {
    /// No AI: every quest gets a template story.
    #[default]
    None,
    Anthropic,
    /// Any OpenAI-compatible chat completions endpoint (OpenRouter, Ollama, llama.cpp, vLLM, …).
    OpenAi,
}

/// Whether to ask the model for JSON-schema constrained output.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StructuredOutput {
    /// Use it, and stop using it after the endpoint rejects it once.
    #[default]
    Auto,
    On,
    Off,
}

#[derive(Clone, Debug)]
pub struct AiConfig {
    pub provider: ProviderKind,
    pub api_key: Option<String>,
    pub base_url: String,
    pub model: String,
    /// Image model for portraits (OpenRouter's Images API); `None` keeps uploaded photos.
    pub image_model: Option<String>,
    pub structured_output: StructuredOutput,
    /// Anthropic `output_config.effort`; `None` leaves it out.
    pub effort: Option<String>,
    pub timeout: Duration,
    pub max_retries: u32,
    /// First retry delay; doubles with each retry.
    pub backoff: Duration,
    pub daily_limit_per_party: i64,
    pub daily_limit: i64,
    /// Optional OpenRouter attribution headers.
    pub http_referer: Option<String>,
    pub title: Option<String>,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: ProviderKind::None,
            api_key: None,
            base_url: String::new(),
            model: String::new(),
            image_model: None,
            structured_output: StructuredOutput::Auto,
            effort: None,
            timeout: Duration::from_secs(60),
            max_retries: 2,
            backoff: Duration::from_secs(1),
            daily_limit_per_party: 100,
            daily_limit: 1000,
            http_referer: None,
            title: None,
        }
    }
}

/// Server-wide default narrative style; parties may override it.
#[derive(Clone, Debug)]
pub struct StyleConfig {
    pub preset: String,
    pub custom_instructions: Option<String>,
    /// `append` or `replace`
    pub custom_mode: String,
    /// Extra preset files (`*.toml`) loaded at startup, next to the built-in ones.
    pub dir: Option<PathBuf>,
}

impl Default for StyleConfig {
    fn default() -> Self {
        Self {
            preset: "fantasy-parody".into(),
            custom_instructions: None,
            custom_mode: "append".into(),
            dir: None,
        }
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let var = |name: &str| env::var(name).ok().filter(|v| !v.is_empty());
        let flag =
            |name: &str| var(name).is_some_and(|v| matches!(v.as_str(), "1" | "true" | "yes"));

        let jwt_secret = var("QUESTHOLD_JWT_SECRET").ok_or("QUESTHOLD_JWT_SECRET is required")?;
        if jwt_secret.len() < 32 {
            return Err("QUESTHOLD_JWT_SECRET must be at least 32 characters".into());
        }
        Ok(Self {
            bind: var("QUESTHOLD_BIND")
                .unwrap_or_else(|| "127.0.0.1:8080".into())
                .parse()
                .map_err(|e| format!("QUESTHOLD_BIND: {e}"))?,
            database_url: var("QUESTHOLD_DATABASE_URL")
                .unwrap_or_else(|| "sqlite://questhold.db".into()),
            jwt_secret: jwt_secret.into_bytes(),
            open_registration: flag("QUESTHOLD_OPEN_REGISTRATION"),
            setup_code: var("QUESTHOLD_SETUP_CODE"),
            trust_proxy: flag("QUESTHOLD_TRUST_PROXY"),
            min_app_version_code: var("QUESTHOLD_MIN_APP_VERSION_CODE")
                .map(|v| {
                    v.parse()
                        .map_err(|e| format!("QUESTHOLD_MIN_APP_VERSION_CODE: {e}"))
                })
                .transpose()?
                .unwrap_or(1),
            ai: ai_from_env(&var)?,
            fcm_credentials: match (
                var("QUESTHOLD_FCM_CREDENTIALS_JSON"),
                var("QUESTHOLD_FCM_CREDENTIALS"),
            ) {
                (Some(json), _) => Some(json),
                (None, Some(path)) => Some(
                    std::fs::read_to_string(&path)
                        .map_err(|e| format!("QUESTHOLD_FCM_CREDENTIALS ({path}): {e}"))?,
                ),
                (None, None) => None,
            },
            style: StyleConfig {
                preset: var("QUESTHOLD_STYLE_PRESET").unwrap_or_else(|| "fantasy-parody".into()),
                custom_instructions: var("QUESTHOLD_STYLE_CUSTOM"),
                custom_mode: match var("QUESTHOLD_STYLE_CUSTOM_MODE").as_deref() {
                    None | Some("append") => "append".into(),
                    Some("replace") => "replace".into(),
                    Some(v) => {
                        return Err(format!("QUESTHOLD_STYLE_CUSTOM_MODE: unknown value {v}"));
                    }
                },
                dir: var("QUESTHOLD_STYLES_DIR").map(PathBuf::from),
            },
        })
    }
}

fn ai_from_env(var: &dyn Fn(&str) -> Option<String>) -> Result<AiConfig, String> {
    let number = |name: &str, default: i64| -> Result<i64, String> {
        var(name).map_or(Ok(default), |v| {
            v.parse().map_err(|e| format!("{name}: {e}"))
        })
    };
    let api_key = var("QUESTHOLD_AI_API_KEY");
    let provider = match var("QUESTHOLD_AI_PROVIDER").as_deref() {
        None if api_key.is_some() => ProviderKind::Anthropic,
        None | Some("none") => ProviderKind::None,
        Some("anthropic") => ProviderKind::Anthropic,
        Some("openai") => ProviderKind::OpenAi,
        Some(v) => return Err(format!("QUESTHOLD_AI_PROVIDER: unknown value {v}")),
    };
    let (base_url, model) = match provider {
        ProviderKind::Anthropic => (
            var("QUESTHOLD_AI_BASE_URL").unwrap_or_else(|| "https://api.anthropic.com".into()),
            var("QUESTHOLD_AI_MODEL").unwrap_or_else(|| "claude-haiku-5-5".into()),
        ),
        ProviderKind::OpenAi => (
            var("QUESTHOLD_AI_BASE_URL")
                .ok_or("QUESTHOLD_AI_BASE_URL is required for provider openai")?,
            var("QUESTHOLD_AI_MODEL")
                .ok_or("QUESTHOLD_AI_MODEL is required for provider openai")?,
        ),
        ProviderKind::None => (String::new(), String::new()),
    };
    if provider == ProviderKind::Anthropic && api_key.is_none() {
        return Err("QUESTHOLD_AI_API_KEY is required for provider anthropic".into());
    }
    Ok(AiConfig {
        provider,
        api_key,
        base_url: base_url.trim_end_matches('/').to_owned(),
        model,
        image_model: var("QUESTHOLD_AI_IMAGE_MODEL").filter(|_| provider == ProviderKind::OpenAi),
        structured_output: match var("QUESTHOLD_AI_STRUCTURED_OUTPUT").as_deref() {
            None | Some("auto") => StructuredOutput::Auto,
            Some("on") => StructuredOutput::On,
            Some("off") => StructuredOutput::Off,
            Some(v) => return Err(format!("QUESTHOLD_AI_STRUCTURED_OUTPUT: unknown value {v}")),
        },
        effort: match var("QUESTHOLD_AI_EFFORT") {
            Some(v) if v == "none" => None,
            v => Some(v.unwrap_or_else(|| "low".into())),
        },
        timeout: Duration::from_secs(number("QUESTHOLD_AI_TIMEOUT_SECS", 60)?.max(1) as u64),
        daily_limit_per_party: number("QUESTHOLD_AI_DAILY_LIMIT_PER_PARTY", 100)?,
        daily_limit: number("QUESTHOLD_AI_DAILY_LIMIT", 1000)?,
        http_referer: var("QUESTHOLD_AI_HTTP_REFERER"),
        title: var("QUESTHOLD_AI_TITLE"),
        ..AiConfig::default()
    })
}
