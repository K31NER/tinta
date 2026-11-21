//! API JSON.

use axum::body::Bytes;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::{Access, Shared};
use axum::Extension;
use crate::collab;
use crate::compile::{self, CompileResult};
use crate::paths::{self, PathError};
use crate::projects;

pub struct ApiError(pub(super) StatusCode, pub(super) String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<PathError> for ApiError {
    fn from(e: PathError) -> Self {
        let code = match e {
            PathError::NotFound => StatusCode::NOT_FOUND,
            PathError::Outside => StatusCode::FORBIDDEN,
            PathError::Invalid(_) => StatusCode::BAD_REQUEST,
        };
        ApiError(code, e.to_string())
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        ApiError(StatusCode::BAD_REQUEST, e.to_string())
    }
}

impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
    }
}

pub(super) type ApiResult<T> = Result<T, ApiError>;

/// Rutas solo para el usuario local (lista de proyectos, invitaciones, túnel).
pub fn local_routes() -> Router<Shared> {
    Router::new()
        .route("/api/projects", get(list_projects).post(create_project))
        .route("/api/organize", get(get_organize).put(put_organize))
        .route("/api/projects/import", post(import_project))
        .route("/api/projects/{name}", axum::routing::patch(rename_project).delete(delete_project))
        .route("/api/projects/{name}/invites", get(list_invites).post(create_invite))
        .route("/api/invites/{id}", axum::routing::delete(revoke_invite).patch(set_invite_role))
        .route("/api/app", get(app_info))
        .route("/api/app/uninstall", post(app_uninstall))
        .route("/api/app/join", post(app_join))
        .route("/api/projects/{name}/save", post(save_to_downloads))
        .route("/api/projects/{name}/thumb", get(get_thumb).put(put_thumb))
        .route("/api/projects/{name}/history", get(history_list))
        .route("/api/projects/{name}/history/version", get(history_version))
        .route("/api/projects/{name}/trust", post(trust_file))
        .route("/api/settings", get(get_settings).put(put_settings))
        .route("/api/ai/models", get(ai_models))
        .route("/api/ai/chat", post(ai_chat))
        .route("/api/voice", get(voice_status))
        .route("/api/voice/transcribe", post(voice_transcribe))
        .route("/api/voice/unload", post(voice_unload))
        .route("/api/tunnel", get(tunnel_status))
        .route("/api/tunnel/start", post(tunnel_start))
        .route("/api/tunnel/stop", post(tunnel_stop))
}

/// Rutas de un proyecto (para locales y para invitados de ese proyecto).
pub fn project_routes() -> Router<Shared> {
    Router::new()
        .route("/api/me", get(me))
        .route("/api/me/name", axum::routing::put(set_my_name))
        .route("/api/projects/{name}/files", get(list_files))
        .route("/api/projects/{name}/file", get(read_file).put(write_file).delete(delete_file))
        .route("/api/projects/{name}/folder", post(create_folder))
        .route("/api/projects/{name}/move", post(move_entry))
        .route("/api/projects/{name}/search", get(search_project))
        .route("/api/projects/{name}/compile", post(compile_project))
        .route("/api/projects/{name}/pdf", get(get_pdf))
        .route("/api/projects/{name}/export", get(export_project))
        .route("/api/projects/{name}/symbols", get(project_symbols))
        .route("/api/projects/{name}/synctex/view", get(synctex_view))
        .route("/api/projects/{name}/synctex/edit", get(synctex_edit))
        .route("/ws/doc/{name}/{*path}", get(ws_doc))
        .route("/ws/events/{name}", get(ws_events))
}

async fn me(State(st): State<Shared>, Extension(access): Extension<Access>) -> Json<serde_json::Value> {
    match access {
        Access::Local => {
            let saved = st.settings.load().name;
            let name = if saved.is_empty() {
                std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default()
            } else {
                saved
            };
            Json(json!({ "role": "local", "name": name }))
        }
        Access::Remote(s) => Json(json!({ "role": "remote", "project": s.project, "access": s.role.get() })),
    }
}

// ── Ajustes y asistente de IA (solo local) ──

async fn get_settings(State(st): State<Shared>) -> Json<crate::ai::PublicSettings> {
    Json(st.settings.load().public())
}

