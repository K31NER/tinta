//! Ajustes y asistente de IA (contra un OpenRouter simulado).

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::routing::{get, post};
use serde_json::{Value, json};
use tower::ServiceExt;

use tinta::ai::{Settings, free_models_from, is_free_id};
use tinta::config::Config;
use tinta::server::{self, Shared, remote_path_ok};
use tinta::{paths, projects};

const LOCAL: &str = "127.0.0.1:4646";

fn state() -> (tempfile::TempDir, Shared) {
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    projects::create(&root, "tesis").unwrap();
    let cfg = Config { dir: root.clone(), port: 4646, compile_timeout_secs: 60, max_upload_bytes: 1 << 20, tex_check: true, mobile: false };
    let st = server::build_state(cfg).unwrap();
    st.settings.set_path(root.join("ajustes-prueba.json"));
    (t, st)
}

fn local(method: &str, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("host", LOCAL)
        .header("origin", format!("http://{LOCAL}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn call(st: &Shared, r: Request<Body>) -> (StatusCode, String) {
    let res = server::local_router(st.clone()).oneshot(r).await.unwrap();
    let code = res.status();
    let body = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (code, String::from_utf8_lossy(&body).into_owned())
}

#[test]
fn only_free_models_are_listed() {
    let list = json!({ "data": [
        { "id": "a/gratis:free", "name": "A", "context_length": 1000, "pricing": { "prompt": "0", "completion": "0" },
          "architecture": { "input_modalities": ["text", "image"], "output_modalities": ["text"] } },
        { "id": "b/pago", "name": "B", "pricing": { "prompt": "0.000001", "completion": "0.000002" } },
        { "id": "c/musica", "name": "C", "pricing": { "prompt": "0", "completion": "0" },
          "architecture": { "output_modalities": ["audio"] } },
        { "id": "openrouter/free", "name": "Router", "pricing": { "prompt": "0", "completion": "0" } },
        { "id": "d/promo", "name": "Gratis sin :free", "pricing": { "prompt": "0", "completion": "0" } },
    ]});
    let v = free_models_from(&list);
    let ids: Vec<&str> = v.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["openrouter/free", "a/gratis:free"], "el enrutador primero; nada de pago ni sin texto");
    assert!(v[1].vision);
    assert!(is_free_id("google/gemma-4-31b-it:free"));
    assert!(!is_free_id("openai/gpt-5"));
    assert!(!is_free_id("x/y:free\nInyección"));
    // El enrutador gratuito siempre queda al final como respaldo.
    let s = Settings { models: vec!["a/gratis:free".into()], ..Default::default() };
    assert_eq!(s.model_order(), ["a/gratis:free", "openrouter/free"]);
}

#[tokio::test]
async fn settings_keep_the_key_private() {
    let (_t, st) = state();
    let (code, body) = call(&st, local("PUT", "/api/settings", json!({
        "name": "  Keiner Zúñiga  ", "api_key": "sk-or-v1-abcdefghijklmnop1234", "models": ["a/gratis:free", "a/gratis:free", "openrouter/free"]
    }))).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["name"], "Keiner Zúñiga");
    assert_eq!(v["has_key"], true);
    assert_eq!(v["key_hint"], "1234");
    assert_eq!(v["models"], json!(["a/gratis:free", "openrouter/free"]), "sin repetidos");
    assert!(!body.contains("abcdefgh"), "la key nunca vuelve al navegador");
    let (_, body) = call(&st, local("GET", "/api/settings", Value::Null)).await;
    assert!(!body.contains("sk-or"), "{body}");
    // El nombre guardado es el del usuario local.
    let (_, me) = call(&st, local("GET", "/api/me", Value::Null)).await;
    assert!(me.contains("Keiner Zúñiga"), "{me}");
    // Modelos de pago: rechazados.
    let (code, _) = call(&st, local("PUT", "/api/settings", json!({ "models": ["openai/gpt-5"] }))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    // Cambiar solo el nombre no borra la key; key vacía sí la borra.
    call(&st, local("PUT", "/api/settings", json!({ "name": "K" }))).await;
    assert_eq!(st.settings.load().api_key, "sk-or-v1-abcdefghijklmnop1234");
    call(&st, local("PUT", "/api/settings", json!({ "api_key": "" }))).await;
    assert!(st.settings.load().api_key.is_empty());
    // Sin Origin local (CSRF desde otra web): rechazado.
    let r = Request::builder().method("PUT").uri("/api/settings").header("host", LOCAL).header("origin", "https://evil.example")
        .header("content-type", "application/json").body(Body::from(r#"{"api_key":"robada"}"#)).unwrap();
    assert_eq!(call(&st, r).await.0, StatusCode::FORBIDDEN);
}

#[test]
fn guests_cannot_reach_settings_or_ai() {
    for p in ["/api/settings", "/api/ai/chat", "/api/ai/models"] {
        assert!(!remote_path_ok(p, "tesis"), "{p}");
    }
}

/// OpenRouter simulado: el primer modelo está saturado (429), el segundo responde en streaming.
async fn mock_openrouter() -> String {
    async fn models() -> axum::Json<Value> {
        axum::Json(json!({ "data": [
            { "id": "uno:free", "name": "Uno", "pricing": { "prompt": "0", "completion": "0" } },
            { "id": "dos:free", "name": "Dos", "pricing": { "prompt": "0", "completion": "0" } },
        ]}))
    }
    async fn chat(headers: axum::http::HeaderMap, axum::Json(body): axum::Json<Value>) -> axum::response::Response {
        use axum::response::IntoResponse;
        assert_eq!(headers["authorization"], "Bearer sk-or-prueba");
        assert_eq!(body["stream"], true);
        match body["model"].as_str().unwrap() {
            "uno:free" => (StatusCode::TOO_MANY_REQUESTS, r#"{"error":{"message":"Rate limit exceeded"}}"#).into_response(),
            m => {
                let sse = format!(
                    ": OPENROUTER PROCESSING\n\ndata: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                    json!({ "model": m, "choices": [{ "delta": { "content": "Hola" } }] }),
                    json!({ "model": m, "choices": [{ "delta": { "content": " mundo" } }] }),
                );
                ([("content-type", "text/event-stream")], sse).into_response()
            }
        }
    }
    let app = axum::Router::new().route("/models", get(models)).route("/chat/completions", post(chat));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    format!("http://127.0.0.1:{port}")
}

#[tokio::test]
async fn chat_falls_back_to_next_model_and_streams() {
    let url = mock_openrouter().await;
    // SAFETY: este archivo de pruebas es el único que usa la variable.
    unsafe { std::env::set_var("TINTA_OPENROUTER_URL", &url) };
    let (_t, st) = state();

    // Sin key: error claro.
    let (_, body) = call(&st, local("POST", "/api/ai/chat", json!({ "messages": [{ "role": "user", "content": "hola" }] }))).await;
    assert!(body.contains("API key"), "{body}");

    call(&st, local("PUT", "/api/settings", json!({ "api_key": "sk-or-prueba", "models": ["uno:free", "dos:free"] }))).await;
    let (code, body) = call(&st, local("POST", "/api/ai/chat", json!({ "messages": [{ "role": "user", "content": "hola" }] }))).await;
    assert_eq!(code, StatusCode::OK);
    let events: Vec<Value> = body.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let kinds: Vec<&str> = events.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["skip", "model", "text", "text", "done"], "{events:?}");
    assert_eq!(events[0]["id"], "uno:free");
    assert!(events[0]["reason"].as_str().unwrap().contains("saturado"));
    assert_eq!(events[1]["id"], "dos:free");
    let text: String = events.iter().filter_map(|e| e["text"].as_str()).collect();
    assert_eq!(text, "Hola mundo");

    // Lista de modelos (a través de Tinta).
    let (code, body) = call(&st, local("GET", "/api/ai/models", Value::Null)).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert!(body.contains("uno:free") && body.contains("dos:free"));

    // Roles de mensaje no válidos: rechazados.
    let (_, body) = call(&st, local("POST", "/api/ai/chat", json!({ "messages": [{ "role": "tool", "content": "x" }] }))).await;
    assert!(body.contains("\"error\""), "{body}");
}
