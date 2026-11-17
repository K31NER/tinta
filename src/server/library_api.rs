//! API de la biblioteca de papers y del traductor (solo en el listener local).
//!
//! La traducción es un trabajo en segundo plano, independiente de la petición que lo
//! inicia: sigue aunque se cierre la ventana, guarda cada lote en `traduccion.json`
//! (frase original → traducción, o `null` si se queda en inglés) y, si se corta,
//! al volver a pedirlo solo traduce lo que falta.

use std::collections::HashMap;
use std::path::Path as FsPath;

use axum::body::Bytes;
use axum::extract::{Multipart, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Shared;
use super::api::{ApiError, ApiResult, save_in_downloads};
use crate::library::{self, NewPaper, Paper, TranslationState};
use crate::translate::text::{is_mostly_symbols, keeps_symbols, split_sentences};

/// Frases por llamada al traductor (y por guardado del progreso).
const CHUNK: usize = 32;
/// Bloques del PDF que pidió traducir el visor (para reanudar y para responder).
const BLOCKS: &str = "bloques.json";

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/library", get(list).post(create))
        .route("/api/library/{id}", get(one).patch(update).delete(remove))
        .route("/api/library/{id}/original.pdf", get(original))
        .route("/api/library/{id}/traducido.pdf", get(translated).put(put_translated))
        .route("/api/library/{id}/translate", post(translate))
        .route("/api/library/{id}/translation", get(translation))
        .route("/api/library/{id}/save", post(save))
        .route("/api/translator", get(translator_status))
        .route("/api/translator/download", post(translator_download))
        // La página de la biblioteca (la app web decide qué mostrar).
        .route("/biblioteca", get(super::assets::index))
        .route("/biblioteca/{*rest}", get(super::assets::index))
}

fn not_found(e: anyhow::Error) -> ApiError {
    ApiError(StatusCode::NOT_FOUND, e.to_string())
}

/// Una traducción «en curso» sin trabajo vivo se cortó (se cerró Tinta a mitad):
/// se muestra como interrumpida, y al pedirla de nuevo sigue donde se quedó.
fn live(st: &Shared, mut p: Paper) -> Paper {
    if p.translation.state == "running" && !st.library_jobs.lock().unwrap().contains(&p.id) {
        p.translation.state = "error".into();
        p.translation.error = Some("se interrumpió al cerrar Tinta".into());
    }
    p
}

async fn list(State(st): State<Shared>) -> ApiResult<Json<Vec<Paper>>> {
    Ok(Json(library::list(&st.root)?.into_iter().map(|p| live(&st, p)).collect()))
}

async fn create(State(st): State<Shared>, mut form: Multipart) -> ApiResult<Json<Paper>> {
    let bad = |e: axum::extract::multipart::MultipartError| ApiError(StatusCode::BAD_REQUEST, format!("subida incompleta: {e}"));
    let mut p = NewPaper { title: String::new(), topic: String::new(), url: None, cite: None, pdf: Vec::new() };
    while let Some(field) = form.next_field().await.map_err(bad)? {
        match field.name() {
            Some("title") => p.title = field.text().await.map_err(bad)?,
            Some("topic") => p.topic = field.text().await.map_err(bad)?,
            Some("url") => p.url = Some(field.text().await.map_err(bad)?),
            Some("cite") => p.cite = Some(field.text().await.map_err(bad)?),
            Some("pdf") => p.pdf = field.bytes().await.map_err(bad)?.to_vec(),
            _ => {}
        }
    }
    let root = st.root.clone();
    Ok(Json(tokio::task::spawn_blocking(move || library::create(&root, p)).await.map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??))
}

async fn one(State(st): State<Shared>, Path(id): Path<String>) -> ApiResult<Json<Paper>> {
    Ok(Json(live(&st, library::get(&st.root, &id).map_err(not_found)?)))
}

#[derive(Deserialize)]
struct Edit {
    title: String,
    topic: String,
    url: Option<String>,
    cite: Option<String>,
}

async fn update(State(st): State<Shared>, Path(id): Path<String>, Json(e): Json<Edit>) -> ApiResult<Json<Paper>> {
    library::get(&st.root, &id).map_err(not_found)?;
    Ok(Json(library::update(&st.root, &id, &e.title, &e.topic, e.url.as_deref(), e.cite.as_deref())?))
}

