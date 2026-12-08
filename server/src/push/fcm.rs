// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Firebase Cloud Messaging over the HTTP v1 API, authorized with a service account.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as B64},
};
use ring::{
    rand::SystemRandom,
    signature::{RSA_PKCS1_SHA256, RsaKeyPair},
};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::Mutex;

use super::{BoxFuture, Delivery, PushSender};

const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";
const GRANT: &str = "urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer";
/// Access tokens live an hour; renew a bit earlier.
const TOKEN_LIFETIME: Duration = Duration::from_secs(50 * 60);

/// The fields of a Google service account JSON that FCM needs.
#[derive(Deserialize)]
struct ServiceAccount {
    project_id: String,
    client_email: String,
    private_key: String,
    #[serde(default = "default_token_uri")]
    token_uri: String,
}

fn default_token_uri() -> String {
    "https://oauth2.googleapis.com/token".into()
}

pub struct Fcm {
    client: reqwest::Client,
    project_id: String,
    client_email: String,
    token_uri: String,
    key: RsaKeyPair,
    token: Mutex<Option<(String, Instant)>>,
}

impl Fcm {
    /// Reads a service account JSON (the content, not the path).
    pub fn new(credentials: &str) -> Result<Self, String> {
        let account: ServiceAccount =
            serde_json::from_str(credentials).map_err(|e| format!("FCM credentials: {e}"))?;
        let key = RsaKeyPair::from_pkcs8(&pem_to_der(&account.private_key)?)
            .map_err(|e| format!("FCM credentials: private_key: {e}"))?;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| format!("FCM client: {e}"))?;
        Ok(Self {
            client,
            project_id: account.project_id,
            client_email: account.client_email,
            token_uri: account.token_uri,
            key,
            token: Mutex::new(None),
        })
    }

    /// A signed JWT that Google exchanges for an access token.
    fn assertion(&self, now: u64) -> Result<String, String> {
        let header = B64.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
        let claims = B64.encode(
            json!({ "iss": self.client_email, "scope": SCOPE, "aud": self.token_uri,
                    "iat": now, "exp": now + 3600 })
            .to_string(),
        );
        let data = format!("{header}.{claims}");
        let mut signature = vec![0; self.key.public().modulus_len()];
        self.key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                data.as_bytes(),
                &mut signature,
            )
            .map_err(|_| "signing failed".to_owned())?;
        Ok(format!("{data}.{}", B64.encode(signature)))
    }

    async fn access_token(&self, renew: bool) -> Result<String, String> {
        let mut cached = self.token.lock().await;
        if !renew
            && let Some((token, at)) = cached.as_ref()
            && at.elapsed() < TOKEN_LIFETIME
        {
            return Ok(token.clone());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_secs();
        #[derive(Deserialize)]
        struct TokenResponse {
            access_token: String,
        }
        let response: TokenResponse = self
            .client
            .post(&self.token_uri)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(format!(
                "grant_type={GRANT}&assertion={}",
                self.assertion(now)?
            ))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        *cached = Some((response.access_token.clone(), Instant::now()));
        Ok(response.access_token)
    }

    async fn deliver(&self, token: &str, data: &BTreeMap<String, String>) -> Delivery {
        let url = format!(
            "https://fcm.googleapis.com/v1/projects/{}/messages:send",
            self.project_id
        );
        let body = json!({ "message": { "token": token, "data": data, "android": { "priority": "high" } } });
        for renew in [false, true] {
            let access = match self.access_token(renew).await {
                Ok(access) => access,
                Err(e) => {
                    tracing::warn!(error = %e, "FCM authorization failed");
                    return Delivery::Failed;
                }
            };
            let response = match self
                .client
                .post(&url)
                .bearer_auth(access)
                .json(&body)
                .send()
                .await
            {
                Ok(response) => response,
                Err(e) => {
                    tracing::warn!(error = %e, "FCM unreachable");
                    return Delivery::Failed;
                }
            };
            let status = response.status();
            if status.is_success() {
                return Delivery::Sent;
            }
            if status == reqwest::StatusCode::UNAUTHORIZED && !renew {
                continue;
            }
            let text = response.text().await.unwrap_or_default();
            return classify(status.as_u16(), &text);
        }
        Delivery::Failed
    }
}

/// Maps an FCM error response: `UNREGISTERED` (404) means the app was uninstalled or the token rotated.
fn classify(status: u16, body: &str) -> Delivery {
    if status == 404 || body.contains("UNREGISTERED") {
        Delivery::Unregistered
    } else {
        tracing::warn!(status, body, "FCM refused a push");
        Delivery::Failed
    }
}

fn pem_to_der(pem: &str) -> Result<Vec<u8>, String> {
    let body: String = pem
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect::<String>()
        .split_whitespace()
        .collect();
    STANDARD
        .decode(body)
        .map_err(|e| format!("FCM credentials: private_key: {e}"))
}

impl PushSender for Fcm {
    fn platform(&self) -> &'static str {
        "fcm"
    }

    fn send<'a>(
        &'a self,
        token: &'a str,
        data: &'a BTreeMap<String, String>,
    ) -> BoxFuture<'a, Delivery> {
        Box::pin(self.deliver(token, data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_broken_credentials() {
        assert!(Fcm::new("{}").is_err());
        let bad_key = json!({ "project_id": "p", "client_email": "e", "private_key": "not a key" });
        assert!(Fcm::new(&bad_key.to_string()).is_err());
    }

    #[test]
    fn classifies_errors() {
        assert_eq!(classify(404, ""), Delivery::Unregistered);
        assert_eq!(
            classify(
                400,
                r#"{"error":{"details":[{"errorCode":"UNREGISTERED"}]}}"#
            ),
            Delivery::Unregistered
        );
        assert_eq!(
            classify(400, r#"{"error":{"status":"INVALID_ARGUMENT"}}"#),
            Delivery::Failed
        );
        assert_eq!(classify(503, ""), Delivery::Failed);
    }
}
