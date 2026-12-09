// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Text generation behind one interface: Anthropic, any OpenAI-compatible endpoint, or none.
//!
//! [`Ai::generate`] asks for one JSON object, parses it tolerantly, validates it with the caller's
//! check and asks once more with the error if the answer is invalid. Transient failures (timeouts,
//! 429, 5xx) are retried with exponential backoff.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio::sync::Semaphore;

use crate::config::{AiConfig, ProviderKind, StructuredOutput};

/// Anthropic Messages API version sent with every request.
const ANTHROPIC_VERSION: &str = "2026-10-21";
/// Models that accept server-side refusal fallbacks (`fallbacks: "default"`).
const FALLBACK_MODELS: [&str; 5] = [
    "claude-fable-5-2",
    "claude-fable-5-1",
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-5",
];
const MAX_TOKENS: u32 = 4096;
/// Concurrent requests to the provider.
const PARALLEL: usize = 4;

#[derive(Debug, PartialEq, Eq)]
pub enum AiError {
    /// No provider configured.
    Disabled,
    /// Worth retrying: timeout, network error, 429, 5xx.
    Transient(String),
    /// Retrying will not help: bad key, unknown model, refusal, cut-off answer.
    Permanent(String),
    /// The answer did not pass validation, even after asking again.
    Invalid(String),
}

impl std::fmt::Display for AiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disabled => write!(f, "AI disabled"),
            Self::Transient(e) | Self::Permanent(e) | Self::Invalid(e) => write!(f, "{e}"),
        }
    }
}

/// Test double: receives (system, user) and returns the raw model output.
pub type MockFn = Arc<dyn Fn(&str, &str) -> Result<String, AiError> + Send + Sync>;
/// Test double for [`Ai::paint`]: receives the prompt and returns the image.
pub type PaintFn = Arc<dyn Fn(&str) -> Result<Vec<u8>, AiError> + Send + Sync>;

/// Largest painted image the server keeps.
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
/// Image models take longer than text.
const IMAGE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);

pub struct Prompt {
    pub system: String,
    pub user: String,
    /// JSON schema of the expected object (used where structured output is available).
    pub schema: Value,
}

pub struct Ai {
    config: AiConfig,
    client: reqwest::Client,
    mock: Option<MockFn>,
    painter: Option<PaintFn>,
    /// Cleared after an endpoint rejected structured output (mode `auto`).
    structured: AtomicBool,
    permits: Semaphore,
}

