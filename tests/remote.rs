//! Invitaciones, sesiones y acceso remoto (lo que entra por el túnel).

use std::collections::HashSet;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use futures_util::StreamExt;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tower::ServiceExt;

use tinta::config::Config;
use tinta::remote::{Invites, SESSION_COOKIE, random_token};
use tinta::server::{self, Shared, remote_path_ok};
use tinta::{paths, projects};

const PUBLIC: &str = "prueba-abc.trycloudflare.com";

#[test]
fn tokens_are_long_random_and_url_safe() {
    let mut seen = HashSet::new();
    for _ in 0..2000 {
        let t = random_token();
        assert_eq!(t.len(), 43, "256 bits en base64url sin relleno");
        assert!(t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert!(seen.insert(t), "token repetido");
    }
}

#[test]
fn invite_lifecycle() {
    let inv = Invites::default();
    let (id, token) = inv.create("tesis", "/x/tesis".into(), tinta::remote::Role::Edit);
    assert!(inv.redeem("no-es-un-token").is_none());
    assert!(inv.redeem(&random_token()).is_none());

    let (s1, sess) = inv.redeem(&token).unwrap();
    assert_eq!(sess.project, "tesis");
    assert!(inv.session(&s1).is_some());
    assert!(inv.session(&token).is_none(), "el token de invitación no es una sesión");
    assert_eq!(inv.list(Some("tesis"))[0].sessions, 1);
    assert!(inv.list(Some("otro")).is_empty());

    assert!(inv.revoke(&id));
    assert!(sess.cancel.is_cancelled(), "revocar corta las conexiones abiertas");
    assert!(inv.session(&s1).is_none());
    assert!(inv.redeem(&token).is_none());
    assert!(inv.list(None).is_empty());
}

#[test]
fn revoke_all_kills_everything() {
    let inv = Invites::default();
    let (_, t1) = inv.create("a", "/a".into(), tinta::remote::Role::Edit);
    let (_, t2) = inv.create("b", "/b".into(), tinta::remote::Role::Edit);
    let (s1, _) = inv.redeem(&t1).unwrap();
    inv.revoke_all();
    assert!(inv.session(&s1).is_none());
    assert!(inv.redeem(&t2).is_none());
}

#[test]
fn remote_allowlist() {
    let ok = ["/p/tesis", "/api/projects/tesis/files", "/api/projects/tesis/pdf", "/ws/doc/tesis/main.tex", "/ws/events/tesis", "/assets/app.js", "/api/me"];
    for p in ok {
        assert!(remote_path_ok(p, "tesis"), "{p}");
    }
    assert!(remote_path_ok("/p/Mi%20tesis", "Mi tesis"));
    let bad = [
        "/api/projects", "/api/projects/", "/api/projects/otro/files", "/p/otro", "/ws/doc/otro/main.tex",
        "/api/tunnel", "/api/tunnel/start", "/api/invites/abc", "/api/projects/tesis", "/algo", "/",
        "/api/projects/%2E%2E/files", "/api/projects/tesis%2F..%2Fotro/files", "/api/organize",
    ];
    for p in bad {
        assert!(!remote_path_ok(p, "tesis"), "{p}");
    }
}

fn state() -> (tempfile::TempDir, Shared) {
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    projects::create(&root, "tesis").unwrap();
    projects::create(&root, "otro").unwrap();
    let cfg = Config { dir: root, port: 4646, compile_timeout_secs: 60, max_upload_bytes: 1 << 20, tex_check: true, mobile: false };
    let st = server::build_state(cfg).unwrap();
    st.set_public_host(Some(PUBLIC.into()));
    (t, st)
}

fn get(uri: &str, cookie: Option<&str>) -> Request<Body> {
    let mut b = Request::builder().uri(uri).header("host", PUBLIC);
    if let Some(c) = cookie {
        b = b.header("cookie", format!("{SESSION_COOKIE}={c}"));
    }
    b.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn remote_router_enforces_invites() {
    let (_t, st) = state();
    let app = server::remote_router(st.clone());
    let dir = paths::project_dir(&st.root, "tesis").unwrap();
    let (id, token) = st.invites.create("tesis", dir, tinta::remote::Role::Edit);

    // Host distinto al del túnel
    let r = app.clone().oneshot(Request::builder().uri("/api/me").header("host", "127.0.0.1:4646").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // Sin sesión
    let r = app.clone().oneshot(get("/api/projects/tesis/files", None)).await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);
    // Token falso
    let r = app.clone().oneshot(get(&format!("/join/{}", random_token()), None)).await.unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);

    // Canje correcto: cookie segura y redirección al proyecto
    let r = app.clone().oneshot(get(&format!("/join/{token}"), None)).await.unwrap();
    assert_eq!(r.status(), StatusCode::SEE_OTHER);
    assert_eq!(r.headers()[header::LOCATION], "/p/tesis");
    let set_cookie = r.headers()[header::SET_COOKIE].to_str().unwrap().to_string();
    for attr in ["__Host-", "HttpOnly", "Secure", "SameSite=Lax", "Path=/"] {
        assert!(set_cookie.contains(attr), "falta {attr} en {set_cookie}");
    }
    let session = set_cookie.split(';').next().unwrap().split_once('=').unwrap().1.to_string();

    // Con sesión: solo su proyecto
    let r = app.clone().oneshot(get("/api/projects/tesis/files", Some(&session))).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(r.headers().contains_key(header::CONTENT_SECURITY_POLICY));
    assert_eq!(r.headers()[header::X_FRAME_OPTIONS], "DENY");
    for uri in ["/api/projects/otro/files", "/api/projects", "/api/tunnel", "/p/otro"] {
        let r = app.clone().oneshot(get(uri, Some(&session))).await.unwrap();
        assert_eq!(r.status(), StatusCode::FORBIDDEN, "{uri}");
    }
    let r = app.clone().oneshot(get("/api/projects/tesis/invites", Some(&session))).await.unwrap();
    assert!(r.status().is_client_error(), "un invitado no puede gestionar invitaciones");
    let r = app.clone().oneshot(get("/api/projects/tesis/file?path=../otro/main.tex", Some(&session))).await.unwrap();
    assert_eq!(r.status(), StatusCode::BAD_REQUEST);
    let r = app.clone().oneshot(get("/", Some(&session))).await.unwrap();
    assert_eq!(r.headers()[header::LOCATION], "/p/tesis");
    let r = app.clone().oneshot(get("/api/me", Some(&session))).await.unwrap();
    let body = axum::body::to_bytes(r.into_body(), 1024).await.unwrap();
    assert!(String::from_utf8_lossy(&body).contains("\"remote\""));

    // Escrituras: exigen Origin del túnel
    let put = |origin: Option<&str>| {
        let mut b = Request::builder().method("PUT").uri("/api/projects/tesis/file?path=nuevo.tex").header("host", PUBLIC)
            .header("cookie", format!("{SESSION_COOKIE}={session}"));
        if let Some(o) = origin { b = b.header("origin", o); }
        b.body(Body::from("hola")).unwrap()
    };
    assert_eq!(app.clone().oneshot(put(None)).await.unwrap().status(), StatusCode::FORBIDDEN);
    assert_eq!(app.clone().oneshot(put(Some("https://evil.example"))).await.unwrap().status(), StatusCode::FORBIDDEN);
    assert_eq!(app.clone().oneshot(put(Some(&format!("https://{PUBLIC}")))).await.unwrap().status(), StatusCode::OK);

    // Revocar → la sesión deja de valer
    assert!(st.invites.revoke(&id));
    let r = app.clone().oneshot(get("/api/projects/tesis/files", Some(&session))).await.unwrap();
    assert_eq!(r.status(), StatusCode::UNAUTHORIZED);

    // Túnel cerrado → nada responde
    st.set_public_host(None);
    let r = app.oneshot(get("/api/me", None)).await.unwrap();
    assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn local_and_remote_are_told_apart_by_listener_not_headers() {
    let (_t, st) = state();
    // Un cliente local que finge ser el túnel sigue siendo local, y viceversa:
    // el listener remoto rechaza el Host local aunque venga de 127.0.0.1.
    let local = server::local_router(st.clone());
    let r = local.oneshot(Request::builder().uri("/api/me").header("host", "127.0.0.1:4646")
        .header("cf-connecting-ip", "1.2.3.4").body(Body::empty()).unwrap()).await.unwrap();
    let body = axum::body::to_bytes(r.into_body(), 1024).await.unwrap();
    assert!(String::from_utf8_lossy(&body).contains("\"local\""));

    let remote = server::remote_router(st);
    let r = remote.oneshot(Request::builder().uri("/api/projects").header("host", "127.0.0.1:4646").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn revoking_closes_open_websockets() {
    let (_t, st) = state();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = server::remote_router(st.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let dir = paths::project_dir(&st.root, "tesis").unwrap();
    let (id, token) = st.invites.create("tesis", dir, tinta::remote::Role::Edit);
    let (session, _) = st.invites.redeem(&token).unwrap();

    let mut req = format!("ws://127.0.0.1:{port}/ws/doc/tesis/main.tex").into_client_request().unwrap();
    req.headers_mut().insert("host", PUBLIC.parse().unwrap());
    req.headers_mut().insert("origin", format!("https://{PUBLIC}").parse().unwrap());
    req.headers_mut().insert("cookie", format!("{SESSION_COOKIE}={session}").parse().unwrap());
    let (mut ws, _) = tokio_tungstenite::connect_async(req).await.expect("el invitado debería poder conectarse");
    // Recibe el estado inicial.
    assert!(matches!(ws.next().await, Some(Ok(_))));

    st.invites.revoke(&id);
    let closed = tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(m) = ws.next().await {
            match m {
                Ok(tokio_tungstenite::tungstenite::Message::Close(_)) | Err(_) => return true,
                _ => {}
            }
        }
        true
    })
    .await
    .unwrap_or(false);
    assert!(closed, "el WebSocket debería cerrarse al revocar");
}

#[tokio::test]
async fn guests_cannot_rename_or_delete_projects() {
    let (t, st, session) = guest_setup().await;
    let app = server::remote_router(st.clone());
    for method in ["PATCH", "DELETE"] {
        let r = app.clone().oneshot(
            Request::builder().method(method).uri("/api/projects/tesis").header("host", PUBLIC)
                .header("origin", format!("https://{PUBLIC}")).header("cookie", format!("{SESSION_COOKIE}={session}"))
                .header("content-type", "application/json").body(Body::from(r#"{"name":"robado"}"#)).unwrap(),
        ).await.unwrap();
        assert!(!r.status().is_success(), "{method}: {}", r.status());
    }
    assert!(t.path().join("tesis/main.tex").exists());
}

async fn guest_setup() -> (tempfile::TempDir, Shared, String) {
    let (t, st) = state();
    let dir = paths::project_dir(&st.root, "tesis").unwrap();
    let (_id, token) = st.invites.create("tesis", dir, tinta::remote::Role::Edit);
    let (session, _) = st.invites.redeem(&token).unwrap();
    (t, st, session)
}

#[tokio::test]
async fn guests_cannot_import_or_uninstall() {
    let (_t, st, session) = guest_setup().await;
    let app = server::remote_router(st.clone());
    for (method, uri) in [("POST", "/api/projects/import"), ("GET", "/api/app"), ("POST", "/api/app/uninstall")] {
        let r = app.clone().oneshot(
            Request::builder().method(method).uri(uri).header("host", PUBLIC)
                .header("origin", format!("https://{PUBLIC}")).header("cookie", format!("{SESSION_COOKIE}={session}"))
                .body(Body::empty()).unwrap(),
        ).await.unwrap();
        assert!(!r.status().is_success(), "{method} {uri}: {}", r.status());
    }
}

#[tokio::test]
async fn guest_name_shows_in_invite_list() {
    let (_t, st, session) = guest_setup().await;
    let app = server::remote_router(st.clone());
    let put = |body: &str, origin: bool| {
        let mut b = Request::builder().method("PUT").uri("/api/me/name").header("host", PUBLIC)
            .header("cookie", format!("{SESSION_COOKIE}={session}")).header("content-type", "application/json");
        if origin { b = b.header("origin", format!("https://{PUBLIC}")); }
        b.body(Body::from(body.to_string())).unwrap()
    };
    assert_eq!(st.invites.list(Some("tesis"))[0].people, vec![String::new()]);
    // Sin Origin (CSRF) no se acepta.
    let r = app.clone().oneshot(put(r#"{"name":"Mala"}"#, false)).await.unwrap();
    assert!(!r.status().is_success());
    let r = app.clone().oneshot(put(r#"{"name":"  Ana\u0007 López  "}"#, true)).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(st.invites.list(Some("tesis"))[0].people, vec!["Ana López".to_string()]);
    // Nombres largos se recortan a 40 caracteres.
    app.clone().oneshot(put(&format!(r#"{{"name":"{}"}}"#, "x".repeat(200)), true)).await.unwrap();
    assert_eq!(st.invites.list(Some("tesis"))[0].people[0].chars().count(), 40);
    // Sin cookie válida no se guarda nada.
    let r = app.clone().oneshot(Request::builder().method("PUT").uri("/api/me/name").header("host", PUBLIC)
        .header("origin", format!("https://{PUBLIC}")).header("content-type", "application/json")
        .body(Body::from(r#"{"name":"Intruso"}"#)).unwrap()).await.unwrap();
    assert!(!r.status().is_success());
}
