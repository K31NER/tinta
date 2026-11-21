//! API de la nube (solo en el listener local): destinos, programa, estado, conflictos y
//! descargas. Los secretos nunca salen: ni en las respuestas ni en los mensajes de error.
//!
//! Todo lo que toca un proyecto con el motor (conflictos, resolver, borrar, volver a respaldar)
//! toma antes el cerrojo del proyecto del planificador.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Shared;
use super::api::{ApiError, ApiResult};
use crate::cloud::config::{CloudSettings, Creds, Destination, Mode};
use crate::cloud::engine::{self, Ctx, FileConflict, Resolution};
use crate::cloud::format;
use crate::{paths, projects};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/nube", get(overview))
        .route("/api/nube/destinos", post(add_destination))
        .route("/api/nube/destinos/{id}", axum::routing::delete(remove_destination))
        .route("/api/nube/destinos/{id}/principal", post(set_primary))
        .route("/api/nube/destinos/{id}/probar", post(test_destination))
        .route("/api/nube/programa", patch(set_schedule))
        .route("/api/nube/respaldar", post(backup_now))
        .route("/api/nube/proyectos/{name}", patch(set_excluded))
        .route("/api/nube/remotos", get(remotes))
        .route("/api/nube/remotos/{id}/descargar", post(download))
        .route("/api/nube/proyectos/{name}/conflictos", get(conflicts).post(resolve))
        .route("/api/nube/proyectos/{name}/objeto/{sha}", get(conflict_object))
        .route("/api/nube/proyectos/{name}/volver-a-respaldar", post(back_up_again))
        // La página de la nube (la app web decide qué mostrar).
        .route("/nube", get(super::assets::index))
        .route("/nube/{*rest}", get(super::assets::index))
        // Interfaz del teléfono (app de Android).
        .route("/movil", get(super::assets::index))
        .route("/movil/{*rest}", get(super::assets::index))
}

/// Quita de un mensaje cualquier secreto del destino (los servicios no deberían devolverlos,
/// pero un mensaje de error nunca debe llevarlos).
fn scrub(msg: String, creds: &Creds) -> String {
    let secret = match creds {
        Creds::S3(c) => &c.secret_key,
        Creds::Webdav(c) => &c.password,
    };
    if secret.len() >= 4 { msg.replace(secret.as_str(), "…") } else { msg }
}

/// Mensaje (409) de lo que escribiría en la nube, en el teléfono (modo visor).
pub const NOT_ON_PHONE: &str = "No disponible en el teléfono";

/// En el teléfono la nube solo baja: lo que escribiría en ella se rechaza con 409.
pub(super) fn not_on_phone(st: &Shared) -> ApiResult<()> {
    if st.cfg.mobile || st.cloud.viewer() {
        return Err(ApiError(StatusCode::CONFLICT, NOT_ON_PHONE.into()));
    }
    Ok(())
}

fn public(st: &Shared) -> Value {
    st.cloud.store.load().public()
}

async fn overview(State(st): State<Shared>) -> Json<Value> {
    let status = st.cloud.status();
    // Proyectos que ya tienen estado de nube (la interfaz ofrece «Borrarlo también de la nube»).
    // Con su id, para no listar como «Solo en la nube» lo que ya está aquí.
    let backed_up: Vec<Value> = projects::list(&st.root)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|p| {
            let id = cloud_id(&paths::project_dir(&st.root, &p.name).ok()?)?;
            Some(json!({ "name": p.name, "id": id }))
        })
        .collect();
    // `health` ya dice si nube.json está dañado; arriba, para que la interfaz lo muestre sin buscar.
    Json(json!({ "settings": public(&st), "error": status["health"].clone(), "status": status, "backed_up": backed_up }))
}

#[derive(Deserialize)]
struct NewDestination {
    /// Opcional: id propio (letras minúsculas, dígitos y guiones). Sin él se genera uno.
    #[serde(default)]
    id: Option<String>,
    provider: String,
    label: String,
    creds: Creds,
}

async fn add_destination(State(st): State<Shared>, Json(b): Json<NewDestination>) -> ApiResult<Json<Value>> {
    let id = b.id.unwrap_or_default();
    if !id.is_empty() && (id.len() > 32 || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "el id del destino solo admite minúsculas, dígitos y guiones".into()));
    }
    if b.provider.trim().is_empty() || b.label.trim().is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "faltan el proveedor o el nombre del destino".into()));
    }
    let creds = b.creds.clone();
    let d = Destination { id, provider: b.provider, label: b.label, primary: false, creds: b.creds };
    // Primero se prueba con las credenciales recibidas; solo si funciona se guarda.
    let backend = st.cloud.backend_of(&d).map_err(|e| ApiError(StatusCode::BAD_REQUEST, scrub(format!("{e:#}"), &creds)))?;
    crate::cloud::test_connection(backend.as_ref())
        .await
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, scrub(format!("No se pudo conectar: {e:#}"), &creds)))?;
    let s = st.cloud.store.add(d)?;
    st.cloud.kick();
    Ok(Json(json!({ "settings": s.public() })))
}

