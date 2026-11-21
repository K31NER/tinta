//! Servidor HTTP. Escucha **solo en 127.0.0.1**, en dos puertos:
//!
//! - **Local** (el puerto principal, p. ej. 4646): acceso completo. Exige que la
//!   cabecera `Host` sea `127.0.0.1:<puerto>` o `localhost:<puerto>` (protege
//!   contra DNS rebinding) y un `Origin` local en peticiones que modifican estado
//!   y en WebSocket (protege contra CSRF desde otras webs).
//! - **Remoto** (puerto efímero): solo lo usa `cloudflared`. Exige `Host` igual al
//!   dominio del túnel, una sesión válida (cookie canjeada con un token de
//!   invitación) y solo deja acceder al proyecto de esa invitación.
//!
//! La distinción local/remoto la decide el **socket que aceptó la conexión**, no
//! ninguna cabecera que el cliente pueda falsificar: el túnel solo llega al
//! puerto remoto.

mod api;
mod cloud_api;
mod library_api;
mod assets;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Context, Result};
use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::get;
use percent_encoding::{NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use tokio_util::sync::CancellationToken;
use tower_http::set_header::SetResponseHeaderLayer;

use crate::collab::Collab;
use crate::compile::Compiler;
use crate::config::Config;
use crate::paths;
use crate::remote::{Invites, RemoteSession, SESSION_COOKIE};
use crate::tunnel::Tunnel;

/// Quién hace la petición. Lo inserta el guardián de cada listener.
#[derive(Clone, Debug)]
pub enum Access {
    Local,
    Remote(RemoteSession),
}

pub struct AppState {
    pub cfg: Config,
    /// Raíz de proyectos, canonicalizada.
    pub root: PathBuf,
    pub collab: Arc<Collab>,
    /// `Host` aceptados en el listener local, p. ej. `127.0.0.1:4646`.
    pub local_hosts: Vec<String>,
    pub invites: Invites,
    /// Ajustes del usuario (nombre, API key y modelos del asistente).
    pub settings: crate::ai::Store,
    /// Dictado por voz (Whistle), cargado solo mientras se usa.
    pub voice: crate::voice::Voice,
    /// Traductor de la biblioteca (modelo y proceso aparte).
    pub translator: Arc<crate::translate::Translator>,
    /// Cómo se traducen las frases (el traductor real, o uno falso en las pruebas).
    pub translate_fn: RwLock<TranslateFn>,
    /// Papers que se están traduciendo ahora (un trabajo por paper).
    pub library_jobs: std::sync::Mutex<std::collections::HashSet<String>>,
    /// Respaldo en la nube (configuración, planificador y estado).
    pub cloud: Arc<crate::cloud::scheduler::Cloud>,
    tunnel: tokio::sync::Mutex<Option<Tunnel>>,
    /// Dominio público del túnel (`xxx.trycloudflare.com`), si está abierto.
    public_host: RwLock<Option<String>>,
    /// Puerto del listener remoto (al que apunta cloudflared).
    remote_port: AtomicU16,
    /// Se cancela al cerrar Tinta (cierra todos los WebSocket).
    pub shutdown: CancellationToken,
}

pub type Shared = Arc<AppState>;
/// Traduce frases (bloquea; se llama desde `spawn_blocking`).
pub type TranslateFn = Arc<dyn Fn(&[String]) -> Result<Vec<String>> + Send + Sync>;

pub fn build_state(cfg: Config) -> Result<Shared> {
    build_state_with(cfg, |root, nube_path| crate::cloud::scheduler::Cloud::new(crate::cloud::config::CloudStore::new(nube_path), root))
}

/// Como `build_state`, pero quien llama decide cómo se crea la nube (las pruebas la crean con
/// backends falsos). Recibe la raíz de proyectos y la ruta por defecto de `nube.json`.
#[doc(hidden)]
pub fn build_state_with(cfg: Config, make_cloud: impl FnOnce(PathBuf, PathBuf) -> Arc<crate::cloud::scheduler::Cloud>) -> Result<Shared> {
    std::fs::create_dir_all(&cfg.dir)?;
    let root = paths::canonical(&cfg.dir).map_err(|e| anyhow::anyhow!("{}: {e}", cfg.dir.display()))?;
    let port = cfg.port;
    let settings_path = crate::ai::default_settings_path(&root);
    let voice_dir = settings_path.parent().map(|d| d.join("whistle")).unwrap_or_else(|| root.join(".tinta-whistle"));
    let translator = crate::translate::Translator::new(settings_path.parent().map(|d| d.join("traductor")).unwrap_or_else(|| root.join(".tinta-traductor")));
    // `nube.json` va junto a los ajustes. Crearlo no lee ni escribe nada todavía.
    let nube_path = settings_path.parent().map(|d| d.join("nube.json")).unwrap_or_else(|| root.join(".tinta-nube.json"));
    let cloud = make_cloud(root.clone(), nube_path);
    let collab = Collab::new(Arc::new(Compiler::new(Duration::from_secs(cfg.compile_timeout_secs), cfg.tex_check)));
    if cfg.mobile {
        // Teléfono: la nube solo baja y no se compila (no hay TeX).
        cloud.set_viewer(true);
        collab.compiler().disable();
    }
    let c = cloud.clone();
    let _ = collab.on_saved.set(Arc::new(move |dir: &std::path::Path| c.saved(dir)));
    let c = cloud.clone();
    let _ = collab.on_opened.set(Arc::new(move |dir: &std::path::Path| c.opened(dir)));
    // Débil: la nube no mantiene vivo el editor (y no hay ciclo entre los dos).
    let co = Arc::downgrade(&collab);
    cloud.set_editor(Arc::new(move |dir: &std::path::Path| co.upgrade().is_some_and(|c| c.flush_for_cloud(dir))));
    Ok(Arc::new(AppState {
        collab,
        cloud,
        local_hosts: vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")],
        root,
        cfg,
        invites: Invites::default(),
        settings: crate::ai::Store::new(settings_path),
        voice: crate::voice::Voice::new(voice_dir),
        translator: translator.clone(),
        translate_fn: RwLock::new(Arc::new(move |s: &[String]| translator.translate_blocking(s))),
        library_jobs: std::sync::Mutex::new(Default::default()),
        tunnel: tokio::sync::Mutex::new(None),
        public_host: RwLock::new(None),
        remote_port: AtomicU16::new(0),
        shutdown: CancellationToken::new(),
    }))
}

impl AppState {
    pub fn tunnel_url(&self) -> Option<String> {
        self.public_host.read().unwrap().as_ref().map(|h| format!("https://{h}"))
    }

    /// Cambia la función con la que se traducen las frases (las pruebas ponen una falsa).
    pub fn set_translate_fn(&self, f: TranslateFn) {
        *self.translate_fn.write().unwrap() = f;
    }

    /// Fija el dominio público aceptado por el listener remoto (lo usa el túnel; y
    /// las pruebas, para simular un túnel).
    pub fn set_public_host(&self, host: Option<String>) {
        *self.public_host.write().unwrap() = host;
    }

    pub fn set_remote_port(&self, port: u16) {
        self.remote_port.store(port, Ordering::SeqCst);
    }

    /// Abre el túnel si no está abierto. Devuelve su URL pública.
    pub async fn ensure_tunnel(&self) -> Result<String> {
        let mut t = self.tunnel.lock().await;
        if let Some(t) = t.as_ref() {
            return Ok(t.url.clone());
        }
        let port = self.remote_port.load(Ordering::SeqCst);
        anyhow::ensure!(port != 0, "el listener remoto no está activo");
        let tunnel = Tunnel::start(port).await?;
        let url = tunnel.url.clone();
        self.set_public_host(Some(tunnel.host().to_string()));
        println!("Túnel abierto: {url}");
        *t = Some(tunnel);
        Ok(url)
    }

    /// Cierra el túnel y revoca todas las invitaciones y sesiones.
    pub async fn stop_tunnel(&self) {
        self.invites.revoke_all();
        self.set_public_host(None);
        if let Some(t) = self.tunnel.lock().await.take() {
            t.stop().await;
            println!("Túnel cerrado.");
        }
    }

    /// Token que corta un WebSocket: al cerrar Tinta y, si es remoto, al revocar.
    pub fn stop_token(&self, access: &Access) -> CancellationToken {
        let t = self.shutdown.child_token();
        if let Access::Remote(s) = access {
            let (session, t2) = (s.cancel.clone(), t.clone());
            tokio::spawn(async move {
                tokio::select! {
                    _ = session.cancelled() => t2.cancel(),
                    _ = t2.cancelled() => {}
                }
            });
        }
        t
    }
}

// 'wasm-unsafe-eval' solo permite compilar WebAssembly (descompresores de Parquet
// incluidos en nuestro propio bundle); eval de JavaScript sigue prohibido.
const CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' ws: wss:; \
    worker-src 'self' blob:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

fn security_headers(r: Router) -> Router {
    r.layer(SetResponseHeaderLayer::if_not_present(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP)))
        .layer(SetResponseHeaderLayer::overriding(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer")))
        .layer(SetResponseHeaderLayer::overriding(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")))
        .layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")))
}

pub fn local_router(state: Shared) -> Router {
    security_headers(
        Router::new()
            .merge(api::local_routes())
            .merge(api::project_routes())
            // Biblioteca: solo en el listener local (nunca por el túnel).
            .merge(library_api::routes())
            // Nube: también solo en el listener local.
            .merge(cloud_api::routes())
            .merge(assets::routes())
            .layer(DefaultBodyLimit::max(state.cfg.max_upload_bytes))
            .layer(middleware::from_fn_with_state(state.clone(), local_guard))
            .with_state(state),
    )
}

pub fn remote_router(state: Shared) -> Router {
    security_headers(
        Router::new()
            .route("/join/{token}", get(join))
            .merge(api::project_routes())
            .merge(assets::routes())
            .layer(DefaultBodyLimit::max(state.cfg.max_upload_bytes))
            .layer(middleware::from_fn_with_state(state.clone(), remote_guard))
            .with_state(state),
    )
}

fn needs_origin(req: &Request) -> bool {
    !matches!(*req.method(), Method::GET | Method::HEAD) || req.headers().contains_key(header::UPGRADE)
}

/// Guardián del listener local.
async fn local_guard(State(st): State<Shared>, mut req: Request, next: Next) -> Response {
    if !host_ok(req.headers(), &st.local_hosts) {
        return (StatusCode::FORBIDDEN, "Host no permitido").into_response();
    }
    if needs_origin(&req) && !origin_ok(req.headers(), "http://", &st.local_hosts) {
        return (StatusCode::FORBIDDEN, "Origin no permitido").into_response();
    }
    req.extensions_mut().insert(Access::Local);
    next.run(req).await
}

/// Guardián del listener remoto (todo lo que entra por el túnel).
async fn remote_guard(State(st): State<Shared>, mut req: Request, next: Next) -> Response {
    let Some(public) = st.public_host.read().unwrap().clone() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "El túnel está cerrado").into_response();
    };
    let allowed = [public];
    if !host_ok(req.headers(), &allowed) {
        return (StatusCode::FORBIDDEN, "Host no permitido").into_response();
    }
    if needs_origin(&req) && !origin_ok(req.headers(), "https://", &allowed) {
        return (StatusCode::FORBIDDEN, "Origin no permitido").into_response();
    }
    let path = req.uri().path().to_string();
    if path.starts_with("/join/") {
        return next.run(req).await;
    }
    let Some(session) = cookie(req.headers(), SESSION_COOKIE).and_then(|t| st.invites.session(&t)) else {
        return message_page(StatusCode::UNAUTHORIZED, "Necesitas una invitación", "Abre el enlace de invitación que te enviaron. Si ya lo usaste, puede que haya sido revocado o que el túnel se haya cerrado.");
    };
    if path == "/" {
        return Redirect::to(&project_url(&session.project)).into_response();
    }
    if !remote_path_ok(&path, &session.project) {
        return (StatusCode::FORBIDDEN, "Esta invitación no da acceso a esa ruta").into_response();
    }
    if !role_allows(session.role.get(), req.method(), &path) {
        return (StatusCode::FORBIDDEN, "Tu invitación no te da permiso para esto").into_response();
    }
    req.extensions_mut().insert(Access::Remote(session));
    next.run(req).await
}

/// Qué permite cada rol (además de la lista blanca de rutas):
/// - «solo ver»: solo lecturas (y ponerse nombre); el WebSocket del documento
///   ignora sus cambios.
/// - «editor»: todo menos clonar.
/// - «completo»: todo, incluido descargar el proyecto en .zip.
pub fn role_allows(role: crate::remote::Role, method: &Method, path: &str) -> bool {
    if path.starts_with("/api/projects/") && path.ends_with("/export") {
        return role.can_clone() && *method == Method::GET;
    }
    if path == "/api/me/name" || role.can_edit() {
        return true;
    }
    matches!(*method, Method::GET | Method::HEAD)
}

/// Lista blanca de rutas para un invitado del proyecto `project`.
pub fn remote_path_ok(path: &str, project: &str) -> bool {
    if path.starts_with("/assets/") || path == "/api/me" || path == "/api/me/name" {
        return true;
    }
    for prefix in ["/p/", "/api/projects/", "/ws/doc/", "/ws/events/"] {
        if let Some(rest) = path.strip_prefix(prefix) {
            let seg = rest.split('/').next().unwrap_or("");
            let Ok(name) = percent_decode_str(seg).decode_utf8() else { return false };
            let has_sub = rest.len() > seg.len() + 1;
            return name == project && (prefix == "/p/" || prefix == "/ws/events/" || has_sub);
        }
    }
    false
}

fn project_url(project: &str) -> String {
    format!("/p/{}", utf8_percent_encode(project, NON_ALPHANUMERIC))
}

/// Canjea el token de invitación por una cookie de sesión y redirige al proyecto
/// (así el token desaparece de la barra de direcciones).
async fn join(State(st): State<Shared>, Path(token): Path<String>) -> Response {
    match st.invites.redeem(&token) {
        Some((session_token, session)) => {
            let cookie = format!("{SESSION_COOKIE}={session_token}; Path=/; HttpOnly; Secure; SameSite=Lax");
            let mut res = Redirect::to(&project_url(&session.project)).into_response();
            res.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).unwrap());
            res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            res
        }
        None => message_page(StatusCode::NOT_FOUND, "Invitación no válida", "Este enlace no existe, fue revocado o el túnel se cerró. Pide uno nuevo a quien te invitó."),
    }
}