async fn put_settings(
    State(st): State<Shared>,
    Json(patch): Json<crate::ai::SettingsPatch>,
) -> ApiResult<Json<crate::ai::PublicSettings>> {
    let st2 = st.clone();
    let s = tokio::task::spawn_blocking(move || st2.settings.update(patch))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(s.public()))
}

async fn ai_models() -> ApiResult<Json<serde_json::Value>> {
    let models = crate::ai::free_models().await.map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json(json!({ "models": models, "router": crate::ai::FREE_ROUTER })))
}

/// Respuesta del asistente en streaming: una línea JSON por evento.
async fn ai_chat(State(st): State<Shared>, Json(req): Json<crate::ai::ChatRequest>) -> Response {
    let settings = st.settings.load();
    let (tx, rx) = tokio::sync::mpsc::channel::<crate::ai::ChatEvent>(64);
    tokio::spawn(crate::ai::chat(settings, req, tx));
    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        let ev = rx.recv().await?;
        let mut line = serde_json::to_vec(&ev).unwrap_or_default();
        line.push(b'\n');
        Some((Ok::<_, std::convert::Infallible>(axum::body::Bytes::from(line)), rx))
    });
    (
        [
            (header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        axum::body::Body::from_stream(stream),
    )
        .into_response()
}

// ── Favoritos y grupos de la portada (solo local) ──

async fn get_organize(State(st): State<Shared>) -> Json<crate::organize::Organize> {
    Json(crate::organize::load(&st.root))
}

async fn put_organize(
    State(st): State<Shared>,
    Json(body): Json<crate::organize::Organize>,
) -> ApiResult<Json<crate::organize::Organize>> {
    crate::organize::save(&st.root, body).map(Json).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

/// El invitado dice cómo se llama (para la lista de «Invitar a colaborar»).
async fn set_my_name(
    State(st): State<Shared>,
    Extension(access): Extension<Access>,
    Json(body): Json<NameBody>,
) -> Json<serde_json::Value> {
    if let Access::Remote(s) = access {
        st.invites.set_name(&s.key, &body.name);
    }
    Json(json!({ "ok": true }))
}

async fn list_invites(State(st): State<Shared>, Path(name): Path<String>) -> ApiResult<Json<serde_json::Value>> {
    paths::project_dir(&st.root, &name)?;
    Ok(Json(json!({ "invites": st.invites.list(Some(&name)), "tunnel": st.tunnel_url() })))
}

#[derive(Deserialize, Default)]
struct RoleBody {
    #[serde(default)]
    role: crate::remote::Role,
}

async fn create_invite(
    State(st): State<Shared>,
    Path(name): Path<String>,
    body: Option<Json<RoleBody>>,
) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let role = body.map(|b| b.0.role).unwrap_or_default();
    let base = st.ensure_tunnel().await.map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?;
    let (id, token) = st.invites.create(&name, dir, role);
    Ok(Json(json!({ "id": id, "url": format!("{base}/join/{token}") })))
}

async fn set_invite_role(
    State(st): State<Shared>,
    Path(id): Path<String>,
    Json(body): Json<RoleBody>,
) -> ApiResult<Json<serde_json::Value>> {
    if st.invites.set_role(&id, body.role) {
        Ok(Json(json!({ "ok": true })))
    } else {
        Err(ApiError(StatusCode::NOT_FOUND, "invitación no encontrada".into()))
    }
}

async fn revoke_invite(State(st): State<Shared>, Path(id): Path<String>) -> ApiResult<Json<serde_json::Value>> {
    if st.invites.revoke(&id) {
        Ok(Json(json!({ "ok": true })))
    } else {
        Err(ApiError(StatusCode::NOT_FOUND, "invitación no encontrada".into()))
    }
}

async fn tunnel_status(State(st): State<Shared>) -> Json<serde_json::Value> {
    Json(json!({ "running": st.tunnel_url().is_some(), "url": st.tunnel_url() }))
}

async fn tunnel_start(State(st): State<Shared>) -> ApiResult<Json<serde_json::Value>> {
    let url = st.ensure_tunnel().await.map_err(|e| ApiError(StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json(json!({ "running": true, "url": url })))
}

async fn tunnel_stop(State(st): State<Shared>) -> Json<serde_json::Value> {
    st.stop_tunnel().await;
    Json(json!({ "running": false }))
}

async fn list_projects(State(st): State<Shared>) -> ApiResult<Json<serde_json::Value>> {
    Ok(Json(json!({ "projects": projects::list(&st.root)?, "root": st.root })))
}

#[derive(Deserialize)]
struct NewProject {
    name: String,
    /// Plantilla de `main.tex` (ver `templates`); por defecto, artículo.
    #[serde(default)]
    template: Option<String>,
}

async fn create_project(State(st): State<Shared>, Json(body): Json<NewProject>) -> ApiResult<Json<serde_json::Value>> {
    let template = match body.template.as_deref() {
        None | Some("") => projects::TEMPLATE,
        Some(id) => crate::templates::get(id).ok_or_else(|| ApiError(StatusCode::BAD_REQUEST, "plantilla desconocida".into()))?,
    };
    projects::create_with(&st.root, &body.name, template)?;
    Ok(Json(json!({ "name": body.name.trim() })))
}

async fn list_files(State(st): State<Shared>, Path(name): Path<String>) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let (files, dirs) = projects::list_tree(&dir)?;
    Ok(Json(json!({ "files": files, "dirs": dirs, "main": projects::main_file(&dir) })))
}

async fn create_folder(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Query(q): Query<FileQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let rel = projects::create_folder(&dir, &q.path).map_err(|e| match e.downcast_ref::<PathError>() {
        Some(_) => ApiError(StatusCode::BAD_REQUEST, e.to_string()),
        None => ApiError(StatusCode::CONFLICT, e.to_string()),
    })?;
    st.collab.hub(&dir).send(json!({ "type": "files_changed" }));
    Ok(Json(json!({ "path": rel })))
}

/// Borra (a la papelera del sistema) un archivo o carpeta. No se permite si
/// alguien lo está editando: su sala lo volvería a guardar.
async fn delete_file(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Query(q): Query<FileQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    if st.collab.in_use(&dir, q.path.trim_end_matches('/')) {
        return Err(ApiError(StatusCode::CONFLICT, "está abierto en el editor (tuyo o de un invitado); abre otro archivo y vuelve a intentarlo".into()));
    }
    let d = dir.clone();
    let rel = tokio::task::spawn_blocking(move || projects::trash_entry(&d, &q.path))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| match e.downcast_ref::<PathError>() {
            Some(PathError::NotFound) => ApiError(StatusCode::NOT_FOUND, "no existe".into()),
            Some(_) => ApiError(StatusCode::BAD_REQUEST, e.to_string()),
            None => ApiError(StatusCode::CONFLICT, e.to_string()),
        })?;
    st.collab.hub(&dir).send(json!({ "type": "files_changed" }));
    Ok(Json(json!({ "path": rel })))
}

