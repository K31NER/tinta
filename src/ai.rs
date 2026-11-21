//! Asistente de IA con modelos **gratuitos** de OpenRouter, y ajustes del usuario.
//!
//! - La API key se guarda solo en este equipo (archivo de ajustes del usuario) y
//!   nunca se envía al navegador: el servidor local hace de intermediario.
//! - Solo lo usa el usuario local (las rutas no existen para invitados).
//! - Los modelos se prueban en el orden elegido: si uno falla, está saturado o
//!   no responde, se pasa al siguiente.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::mpsc;

const OPENROUTER: &str = "https://openrouter.ai/api/v1";

/// Dirección de la API (las pruebas la cambian con `TINTA_OPENROUTER_URL` para usar un servidor simulado).
fn base() -> String {
    std::env::var("TINTA_OPENROUTER_URL").unwrap_or_else(|_| OPENROUTER.to_string())
}
/// Enrutador de OpenRouter que elige solo entre modelos gratuitos: buen respaldo final.
pub const FREE_ROUTER: &str = "openrouter/free";
const MAX_MODELS: usize = 12;

/// Ajustes del usuario (archivo `ajustes.json` junto a `config.toml`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Nombre que ven los demás (cursor, avatar).
    pub name: String,
    /// API key de OpenRouter.
    pub api_key: String,
    /// Modelos gratuitos, en orden de preferencia.
    pub models: Vec<String>,
}

/// Lo que ve el navegador: la key nunca sale entera.
#[derive(Debug, Serialize)]
pub struct PublicSettings {
    pub name: String,
    pub has_key: bool,
    /// Últimos 4 caracteres, para reconocerla.
    pub key_hint: String,
    pub models: Vec<String>,
}

impl Settings {
    pub fn public(&self) -> PublicSettings {
        let k = self.api_key.trim();
        PublicSettings {
            name: self.name.clone(),
            has_key: !k.is_empty(),
            key_hint: k.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect(),
            models: self.models.clone(),
        }
    }

    /// Modelos a probar, en orden (con el enrutador gratuito al final como respaldo).
    pub fn model_order(&self) -> Vec<String> {
        let mut v: Vec<String> = self.models.iter().filter(|m| is_free_id(m)).cloned().collect();
        if !v.iter().any(|m| m == FREE_ROUTER) {
            v.push(FREE_ROUTER.to_string());
        }
        v
    }
}

/// Un id de modelo aceptable: los gratuitos de OpenRouter acaban en `:free`
/// (o son el enrutador gratuito). Así nunca se usa uno de pago por error.
pub fn is_free_id(id: &str) -> bool {
    (id.ends_with(":free") || id == FREE_ROUTER)
        && id.len() <= 120
        && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:".contains(c))
}

/// Cambios que llegan del navegador (los campos ausentes no se tocan).
#[derive(Debug, Default, Deserialize)]
pub struct SettingsPatch {
    pub name: Option<String>,
    /// Cadena vacía = borrar la key.
    pub api_key: Option<String>,
    pub models: Option<Vec<String>>,
}

pub struct Store {
    path: Mutex<PathBuf>,
    lock: Mutex<()>,
}

impl Store {
    pub fn new(path: PathBuf) -> Self {
        Self { path: Mutex::new(path), lock: Mutex::new(()) }
    }

    /// Para pruebas: guardar en otro sitio.
    pub fn set_path(&self, p: PathBuf) {
        *self.path.lock().unwrap() = p;
    }

