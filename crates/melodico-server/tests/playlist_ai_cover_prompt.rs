//! The prompt of a generated playlist cover over HTTP: the draft from the playlist, or the
//! prompt that the text model of `cover_prompt` writes, against a fake OpenAI-compatible server.

mod common;

use common::TestApp;
use common::http::send_json;
use melodico_core::ai::{self, Function, Provider, usage};
use melodico_providers::ai::Auth;
use melodico_server::ai::{Ai, Endpoint};
use reqwest::{Client, Method};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const REFINED: &str = "A fox under the northern lights, deep blue and gold";

/// A fake provider whose text model always answers `REFINED`.
async fn provider() -> MockServer {
    let server = MockServer::start().await;
    let content = json!({ "prompt": REFINED }).to_string();
    let answer = json!({ "choices": [{ "message": { "content": content } }] });
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer))
        .mount(&server)
        .await;
    server
}

/// The app with `OpenAI` at `server`, its costs accepted, and its admin.
async fn app(server: &MockServer) -> (TestApp, i64, Client) {
    let endpoint = Endpoint {
        url: Some(server.uri()),
        auth: Auth::Bearer("sk-test".to_owned()),
    };
    let app = TestApp::start_ai(Ai::new([(Provider::OpenAi, endpoint)])).await;
    let (admin_id, admin) = app.user("admin", "admin").await;
    ai::accept(&app.db, Provider::OpenAi, admin_id, 1)
        .await
        .unwrap();
    (app, admin_id, admin)
}