#[derive(Deserialize)]
struct FileQuery {
    path: String,
}

#[derive(Deserialize)]
struct MoveBody {
    from: String,
    to: String,
}

/// Renombra o mueve un archivo o carpeta. Como al borrar, no se permite si
/// alguien lo está editando (su sala lo volvería a crear con el nombre viejo).
async fn move_entry(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Json(body): Json<MoveBody>,
) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let from = body.from.trim_end_matches('/').to_string();
    if st.collab.in_use(&dir, &from) {
        return Err(ApiError(StatusCode::CONFLICT, "está abierto en el editor (tuyo o de un invitado); abre otro archivo y vuelve a intentarlo".into()));
    }
    let d = dir.clone();
    let rel = tokio::task::spawn_blocking(move || projects::move_entry(&d, &from, &body.to))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| match e.downcast_ref::<PathError>() {
            Some(PathError::NotFound) => ApiError(StatusCode::NOT_FOUND, "no existe".into()),
            Some(_) => ApiError(StatusCode::BAD_REQUEST, e.to_string()),
            None => ApiError(StatusCode::CONFLICT, e.to_string()),
        })?;
    st.collab.hub(&dir).send(json!({ "type": "files_changed" }));
    Ok(Json(json!({ "path": rel })))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: String,
}

/// Busca un texto en todos los archivos de texto del proyecto.
async fn search_project(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let collab = st.collab.clone();
    let hits = tokio::task::spawn_blocking(move || crate::search::search(&dir, &collab, q.q.trim()))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let more = hits.len() >= crate::search::MAX_HITS;
    Ok(Json(json!({ "hits": hits, "more": more })))
}

// ── Historial de versiones (solo local) ──