impl Ai {
    pub fn new(config: AiConfig) -> Self {
        // reqwest is built without a bundled crypto provider; use ring (no C toolchain needed).
        // ponytail: ring has no post-quantum key exchange; switch to aws-lc-rs once the musl
        // cross builds handle its C code.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .timeout(config.timeout)
            .user_agent(concat!("questhold-server/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("HTTP client");
        Self {
            structured: AtomicBool::new(config.structured_output != StructuredOutput::Off),
            config,
            client,
            mock: None,
            painter: None,
            permits: Semaphore::new(PARALLEL),
        }
    }

    /// A provider that answers with `f` instead of calling an API (tests).
    pub fn mock(config: AiConfig, f: MockFn) -> Self {
        Self {
            mock: Some(f),
            ..Self::new(config)
        }
    }

    /// Paints with `f` instead of calling an image model (tests).
    #[must_use]
    pub fn with_painter(mut self, f: PaintFn) -> Self {
        self.painter = Some(f);
        self
    }

    /// Whether [`Ai::paint`] can work: an image model on the OpenAI-compatible provider.
    pub fn can_paint(&self) -> bool {
        self.painter.is_some()
            || (self.config.provider == ProviderKind::OpenAi && self.config.image_model.is_some())
    }

    /// Paints an image from `prompt` with `photo` as reference (OpenRouter's Images API).
    /// Returns the image and its content type.
    pub async fn paint(
        &self,
        prompt: &str,
        photo: &[u8],
        content_type: &str,
    ) -> Result<(Vec<u8>, &'static str), AiError> {
        let image = match &self.painter {
            Some(f) => f(prompt)?,
            None => self.request_image(prompt, photo, content_type).await?,
        };
        if image.len() > MAX_IMAGE_BYTES {
            return Err(AiError::Permanent("the painted image is too large".into()));
        }
        let kind = image_type(&image)
            .ok_or_else(|| AiError::Permanent("the reply is not a PNG, JPEG or WebP".into()))?;
        Ok((image, kind))
    }

    async fn request_image(
        &self,
        prompt: &str,
        photo: &[u8],
        content_type: &str,
    ) -> Result<Vec<u8>, AiError> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let c = &self.config;
        let model = c.image_model.as_deref().ok_or(AiError::Disabled)?;
        let body = json!({
            "model": model,
            "prompt": prompt,
            "n": 1,
            "aspect_ratio": "1:1",
            "input_references": [{
                "type": "image_url",
                "image_url": { "url": format!("data:{content_type};base64,{}", STANDARD.encode(photo)) },
            }],
        });
        let _permit = self.permits.acquire().await.expect("semaphore open");
        let mut attempt = 0;
        let res = loop {
            let mut req = self
                .client
                .post(format!("{}/images", c.base_url))
                .timeout(IMAGE_TIMEOUT);
            if let Some(key) = &c.api_key {
                req = req.bearer_auth(key);
            }
            if let Some(referer) = &c.http_referer {
                req = req.header("HTTP-Referer", referer);
            }
            if let Some(title) = &c.title {
                req = req.header("X-Title", title);
            }
            match send(req.json(&body)).await {
                Ok(res) => break res,
                Err(Rejected::Other(AiError::Transient(e))) if attempt < c.max_retries => {
                    let delay = c.backoff * 2u32.pow(attempt);
                    tracing::info!(error = %e, ?delay, "image request failed, retrying");
                    tokio::time::sleep(delay).await;
                    attempt += 1;
                }
                Err(Rejected::BadRequest(e)) => return Err(AiError::Permanent(e)),
                Err(Rejected::Other(e)) => return Err(e),
            }
        };
        let item = &res["data"][0];
        if let Some(b64) = item["b64_json"].as_str() {
            let b64 = b64.rsplit_once(',').map_or(b64, |(_, data)| data);
            return STANDARD
                .decode(b64.trim())
                .map_err(|e| AiError::Permanent(format!("unreadable image: {e}")));
        }
        let url = item["url"]
            .as_str()
            .ok_or_else(|| AiError::Permanent("the reply has no image".into()))?;
        let res = self
            .client
            .get(url)
            .timeout(IMAGE_TIMEOUT)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| AiError::Transient(e.to_string()))?;
        Ok(res
            .bytes()
            .await
            .map_err(|e| AiError::Transient(e.to_string()))?
            .to_vec())
    }

    pub fn enabled(&self) -> bool {
        self.mock.is_some() || self.config.provider != ProviderKind::None
    }

    /// Generates one JSON object and validates it; on invalid output asks once more.
    pub async fn generate<T>(
        &self,
        prompt: &Prompt,
        validate: impl Fn(&Value) -> Result<T, String>,
    ) -> Result<T, AiError> {
        if !self.enabled() {
            return Err(AiError::Disabled);
        }
        let _permit = self.permits.acquire().await.expect("semaphore open");
        let mut user = prompt.user.clone();
        for attempt in 0..2 {
            let text = self.request(&prompt.system, &user, &prompt.schema).await?;
            let error = match extract_json(&text) {
                Some(value) => match validate(&value) {
                    Ok(result) => return Ok(result),
                    Err(e) => e,
                },
                None => "the reply is not a JSON object".to_owned(),
            };
            if attempt == 1 {
                return Err(AiError::Invalid(error));
            }
            // A fresh single-turn request (no edited history): the task, the bad reply, the error.
            user = format!(
                "{}\n\nYour previous reply was invalid ({error}):\n<previous_reply>\n{}\n</previous_reply>\n\
                 Reply again with only the corrected JSON object.",
                prompt.user,
                text.replace('<', "‹").replace('>', "›")
            );
        }
        unreachable!()
    }