fn message_page(code: StatusCode, title: &str, text: &str) -> Response {
    let html = format!(
        "<!doctype html><html lang=\"es\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">\
         <title>{title} · Tinta</title><link rel=\"stylesheet\" href=\"/assets/styles.css\">\
         <main class=\"home\"><h1>{title}</h1><p class=\"sub\">{text}</p></main></html>"
    );
    (code, Html(html)).into_response()
}

fn cookie(h: &HeaderMap, name: &str) -> Option<String> {
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|kv| {
        let (k, v) = kv.trim().split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

pub fn host_ok(h: &HeaderMap, allowed: &[String]) -> bool {
    h.get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|host| allowed.iter().any(|a| a.eq_ignore_ascii_case(host)))
}

pub fn origin_ok(h: &HeaderMap, scheme: &str, allowed: &[String]) -> bool {
    h.get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .and_then(|o| o.strip_prefix(scheme))
        .is_some_and(|o| allowed.iter().any(|a| a.eq_ignore_ascii_case(o)))
}

/// Servidor en marcha. `stop()` lo apaga en orden: cierra conexiones y túnel y guarda.
pub struct Running {
    pub url: String,
    pub port: u16,
    pub root: PathBuf,
    shutdown: CancellationToken,
    task: tokio::task::JoinHandle<Result<()>>,
}

impl Running {
    /// Termina cuando el servidor se detiene (por `stop()` o por un error).
    pub async fn wait(&mut self) -> Result<()> {
        (&mut self.task).await.context("el servidor terminó de forma inesperada")?
    }

    pub async fn stop(mut self) -> Result<()> {
        self.shutdown.cancel();
        self.wait().await
    }
}

/// Abre los puertos y arranca el servidor en segundo plano.
pub async fn start(cfg: Config) -> Result<Running> {
    let state = build_state(cfg)?;
    let addr = SocketAddr::from(([127, 0, 0, 1], state.cfg.port));
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("no se pudo usar el puerto {} (¿está ocupado? prueba con --port)", addr.port()))?;
    // Listener remoto: también solo en 127.0.0.1; únicamente cloudflared lo usa.
    let remote_listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    state.set_remote_port(remote_listener.local_addr()?.port());
    let port = listener.local_addr()?.port();

    let collab = state.collab.clone();
    let watcher = match crate::collab::watch::spawn(state.root.clone(), collab.clone()) {
        Ok(w) => Some(w),
        Err(e) => {
            eprintln!("Aviso: no se pudo vigilar la carpeta de proyectos ({e}); los cambios externos no se reflejarán.");
            None
        }
    };

    let shutdown = state.shutdown.clone();
    tokio::spawn(state.cloud.clone().run(shutdown.clone()));
    let local = axum::serve(listener, local_router(state.clone()))
        .with_graceful_shutdown(shutdown.clone().cancelled_owned());
    let remote = axum::serve(remote_listener, remote_router(state.clone()))
        .with_graceful_shutdown(shutdown.clone().cancelled_owned());
    let root = state.root.clone();
    let task = tokio::spawn(async move {
        let _watcher = watcher;
        let served = tokio::try_join!(local.into_future(), remote.into_future());
        state.shutdown.cancel();
        // Cerrar el túnel (mata cloudflared) y revocar todo.
        state.stop_tunnel().await;
        // Guardar lo que quede pendiente en las salas abiertas.
        for room in collab.rooms() {
            if let Err(e) = room.save() {
                eprintln!("No se pudo guardar {}: {e}", room.path.display());
            }
        }
        served?;
        Ok(())
    });
    Ok(Running { url: format!("http://127.0.0.1:{port}/"), port, root, shutdown, task })
}

/// Modo terminal: arranca, abre el navegador y espera a Ctrl+C.
pub async fn run(cfg: Config, open_browser: bool) -> Result<()> {
    let mut srv = start(cfg).await?;
    println!("Tinta escuchando en {}", srv.url);
    println!("Proyectos en {}", srv.root.display());
    println!("Pulsa Ctrl+C para salir.");
    if open_browser {
        if let Err(e) = open::that(&srv.url) {
            eprintln!("No se pudo abrir el navegador ({e}); abre {} a mano.", srv.url);
        }
    }
    tokio::select! {
        r = srv.wait() => r,
        _ = tokio::signal::ctrl_c() => {
            println!("\nCerrando Tinta…");
            srv.stop().await
        }
    }
}