/// Texto actual de un archivo: el de su sala si está abierto; si no, el del disco.
fn current_text(st: &Shared, dir: &std::path::Path, rel: &str) -> ApiResult<String> {
    if let Some(room) = st.collab.room_if_open(dir, rel) {
        return Ok(room.content());
    }
    let full = paths::resolve_existing(dir, rel)?;
    Ok(String::from_utf8_lossy(&std::fs::read(full)?).into_owned())
}

async fn history_list(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Query(q): Query<FileQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    paths::validate_rel_path(&q.path)?;
    // Lo que hay ahora mismo también queda guardado, para poder volver a ello tras restaurar.
    if let Ok(now) = current_text(&st, &dir, &q.path) {
        crate::history::snapshot(&dir, &q.path, &now, true);
    }
    Ok(Json(json!({ "versions": crate::history::list(&dir, &q.path) })))
}

#[derive(Deserialize)]
struct VersionQuery {
    path: String,
    id: u64,
}

/// Una versión guardada y sus diferencias con el texto actual.
async fn history_version(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Query(q): Query<VersionQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    paths::validate_rel_path(&q.path)?;
    let old = crate::history::read(&dir, &q.path, q.id).ok_or(PathError::NotFound)?;
    let now = current_text(&st, &dir, &q.path).unwrap_or_default();
    let diff = crate::history::diff(&old, &now);
    Ok(Json(json!({ "text": old, "diff": diff })))
}

// ── Miniatura de la portada (solo local) ──

fn thumb_path(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join(projects::INTERNAL_DIR).join("thumb.jpg")
}

/// La miniatura guardada, si es al menos tan reciente como el PDF. Si no (o si
/// no hay), 404: la portada la dibuja a partir del PDF y la sube.
async fn get_thumb(State(st): State<Shared>, Path(name): Path<String>, headers: axum::http::HeaderMap) -> ApiResult<Response> {
    let dir = paths::project_dir(&st.root, &name)?;
    let missing = || ApiError(StatusCode::NOT_FOUND, "sin miniatura".into());
    let thumb = thumb_path(&dir);
    let meta = std::fs::metadata(&thumb).map_err(|_| missing())?;
    let made = meta.modified().map_err(|_| missing())?;
    let pdf = projects::main_file(&dir).map(|m| compile::build_dir(&dir).join(format!("{}.pdf", m.trim_end_matches(".tex"))));
    if let Some(pdf_time) = pdf.and_then(|p| std::fs::metadata(p).ok()).and_then(|m| m.modified().ok()) {
        if pdf_time > made {
            return Err(missing());
        }
    }
    let stamp = made.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let etag = format!("\"{stamp:x}-{:x}\"", meta.len());
    let cache = [(header::CACHE_CONTROL, "no-cache".to_string()), (header::ETAG, etag.clone())];
    if headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some(etag.as_str()) {
        return Ok((StatusCode::NOT_MODIFIED, cache).into_response());
    }
    let data = tokio::fs::read(&thumb).await.map_err(|_| missing())?;
    Ok((cache, [(header::CONTENT_TYPE, "image/jpeg")], data).into_response())
}

async fn put_thumb(State(st): State<Shared>, Path(name): Path<String>, body: Bytes) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    if body.len() > 400 * 1024 || !body.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "la miniatura debe ser un JPEG de menos de 400 kB".into()));
    }
    let path = thumb_path(&dir);
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(&path, &body).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn read_file(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Query(q): Query<FileQuery>,
) -> ApiResult<Response> {
    let dir = paths::project_dir(&st.root, &name)?;
    let full = paths::resolve_existing(&dir, &q.path)?;
    if !full.is_file() {
        return Err(PathError::NotFound.into());
    }
    let data = tokio::fs::read(&full).await?;
    let mime = mime_guess::from_path(&full).first_or_octet_stream();
    Ok((
        [(header::CONTENT_TYPE, mime.to_string()), (header::CACHE_CONTROL, "no-store".into())],
        data,
    )
        .into_response())
}

#[derive(Deserialize)]
struct WriteQuery {
    path: String,
    #[serde(default)]
    overwrite: bool,
}