    pub fn load(&self) -> Settings {
        let p = self.path.lock().unwrap().clone();
        std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn update(&self, patch: SettingsPatch) -> Result<Settings> {
        let _g = self.lock.lock().unwrap();
        let mut s = self.load();
        if let Some(n) = patch.name {
            let n: String = n.chars().filter(|c| !c.is_control()).take(40).collect();
            s.name = n.trim().to_string();
        }
        if let Some(k) = patch.api_key {
            let k = k.trim();
            if !k.is_empty() && (k.len() > 200 || !k.chars().all(|c| c.is_ascii_graphic())) {
                bail!("la API key no parece válida");
            }
            s.api_key = k.to_string();
        }
        if let Some(models) = patch.models {
            let mut v: Vec<String> = Vec::new();
            for m in models {
                if !is_free_id(&m) {
                    bail!("solo se pueden elegir modelos gratuitos (terminan en «:free»): {m}");
                }
                if !v.contains(&m) {
                    v.push(m);
                }
            }
            v.truncate(MAX_MODELS);
            s.models = v;
        }
        let path = self.path.lock().unwrap().clone();
        save_private(&path, &serde_json::to_vec_pretty(&s)?)?;
        Ok(s)
    }
}

/// Escribe de forma atómica (archivo temporal + renombrar).
pub(crate) fn save_private(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Ubicación por defecto: junto a `config.toml` (o la de `TINTA_SETTINGS`, para pruebas).
pub fn default_settings_path(root: &Path) -> PathBuf {
    if let Some(p) = std::env::var_os("TINTA_SETTINGS").filter(|v| !v.is_empty()) {
        return PathBuf::from(p);
    }
    crate::config::config_file_path()
        .and_then(|p| p.parent().map(|d| d.join("ajustes.json")))
        .unwrap_or_else(|| root.join(".tinta-ajustes.json"))
}

// ── Modelos gratuitos ──

#[derive(Debug, Clone, Serialize)]
pub struct FreeModel {
    pub id: String,
    pub name: String,
    pub context: u64,
    /// Acepta imágenes como entrada.
    pub vision: bool,
}

static MODELS_CACHE: Mutex<Option<(Instant, Vec<FreeModel>)>> = Mutex::new(None);

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .user_agent("Tinta (editor LaTeX)")
        .build()
        .expect("cliente HTTP")
}

/// Filtra la lista de OpenRouter: solo gratis (precio 0) y que respondan con texto.
pub fn free_models_from(list: &Value) -> Vec<FreeModel> {
    let mut v: Vec<FreeModel> = list["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| {
            let zero = |k: &str| m["pricing"][k].as_str().and_then(|s| s.parse::<f64>().ok()) == Some(0.0);
            let id = m["id"].as_str().unwrap_or("");
            let text_out = m["architecture"]["output_modalities"]
                .as_array()
                .is_none_or(|o| o.iter().any(|x| x == "text"));
            zero("prompt") && zero("completion") && text_out && is_free_id(id)
        })
        .map(|m| FreeModel {
            id: m["id"].as_str().unwrap_or("").to_string(),
            name: m["name"].as_str().unwrap_or("").to_string(),
            context: m["context_length"].as_u64().unwrap_or(0),
            vision: m["architecture"]["input_modalities"].as_array().is_some_and(|i| i.iter().any(|x| x == "image")),
        })
        .collect();
    v.sort_by(|a, b| (a.id != FREE_ROUTER).cmp(&(b.id != FREE_ROUTER)).then(a.name.cmp(&b.name)));
    v
}

/// Modelos gratuitos disponibles ahora (con caché de 10 minutos).
pub async fn free_models() -> Result<Vec<FreeModel>> {
    if let Some((t, v)) = MODELS_CACHE.lock().unwrap().as_ref() {
        if t.elapsed() < Duration::from_secs(600) {
            return Ok(v.clone());
        }
    }
    let list: Value = client()
        .get(format!("{}/models", base()))
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .context("no se pudo conectar con OpenRouter (¿hay internet?)")?
        .error_for_status()?
        .json()
        .await?;
    let v = free_models_from(&list);
    *MODELS_CACHE.lock().unwrap() = Some((Instant::now(), v.clone()));
    Ok(v)
}

// ── Chat ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct ChatRequest {
    pub messages: Vec<ChatMessage>,
    #[serde(default)]
    pub max_tokens: Option<u32>,
}

/// Eventos que se envían al navegador (una línea JSON cada uno).
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ChatEvent {
    /// Empieza a responder este modelo.
    Model { id: String },
    /// Un trozo de texto.
    Text { text: String },
    /// Un modelo falló antes de responder; se prueba el siguiente.
    Skip { id: String, reason: String },
    Done,
    Error { message: String },
}

fn validate(req: &ChatRequest) -> Result<()> {
    if req.messages.is_empty() || req.messages.len() > 200 {
        bail!("conversación vacía o demasiado larga");
    }
    for m in &req.messages {
        if !matches!(m.role.as_str(), "system" | "user" | "assistant") {
            bail!("rol de mensaje no válido");
        }
    }
    Ok(())
}

/// Error de OpenRouter legible para el usuario.
fn explain(status: reqwest::StatusCode, body: &str) -> String {
    let msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(String::from))
        .unwrap_or_else(|| body.chars().take(200).collect());
    match status.as_u16() {
        401 => "la API key no es válida (revísala en Configuración)".into(),
        402 => format!("OpenRouter pide saldo para este modelo: {msg}"),
        429 => format!("modelo saturado o límite gratuito alcanzado: {msg}"),
        _ => format!("{status}: {msg}"),
    }
}

