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
        mobile: false,
    };
    let st = server::build_state(cfg).unwrap();
    (t, server::local_router(st))
}

fn req(method: &str, uri: &str, host: &str, origin: Option<&str>, body: &str) -> Request<Body> {
    let mut b = Request::builder().method(method).uri(uri).header("host", host);
    if let Some(o) = origin {
        b = b.header("origin", o);
    }
    if body.starts_with('{') {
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

#[tokio::test]
async fn rename_and_delete_projects() {
    let t = tempfile::tempdir().unwrap();
    let cfg = Config { dir: t.path().to_path_buf(), port: 4646, compile_timeout_secs: 60, max_upload_bytes: 1024, tex_check: true, mobile: false };
    let st = server::build_state(cfg).unwrap();
    let app = server::local_router(st.clone());
    for n in ["tesis", "otro"] {
        app.clone().oneshot(req("POST", "/api/projects", H, O, &format!(r#"{{"name":"{n}"}}"#))).await.unwrap();
    }
    let rename = |from: &str, to: &str| req("PATCH", &format!("/api/projects/{from}"), H, O, &format!(r#"{{"name":"{to}"}}"#));

    // Sin Origin (CSRF) no se puede.
    let r = app.clone().oneshot(req("PATCH", "/api/projects/tesis", H, None, r#"{"name":"x"}"#)).await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // Nombre inválido, existente o fuera de la raíz.
    for bad in ["../fuera", ".oculto", "a/b", "otro", ""] {
        let r = app.clone().oneshot(rename("tesis", bad)).await.unwrap();
        assert!(r.status().is_client_error(), "{bad}: {}", r.status());
    }
    assert!(t.path().join("tesis/main.tex").exists() && !t.path().join("fuera").exists());

    // Renombrar de verdad, también solo mayúsculas.
    let r = app.clone().oneshot(rename("tesis", "Mi tesis")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(t.path().join("Mi tesis/main.tex").exists() && !t.path().join("tesis").exists());
    let r = app.clone().oneshot(rename("Mi%20tesis", "MI TESIS")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let names: Vec<String> = std::fs::read_dir(t.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(names.contains(&"MI TESIS".to_string()), "{names:?}");

    // Proyecto abierto (página del proyecto conectada) → 409, y no se toca.
    let dir = tinta::paths::project_dir(&tinta::paths::canonical(t.path()).unwrap(), "otro").unwrap();
    let hub = st.collab.hub(&dir);
    let r = app.clone().oneshot(rename("otro", "nuevo")).await.unwrap();
    assert_eq!(r.status(), StatusCode::CONFLICT);
    let r = app.clone().oneshot(req("DELETE", "/api/projects/otro", H, O, "")).await.unwrap();
    assert_eq!(r.status(), StatusCode::CONFLICT);
    assert!(t.path().join("otro/main.tex").exists());
    drop(hub);

    // Borrar algo que no existe o fuera de la raíz.
    for bad in ["no-existe", "..", "%2E%2E"] {
        let r = app.clone().oneshot(req("DELETE", &format!("/api/projects/{bad}"), H, O, "")).await.unwrap();
        assert!(r.status().is_client_error(), "{bad}: {}", r.status());
    }
}

#[tokio::test]
async fn create_folders() {
    let (t, app) = app();
    app.clone().oneshot(req("POST", "/api/projects", H, O, r#"{"name":"tesis"}"#)).await.unwrap();
    let mk = |p: &str| req("POST", &format!("/api/projects/tesis/folder?path={p}"), H, O, "");

    let r = app.clone().oneshot(mk("figuras/graficas")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(t.path().join("tesis/figuras/graficas").is_dir());
    // Ya existe → 409; fuera del proyecto, oculta o absoluta → 400.
    let r = app.clone().oneshot(mk("figuras")).await.unwrap();
    assert_eq!(r.status(), StatusCode::CONFLICT);
    for bad in ["..%2Ffuera", "a%2F..%2F..%2Ffuera", ".oculta", "%2Fabs", ""] {
        let r = app.clone().oneshot(mk(bad)).await.unwrap();
        assert_eq!(r.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    assert!(!t.path().join("fuera").exists());
    // Sin Origin no se puede (CSRF).
    let r = app.clone().oneshot(req("POST", "/api/projects/tesis/folder?path=x", H, None, "")).await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);

    // Las carpetas vacías aparecen en el listado.
    let r = app.clone().oneshot(req("GET", "/api/projects/tesis/files", H, None, "")).await.unwrap();
    let body = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["dirs"], serde_json::json!(["figuras", "figuras/graficas"]));
}

#[tokio::test]
async fn delete_files() {
    let (t, app) = app();
    app.clone().oneshot(req("POST", "/api/projects", H, O, r#"{"name":"tesis"}"#)).await.unwrap();
    std::fs::create_dir_all(t.path().join("tesis/figuras")).unwrap();
    std::fs::write(t.path().join("tesis/figuras/mal.png"), b"x").unwrap();
    std::fs::write(t.path().join("fuera.txt"), b"x").unwrap();
    let del = |p: &str| req("DELETE", &format!("/api/projects/tesis/file?path={p}"), H, O, "");

    // Fuera del proyecto, oculto, absoluto o vacío → 400; no existe → 404.
    for bad in ["..%2Ffuera.txt", "figuras%2F..%2F..%2Ffuera.txt", ".tinta", "%2Fabs", ""] {
        let r = app.clone().oneshot(del(bad)).await.unwrap();
        assert_eq!(r.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    assert!(t.path().join("fuera.txt").exists());
    let r = app.clone().oneshot(del("figuras%2Fno.png")).await.unwrap();
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    // Sin Origin no se puede (CSRF).
    let r = app.clone().oneshot(req("DELETE", "/api/projects/tesis/file?path=figuras%2Fmal.png", H, None, "")).await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // Borrado de verdad (a la papelera del sistema).
    let r = app.clone().oneshot(del("figuras%2Fmal.png")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert!(!t.path().join("tesis/figuras/mal.png").exists());
    assert!(t.path().join("tesis/figuras").is_dir());
}

#[tokio::test]
async fn favorites_and_groups() {
    let (t, app) = app();
    for n in ["tesis", "ensayo", "notas"] {
        app.clone().oneshot(req("POST", "/api/projects", H, O, &format!(r#"{{"name":"{n}"}}"#))).await.unwrap();
    }
    let put = |b: &str| req("PUT", "/api/organize", H, O, b);
    let get = || req("GET", "/api/organize", H, None, "");
    let body = |r: axum::response::Response| async move {
        serde_json::from_slice::<serde_json::Value>(&axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap()).unwrap()
    };
    // Vacío al principio.
    let v = body(app.clone().oneshot(get()).await.unwrap()).await;
    assert_eq!(v, serde_json::json!({ "favorites": [], "groups": [] }));
    // Guardar (con duplicados y espacios, que se limpian).
    let r = app.clone().oneshot(put(r#"{"favorites":["tesis","tesis"],"groups":[{"name":"  Universidad ","projects":["tesis","ensayo","ensayo"]}]}"#)).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let v = body(app.clone().oneshot(get()).await.unwrap()).await;
    assert_eq!(v, serde_json::json!({ "favorites": ["tesis"], "groups": [{ "name": "Universidad", "projects": ["tesis", "ensayo"] }] }));
    assert!(t.path().join(".tinta-inicio.json").exists());
    // Inválidos → 400 (nombre de proyecto con ruta, grupo repetido o vacío). Sin Origin → 403.
    for bad in [r#"{"favorites":["../fuera"]}"#, r#"{"groups":[{"name":"A"},{"name":"a"}]}"#, r#"{"groups":[{"name":"  "}]}"#] {
        let r = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(r.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    let r = app.clone().oneshot(req("PUT", "/api/organize", H, None, "{}")).await.unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    // Renombrar y borrar proyectos mantiene favoritos y grupos al día.
    app.clone().oneshot(req("PATCH", "/api/projects/tesis", H, O, r#"{"name":"tesis-final"}"#)).await.unwrap();
    app.clone().oneshot(req("DELETE", "/api/projects/ensayo", H, O, "")).await.unwrap();
    let v = body(app.clone().oneshot(get()).await.unwrap()).await;
    assert_eq!(v, serde_json::json!({ "favorites": ["tesis-final"], "groups": [{ "name": "Universidad", "projects": ["tesis-final"] }] }));
    // El archivo no aparece como proyecto.
    let v = body(app.clone().oneshot(req("GET", "/api/projects", H, None, "")).await.unwrap()).await;
    assert!(!v.to_string().contains("tinta-inicio"));
}
