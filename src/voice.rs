//! Dictado por voz con Whistle (Cactus Compute), sin Python.
//!
//! El motor nativo de Whistle (`vendor/whistle`, Apache-2.0) va dentro del ejecutable.
//! El modelo (`whistle.cact`, 17 MB) se descarga la primera vez que se dicta, con
//! revisión fija y SHA-256 comprobado, o se reutiliza de `~/.cache/cactus-needle`.
//!
//! El modelo vive en un proceso aparte (el propio ejecutable con `voice-worker`) que
//! solo se arranca al dictar y se mata al salir del proyecto o tras un rato sin uso,
//! así no ocupa memoria mientras no se dicta.
//!
//! Protocolo con ese proceso: Tinta escribe en su stdin `u32` (little-endian) con la
//! longitud y luego las muestras (float32 LE, 16 kHz, mono, ≤ 30 s); el proceso
//! responde una línea JSON `{"text": …}` o `{"error": …}`. Al arrancar manda
//! `{"ready": true}` (o `{"error": …}` si no puede cargar el modelo).

use anyhow::{anyhow, bail, Context, Result};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Argumento con el que el ejecutable arranca como proceso de voz.
pub const WORKER_ARG: &str = "voice-worker";

#[cfg(all(windows, target_arch = "x86_64"))]
const ENGINE: Option<(&[u8], &str, &str)> = Some((
    include_bytes!("../vendor/whistle/libneedle3-windows-x86_64.dll"),
    "libneedle3-3.1.0.dll",
    "de2e2c39cd311fbd9971fad4736abc329ed970653674c203e149c4ef27fd1c62",
));
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const ENGINE: Option<(&[u8], &str, &str)> = Some((
    include_bytes!("../vendor/whistle/libneedle3-macos-arm64.dylib"),
    "libneedle3-3.1.0.dylib",
    "6c3d79e04c48656b275feb9b4157b43fc20a6efbb5993d0aff9e6414eaef21be",
));
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const ENGINE: Option<(&[u8], &str, &str)> = Some((
    include_bytes!("../vendor/whistle/libneedle3-macos-x86_64.dylib"),
    "libneedle3-3.1.0.dylib",
    "e5077b70576281ca39c08acd07e30e819ec61d74df4d3193b9a92c225e4f7cab",
));
#[cfg(not(any(all(windows, target_arch = "x86_64"), target_os = "macos")))]
const ENGINE: Option<(&[u8], &str, &str)> = None;

const WEIGHTS_URL: &str = "https://huggingface.co/Cactus-Compute/whistle/resolve/ad73f1468dd5203791e0cc81d31544c553563645/whistle.cact";
const WEIGHTS_SHA: &str = "b6e02f048568ac5d01a2042556c658061e699acbc0aa2a1439f52f3d461dffeb";
const WEIGHTS_SIZE: u64 = 16_919_407;
const WEIGHTS_NAME: &str = "whistle-2.0.0.cact";

/// Muestras por trozo: Whistle acepta como mucho 30 s; se corta un poco antes.
const CHUNK_SAMPLES: usize = 16_000 * 29;
/// Tiempo sin dictar tras el que se descarga el modelo aunque no se haya salido.
const IDLE: Duration = Duration::from_secs(10 * 60);

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn file_ok(path: &Path, sha: &str) -> bool {
    std::fs::read(path).map(|d| sha256_hex(&d) == sha).unwrap_or(false)
}

/// Escribe `data` en `path` de forma atómica (temporal + renombrar).
fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension("descarga");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

// ── Proceso de voz ──

struct Helper {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Helper {
    fn spawn(engine: &Path, weights: &Path) -> Result<Self> {
        let exe = std::env::current_exe().context("no encuentro el ejecutable de Tinta")?;
        let mut cmd = Command::new(exe);
        cmd.arg(WORKER_ARG).arg(engine).arg(weights)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(crate::NO_WINDOW);
        }
        let mut child = cmd.spawn().context("no pude arrancar el proceso de voz")?;
        let stdin = child.stdin.take().context("sin stdin")?;
        let stdout = BufReader::new(child.stdout.take().context("sin stdout")?);
        let mut h = Helper { child, stdin, stdout };
        let first = h.read_line()?;
        if let Some(err) = first.get("error").and_then(|e| e.as_str()) {
            bail!("No pude cargar Whistle: {err}");
        }
        Ok(h)
    }

    fn read_line(&mut self) -> Result<serde_json::Value> {
        let mut line = String::new();
        if self.stdout.read_line(&mut line)? == 0 {
            bail!("el proceso de voz se cerró");
        }
        Ok(serde_json::from_str(line.trim())?)
    }