fn find(st: &Shared, id: &str) -> ApiResult<Destination> {
    st.cloud
        .store
        .load()
        .destinations
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "destino desconocido".into()))
}

async fn remove_destination(State(st): State<Shared>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    find(&st, &id)?;
    let s = st.cloud.store.remove(&id)?;
    st.cloud.kick();
    Ok(Json(json!({ "settings": s.public() })))
}

async fn set_primary(State(st): State<Shared>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    find(&st, &id)?;
    let s = st.cloud.store.set_primary(&id)?;
    st.cloud.kick();
    Ok(Json(json!({ "settings": s.public() })))
}

async fn test_destination(State(st): State<Shared>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let d = find(&st, &id)?;
    let backend = st.cloud.backend_of(&d).map_err(|e| ApiError(StatusCode::BAD_REQUEST, scrub(format!("{e:#}"), &d.creds)))?;
    crate::cloud::test_connection(backend.as_ref())
        .await
        .map_err(|e| ApiError(StatusCode::BAD_REQUEST, scrub(format!("No se pudo conectar: {e:#}"), &d.creds)))?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct Schedule {
    mode: Mode,
    interval_min: u32,
    sync: bool,
}

async fn set_schedule(State(st): State<Shared>, Json(b): Json<Schedule>) -> ApiResult<Json<Value>> {
    let s = st.cloud.store.set_schedule(b.mode, b.interval_min, b.sync)?;
    // El bucle recalcula cuánto dormir con el horario nuevo.
    st.cloud.kick();
    Ok(Json(json!({ "settings": s.public() })))
}

#[derive(Deserialize, Default)]
struct BackupBody {
    #[serde(default)]
    project: Option<String>,
}

async fn backup_now(State(st): State<Shared>, body: Bytes) -> ApiResult<(StatusCode, Json<Value>)> {
    let b: BackupBody = if body.iter().all(u8::is_ascii_whitespace) {
        BackupBody::default()
    } else {
        serde_json::from_slice(&body).map_err(|e| ApiError(StatusCode::BAD_REQUEST, format!("cuerpo no válido: {e}")))?
    };
    if let Some(name) = &b.project {
        paths::project_dir(&st.root, name)?;
        if st.cloud.store.load().excluded.contains(name) {
            return Err(ApiError(StatusCode::BAD_REQUEST, "Este proyecto está marcado «No respaldar» en este equipo".into()));
        }
    }
    // En segundo plano: el resultado queda en el estado de la nube.
    let cloud = st.cloud.clone();
    tokio::spawn(async move {
        if let Err(e) = cloud.sync_now(b.project).await {
            tracing::warn!("Respaldo en la nube: {e:#}");
        }
    });
    Ok((StatusCode::ACCEPTED, Json(json!({ "ok": true }))))
}

#[derive(Deserialize)]
struct Excluded {
    excluded: bool,
}

async fn set_excluded(State(st): State<Shared>, Path(name): Path<String>, Json(b): Json<Excluded>) -> ApiResult<Json<Value>> {
    paths::project_dir(&st.root, &name)?;
    let s = st.cloud.store.set_excluded(&name, b.excluded)?;
    st.cloud.kick();
    Ok(Json(json!({ "settings": s.public() })))
}

/// Destinos y contexto del motor con la configuración de ahora.
fn targets(st: &Shared) -> ApiResult<(CloudSettings, Vec<engine::Target>)> {
    let s = st.cloud.store.load();
    let t = st.cloud.build_targets(&s)?;
    Ok((s, t))
}

async fn remotes(State(st): State<Shared>) -> ApiResult<Json<Vec<engine::RemoteProject>>> {
    let (s, t) = targets(&st)?;
    let ctx = Ctx { targets: &t, sync: s.sync, device: &s.device_id, device_name: &s.device_name };
    Ok(Json(engine::list_remote(&ctx).await?))
}

async fn download(State(st): State<Shared>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let name = st.cloud.download(&id).await?;
    Ok(Json(json!({ "name": name })))
}

async fn conflicts(State(st): State<Shared>, Path(name): Path<String>) -> ApiResult<Json<Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let _cerrojo = st.cloud.lock_project(&name).await;
    flush_editors(&st, &dir).await?;
    let (s, t) = targets(&st)?;
    let ctx = Ctx { targets: &t, sync: s.sync, device: &s.device_id, device_name: &s.device_name };
    let (conflicts, merged) = engine::conflicts(&dir, &ctx).await?;
    Ok(Json(json!({ "conflicts": conflicts, "merged": merged })))
}

#[derive(Deserialize)]
struct ResolveBody {
    seen: Vec<FileConflict>,
    resolutions: Vec<Resolution>,
}