async fn remove(State(st): State<Shared>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    if st.library_jobs.lock().unwrap().contains(&id) {
        return Err(ApiError(StatusCode::CONFLICT, "Ese paper se está traduciendo; espera a que termine para borrarlo.".into()));
    }
    library::delete(&st.root, &id).map_err(not_found)?;
    Ok(Json(json!({ "ok": true })))
}

async fn pdf_file(st: &Shared, id: &str, file: &str) -> ApiResult<Response> {
    let dir = library::dir(&st.root, id).map_err(not_found)?;
    let data = tokio::fs::read(dir.join(file)).await.map_err(|_| ApiError(StatusCode::NOT_FOUND, "No existe ese PDF.".into()))?;
    Ok(([(header::CONTENT_TYPE, "application/pdf"), (header::CACHE_CONTROL, "no-store")], data).into_response())
}

async fn original(State(st): State<Shared>, Path(id): Path<String>) -> ApiResult<Response> {
    pdf_file(&st, &id, library::ORIGINAL).await
}

async fn translated(State(st): State<Shared>, Path(id): Path<String>) -> ApiResult<Response> {
    pdf_file(&st, &id, library::TRANSLATED).await
}

/// El visor compone el PDF traducido y lo sube aquí.
async fn put_translated(State(st): State<Shared>, Path(id): Path<String>, body: Bytes) -> ApiResult<Json<Value>> {
    library::get(&st.root, &id).map_err(not_found)?;
    if !body.starts_with(b"%PDF-") {
        return Err(ApiError(StatusCode::BAD_REQUEST, "El archivo no es un PDF.".into()));
    }
    let dir = library::dir(&st.root, &id)?;
    let tmp = dir.join(format!("{}.tmp", library::TRANSLATED));
    tokio::fs::write(&tmp, &body).await?;
    tokio::fs::rename(&tmp, dir.join(library::TRANSLATED)).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct SaveQuery {
    what: String,
}

/// App de escritorio: guarda el original o la traducción en Descargas.
async fn save(State(st): State<Shared>, Path(id): Path<String>, Query(q): Query<SaveQuery>) -> ApiResult<Json<Value>> {
    let p = library::get(&st.root, &id).map_err(not_found)?;
    let (file, suffix) = match q.what.as_str() {
        "original" => (library::ORIGINAL, ""),
        "traducido" => (library::TRANSLATED, " (español)"),
        _ => return Err(ApiError(StatusCode::BAD_REQUEST, "tipo de descarga desconocido".into())),
    };
    let data = tokio::fs::read(library::dir(&st.root, &id)?.join(file)).await.map_err(|_| ApiError(StatusCode::NOT_FOUND, "Aún no hay traducción.".into()))?;
    let stem: String = p.title.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { ' ' } else { c }).take(120).collect();
    save_in_downloads(format!("{}{suffix}", stem.trim()), "pdf", data).await
}

// ── Traducción ──

#[derive(Deserialize, serde::Serialize, Clone)]
struct Block {
    id: String,
    text: String,
}

#[derive(Deserialize)]
struct TranslateReq {
    blocks: Vec<Block>,
    #[serde(default)]
    restart: bool,
}

type Cache = HashMap<String, Option<String>>;

fn read_cache(dir: &FsPath) -> Cache {
    std::fs::read(dir.join(library::SENTENCES)).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
}

fn write_json(path: &FsPath, v: &impl serde::Serialize) -> anyhow::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(v)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Frases que hay que traducir, sin repetir, en orden de aparición.
fn sentences_of(blocks: &[Block]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    blocks
        .iter()
        .filter(|b| !is_mostly_symbols(&b.text))
        .flat_map(|b| split_sentences(&b.text))
        .filter(|s| seen.insert(s.clone()))
        .collect()
}

