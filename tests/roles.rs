//! Roles de invitado: solo ver, editor y completo (ver, editar y clonar).

use std::io::Read;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tower::ServiceExt;

use tinta::config::Config;
use tinta::remote::{Role, SESSION_COOKIE};
use tinta::server::{self, Shared};
use tinta::{paths, projects};

const PUBLIC: &str = "prueba-roles.trycloudflare.com";

fn state() -> (tempfile::TempDir, Shared) {
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    let dir = projects::create(&root, "tesis").unwrap();
    std::fs::create_dir_all(dir.join("figuras")).unwrap();
    std::fs::write(dir.join("figuras/foto.png"), b"\x89PNG falso").unwrap();
    let cfg = Config { dir: root, port: 4646, compile_timeout_secs: 60, max_upload_bytes: 1 << 20, tex_check: true, mobile: false };
    let st = server::build_state(cfg).unwrap();
    st.set_public_host(Some(PUBLIC.into()));
    (t, st)
}

fn guest(st: &Shared, role: Role) -> (String, String) {
    let dir = paths::project_dir(&st.root, "tesis").unwrap();
    let (id, token) = st.invites.create("tesis", dir, role);
    let (session, _) = st.invites.redeem(&token).unwrap();
    (id, session)
}

fn req(method: &str, uri: &str, session: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("host", PUBLIC)
        .header("origin", format!("https://{PUBLIC}"))
        .header("cookie", format!("{SESSION_COOKIE}={session}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn status(st: &Shared, r: Request<Body>) -> StatusCode {
    server::remote_router(st.clone()).oneshot(r).await.unwrap().status()
}

#[tokio::test]
async fn each_role_can_do_only_its_part() {
    let (_t, st) = state();
    let (view_id, view) = guest(&st, Role::View);
    let (_, edit) = guest(&st, Role::Edit);
    let (_, full) = guest(&st, Role::Full);

    // Todos pueden leer y ponerse nombre.
    for s in [&view, &edit, &full] {
        assert_eq!(status(&st, req("GET", "/api/projects/tesis/files", s, "")).await, StatusCode::OK);
        assert_eq!(status(&st, req("PUT", "/api/me/name", s, r#"{"name":"Ana"}"#)).await, StatusCode::OK);
    }
    // Solo ver: nada de escribir, crear carpetas, borrar, compilar ni clonar.
    for (m, uri) in [
        ("PUT", "/api/projects/tesis/file?path=nuevo.tex"),
        ("DELETE", "/api/projects/tesis/file?path=main.tex"),
        ("POST", "/api/projects/tesis/folder"),
        ("POST", "/api/projects/tesis/compile"),
        ("GET", "/api/projects/tesis/export"),
    ] {
        assert_eq!(status(&st, req(m, uri, &view, "")).await, StatusCode::FORBIDDEN, "ver: {m} {uri}");
    }
    // Editor: escribe, pero no clona.
    assert_eq!(status(&st, req("PUT", "/api/projects/tesis/file?path=nuevo.tex", &edit, "hola")).await, StatusCode::OK);
    assert_eq!(status(&st, req("GET", "/api/projects/tesis/export", &edit, "")).await, StatusCode::FORBIDDEN);
    // Completo: clona.
    let r = server::remote_router(st.clone()).oneshot(req("GET", "/api/projects/tesis/export", &full, "")).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()["content-type"], "application/zip");
    let zip = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip.to_vec())).unwrap();
    let mut names: Vec<String> = z.file_names().map(|n| n.unwrap().into_owned()).collect();
    names.sort();
    assert!(names.contains(&"tesis/main.tex".to_string()), "{names:?}");
    assert!(names.contains(&"tesis/figuras/foto.png".to_string()), "{names:?}");
    assert!(names.contains(&"tesis/nuevo.tex".to_string()), "lo que escribió el editor: {names:?}");
    assert!(!names.iter().any(|n| n.contains(".tinta")), "sin carpetas internas: {names:?}");
    let mut s = String::new();
    z.by_name("tesis/nuevo.tex").unwrap().read_to_string(&mut s).unwrap();
    assert_eq!(s, "hola");

    // El rol se puede cambiar y afecta al instante a quien ya entró.
    assert_eq!(st.invites.list(Some("tesis")).iter().find(|i| i.id == view_id).unwrap().role, Role::View);
    assert!(st.invites.set_role(&view_id, Role::Edit));
    assert_eq!(status(&st, req("PUT", "/api/projects/tesis/file?path=otro.tex", &view, "x")).await, StatusCode::OK);
    assert!(st.invites.set_role(&view_id, Role::View));
    assert_eq!(status(&st, req("PUT", "/api/projects/tesis/file?path=otro.tex", &view, "y")).await, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn exported_zip_imports_back() {
    let (_t, st) = state();
    let dir = paths::project_dir(&st.root, "tesis").unwrap();
    let zip = projects::export_zip(&dir, "tesis").unwrap();
    let r = tinta::import::import(&st.root, "copia", vec![tinta::import::Upload { filename: "tesis.zip".into(), data: zip }]).unwrap();
    assert_eq!(r.main.as_deref(), Some("main.tex"));
    let copia = paths::project_dir(&st.root, "copia").unwrap();
    assert_eq!(std::fs::read(copia.join("main.tex")).unwrap(), std::fs::read(dir.join("main.tex")).unwrap());
    assert!(copia.join("figuras/foto.png").is_file());
}

/// Un invitado de «solo ver» recibe el documento, pero sus cambios no se aplican.
#[tokio::test]
async fn view_only_websocket_ignores_edits() {
    use yrs::updates::encoder::Encode;
    use yrs::{Text, Transact};

    let (_t, st) = state();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let app = server::remote_router(st.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let (id, session) = guest(&st, Role::View);
    let connect = || {
        let mut r = format!("ws://127.0.0.1:{port}/ws/doc/tesis/main.tex").into_client_request().unwrap();
        r.headers_mut().insert("host", PUBLIC.parse().unwrap());
        r.headers_mut().insert("origin", format!("https://{PUBLIC}").parse().unwrap());
        r.headers_mut().insert("cookie", format!("{SESSION_COOKIE}={session}").parse().unwrap());
        tokio_tungstenite::connect_async(r)
    };
    // Un cambio cualquiera de Yjs: insertar «HACK» al principio.
    let update = {
        let doc = yrs::Doc::new();
        let text = doc.get_or_insert_text(tinta::collab::room::TEXT_NAME);
        let mut txn = doc.transact_mut();
        text.insert(&mut txn, 0, "HACK");
        txn.encode_update_v1()
    };
    let msg = yrs::sync::Message::Sync(yrs::sync::SyncMessage::Update(update)).encode_v1();
    let content = || st.collab.rooms().iter().find(|r| r.rel == "main.tex").map(|r| r.content()).unwrap_or_default();

    let (mut ws, _) = connect().await.unwrap();
    assert!(matches!(ws.next().await, Some(Ok(_))), "recibe el estado inicial");
    ws.send(tokio_tungstenite::tungstenite::Message::Binary(msg.clone().into())).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!content().contains("HACK"), "«solo ver» no debe poder editar");

    // Si se le da permiso de edición, el mismo cambio sí entra (sin reconectar).
    st.invites.set_role(&id, Role::Edit);
    ws.send(tokio_tungstenite::tungstenite::Message::Binary(msg.into())).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    // Con permiso, el cambio entra. (Dónde exactamente lo decide Yjs: el cambio viene de un
    // documento vacío con un id de cliente al azar, así que puede quedar antes o después del texto.)
    assert!(content().contains("HACK"), "{}", content());
}
