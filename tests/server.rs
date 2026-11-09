//! Pruebas del router local: Host, Origin, API y path traversal por HTTP.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

use tinta::config::Config;
use tinta::server;

fn app() -> (tempfile::TempDir, axum::Router) {
    let t = tempfile::tempdir().unwrap();
    let cfg = Config {
        dir: t.path().to_path_buf(),
        port: 4646,
        compile_timeout_secs: 60,
        max_upload_bytes: 1024,
        tex_check: true,
    };
    let st = server::build_state(cfg).unwrap();
    (t, server::local_router(st))
}

fn req(method: &str, uri: &str, host: &str, origin: Option<&str>, body: &str) -> Request<Body> {
    let mut b = Request::builder().method(method).uri(uri).header("host", host);
    if let Some(o) = origin {
        b = b.header("origin", o);
    }
    if method == "POST" && uri == "/api/projects" {
        b = b.header("content-type", "application/json");
    }
    b.body(Body::from(body.to_string())).unwrap()
}

const H: &str = "127.0.0.1:4646";
const O: Option<&str> = Some("http://127.0.0.1:4646");

#[tokio::test]
async fn rejects_foreign_host() {
    let (_t, app) = app();
    let r = app.oneshot(req("GET", "/api/projects", "evil.example:4646", None, "")).await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn rejects_cross_origin_writes() {
    let (_t, app) = app();
    let r = app.clone().oneshot(req("POST", "/api/projects", H, Some("https://evil.example"), r#"{"name":"x"}"#)).await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    let r = app.oneshot(req("POST", "/api/projects", H, None, r#"{"name":"x"}"#)).await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn create_read_write_and_traversal() {
    let (t, app) = app();
    std::fs::write(t.path().join("secreto.txt"), "s").unwrap();

    let r = app.clone().oneshot(req("POST", "/api/projects", H, O, r#"{"name":"tesis"}"#)).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let r = app.clone().oneshot(req("POST", "/api/projects", H, O, r#"{"name":"../fuera"}"#)).await.unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);

    let r = app.clone().oneshot(req("GET", "/api/projects/tesis/file?path=main.tex", "localhost:4646", None, "")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);

    for uri in [
        "/api/projects/tesis/file?path=../secreto.txt",
        "/api/projects/tesis/file?path=..%2Fsecreto.txt",
        "/api/projects/tesis/file?path=%2E%2E/secreto.txt",
        "/api/projects/..%2F/files",
        "/api/projects/tesis/file?path=.tinta/build/main.log",
    ] {
        let r = app.clone().oneshot(req("GET", uri, H, None, "")).await.unwrap();
        assert!(r.status().is_client_error(), "{uri} -> {}", r.status());
    }

    let r = app.clone().oneshot(req("PUT", "/api/projects/tesis/file?path=../x.tex", H, O, "x")).await.unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    assert!(!t.path().join("x.tex").exists());

    let r = app.clone().oneshot(req("PUT", "/api/projects/tesis/file?path=cap/a.tex", H, O, "hola")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(std::fs::read_to_string(t.path().join("tesis/cap/a.tex")).unwrap(), "hola");
    // No pisa un archivo existente salvo que se pida explícitamente.
    let r = app.clone().oneshot(req("PUT", "/api/projects/tesis/file?path=cap/a.tex", H, O, "otro")).await.unwrap();
    assert_eq!(r.status(), StatusCode::CONFLICT);
    assert_eq!(std::fs::read_to_string(t.path().join("tesis/cap/a.tex")).unwrap(), "hola");
    let r = app.clone().oneshot(req("PUT", "/api/projects/tesis/file?path=cap/a.tex&overwrite=true", H, O, "otro")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(std::fs::read_to_string(t.path().join("tesis/cap/a.tex")).unwrap(), "otro");
    // Ni sobre una carpeta.
    let r = app.clone().oneshot(req("PUT", "/api/projects/tesis/file?path=cap&overwrite=true", H, O, "x")).await.unwrap();
    assert_eq!(r.status(), StatusCode::CONFLICT);

    // Límite de tamaño (1024 bytes en esta configuración).
    let big = "x".repeat(4096);
    let r = app.oneshot(req("PUT", "/api/projects/tesis/file?path=big.tex", H, O, &big)).await.unwrap();
    assert_eq!(r.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn serves_embedded_frontend() {
    let (_t, app) = app();
    let r = app.clone().oneshot(req("GET", "/", H, None, "")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let r = app.oneshot(req("GET", "/assets/pdf.worker.js", H, None, "")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
}
