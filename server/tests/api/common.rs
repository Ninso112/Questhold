// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The test server and helpers shared by all areas.

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::Body,
    extract::ConnectInfo,
    http::{Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use questhold_server::{
    AppState,
    ai::{Ai, AiError, MockFn},
    app,
    config::{AiConfig, Config, StyleConfig},
    connect,
    push::{BoxFuture, Delivery, PushSender},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tower::ServiceExt;

pub const SETUP: &str = "TEST-SETUP";

pub const PW: &str = "correct horse battery";

pub struct Api {
    pub app: Router,
    pub state: AppState,
    pub path: std::path::PathBuf,
}

/// A fresh database file in a folder of its own: backups land next to it.
pub fn temp_db() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("questhold-test-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir(&dir).unwrap();
    dir.join("questhold.db")
}

impl Drop for Api {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
        }
    }
}

impl Api {
    pub async fn new() -> Self {
        Self::with_ai(None, AiConfig::default()).await
    }

    /// A server whose AI answers through `mock`.
    pub async fn with_ai(mock: Option<MockFn>, ai: AiConfig) -> Self {
        Self::open(temp_db(), mock, ai).await
    }

    /// A server on the database at `path`, which it migrates to the current schema.
    pub async fn open(path: std::path::PathBuf, mock: Option<MockFn>, ai: AiConfig) -> Self {
        let db = connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        let config = Config {
            bind: "127.0.0.1:0".parse().unwrap(),
            database_url: String::new(),
            jwt_secret: b"test-secret-test-secret-test-secret".to_vec(),
            open_registration: false,
            setup_code: Some(SETUP.into()),
            trust_proxy: false,
            min_app_version_code: 1,
            ai: ai.clone(),
            style: StyleConfig::default(),
            fcm_credentials: None,
        };
        let mut state = AppState::new(db, config).unwrap();
        state.item_drops = false;
        if let Some(mock) = mock {
            state.ai = Arc::new(Ai::mock(ai, mock));
        }
        Self {
            app: app(state.clone()),
            state,
            path,
        }
    }

    pub async fn call(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.call_with(method, uri, token, body, "en").await.0
    }

    pub async fn call_with(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
        lang: &str,
    ) -> ((StatusCode, Value), Option<String>) {
        let mut req = Request::builder()
            .method(method.clone())
            .uri(uri)
            .header("accept-language", lang);
        if let Some(token) = token {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        let body = match body {
            Some(b) => {
                req = req.header("content-type", "application/json");
                Body::from(b.to_string())
            }
            None => Body::empty(),
        };
        let mut req = req.body(body).unwrap();
        req.extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 1], 1234))));
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let retry = res
            .headers()
            .get("retry-after")
            .map(|v| v.to_str().unwrap().to_owned());
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        crate::contract::check(&method, uri, status, &json);
        ((status, json), retry)
    }

    pub async fn post(&self, uri: &str, token: Option<&str>, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, uri, token, Some(body)).await
    }

    pub async fn get(&self, uri: &str, token: &str) -> (StatusCode, Value) {
        self.call(Method::GET, uri, Some(token), None).await
    }

    /// Registers a user and returns (access token, refresh token, user id).
    pub async fn register(&self, username: &str, extra: Value) -> (String, String, String) {
        let mut body = json!({ "username": username, "password": PW, "display_name": username, "locale": "en" });
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let (status, res) = self.post("/api/v1/auth/register", None, body).await;
        assert_eq!(status, StatusCode::CREATED, "{res}");
        let s = |k: &str| res[k].as_str().unwrap().to_owned();
        (
            s("access_token"),
            s("refresh_token"),
            res["user"]["user_id"].as_str().unwrap().to_owned(),
        )
    }

    /// Admin "alice" with a party and member "bob"; returns their tokens and ids.
    pub async fn party_of_two(&self) -> ((String, String), (String, String)) {
        let (alice, _, alice_id) = self.register("alice", json!({ "setup_code": SETUP })).await;
        let (status, _) = self
            .post(
                "/api/v1/party",
                Some(&alice),
                json!({ "name": "Home", "time_zone": "Europe/Berlin" }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let (_, invite) = self
            .post("/api/v1/party/invites", Some(&alice), json!({}))
            .await;
        let (bob, _, bob_id) = self
            .register("bob", json!({ "invite_code": invite["code"] }))
            .await;
        ((alice, alice_id), (bob, bob_id))
    }

    /// Waits until the quest's story is no longer pending.
    pub async fn settled(&self, token: &str, quest_id: &str) -> Value {
        for _ in 0..500 {
            let (_, quest) = self.get(&format!("/api/v1/quests/{quest_id}"), token).await;
            if quest["story_status"] != "pending" {
                return quest;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("story of {quest_id} still pending");
    }

    pub async fn quest(&self, token: &str, body: Value) -> Value {
        let (status, quest) = self.post("/api/v1/quests", Some(token), body).await;
        assert_eq!(status, StatusCode::CREATED, "{quest}");
        quest
    }
}

/// The smallest PNG the upload check accepts: signature, header and end chunk (CRCs unchecked).
pub fn tiny_png() -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(&[0, 0, 0, 13]);
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0, 0, 0, 0]);
    png.extend_from_slice(&[0, 0, 0, 0]);
    png.extend_from_slice(b"IEND");
    png.extend_from_slice(&[0, 0, 0, 0]);
    png
}

/// Every (system, user) prompt the mock AI received.
pub type Prompts = Arc<Mutex<Vec<(String, String)>>>;