/// Crea o sube un archivo (texto o imagen). Sin `overwrite=true` no pisa uno existente.
async fn write_file(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Query(q): Query<WriteQuery>,
    body: Bytes,
) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let full = paths::resolve_for_write(&dir, &q.path)?;
    if full.is_dir() {
        return Err(ApiError(StatusCode::CONFLICT, "ya existe una carpeta con ese nombre".into()));
    }
    use tokio::io::AsyncWriteExt;
    if q.overwrite {
        // Sobrescribir: se escribe aparte y se reemplaza de una vez (nunca se ve a medias).
        let tmp = full.with_file_name(format!(
            ".{}.tinta-tmp",
            full.file_name().and_then(|n| n.to_str()).unwrap_or("archivo")
        ));
        let mut f = tokio::fs::File::create(&tmp).await?;
        let written = async {
            f.write_all(&body).await?;
            f.flush().await?;
            drop(f);
            tokio::fs::rename(&tmp, &full).await
        }
        .await;
        if let Err(e) = written {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e.into());
        }
    } else {
        let mut f = tokio::fs::OpenOptions::new().write(true).create_new(true).open(&full).await.map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => ApiError(StatusCode::CONFLICT, "ya existe un archivo con ese nombre".into()),
            _ => e.into(),
        })?;
        // Sin `flush`, tokio puede responder antes de que el contenido llegue al disco.
        f.write_all(&body).await?;
        f.flush().await?;
    }
    Ok(Json(json!({ "ok": true, "path": q.path, "size": body.len() })))
}

#[derive(Deserialize)]
struct TrustBody {
    path: String,
}

/// Marca una clase o estilo del proyecto como de confianza (solo el usuario local):
/// la validación de seguridad no lo analiza mientras su contenido no cambie.
async fn trust_file(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Json(body): Json<TrustBody>,
) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    paths::validate_rel_path(&body.path)?;
    let rel = body.path.clone();
    tokio::task::spawn_blocking(move || compile::trust::trust(&dir, &rel))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(json!({ "ok": true })))
}

async fn compile_project(State(st): State<Shared>, Path(name): Path<String>) -> ApiResult<Json<CompileResult>> {
    if st.cfg.mobile {
        return Err(ApiError(StatusCode::CONFLICT, compile::NO_COMPILE_MOBILE.into()));
    }
    let dir = paths::project_dir(&st.root, &name)?;
    let hub = st.collab.hub(&dir);
    // Guardar antes lo que haya pendiente en las salas abiertas del proyecto.
    for room in st.collab.rooms().into_iter().filter(|r| r.project == dir) {
        let _ = tokio::task::spawn_blocking(move || room.save()).await;
    }
    hub.send(json!({ "type": "compiling" }));
    let r = st.collab.compiler().compile(&dir).await;
    hub.publish_result(&r);
    Ok(Json(r))
}

async fn ws_doc(
    State(st): State<Shared>,
    Path((name, path)): Path<(String, String)>,
    Extension(access): Extension<Access>,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    let dir = paths::project_dir(&st.root, &name)?;
    if !collab::is_text_file(&path) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "solo se pueden editar archivos de texto".into()));
    }
    let full = paths::resolve_existing(&dir, &path)?;
    let len = std::fs::metadata(&full)?.len();
    if len as usize > st.cfg.max_upload_bytes {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "archivo demasiado grande".into()));
    }
    let collab = st.collab.clone();
    let stop = st.stop_token(&access);
    let role = match &access {
        Access::Remote(s) => Some(s.role.clone()),
        Access::Local => None,
    };
    let room = collab.join(&dir, &path, &full).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(ws
        .max_message_size(st.cfg.max_upload_bytes * 2)
        .on_failed_upgrade({
            let collab = collab.clone();
            let room = room.clone();
            move |_| collab.leave(&room)
        })
        .on_upgrade(move |socket| collab::ws::serve_doc(collab, room, socket, stop, role)))
}

async fn ws_events(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Extension(access): Extension<Access>,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    let dir = paths::project_dir(&st.root, &name)?;
    let hub = st.collab.hub(&dir);
    let stop = st.stop_token(&access);
    Ok(ws.max_message_size(64 * 1024).on_upgrade(move |socket| collab::ws::serve_events(hub, socket, stop)))
}

#[derive(Deserialize)]
struct PdfQuery {
    #[serde(default)]
    download: bool,
}

async fn get_pdf(State(st): State<Shared>, Path(name): Path<String>, Query(q): Query<PdfQuery>) -> ApiResult<Response> {
    let dir = paths::project_dir(&st.root, &name)?;
    let main = projects::main_file(&dir).ok_or(PathError::NotFound)?;
    let pdf = compile::build_dir(&dir).join(format!("{}.pdf", main.trim_end_matches(".tex")));
    let data = tokio::fs::read(&pdf).await.map_err(|_| ApiError(StatusCode::NOT_FOUND, "aún no hay PDF".into()))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::CONTENT_DISPOSITION, format!("{}; filename=\"{}.pdf\"", if q.download { "attachment" } else { "inline" }, sanitize(&name))),
        ],
        data,
    )
        .into_response())
}