async fn translate(State(st): State<Shared>, Path(id): Path<String>, Json(req): Json<TranslateReq>) -> ApiResult<Json<TranslationState>> {
    let paper = library::get(&st.root, &id).map_err(not_found)?;
    // Un solo trabajo por paper: si ya hay uno, se devuelve su estado.
    if !st.library_jobs.lock().unwrap().insert(id.clone()) {
        return Ok(Json(paper.translation));
    }
    let dir = library::dir(&st.root, &id)?;
    let prepared = (|| -> anyhow::Result<TranslationState> {
        if req.restart {
            let _ = std::fs::remove_file(dir.join(library::SENTENCES));
            let _ = std::fs::remove_file(dir.join(library::TRANSLATED));
        }
        write_json(&dir.join(BLOCKS), &req.blocks)?;
        let cache = read_cache(&dir);
        let all = sentences_of(&req.blocks);
        let done = all.iter().filter(|s| cache.contains_key(*s)).count();
        let state = TranslationState { state: "running".into(), done, total: all.len(), error: None };
        library::set_translation(&st.root, &id, &state)?;
        Ok(state)
    })();
    let state = match prepared {
        Ok(s) => s,
        Err(e) => {
            st.library_jobs.lock().unwrap().remove(&id);
            return Err(e.into());
        }
    };
    let (st2, id2) = (st.clone(), id.clone());
    tokio::spawn(async move {
        let result = run_job(&st2, &id2, req.blocks).await;
        let mut s = library::get(&st2.root, &id2).map(|p| p.translation).unwrap_or_default();
        match result {
            Ok(()) => {
                s.state = "translated".into();
                s.error = None;
            }
            Err(e) => {
                s.state = "error".into();
                s.error = Some(format!("{e:#}"));
            }
        }
        let _ = library::set_translation(&st2.root, &id2, &s);
        st2.library_jobs.lock().unwrap().remove(&id2);
    });
    Ok(Json(state))
}

async fn run_job(st: &Shared, id: &str, blocks: Vec<Block>) -> anyhow::Result<()> {
    let dir = library::dir(&st.root, id)?;
    let mut cache = read_cache(&dir);
    let all = sentences_of(&blocks);
    let pending: Vec<String> = all.iter().filter(|s| !cache.contains_key(*s)).cloned().collect();
    let mut done = all.len() - pending.len();
    for chunk in pending.chunks(CHUNK) {
        let f = st.translate_fn.read().unwrap().clone();
        let src = chunk.to_vec();
        let out = tokio::task::spawn_blocking(move || f(&src)).await??;
        for (s, t) in chunk.iter().zip(out) {
            // Regla de los símbolos: si la traducción pierde alguno, la frase queda en inglés.
            cache.insert(s.clone(), keeps_symbols(s, &t).then_some(t));
        }
        write_json(&dir.join(library::SENTENCES), &cache)?;
        done += chunk.len();
        library::set_translation(&st.root, id, &TranslationState { state: "running".into(), done, total: all.len(), error: None })?;
    }
    Ok(())
}

/// Estado y bloques ya traducidos. Por bloque: el texto traducido (las frases que se
/// quedan en inglés van tal cual), `null` si el bloque entero se queda como en el
/// original (fórmula, o ninguna frase traducible); los bloques aún sin terminar no
/// aparecen.
async fn translation(State(st): State<Shared>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let paper = live(&st, library::get(&st.root, &id).map_err(not_found)?);
    let dir = library::dir(&st.root, &id)?;
    let blocks: Vec<Block> = std::fs::read(dir.join(BLOCKS)).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
    let cache = read_cache(&dir);
    let mut out = serde_json::Map::new();
    for b in &blocks {
        if is_mostly_symbols(&b.text) {
            out.insert(b.id.clone(), Value::Null);
            continue;
        }
        let sents = split_sentences(&b.text);
        let Some(parts) = sents.iter().map(|s| cache.get(s).cloned()).collect::<Option<Vec<Option<String>>>>() else { continue };
        if parts.iter().all(Option::is_none) {
            out.insert(b.id.clone(), Value::Null);
        } else {
            let text: Vec<String> = sents.iter().zip(parts).map(|(s, t)| t.unwrap_or_else(|| s.clone())).collect();
            out.insert(b.id.clone(), Value::String(text.join(" ")));
        }
    }
    Ok(Json(json!({ "state": paper.translation, "blocks": out })))
}

// ── Traductor (modelo) ──

async fn translator_status(State(st): State<Shared>) -> Json<Value> {
    let p = st.translator.progress();
    Json(json!({
        "installed": st.translator.installed(),
        "bytes": st.translator.bytes(),
        "downloading": p.downloading,
        "done": p.done,
        "total": p.total,
        "error": p.error,
    }))
}

/// Empieza a descargar el modelo (en segundo plano); el progreso, con `GET /api/translator`.
async fn translator_download(State(st): State<Shared>) -> Json<Value> {
    if !st.translator.installed() && !st.translator.progress().downloading {
        let t = st.translator.clone();
        tokio::spawn(async move {
            let _ = t.download().await;
        });
    }
    translator_status(State(st)).await
}