/// Mock AI that records every prompt and answers with `reply`.
pub fn recording(reply: Result<Value, ()>) -> (MockFn, Prompts) {
    let prompts = Arc::new(Mutex::new(vec![]));
    let seen = prompts.clone();
    let mock: MockFn = Arc::new(move |system: &str, user: &str| {
        seen.lock()
            .unwrap()
            .push((system.to_owned(), user.to_owned()));
        reply
            .clone()
            .map(|v| v.to_string())
            .map_err(|()| AiError::Permanent("HTTP 401".into()))
    });
    (mock, prompts)
}

/// A WebDAV folder in memory: PUT stores, PROPFIND lists, DELETE removes.
pub async fn webdav() -> (String, Arc<Mutex<Vec<String>>>) {
    use axum::extract::{Path, State};
    let files: Arc<Mutex<Vec<String>>> = Arc::default();
    // Old copies from earlier days and a stranger's file that must survive the pruning.
    files.lock().unwrap().extend([
        "questhold-20200101-030000.db".to_owned(),
        "questhold-20200102-030000.db".to_owned(),
        "notes.txt".to_owned(),
    ]);
    let app = Router::new()
        .route(
            "/dav/",
            axum::routing::any(|State(f): State<Arc<Mutex<Vec<String>>>>| async move {
                let body: String = f
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|n| format!("<d:href>/dav/{n}</d:href>"))
                    .collect();
                (StatusCode::MULTI_STATUS, body)
            }),
        )
        .route(
            "/dav/{name}",
            axum::routing::put(
                |State(f): State<Arc<Mutex<Vec<String>>>>, Path(n): Path<String>| async move {
                    f.lock().unwrap().push(n);
                    StatusCode::CREATED
                },
            )
            .delete(
                |State(f): State<Arc<Mutex<Vec<String>>>>, Path(n): Path<String>| async move {
                    f.lock().unwrap().retain(|x| *x != n);
                    StatusCode::NO_CONTENT
                },
            ),
        )
        .with_state(files.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/dav"), files)
}

/// Today and an offset day in the test party's time zone (Europe/Berlin), as YYYY-MM-DD.
pub fn local_day(offset: i64) -> String {
    let tz = jiff::tz::TimeZone::get("Europe/Berlin").unwrap();
    let today = jiff::Timestamp::now().to_zoned_datetime(tz).date();
    today
        .checked_add(jiff::Span::new().days(offset))
        .unwrap()
        .to_string()
}

/// Open quests of a series.
pub async fn occurrences(api: &Api, token: &str, series_id: &Value) -> Vec<Value> {
    let (_, list) = api.get("/api/v1/quests?status=open", token).await;
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["series_id"] == *series_id)
        .cloned()
        .collect()
}

/// The first daily chronicle of a list (on Sundays a weekly review comes first).
pub fn first_day(list: &Value) -> &Value {
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "day")
        .unwrap()
}

pub async fn bob_id(api: &Api, token: &str) -> String {
    let (_, me) = api.get("/api/v1/me", token).await;
    me["user_id"].as_str().unwrap().to_owned()
}

/// Records pushes instead of sending them; the token "gone" is reported as unregistered.
#[derive(Default)]
pub struct Recorder(Mutex<Vec<(String, BTreeMap<String, String>)>>);

impl PushSender for Recorder {
    fn platform(&self) -> &'static str {
        "fcm"
    }

    fn send<'a>(
        &'a self,
        token: &'a str,
        data: &'a BTreeMap<String, String>,
    ) -> BoxFuture<'a, Delivery> {
        self.0
            .lock()
            .unwrap()
            .push((token.to_owned(), data.clone()));
        Box::pin(async move {
            if token == "gone" {
                Delivery::Unregistered
            } else {
                Delivery::Sent
            }
        })
    }
}

impl Recorder {
    /// Waits for the background sends, then returns (token, type) pairs sorted.
    pub async fn take(&self, count: usize) -> Vec<(String, String)> {
        for _ in 0..200 {
            if self.0.lock().unwrap().len() >= count {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
        let mut sent: Vec<_> = self
            .0
            .lock()
            .unwrap()
            .drain(..)
            .map(|(token, data)| (token, data["type"].clone()))
            .collect();
        sent.sort();
        sent
    }
}

impl Api {
    /// Uploads raw bytes as the caller's avatar.
    pub async fn upload_avatar(
        &self,
        token: &str,
        bytes: Vec<u8>,
        kind: &str,
    ) -> (StatusCode, Value) {
        self.put_bytes("/api/v1/me/avatar", token, bytes, kind)
            .await
    }

    pub async fn put_bytes(
        &self,
        uri: &str,
        token: &str,
        bytes: Vec<u8>,
        kind: &str,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder()
            .method(Method::PUT)
            .uri(uri)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", kind)
            .body(Body::from(bytes))
            .unwrap();
        req.extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 1], 1234))));
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        crate::contract::check(&Method::PUT, uri, status, &json);
        (status, json)
    }

    /// A page outside the API, without login: status, content type and text.
    pub async fn page(&self, uri: &str) -> (StatusCode, String, String) {
        let mut req = Request::builder().uri(uri).body(Body::empty()).unwrap();
        req.extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 1], 1234))));
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let kind = res
            .headers()
            .get("content-type")
            .map(|v| v.to_str().unwrap().to_owned())
            .unwrap_or_default();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (status, kind, String::from_utf8_lossy(&bytes).into_owned())
    }

    pub async fn complete(&self, token: &str, quest: &Value, body: Value) -> Value {
        let (status, done) = self
            .post(
                &format!("/api/v1/quests/{}/complete", quest["id"].as_str().unwrap()),
                Some(token),
                body,
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{done}");
        done
    }
}

/// `PATCH /party` with feature toggles.
pub async fn toggle(api: &Api, token: &str, features: Value) -> (StatusCode, Value) {
    api.call(
        Method::PATCH,
        "/api/v1/party",
        Some(token),
        Some(json!({ "features": features })),
    )
    .await
}
