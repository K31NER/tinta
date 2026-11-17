//! Frontend incrustado en el binario.
//!
//! - Los trozos (`assets/chunks/…`) llevan un hash en el nombre: se guardan en la
//!   caché del navegador para siempre.
//! - El resto lleva `ETag`: el navegador pregunta y, si no cambió, recibe un 304.
//! - El texto (JS, CSS, HTML) se envía comprimido con gzip si el navegador lo
//!   admite; se comprime una vez y se reutiliza. Importa sobre todo para los
//!   invitados, que lo descargan a través del túnel.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::Embed;

use super::Shared;

#[derive(Embed)]
#[folder = "web/dist"]
struct Dist;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/", get(index))
        .route("/p/{*rest}", get(index))
        .route("/assets/{*path}", get(asset))
}

pub(super) async fn index(headers: HeaderMap) -> Response {
    serve("index.html", &headers)
}

async fn asset(Path(path): Path<String>, headers: HeaderMap) -> Response {
    serve(&format!("assets/{path}"), &headers)
}

fn compressible(path: &str) -> bool {
    [".js", ".mjs", ".css", ".html", ".json", ".svg"].iter().any(|ext| path.ends_with(ext))
}

/// Versión gzip de un archivo incrustado (se calcula la primera vez que se pide).
/// `key` identifica el contenido (ruta + hash): en desarrollo los archivos se leen
/// del disco y pueden cambiar sin reiniciar.
fn gzipped(key: &str, data: &[u8]) -> Arc<Vec<u8>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Vec<u8>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(hit) = cache.lock().unwrap().get(key) {
        return hit.clone();
    }
    use std::io::Write;
    let mut enc = flate2::write::GzEncoder::new(Vec::with_capacity(data.len() / 3), flate2::Compression::new(6));
    let _ = enc.write_all(data);
    let out = Arc::new(enc.finish().unwrap_or_default());
    cache.lock().unwrap().insert(key.to_string(), out.clone());
    out
}

fn serve(path: &str, req: &HeaderMap) -> Response {
    let Some(file) = Dist::get(path) else {
        return (StatusCode::NOT_FOUND, "no encontrado").into_response();
    };
    let etag = format!("\"{}\"", file.metadata.sha256_hash().iter().take(12).map(|b| format!("{b:02x}")).collect::<String>());
    let cache = if path.starts_with("assets/chunks/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    let mut headers = vec![
        (header::CACHE_CONTROL, cache.to_string()),
        (header::ETAG, etag.clone()),
        (header::VARY, "Accept-Encoding".to_string()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
    ];
    let same = req.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()).is_some_and(|v| v.split(',').any(|t| t.trim() == etag));
    if same {
        return (StatusCode::NOT_MODIFIED, headers_of(headers)).into_response();
    }
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    headers.push((header::CONTENT_TYPE, mime.as_ref().to_string()));
    let gzip_ok = req.get(header::ACCEPT_ENCODING).and_then(|v| v.to_str().ok()).is_some_and(|v| v.split(',').any(|e| e.trim().starts_with("gzip")));
    if gzip_ok && compressible(path) && file.data.len() > 1024 {
        let body = gzipped(&format!("{path}{etag}"), &file.data);
        if !body.is_empty() {
            headers.push((header::CONTENT_ENCODING, "gzip".to_string()));
            return (headers_of(headers), body.as_ref().clone()).into_response();
        }
    }
    (headers_of(headers), file.data).into_response()
}

fn headers_of(list: Vec<(header::HeaderName, String)>) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (k, v) in list {
        if let Ok(v) = v.parse() {
            map.insert(k, v);
        }
    }
    map
}