    /// One logical request with retries; falls back to plain JSON if structured output is rejected.
    async fn request(&self, system: &str, user: &str, schema: &Value) -> Result<String, AiError> {
        if let Some(mock) = &self.mock {
            return mock(system, user);
        }
        let mut attempt = 0;
        loop {
            let structured = self.structured.load(Ordering::Relaxed);
            let result = match self.config.provider {
                ProviderKind::Anthropic => {
                    self.anthropic(system, user, structured.then_some(schema))
                        .await
                }
                ProviderKind::OpenAi => {
                    self.openai(system, user, structured.then_some(schema))
                        .await
                }
                ProviderKind::None => return Err(AiError::Disabled),
            };
            match result {
                Err(Rejected::BadRequest(e))
                    if structured && self.config.structured_output == StructuredOutput::Auto =>
                {
                    tracing::info!(
                        error = %e,
                        "AI endpoint rejected structured output; asking for plain JSON from now on"
                    );
                    self.structured.store(false, Ordering::Relaxed);
                }
                Err(Rejected::BadRequest(e)) => return Err(AiError::Permanent(e)),
                Err(Rejected::Other(AiError::Transient(e)))
                    if attempt < self.config.max_retries =>
                {
                    let delay = self.config.backoff * 2u32.pow(attempt);
                    tracing::info!(error = %e, ?delay, "AI request failed, retrying");
                    tokio::time::sleep(delay).await;
                    attempt += 1;
                }
                Err(Rejected::Other(e)) => return Err(e),
                Ok(text) => return Ok(text),
            }
        }
    }

    async fn anthropic(
        &self,
        system: &str,
        user: &str,
        schema: Option<&Value>,
    ) -> Result<String, Rejected> {
        let c = &self.config;
        let mut body = json!({
            "model": c.model,
            "max_tokens": MAX_TOKENS,
            "system": system,
            "messages": [{ "role": "user", "content": user }],
        });
        if let Some(effort) = &c.effort {
            body["output_config"]["effort"] = json!(effort);
        }
        if let Some(schema) = schema {
            body["output_config"]["format"] = json!({ "type": "json_schema", "schema": schema });
        }
        let mut req = self
            .client
            .post(format!("{}/v1/messages", c.base_url))
            .header("x-api-key", c.api_key.as_deref().unwrap_or_default())
            .header("anthropic-version", ANTHROPIC_VERSION);
        if FALLBACK_MODELS.contains(&c.model.as_str()) {
            // On a safety refusal the API retries on a suitable model within the same call.
            body["fallbacks"] = json!("default");
            req = req.header("anthropic-beta", "server-side-fallback-2026-07-01");
        }
        let res = send(req.json(&body)).await?;
        match res["stop_reason"].as_str() {
            Some("refusal") => return Err(permanent("the model declined the request")),
            Some("max_tokens") => return Err(permanent("the reply was cut off (max_tokens)")),
            _ => {}
        }
        let text: String = res["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect();
        Ok(text)
    }

    async fn openai(
        &self,
        system: &str,
        user: &str,
        schema: Option<&Value>,
    ) -> Result<String, Rejected> {
        let c = &self.config;
        let mut body = json!({
            "model": c.model,
            "max_tokens": MAX_TOKENS,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user },
            ],
        });
        if let Some(schema) = schema {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": { "name": "result", "strict": true, "schema": schema },
            });
        }
        let mut req = self.client.post(format!("{}/chat/completions", c.base_url));
        if let Some(key) = &c.api_key {
            req = req.bearer_auth(key);
        }
        if let Some(referer) = &c.http_referer {
            req = req.header("HTTP-Referer", referer);
        }
        if let Some(title) = &c.title {
            req = req.header("X-Title", title);
        }
        let res = send(req.json(&body)).await?;
        let choice = &res["choices"][0];
        if choice["finish_reason"] == "length" {
            return Err(permanent("the reply was cut off (max_tokens)"));
        }
        Ok(choice["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned())
    }
}

enum Rejected {
    /// HTTP 400: possibly structured output not supported.
    BadRequest(String),
    Other(AiError),
}

fn permanent(e: &str) -> Rejected {
    Rejected::Other(AiError::Permanent(e.to_owned()))
}

async fn send(req: reqwest::RequestBuilder) -> Result<Value, Rejected> {
    let transient = |e: String| Rejected::Other(AiError::Transient(e));
    let res = req.send().await.map_err(|e| transient(e.to_string()))?;
    let status = res.status();
    let body = res.text().await.map_err(|e| transient(e.to_string()))?;
    if status.is_success() {
        return serde_json::from_str(&body)
            .map_err(|e| Rejected::Other(AiError::Permanent(format!("unreadable response: {e}"))));
    }
    let error = format!(
        "HTTP {status}: {}",
        body.chars().take(300).collect::<String>()
    );
    Err(match status {
        StatusCode::BAD_REQUEST => Rejected::BadRequest(error),
        StatusCode::REQUEST_TIMEOUT | StatusCode::CONFLICT | StatusCode::TOO_MANY_REQUESTS => {
            transient(error)
        }
        s if s.is_server_error() || s.as_u16() == 529 => transient(error),
        _ => Rejected::Other(AiError::Permanent(error)),
    })
}