/// Descarga el proyecto en .zip (local, o invitado con rol «completo»: «Clonar»).
async fn export_project(State(st): State<Shared>, Path(name): Path<String>) -> ApiResult<Response> {
    let data = zip_bytes(&st, &name).await?;
    let utf8: String = percent_encoding::utf8_percent_encode(&name, percent_encoding::NON_ALPHANUMERIC).to_string();
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}.zip\"; filename*=UTF-8''{utf8}.zip", sanitize(&name))),
        ],
        data,
    )
        .into_response())
}

async fn zip_bytes(st: &Shared, name: &str) -> ApiResult<Vec<u8>> {
    let dir = paths::project_dir(&st.root, name)?;
    // Guardar antes lo que se esté editando, para que el .zip esté al día.
    for room in st.collab.rooms() {
        if room.path.starts_with(&dir) {
            let _ = room.save();
        }
    }
    let n = name.to_string();
    Ok(tokio::task::spawn_blocking(move || projects::export_zip(&dir, &n))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??)
}

#[derive(Deserialize)]
struct SaveQuery {
    what: String,
}

/// Guarda el PDF o el .zip del proyecto en la carpeta Descargas (sin pisar nada)
/// y lo muestra: abre el PDF, o señala el .zip en el Explorador o el Finder.
///
/// Lo usa la app de escritorio en vez de la descarga del WebView, que en macOS
/// (WKWebView) fallaba. Solo para el usuario local.
async fn save_to_downloads(State(st): State<Shared>, Path(name): Path<String>, Query(q): Query<SaveQuery>) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let (data, ext) = match q.what.as_str() {
        "pdf" => {
            let main = projects::main_file(&dir).ok_or(PathError::NotFound)?;
            let pdf = compile::build_dir(&dir).join(format!("{}.pdf", main.trim_end_matches(".tex")));
            let data = tokio::fs::read(&pdf).await.map_err(|_| ApiError(StatusCode::NOT_FOUND, "Aún no hay PDF: compila primero".into()))?;
            (data, "pdf")
        }
        "zip" => (zip_bytes(&st, &name).await?, "zip"),
        _ => return Err(ApiError(StatusCode::BAD_REQUEST, "tipo de descarga desconocido".into())),
    };
    let stem = std::path::Path::new(&name).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| "documento".into());
    save_in_downloads(stem, ext, data).await
}

