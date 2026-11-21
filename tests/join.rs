//! «Unirse» desde la app: «Clonar» descarga el proyecto con la sesión del invitado
//! y lo importa en los proyectos propios, sin pisar ninguno.

use reqwest::Url;

use tinta::config::Config;
use tinta::remote::{Role, SESSION_COOKIE};
use tinta::server;
use tinta::{paths, projects};

/// Servidor del anfitrión (solo la parte remota) en un puerto libre.
async fn host() -> (tempfile::TempDir, server::Shared, String) {
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    let dir = projects::create(&root, "Mi tesis").unwrap();
    std::fs::write(dir.join("capitulo.tex"), "Hola desde el anfitrión.\n").unwrap();
    let cfg = Config { dir: root, port: 4646, compile_timeout_secs: 60, max_upload_bytes: 1 << 20, tex_check: true, mobile: false };
    let st = server::build_state(cfg).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    st.set_public_host(Some(addr.clone()));
    let app = server::remote_router(st.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (t, st, addr)
}

fn session(st: &server::Shared, role: Role) -> String {
    let dir = paths::project_dir(&st.root, "Mi tesis").unwrap();
    let (_, token) = st.invites.create("Mi tesis", dir, role);
    let (s, _) = st.invites.redeem(&token).unwrap();
    format!("{SESSION_COOKIE}={s}")
}

#[tokio::test]
async fn clonar_copia_el_proyecto_en_los_propios_sin_pisar() {
    let (_t, st, addr) = host().await;
    let export = Url::parse(&format!("http://{addr}/api/projects/Mi%20tesis/export")).unwrap();
    let mine = tempfile::tempdir().unwrap();
    std::fs::create_dir(mine.path().join("Mi tesis")).unwrap(); // ya tengo uno con ese nombre

    let cookie = session(&st, Role::Full);
    let name = tinta::join::clone_into(&export, &cookie, mine.path()).await.unwrap();
    assert_eq!(name, "Mi tesis (2)");
    let copied = std::fs::read_to_string(mine.path().join("Mi tesis (2)/capitulo.tex")).unwrap();
    assert_eq!(copied, "Hola desde el anfitrión.\n");
    assert!(mine.path().join("Mi tesis (2)/main.tex").is_file());

    // Con una invitación que no permite clonar, no se copia nada.
    let cookie = session(&st, Role::Edit);
    let err = tinta::join::clone_into(&export, &cookie, mine.path()).await.unwrap_err();
    assert!(err.to_string().contains("no permite clonar"), "{err}");
    assert!(!mine.path().join("Mi tesis (3)").exists());
}
