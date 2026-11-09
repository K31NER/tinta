//! Servidor HTTP. Escucha solo en 127.0.0.1.
//!
//! El listener "local" (el puerto principal) da acceso completo, pero exige que
//! la cabecera `Host` sea `127.0.0.1:<puerto>` o `localhost:<puerto>` (protege
//! contra DNS rebinding) y que las peticiones que modifican estado traigan un
//! `Origin` local (protege contra CSRF desde otras webs).

mod api;
mod assets;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};

use crate::collab::Collab;
use crate::compile::Compiler;
use crate::config::Config;
use crate::paths;

pub struct AppState {
    pub cfg: Config,
    /// Raíz de proyectos, canonicalizada.
    pub root: PathBuf,
    pub collab: Arc<Collab>,
    /// Orígenes locales aceptados, p. ej. `http://127.0.0.1:4646`.
    pub local_hosts: Vec<String>,
}

pub type Shared = Arc<AppState>;

pub fn build_state(cfg: Config) -> Result<Shared> {
    std::fs::create_dir_all(&cfg.dir)?;
    let root = paths::canonical(&cfg.dir).map_err(|e| anyhow::anyhow!("{}: {e}", cfg.dir.display()))?;
    let port = cfg.port;
    Ok(Arc::new(AppState {
        collab: Collab::new(Arc::new(Compiler::new(
            Duration::from_secs(cfg.compile_timeout_secs),
            cfg.tex_check,
        ))),
        local_hosts: vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")],
        root,
        cfg,
    }))
}

pub fn local_router(state: Shared) -> Router {
    Router::new()
        .merge(api::routes())
        .merge(assets::routes())
        .layer(DefaultBodyLimit::max(state.cfg.max_upload_bytes))
        .layer(middleware::from_fn_with_state(state.clone(), local_guard))
        .with_state(state)
}

/// Comprueba `Host` y, en métodos que modifican estado o en WebSocket, `Origin`.
async fn local_guard(State(st): State<Shared>, req: Request, next: Next) -> Response {
    if !host_ok(req.headers(), &st.local_hosts) {
        return (StatusCode::FORBIDDEN, "Host no permitido").into_response();
    }
    let needs_origin = !matches!(*req.method(), Method::GET | Method::HEAD)
        || req.headers().contains_key(header::UPGRADE);
    if needs_origin && !origin_ok(req.headers(), &st.local_hosts) {
        return (StatusCode::FORBIDDEN, "Origin no permitido").into_response();
    }
    next.run(req).await
}

pub fn host_ok(h: &HeaderMap, allowed: &[String]) -> bool {
    h.get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|host| allowed.iter().any(|a| a.eq_ignore_ascii_case(host)))
}

pub fn origin_ok(h: &HeaderMap, allowed: &[String]) -> bool {
    h.get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .and_then(|o| o.strip_prefix("http://"))
        .is_some_and(|o| allowed.iter().any(|a| a.eq_ignore_ascii_case(o)))
}

pub async fn run(cfg: Config, open_browser: bool) -> Result<()> {
    let state = build_state(cfg)?;
    let addr = SocketAddr::from(([127, 0, 0, 1], state.cfg.port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("no se pudo usar el puerto {} (¿está ocupado? prueba con --port)", addr.port()))?;
    let url = format!("http://127.0.0.1:{}/", addr.port());
    println!("Tinta escuchando en {url}");
    println!("Proyectos en {}", state.root.display());
    println!("Pulsa Ctrl+C para salir.");
    if open_browser {
        if let Err(e) = open::that(&url) {
            eprintln!("No se pudo abrir el navegador ({e}); abre {url} a mano.");
        }
    }
    let collab = state.collab.clone();
    let _watcher = match crate::collab::watch::spawn(state.root.clone(), collab.clone()) {
        Ok(w) => Some(w),
        Err(e) => {
            eprintln!("Aviso: no se pudo vigilar la carpeta de proyectos ({e}); los cambios externos no se reflejarán.");
            None
        }
    };
    axum::serve(listener, local_router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            println!("\nCerrando Tinta…");
        })
        .await?;
    // Guardar lo que quede pendiente en las salas abiertas.
    for room in collab.rooms() {
        if let Err(e) = room.save() {
            eprintln!("No se pudo guardar {}: {e}", room.path.display());
        }
    }
    Ok(())
}