/// Guarda `data` en Descargas como «stem.ext» (sin pisar nada) y lo muestra: abre
/// el PDF o señala el archivo en el Explorador o el Finder.
pub(super) async fn save_in_downloads(stem: String, ext: &'static str, data: Vec<u8>) -> ApiResult<Json<serde_json::Value>> {
    let path = tokio::task::spawn_blocking(move || -> anyhow::Result<std::path::PathBuf> {
        use anyhow::Context;
        let downloads = directories::UserDirs::new()
            .and_then(|d| d.download_dir().map(|p| p.to_path_buf()).or_else(|| Some(d.home_dir().join("Downloads"))))
            .context("No se encontró la carpeta Descargas")?;
        std::fs::create_dir_all(&downloads).with_context(|| format!("No se pudo crear {}", downloads.display()))?;
        let path = crate::app::free_name(&downloads, &stem, ext);
        std::fs::write(&path, &data).with_context(|| {
            format!("No se pudo guardar en {} (en macOS, revisa en Ajustes del Sistema → Privacidad y seguridad → Archivos y carpetas que Tinta tenga acceso a Descargas)", path.display())
        })?;
        if ext == "pdf" {
            let _ = open::that_detached(&path);
        } else {
            crate::app::reveal(&path);
        }
        Ok(path)
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")))?;
    Ok(Json(json!({
        "name": path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
        "path": path.display().to_string(),
    })))
}

fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

// ── SyncTeX ──

/// Datos de SyncTeX ya leídos, por archivo; se releen solo si cambia el archivo
/// (fecha y tamaño). El editor los pide a menudo al «seguir el cursor».
type SyncCache = std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, (std::time::SystemTime, u64, std::sync::Arc<crate::synctex::SyncTex>)>>;
static SYNCTEX_CACHE: std::sync::LazyLock<SyncCache> = std::sync::LazyLock::new(Default::default);

fn load_synctex(dir: &std::path::Path) -> ApiResult<std::sync::Arc<crate::synctex::SyncTex>> {
    let main = projects::main_file(dir).ok_or(PathError::NotFound)?;
    let gz = compile::build_dir(dir).join(format!("{}.synctex.gz", main.trim_end_matches(".tex")));
    let missing = || ApiError(StatusCode::NOT_FOUND, "aún no hay datos de SyncTeX; compila primero".into());
    let meta = std::fs::metadata(&gz).map_err(|_| missing())?;
    let stamp = (meta.modified().unwrap_or(std::time::UNIX_EPOCH), meta.len());
    if let Some((m, l, s)) = SYNCTEX_CACHE.lock().unwrap().get(&gz) {
        if (*m, *l) == stamp {
            return Ok(s.clone());
        }
    }
    let sandbox = compile::sandbox::sandbox_dir(dir);
    let s = std::sync::Arc::new(crate::synctex::SyncTex::load(&gz, &sandbox).map_err(|_| missing())?);
    let mut cache = SYNCTEX_CACHE.lock().unwrap();
    if cache.len() >= 16 {
        cache.clear();
    }
    cache.insert(gz, (stamp.0, stamp.1, s.clone()));
    Ok(s)
}

#[derive(Deserialize)]
struct ViewQuery {
    file: String,
    line: u32,
}

/// Código → PDF.
async fn synctex_view(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Query(q): Query<ViewQuery>,
) -> ApiResult<Json<crate::synctex::PdfRect>> {
    let dir = paths::project_dir(&st.root, &name)?;
    paths::validate_rel_path(&q.file)?;
    let r = tokio::task::spawn_blocking(move || load_synctex(&dir).map(|s| s.view(&q.file, q.line)))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    r.map(Json).ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "esa línea no aparece en el PDF".into()))
}

#[derive(Deserialize)]
struct EditQuery {
    page: u32,
    x: f64,
    y: f64,
}

/// PDF → código.
async fn synctex_edit(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Query(q): Query<EditQuery>,
) -> ApiResult<Json<crate::synctex::SourcePos>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let r = tokio::task::spawn_blocking(move || load_synctex(&dir).map(|s| s.edit(q.page, q.x, q.y)))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    r.map(Json).ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "no hay código para ese punto".into()))
}

// ── Renombrar y borrar proyectos (solo el usuario local) ──

/// Comprueba que nadie esté usando el proyecto y revoca sus invitaciones.
fn release(st: &Shared, name: &str) -> ApiResult<()> {
    let dir = paths::project_dir(&st.root, name)?;
    if !st.collab.release_project(&dir) {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "el proyecto está abierto (en otra ventana o por un invitado). Ciérralo y vuelve a intentarlo.".into(),
        ));
    }
    st.invites.revoke_project(name);
    Ok(())
}

#[derive(Deserialize)]
struct RenameBody {
    name: String,
}

async fn rename_project(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Json(body): Json<RenameBody>,
) -> ApiResult<Json<serde_json::Value>> {
    paths::validate_project_name(body.name.trim())?;
    release(&st, &name)?;
    // Con el cerrojo del proyecto: una sincronización a medias no vuelve a crear la carpeta
    // vieja (ni sube desde ella) tras el renombrado.
    let _cerrojo = st.cloud.lock_project(&name).await;
    let to = projects::rename(&st.root, &name, &body.name)?;
    let new = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    st.cloud.renamed(&name, &new);
    crate::organize::project_changed(&st.root, &name, Some(&new));
    Ok(Json(json!({ "name": new })))
}

#[derive(Deserialize)]
struct DeleteQuery {
    /// `nube=1`: también se marca como borrado en la nube (los otros equipos lo verán).
    #[serde(default)]
    nube: Option<String>,
}