/// The content type of a PNG, JPEG or WebP image, from its first bytes.
pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Finds the JSON object in a reply that may wrap it in prose or code fences.
pub fn extract_json(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str::<Value>(text.get(start..=end)?)
        .ok()
        .filter(Value::is_object)
}

#[cfg(test)]
mod tests {
    use std::{sync::Mutex, time::Duration};

    use super::*;

    fn prompt() -> Prompt {
        Prompt {
            system: "sys".into(),
            user: "task".into(),
            schema: json!({}),
        }
    }

    #[test]
    fn extracts_json_from_fences_and_prose() {
        let v = extract_json("Sure!\n```json\n{\"a\": {\"b\": 1}}\n```").unwrap();
        assert_eq!(v["a"]["b"], 1);
        assert!(extract_json("no json here").is_none());
        assert!(extract_json("[1, 2]").is_none());
        assert!(extract_json("{broken").is_none());
    }

    #[tokio::test]
    async fn asks_again_once_with_the_error() {
        let calls = Arc::new(Mutex::new(vec![]));
        let seen = calls.clone();
        let ai = Ai::mock(
            AiConfig::default(),
            Arc::new(move |_, user| {
                seen.lock().unwrap().push(user.to_owned());
                Ok(if seen.lock().unwrap().len() == 1 {
                    "{\"n\": \"x\"}"
                } else {
                    "{\"n\": 2}"
                }
                .into())
            }),
        );
        let n = ai
            .generate(&prompt(), |v| {
                v["n"].as_i64().ok_or("n must be an integer".to_owned())
            })
            .await;
        assert_eq!(n, Ok(2));
        {
            let calls = calls.lock().unwrap();
            assert!(calls[1].starts_with("task") && calls[1].contains("n must be an integer"));
        }

        let bad = Ai::mock(AiConfig::default(), Arc::new(|_, _| Ok("nope".into())));
        let err = bad.generate(&prompt(), |_| Ok(())).await;
        assert!(matches!(err, Err(AiError::Invalid(_))));
        let off = Ai::new(AiConfig::default());
        assert_eq!(
            off.generate(&prompt(), |_| Ok(())).await,
            Err(AiError::Disabled)
        );
    }

    /// Starts a fake endpoint at `path` that answers with `responses` in order and records
    /// each request's headers of interest and body.
    async fn fake_endpoint(
        path: &str,
        responses: Vec<(u16, Value)>,
    ) -> (String, Arc<Mutex<Vec<Value>>>) {
        use axum::{Json, Router, extract::State, http::StatusCode, routing::post};
        type Shared = (Arc<Mutex<Vec<(u16, Value)>>>, Arc<Mutex<Vec<Value>>>);
        let requests = Arc::new(Mutex::new(vec![]));
        let state: Shared = (Arc::new(Mutex::new(responses)), requests.clone());
        let app = Router::new()
            .route(
                path,
                post(
                    |State((responses, requests)): State<Shared>,
                     headers: axum::http::HeaderMap,
                     Json(mut body): Json<Value>| async move {
                        for name in [
                            "x-api-key",
                            "anthropic-version",
                            "anthropic-beta",
                            "authorization",
                            "x-title",
                        ] {
                            body["_headers"][name] =
                                json!(headers.get(name).map(|v| v.to_str().unwrap()));
                        }
                        requests.lock().unwrap().push(body);
                        let (status, body) = responses.lock().unwrap().remove(0);
                        (StatusCode::from_u16(status).unwrap(), Json(body))
                    },
                ),
            )
            .with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (url, requests)
    }