async fn resolve(State(st): State<Shared>, Path(name): Path<String>, Json(b): Json<ResolveBody>) -> ApiResult<Json<engine::Outcome>> {
    not_on_phone(&st)?;
    let dir = paths::project_dir(&st.root, &name)?;
    let _cerrojo = st.cloud.lock_project(&name).await;
    // Lo escrito en el editor y aún no guardado va a disco antes: si toca un bloque en
    // conflicto, los conflictos ya no son los vistos (409); si no, el resultado lo conserva.
    flush_editors(&st, &dir).await?;
    let (s, t) = targets(&st)?;
    let ctx = Ctx { targets: &t, sync: s.sync, device: &s.device_id, device_name: &s.device_name };
    match engine::resolve(&dir, &name, &ctx, &b.resolutions, &b.seen).await {
        Ok(o) => {
            st.cloud.resolved(&name, &o);
            Ok(Json(o))
        }
        Err(e) if e.to_string() == engine::STALE => Err(ApiError(StatusCode::CONFLICT, e.to_string())),
        Err(e) => Err(e.into()),
    }
}

/// Guarda lo que los editores abiertos del proyecto aún no han escrito en disco.
async fn flush_editors(st: &Shared, dir: &std::path::Path) -> ApiResult<()> {
    let (collab, dir) = (st.collab.clone(), dir.to_path_buf());
    tokio::task::spawn_blocking(move || collab.save_project(&dir))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("No se pudo guardar lo abierto en el editor: {e}")))
}

/// Tipo de una imagen por sus primeros bytes (PNG, JPEG, GIF o WebP). Nada más se sirve en
/// línea: ni HTML ni SVG, que el navegador podría interpretar.
fn image_type(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Versión de la nube de un archivo binario en conflicto (vista previa). Solo objetos que son
/// la versión remota de un conflicto actual del proyecto.
async fn conflict_object(State(st): State<Shared>, Path((name, sha)): Path<(String, String)>) -> ApiResult<Response> {
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "huella de objeto no válida".into()));
    }
    let dir = paths::project_dir(&st.root, &name)?;
    let _cerrojo = st.cloud.lock_project(&name).await;
    let (s, t) = targets(&st)?;
    let ctx = Ctx { targets: &t, sync: s.sync, device: &s.device_id, device_name: &s.device_name };
    let Some(data) = engine::conflict_object(&dir, &ctx, &sha).await? else {
        return Err(ApiError(StatusCode::NOT_FOUND, "Ese archivo no está entre los conflictos de este proyecto".into()));
    };
    let no_store = (header::CACHE_CONTROL, "no-store");
    Ok(match image_type(&data) {
        Some(tipo) => ([(header::CONTENT_TYPE, tipo), no_store], data).into_response(),
        None => (
            [(header::CONTENT_TYPE, "application/octet-stream"), (header::CONTENT_DISPOSITION, "attachment"), no_store],
            data,
        )
            .into_response(),
    })
}

/// Id de nube del proyecto si ya tiene estado guardado (si nunca se respaldó, `None`).
pub(super) fn cloud_id(dir: &std::path::Path) -> Option<String> {
    if !dir.join(projects::INTERNAL_DIR).join("nube.json").is_file() {
        return None;
    }
    format::load_state(dir).ok().map(|s| s.project_id)
}

/// Antes de borrar un proyecto con `?nube=1`: escribe la marca de borrado en los destinos.
/// Quien llama tiene el cerrojo del proyecto. Si falla, el proyecto no se borra.
pub(super) async fn mark_deleted(st: &Shared, dir: &std::path::Path) -> ApiResult<()> {
    if cloud_id(dir).is_none() {
        // Nunca se respaldó: no hay nada que marcar en la nube.
        return Ok(());
    }
    let (s, t) = targets(st)?;
    let ctx = Ctx { targets: &t, sync: s.sync, device: &s.device_id, device_name: &s.device_name };
    engine::mark_deleted(dir, &ctx).await?;
    Ok(())
}

/// Tras borrar un proyecto sin `?nube=1`: su id se ignora para que no se vuelva a bajar solo.
pub(super) fn ignore_deleted(st: &Shared, project_id: Option<String>) {
    let Some(id) = project_id else { return };
    if st.cloud.store.load().destinations.is_empty() {
        return;
    }
    if let Err(e) = st.cloud.store.set_ignored(&id, true) {
        tracing::warn!("Respaldo en la nube: no se pudo ignorar el proyecto borrado: {e:#}");
    }
}

async fn back_up_again(State(st): State<Shared>, Path(name): Path<String>) -> ApiResult<Json<Value>> {
    not_on_phone(&st)?;
    let dir = paths::project_dir(&st.root, &name)?;
    let nuevo = {
        let _cerrojo = st.cloud.lock_project(&name).await;
        let mut state = format::load_state(&dir)?;
        let mut azar = [0u8; 8];
        getrandom::fill(&mut azar).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        state.project_id = crate::cloud::util::hex(&azar);
        // Es otro proyecto para la nube: no hereda commits base ni conflictos del anterior.
        state.bases.clear();
        state.base_files.clear();
        state.conflict = false;
        state.unsynced_after_delete = false;
        state.last_pdf = None;
        format::save_state(&dir, &state)?;
        state.project_id
    };
    let cloud = st.cloud.clone();
    tokio::spawn(async move {
        if let Err(e) = cloud.sync_now(Some(name)).await {
            tracing::warn!("Respaldo en la nube: {e:#}");
        }
    });
    Ok(Json(json!({ "project_id": nuevo })))
}