async fn delete_project(
    State(st): State<Shared>,
    Path(name): Path<String>,
    axum::extract::Query(q): axum::extract::Query<DeleteQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let nube = q.nube.as_deref() == Some("1");
    if nube {
        // El teléfono nunca marca nada como borrado en la nube.
        super::cloud_api::not_on_phone(&st)?;
    }
    let dir = paths::project_dir(&st.root, &name)?;
    release(&st, &name)?;
    // Con el cerrojo del proyecto: ninguna sincronización corre mientras se marca y se borra.
    let _cerrojo = st.cloud.lock_project(&name).await;
    if nube {
        super::cloud_api::mark_deleted(&st, &dir).await?;
    }
    let cloud_id = super::cloud_api::cloud_id(&dir);
    let root = st.root.clone();
    let n = name.clone();
    tokio::task::spawn_blocking(move || projects::trash(&root, &n))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    if !nube {
        // Sin avisar a la nube: que este equipo no lo vuelva a bajar solo.
        super::cloud_api::ignore_deleted(&st, cloud_id);
    }
    st.cloud.forget(&name);
    crate::organize::project_changed(&st.root, &name, None);
    Ok(Json(json!({ "ok": true })))
}

// ── Importar un proyecto (.tex sueltos o .zip) ──

async fn import_project(
    State(st): State<Shared>,
    mut form: axum::extract::Multipart,
) -> ApiResult<Json<crate::import::Report>> {
    let bad = |e: axum::extract::multipart::MultipartError| ApiError(StatusCode::BAD_REQUEST, format!("subida incompleta: {e}"));
    let mut name = String::new();
    let mut uploads = Vec::new();
    while let Some(field) = form.next_field().await.map_err(bad)? {
        match field.name() {
            Some("name") => name = field.text().await.map_err(bad)?,
            Some("files") => {
                let filename = field.file_name().unwrap_or("archivo").to_string();
                let data = field.bytes().await.map_err(bad)?.to_vec();
                uploads.push(crate::import::Upload { filename, data });
            }
            _ => {}
        }
    }
    let root = st.root.clone();
    let report = tokio::task::spawn_blocking(move || crate::import::import(&root, &name, uploads))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(report))
}

// ── App de escritorio ──

async fn app_info(State(st): State<Shared>) -> Json<serde_json::Value> {
    Json(json!({
        "desktop": crate::app::is_desktop(),
        // App del teléfono: solo lectura, sin compilar; la nube solo baja.
        "mobile": st.cfg.mobile,
        "uninstall": crate::app::uninstall_kind(),
        "root": st.root.display().to_string(),
    }))
}

async fn app_uninstall() -> ApiResult<Json<serde_json::Value>> {
    crate::app::uninstall().map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct JoinReq {
    url: String,
    name: String,
}

/// App de escritorio: abre la invitación de otra persona en una ventana de Tinta.
async fn app_join(Json(req): Json<JoinReq>) -> ApiResult<Json<serde_json::Value>> {
    crate::app::join(&req.url, &req.name).map_err(|e| ApiError(StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(json!({ "ok": true })))
}

// ── Etiquetas, bibliografía y esquema (autocompletado y panel Esquema) ──

async fn project_symbols(State(st): State<Shared>, Path(name): Path<String>) -> ApiResult<Json<crate::symbols::Symbols>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let s = tokio::task::spawn_blocking(move || crate::symbols::collect(&dir))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(s))
}

/// ¿Está cargado el modelo de voz? (y su PID, para comprobar que se descarga).
async fn voice_status(State(st): State<Shared>) -> Json<serde_json::Value> {
    let pid = st.voice.pid();
    Json(json!({ "loaded": pid.is_some(), "pid": pid, "ready": st.voice.ready(), "supported": crate::voice::Voice::supported() }))
}

/// Dictado: audio float32 LE, 16 kHz, mono → texto. Carga Whistle la primera vez.
async fn voice_transcribe(State(st): State<Shared>, body: axum::body::Bytes) -> ApiResult<Json<serde_json::Value>> {
    st.voice.prepare().await.map_err(|e| ApiError(StatusCode::SERVICE_UNAVAILABLE, e.to_string()))?;
    let voice = st.voice.clone();
    let text = tokio::task::spawn_blocking(move || voice.transcribe(&body))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| ApiError(StatusCode::SERVICE_UNAVAILABLE, e.to_string()))?;
    Ok(Json(json!({ "text": text })))
}

/// Descarga el modelo de voz (al salir del proyecto).
async fn voice_unload(State(st): State<Shared>) -> Json<serde_json::Value> {
    let voice = st.voice.clone();
    let was = tokio::task::spawn_blocking(move || voice.unload()).await.unwrap_or(false);
    Json(json!({ "unloaded": was }))
}