    #[tokio::test]
    async fn openai_retries_and_drops_unsupported_structured_output() {
        let ok = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": "{\"n\": 1}" } }] });
        let (url, requests) = fake_endpoint(
            "/chat/completions",
            vec![
                (503, json!({})),
                (400, json!({ "error": "response_format not supported" })),
                (200, ok.clone()),
                (200, ok),
            ],
        )
        .await;
        let config = AiConfig {
            provider: ProviderKind::OpenAi,
            base_url: url,
            model: "local".into(),
            api_key: Some("k".into()),
            title: Some("Questhold".into()),
            backoff: Duration::from_millis(1),
            ..AiConfig::default()
        };
        let ai = Ai::new(config);
        let n = |v: &Value| v["n"].as_i64().ok_or("n".to_owned());
        assert_eq!(ai.generate(&prompt(), n).await, Ok(1));
        assert_eq!(ai.generate(&prompt(), n).await, Ok(1));
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        assert!(
            requests[0]["response_format"].is_object()
                && requests[1]["response_format"].is_object()
        );
        assert!(
            requests[2]["response_format"].is_null() && requests[3]["response_format"].is_null()
        );
        assert_eq!(requests[0]["messages"][0]["role"], "system");
        assert_eq!(requests[0]["_headers"]["authorization"], "Bearer k");
        assert_eq!(requests[0]["_headers"]["x-title"], "Questhold");
    }

    #[tokio::test]
    async fn paints_through_the_images_api() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        let (url, requests) = fake_endpoint(
            "/images",
            vec![
                (503, json!({})),
                (
                    200,
                    json!({ "data": [{ "b64_json": STANDARD.encode(&png) }] }),
                ),
                (200, json!({ "data": [{ "b64_json": "not an image" }] })),
            ],
        )
        .await;
        let config = AiConfig {
            provider: ProviderKind::OpenAi,
            base_url: url,
            model: "text".into(),
            image_model: Some("painter".into()),
            api_key: Some("k".into()),
            backoff: Duration::from_millis(1),
            ..AiConfig::default()
        };
        let ai = Ai::new(config);
        assert!(ai.can_paint());
        let photo = [0xFF, 0xD8, 0xFF, 1];
        assert_eq!(
            ai.paint("a hero", &photo, "image/jpeg").await,
            Ok((png, "image/png"))
        );
        assert!(ai.paint("a hero", &photo, "image/jpeg").await.is_err());
        let requests = requests.lock().unwrap();
        assert_eq!(requests[1]["model"], "painter");
        assert_eq!(requests[1]["prompt"], "a hero");
        assert_eq!(
            requests[1]["input_references"][0]["image_url"]["url"],
            "data:image/jpeg;base64,/9j/AQ=="
        );
        assert_eq!(requests[1]["_headers"]["authorization"], "Bearer k");
        assert!(!Ai::new(AiConfig::default()).can_paint());
    }

    #[tokio::test]
    async fn anthropic_request_shape_and_refusal() {
        let text = |t: &str| json!({ "stop_reason": "end_turn", "content": [{ "type": "thinking", "thinking": "" }, { "type": "text", "text": t }] });
        let (url, requests) = fake_endpoint(
            "/v1/messages",
            vec![
                (200, text("{\"n\": 3}")),
                (200, json!({ "stop_reason": "refusal", "content": [] })),
            ],
        )
        .await;
        let ai = Ai::new(AiConfig {
            provider: ProviderKind::Anthropic,
            base_url: url,
            model: "claude-opus-5-5".into(),
            api_key: Some("sk-test".into()),
            effort: Some("low".into()),
            ..AiConfig::default()
        });
        let n = |v: &Value| v["n"].as_i64().ok_or("n".to_owned());
        assert_eq!(ai.generate(&prompt(), n).await, Ok(3));
        assert!(matches!(
            ai.generate(&prompt(), n).await,
            Err(AiError::Permanent(_))
        ));
        let requests = requests.lock().unwrap();
        let r = &requests[0];
        assert_eq!(
            (
                r["_headers"]["x-api-key"].as_str(),
                r["_headers"]["anthropic-version"].as_str()
            ),
            (Some("sk-test"), Some(ANTHROPIC_VERSION))
        );
        assert_eq!(
            r["_headers"]["anthropic-beta"],
            "server-side-fallback-2026-07-01"
        );
        assert_eq!(
            (r["system"].as_str(), r["fallbacks"].as_str()),
            (Some("sys"), Some("default"))
        );
        assert_eq!(r["output_config"]["effort"], "low");
        assert_eq!(r["output_config"]["format"]["type"], "json_schema");
        assert!(r["thinking"].is_null() && r["temperature"].is_null());
    }
}