/// POSTs `body` to `path` from `client`: the status and the body.
async fn post(app: &TestApp, client: &Client, path: &str, body: Value) -> (u16, Value) {
    let response = client
        .post(app.url(path))
        .header("sec-fetch-site", "same-origin")
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

/// A new playlist of `client`: its id.
async fn playlist(app: &TestApp, client: &Client) -> i64 {
    let body = json!({ "name": "Sera", "description": "Per le sere d'inverno" });
    let (status, made) = post(app, client, "/api/playlists", body).await;
    assert_eq!(status, 201);
    made["id"].as_i64().unwrap()
}

#[tokio::test]
async fn without_a_text_model_the_prompt_is_the_draft_of_the_playlist() {
    let server = provider().await;
    let (app, _, admin) = app(&server).await;
    let id = playlist(&app, &admin).await;
    let (status, answer) = post(
        &app,
        &admin,
        &format!("/api/playlists/{id}/cover/prompt"),
        json!({}),
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["refined"], false);
    let prompt = answer["prompt"].as_str().unwrap();
    assert!(prompt.contains("\"Sera\""), "{prompt}");
    assert!(prompt.contains("Per le sere d'inverno"), "{prompt}");
    assert_eq!(server.received_requests().await.unwrap().len(), 0);

    let path = format!("/api/playlists/{id}/cover/prompt");
    let (status, italian) = post(&app, &admin, &format!("{path}?lang=it"), json!({})).await;
    assert_eq!(status, 200);
    assert!(
        italian["prompt"]
            .as_str()
            .unwrap()
            .starts_with("Copertina per")
    );
    assert_eq!(
        post(&app, &admin, &format!("{path}?lang=fr"), json!({}))
            .await
            .0,
        422
    );
    // A user without the permission "use the AI" gets no prompt, even for a playlist of their own;
    // another's playlist is not found.
    let (_, bruno) = app.user("bruno", "user").await;
    let own = playlist(&app, &bruno).await;
    let (status, answer) = post(
        &app,
        &bruno,
        &format!("/api/playlists/{own}/cover/prompt"),
        json!({}),
    )
    .await;
    assert_eq!(
        (status, answer["error"]["code"].as_str()),
        (403, Some("forbidden"))
    );
    let (status, _) = post(
        &app,
        &bruno,
        &format!("/api/playlists/{id}/cover/prompt"),
        json!({}),
    )
    .await;
    assert_eq!(status, 404);
    app.stop().await;
}

#[tokio::test]
async fn the_text_model_of_cover_prompt_writes_the_prompt_again() {
    let server = provider().await;
    let (app, admin_id, admin) = app(&server).await;
    ai::assign(&app.db, Function::CoverPrompt, Provider::OpenAi, "gpt-a")
        .await
        .unwrap();
    let id = playlist(&app, &admin).await;
    let (status, answer) = post(
        &app,
        &admin,
        &format!("/api/playlists/{id}/cover/prompt?lang=it"),
        json!({}),
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer, json!({ "prompt": REFINED, "refined": true }));
    // The model got the draft, and the call counts.
    let sent = server.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(&sent[0].body).unwrap();
    assert!(body.to_string().contains("Per le sere d'inverno"), "{body}");
    assert!(
        body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("in Italian")
    );
    app.ai_calls_past_midnight().await;
    let used = usage::used(&app.db, admin_id, Function::CoverPrompt, &usage::today()).await;
    assert_eq!(used.unwrap(), 1);
    app.stop().await;
}

const GOOGLE_TEXT: &str = "/api/admin/ai/functions/cover_prompt";
const PREFIXED: &str = "models/gemini-2.5-flash";
const BARE: &str = "gemini-2.5-pro";

/// Assignments persist across catalog changes. No real credentials or paid requests.
struct Google {
    server: MockServer,
    app: TestApp,
    admin: Client,
    user_id: i64,
    url: String,
}

impl Google {
    async fn start() -> Self {
        let server = MockServer::start().await;
        let endpoint = Endpoint {
            url: Some(server.uri()),
            auth: Auth::Bearer("test".to_owned()),
        };
        let app = TestApp::start_ai(Ai::new([(Provider::Google, endpoint)])).await;
        let (user_id, admin) = app.user("admin", "admin").await;
        ai::accept(&app.db, Provider::Google, user_id, 1)
            .await
            .unwrap();
        let limits = usage::Limits {
            user_text: 2,
            server_text: 2,
            ..usage::Limits::default()
        };
        let value = serde_json::to_string(&limits).unwrap();
        melodico_core::settings::save(&app.db, &[(usage::LIMITS_KEY, value)])
            .await
            .unwrap();
        let id = playlist(&app, &admin).await;
        Self {
            server,
            app,
            admin,
            user_id,
            url: format!("/api/playlists/{id}/cover/prompt"),
        }
    }

    async fn catalog(&self, ids: &[&str]) -> Vec<String> {
        let data: Vec<_> = ids.iter().map(|id| json!({"id": id})).collect();
        let _listed = Mock::given(method("GET"))
            .and(path("/models"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": data})))
            .mount_as_scoped(&self.server)
            .await;
        let (status, list) = send_json(
            &self.app,
            &self.admin,
            Method::GET,
            "/api/admin/ai/models/google",
            None,
        )
        .await;
        assert_eq!(status, 200);
        serde_json::from_value(list).unwrap()
    }

    async fn choose(&self, model: &str) {
        let body = json!({"provider": "google", "model": model});
        let (status, _) =
            send_json(&self.app, &self.admin, Method::PUT, GOOGLE_TEXT, Some(body)).await;
        assert_eq!(status, 200);
    }

    // Sum across the whole test database so crossing midnight cannot hide a leaked reservation.
    async fn quota(&self, expected: i64) {
        let counts: (i64, i64) = sqlx::query_as(
            "SELECT COALESCE(SUM(count) FILTER (WHERE user_id = ? AND function = 'cover_prompt'), 0),
                    COALESCE(SUM(count), 0) FROM ai_usage WHERE function <> 'cover_image'"
        ).bind(self.user_id).fetch_one(self.app.db.read()).await.unwrap();
        assert_eq!(counts, (expected, expected));
    }

    async fn suggest(&self, id: &str, lang: &str, reply: ResponseTemplate) -> (u16, Value) {
        let _answer = Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(reply)
            .mount_as_scoped(&self.server)
            .await;
        let before = self.server.received_requests().await.unwrap().len();
        let url = format!("{}?lang={lang}", self.url);
        let result = post(&self.app, &self.admin, &url, json!({})).await;
        let sent = self.server.received_requests().await.unwrap();
        assert_eq!(sent.len(), before + 1);
        assert_eq!(sent[before].url.path(), "/chat/completions");
        let body: Value = serde_json::from_slice(&sent[before].body).unwrap();
        assert_eq!(body["model"], id);
        let format = &body["response_format"];
        assert_eq!(format["type"], "json_schema");
        assert_eq!(format["json_schema"]["name"], "cover_prompt");
        assert_eq!(format["json_schema"]["strict"], true);
        assert_eq!(
            format["json_schema"]["schema"]["required"],
            json!(["prompt"])
        );
        let instruction = if lang == "it" {
            "in Italian"
        } else {
            "in English"
        };
        assert!(
            body["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains(instruction)
        );
        result
    }

    async fn failure(&self, id: &str, status: u16, body: Value, reason: &str, used: i64) {
        let reply = ResponseTemplate::new(status).set_body_json(body);
        let (status, result) = self.suggest(id, "it", reply).await;
        assert_eq!(status, 502);
        assert_eq!(result["error"]["code"], "provider_error");
        assert_eq!(result["error"]["details"]["reason"], reason);
        self.quota(used).await;
    }

    async fn success(&self, id: &str, lang: &str, used: i64) {
        let content = json!({"prompt": REFINED}).to_string();
        let body = json!({"choices":[{"message":{"content": content}}]});
        let reply = ResponseTemplate::new(200).set_body_json(body);
        let (status, result) = self.suggest(id, lang, reply).await;
        assert_eq!(status, 200);
        assert_eq!(result["refined"], true);
        assert!(matches!(result["prompt"].as_str(), Some(REFINED)));
        self.quota(used).await;
    }
}

#[tokio::test]
async fn google_suggestions_keep_catalog_ids_and_only_successes_use_text_quota() {
    let google = Google::start().await;
    let initial = google
        .catalog(&[PREFIXED, "models/antigravity-preview-05-2026"])
        .await;
    assert_eq!(initial, [PREFIXED]);
    google.choose(&initial[0]).await;
    google.quota(0).await;

    // Present in the list does not guarantee that the provider accepts a strict schema.
    let unsupported = json!({"error":{"message":"unsupported format"}});
    google
        .failure(PREFIXED, 400, unsupported.clone(), "provider", 0)
        .await;
    google
        .failure(PREFIXED, 200, json!({"choices":[]}), "provider", 0)
        .await;
    google.success(PREFIXED, "it", 1).await;

    // A successful refresh does not rewrite a saved choice or retry with another model.
    let updated = google.catalog(&[BARE]).await;
    assert_eq!(updated, [BARE]);
    google
        .failure(
            PREFIXED,
            404,
            json!({"error":{"message":"not found"}}),
            "provider",
            1,
        )
        .await;
    google.choose(&updated[0]).await;
    google.failure(BARE, 400, unsupported, "provider", 1).await;
    let refused = json!({"choices":[{"message":{"refusal":"blocked"}}]});
    google.failure(BARE, 200, refused, "refused", 1).await;
    google.success(BARE, "en", 2).await;

    let (status, _) = send_json(
        &google.app,
        &google.admin,
        Method::DELETE,
        GOOGLE_TEXT,
        None,
    )
    .await;
    assert_eq!(status, 200);
    let url = format!("{}?lang=it", google.url);
    let (status, local) = post(&google.app, &google.admin, &url, json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(local["refined"], false);
    assert!(
        local["prompt"]
            .as_str()
            .unwrap()
            .starts_with("Copertina per")
    );
    google.quota(2).await;
    // Two catalog reads and seven suggestions. Switching off adds no provider call.
    assert_eq!(google.server.received_requests().await.unwrap().len(), 9);
    google.app.stop().await;
}