    fn transcribe(&mut self, pcm: &[u8]) -> Result<String> {
        self.stdin.write_all(&(pcm.len() as u32).to_le_bytes())?;
        self.stdin.write_all(pcm)?;
        self.stdin.flush()?;
        let r = self.read_line()?;
        if let Some(err) = r.get("error").and_then(|e| e.as_str()) {
            bail!("Whistle: {err}");
        }
        Ok(r.get("text").and_then(|t| t.as_str()).unwrap_or("").trim().to_string())
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Inner {
    helper: Option<Helper>,
    last_used: Instant,
    watchdog: bool,
    /// Rutas del motor y del modelo ya comprobadas.
    files: Option<(PathBuf, PathBuf)>,
}

/// El modelo de voz, cargado solo mientras se usa.
#[derive(Clone)]
pub struct Voice {
    inner: Arc<Mutex<Inner>>,
    dir: PathBuf,
    /// Evita dos descargas a la vez.
    download: Arc<tokio::sync::Mutex<()>>,
}

impl Voice {
    /// `dir`: carpeta donde guardar el motor y el modelo.
    pub fn new(dir: PathBuf) -> Self {
        Voice {
            inner: Arc::new(Mutex::new(Inner { helper: None, last_used: Instant::now(), watchdog: false, files: None })),
            dir,
            download: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    pub fn supported() -> bool {
        ENGINE.is_some()
    }

    fn weights_path(&self) -> PathBuf {
        self.dir.join(WEIGHTS_NAME)
    }

    /// ¿Están ya el motor y el modelo (no hace falta descargar nada)?
    pub fn ready(&self) -> bool {
        self.inner.lock().unwrap().files.is_some()
            || self.weights_path().is_file()
            || cached_weights().is_some_and(|p| p.is_file())
    }

    /// Deja listos el motor y el modelo (descargando el modelo si hace falta).
    pub async fn prepare(&self) -> Result<()> {
        if self.inner.lock().unwrap().files.is_some() {
            return Ok(());
        }
        let Some((bytes, name, sha)) = ENGINE else {
            bail!("El dictado por voz todavía no está disponible en este sistema.");
        };
        let _guard = self.download.lock().await;
        if self.inner.lock().unwrap().files.is_some() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir).with_context(|| format!("no pude crear {}", self.dir.display()))?;
        let engine = self.dir.join(name);
        if !file_ok(&engine, sha) {
            write_atomic(&engine, bytes)?;
        }
        let weights = self.weights_path();
        if !file_ok(&weights, WEIGHTS_SHA) {
            let data = match cached_weights().and_then(|p| std::fs::read(p).ok()).filter(|d| sha256_hex(d) == WEIGHTS_SHA) {
                Some(d) => d,
                None => download_weights().await?,
            };
            write_atomic(&weights, &data)?;
        }
        self.inner.lock().unwrap().files = Some((engine, weights));
        Ok(())
    }

    /// Transcribe audio (float32 LE, 16 kHz, mono). Llamar tras `prepare`. Bloquea:
    /// usar desde `spawn_blocking`.
    pub fn transcribe(&self, pcm: &[u8]) -> Result<String> {
        if pcm.len() % 4 != 0 {
            bail!("audio con tamaño inválido");
        }
        let mut g = self.inner.lock().unwrap();
        let (engine, weights) = g.files.clone().ok_or_else(|| anyhow!("el modelo de voz no está preparado"))?;
        g.last_used = Instant::now();
        let mut texts = Vec::new();
        for chunk in pcm.chunks(CHUNK_SAMPLES * 4) {
            // Si el proceso murió por el camino, se arranca otro y se reintenta una vez.
            let mut tries = 0;
            let text = loop {
                if g.helper.is_none() {
                    g.helper = Some(Helper::spawn(&engine, &weights)?);
                }
                match g.helper.as_mut().unwrap().transcribe(chunk) {
                    Ok(t) => break t,
                    Err(e) => {
                        g.helper = None;
                        tries += 1;
                        if tries > 1 {
                            return Err(e);
                        }
                    }
                }
            };
            if !text.is_empty() {
                texts.push(text);
            }
        }
        g.last_used = Instant::now();
        if !g.watchdog {
            g.watchdog = true;
            let me = self.clone();
            std::thread::spawn(move || me.watchdog());
        }
        Ok(texts.join(" "))
    }

    /// Descarga el modelo de la memoria (mata el proceso). Devuelve si estaba cargado.
    pub fn unload(&self) -> bool {
        let helper = self.inner.lock().unwrap().helper.take();
        helper.is_some()
    }

    /// PID del proceso de voz, si está cargado.
    pub fn pid(&self) -> Option<u32> {
        self.inner.lock().unwrap().helper.as_ref().map(|h| h.child.id())
    }

    fn watchdog(&self) {
        loop {
            std::thread::sleep(Duration::from_secs(30));
            let mut g = self.inner.lock().unwrap();
            if g.helper.is_none() || g.last_used.elapsed() > IDLE {
                g.helper = None;
                g.watchdog = false;
                return;
            }
        }
    }
}

/// El modelo que descarga el paquete de Python de Whistle, si ya está en el equipo.
fn cached_weights() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
    Some(PathBuf::from(home).join(".cache/cactus-needle/whistle/2.0.0/whistle.cact"))
}

async fn download_weights() -> Result<Vec<u8>> {
    let fail = |e: &dyn std::fmt::Display| anyhow!("No pude descargar el modelo de voz (17 MB): {e}. Revisa la conexión e inténtalo otra vez.");
    let resp = crate::http::client().get(WEIGHTS_URL).send().await.map_err(|e| fail(&e))?;
    if !resp.status().is_success() {
        return Err(fail(&resp.status()));
    }
    let data = resp.bytes().await.map_err(|e| fail(&e))?;
    if data.len() as u64 != WEIGHTS_SIZE || sha256_hex(&data) != WEIGHTS_SHA {
        bail!("El modelo de voz descargado no coincide con el esperado (SHA-256); no se usará.");
    }
    Ok(data.to_vec())
}

// ── El proceso de voz en sí ──

/// Si el ejecutable se lanzó como proceso de voz, lo ejecuta y devuelve el código de
/// salida; si no, `None`. Llamar al principio de `main`.
pub fn run_worker_if_requested() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != WORKER_ARG {
        return None;
    }
    let engine = PathBuf::from(args.next()?);
    let weights = PathBuf::from(args.next()?);
    Some(match worker(&engine, &weights) {
        Ok(()) => 0,
        Err(_) => 1,
    })
}

fn worker(engine: &Path, weights: &Path) -> Result<()> {
    let mut out = std::io::stdout().lock();
    let mut send = |v: serde_json::Value| -> Result<()> {
        writeln!(out, "{v}")?;
        out.flush()?;
        Ok(())
    };
    type Load = unsafe extern "C" fn(*const u8, u64) -> i32;
    type Transcribe = unsafe extern "C" fn(*const f32, i32, *const std::ffi::c_char, *const std::ffi::c_char, i32, *mut u8, i32) -> i32;
    type LastError = unsafe extern "C" fn() -> *const std::ffi::c_char;

    // SAFETY: el motor es el de `vendor/whistle` (SHA-256 comprobado en `prepare`) y
    // las firmas son las que usa el paquete oficial de Python (ctypes).
    let loaded = (|| -> Result<_> {
        let lib = unsafe { libloading::Library::new(engine) }?;
        let load: Load = *unsafe { lib.get::<Load>(b"needle_load\0") }?;
        let transcribe: Transcribe = *unsafe { lib.get::<Transcribe>(b"needle_transcribe\0") }?;
        let last_error: LastError = *unsafe { lib.get::<LastError>(b"needle_last_error\0") }?;
        let data = std::fs::read(weights)?;
        if unsafe { load(data.as_ptr(), data.len() as u64) } < 0 {
            let msg = unsafe { std::ffi::CStr::from_ptr(last_error()) }.to_string_lossy().into_owned();
            bail!("needle_load: {msg}");
        }
        Ok((lib, transcribe, last_error))
    })();
    let (_lib, transcribe, last_error) = match loaded {
        Ok(x) => x,
        Err(e) => {
            send(serde_json::json!({ "error": e.to_string() }))?;
            return Err(e);
        }
    };
    send(serde_json::json!({ "ready": true }))?;

    let mut input = std::io::stdin().lock();
    let mut buf = vec![0u8; 1 << 18];
    let lang = c"es";
    loop {
        let mut head = [0u8; 4];
        if input.read_exact(&mut head).is_err() {
            return Ok(());
        }
        let n = u32::from_le_bytes(head) as usize;
        if n % 4 != 0 || n > CHUNK_SAMPLES * 4 * 2 {
            send(serde_json::json!({ "error": "trozo de audio inválido" }))?;
            return Ok(());
        }
        let mut bytes = vec![0u8; n];
        input.read_exact(&mut bytes)?;
        let samples: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        buf.fill(0);
        let code = unsafe {
            transcribe(samples.as_ptr(), samples.len() as i32, lang.as_ptr(), std::ptr::null(), 0, buf.as_mut_ptr(), buf.len() as i32)
        };
        if code < 0 {
            let msg = unsafe { std::ffi::CStr::from_ptr(last_error()) }.to_string_lossy().into_owned();
            send(serde_json::json!({ "error": msg }))?;
            continue;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        let text = serde_json::from_slice::<serde_json::Value>(&buf[..end])
            .ok()
            .and_then(|v| v.get("text").and_then(|t| t.as_str()).map(str::to_string))
            .unwrap_or_default();
        send(serde_json::json!({ "text": text }))?;
    }
}
