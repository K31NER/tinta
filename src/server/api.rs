//! API JSON.

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use super::Shared;
use crate::compile::{self, CompileResult};
use crate::paths::{self, PathError};
use crate::projects;

pub struct ApiError(StatusCode, String);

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

type ApiResult<T> = Result<T, ApiError>;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/projects", get(list_projects).post(create_project))
        .route("/api/projects/{name}/files", get(list_files))
        .route("/api/projects/{name}/file", get(read_file).put(write_file))
        .route("/api/projects/{name}/compile", post(compile_project))
        .route("/api/projects/{name}/pdf", get(get_pdf))
}

async fn list_projects(State(st): State<Shared>) -> ApiResult<Json<serde_json::Value>> {
    Ok(Json(json!({ "projects": projects::list(&st.root)?, "root": st.root })))
}

#[derive(Deserialize)]
struct NewProject {
    name: String,
}

async fn create_project(State(st): State<Shared>, Json(body): Json<NewProject>) -> ApiResult<Json<serde_json::Value>> {
    projects::create(&st.root, &body.name)?;
    Ok(Json(json!({ "name": body.name.trim() })))
}

async fn list_files(State(st): State<Shared>, Path(name): Path<String>) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    Ok(Json(json!({ "files": projects::list_files(&dir)?, "main": projects::main_file(&dir) })))
}

#[derive(Deserialize)]
struct FileQuery {
    path: String,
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

async fn write_file(
    State(st): State<Shared>,
    Path(name): Path<String>,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> ApiResult<Json<serde_json::Value>> {
    let dir = paths::project_dir(&st.root, &name)?;
    let full = paths::resolve_for_write(&dir, &q.path)?;
    tokio::fs::write(&full, &body).await?;
    Ok(Json(json!({ "ok": true, "size": body.len() })))
}

async fn compile_project(State(st): State<Shared>, Path(name): Path<String>) -> ApiResult<Json<CompileResult>> {
    let dir = paths::project_dir(&st.root, &name)?;
    Ok(Json(st.compiler.compile(&dir).await))
}

async fn get_pdf(State(st): State<Shared>, Path(name): Path<String>) -> ApiResult<Response> {
    let dir = paths::project_dir(&st.root, &name)?;
    let main = projects::main_file(&dir).ok_or(PathError::NotFound)?;
    let pdf = compile::build_dir(&dir).join(format!("{}.pdf", main.trim_end_matches(".tex")));
    let data = tokio::fs::read(&pdf).await.map_err(|_| ApiError(StatusCode::NOT_FOUND, "aún no hay PDF".into()))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::CONTENT_DISPOSITION, format!("inline; filename=\"{}.pdf\"", sanitize(&name))),
        ],
        data,
    )
        .into_response())
}

fn sanitize(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}