/// Pide la respuesta, probando los modelos en orden, y la va enviando por `tx`.
pub async fn chat(settings: Settings, req: ChatRequest, tx: mpsc::Sender<ChatEvent>) {
    if let Err(e) = validate(&req) {
        let _ = tx.send(ChatEvent::Error { message: e.to_string() }).await;
        return;
    }
    if settings.api_key.trim().is_empty() {
        let _ = tx
            .send(ChatEvent::Error { message: "Falta tu API key de OpenRouter: ponla en Configuración (en la portada).".into() })
            .await;
        return;
    }
    let http = client();
    let mut last_err = String::new();
    for model in settings.model_order() {
        let body = json!({
            "model": model,
            "messages": req.messages,
            "stream": true,
            "max_tokens": req.max_tokens.unwrap_or(4096).min(16384),
        });
        let res = http
            .post(format!("{}/chat/completions", base()))
            .bearer_auth(settings.api_key.trim())
            .header("X-Title", "Tinta")
            .header("HTTP-Referer", "https://tinta.local")
            .timeout(Duration::from_secs(180))
            .json(&body)
            .send()
            .await;
        let res = match res {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("no se pudo conectar con OpenRouter: {e}");
                if tx.send(ChatEvent::Skip { id: model, reason: last_err.clone() }).await.is_err() {
                    return;
                }
                continue;
            }
        };
        if !res.status().is_success() {
            let status = res.status();
            let text = res.text().await.unwrap_or_default();
            last_err = explain(status, &text);
            if status.as_u16() == 401 {
                break; // con otra key no: no tiene sentido seguir probando
            }
            if tx.send(ChatEvent::Skip { id: model, reason: last_err.clone() }).await.is_err() {
                return;
            }
            continue;
        }
        match relay(res, &model, &tx).await {
            Relay::Done => return,
            Relay::Closed => return,
            Relay::Failed(e) => {
                last_err = e;
                if tx.send(ChatEvent::Skip { id: model, reason: last_err.clone() }).await.is_err() {
                    return;
                }
            }
        }
    }
    let _ = tx
        .send(ChatEvent::Error { message: format!("Ningún modelo respondió. Último error: {last_err}") })
        .await;
}

enum Relay {
    Done,
    /// El navegador cerró la conexión.
    Closed,
    /// Falló antes de escribir nada: se puede probar otro modelo.
    Failed(String),
}

/// Reenvía el flujo SSE de OpenRouter. Si el modelo falla antes de escribir nada,
/// devuelve `Failed` para probar el siguiente.
async fn relay(res: reqwest::Response, model: &str, tx: &mpsc::Sender<ChatEvent>) -> Relay {
    let mut stream = res.bytes_stream();
    let mut buf = String::new();
    let mut started = false;
    // Si en 60 s no llega nada, se considera colgado.
    let idle = Duration::from_secs(60);
    loop {
        let chunk = match tokio::time::timeout(idle, stream.next()).await {
            Ok(Some(Ok(c))) => c,
            Ok(Some(Err(e))) => {
                return if started { finish(tx, Some(format!("se cortó la conexión: {e}"))).await } else { Relay::Failed(e.to_string()) };
            }
            Ok(None) => break,
            Err(_) => {
                return if started { finish(tx, Some("el modelo dejó de responder".into())).await } else { Relay::Failed("no respondió a tiempo".into()) };
            }
        };
        buf.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(nl) = buf.find('\n') {
            let line = buf[..nl].trim().to_string();
            buf.drain(..=nl);
            let Some(data) = line.strip_prefix("data:") else { continue };
            let data = data.trim();
            if data == "[DONE]" {
                return finish(tx, None).await;
            }
            let Ok(v) = serde_json::from_str::<Value>(data) else { continue };
            if let Some(err) = v["error"]["message"].as_str() {
                return if started { finish(tx, Some(err.to_string())).await } else { Relay::Failed(err.to_string()) };
            }
            let text = v["choices"][0]["delta"]["content"].as_str().unwrap_or("");
            if text.is_empty() {
                continue;
            }
            if !started {
                started = true;
                if tx.send(ChatEvent::Model { id: v["model"].as_str().unwrap_or(model).to_string() }).await.is_err() {
                    return Relay::Closed;
                }
            }
            if tx.send(ChatEvent::Text { text: text.to_string() }).await.is_err() {
                return Relay::Closed;
            }
        }
    }
    if started { finish(tx, None).await } else { Relay::Failed("respuesta vacía".into()) }
}

async fn finish(tx: &mpsc::Sender<ChatEvent>, err: Option<String>) -> Relay {
    let ev = match err {
        Some(message) => ChatEvent::Error { message },
        None => ChatEvent::Done,
    };
    let _ = tx.send(ev).await;
    Relay::Done
}
