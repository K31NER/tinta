//! Traducción inglés → español de los papers de la biblioteca.
//!
//! El modelo (opus-mt-tc-big-en-es, ONNX int8, ≈ 353 MB) se descarga la primera vez
//! que se traduce, con SHA-256 comprobado, y se guarda en la carpeta de
//! configuración (`traductor/`). Igual que el dictado con Whistle, el modelo vive en
//! un proceso aparte (el propio ejecutable con `translate-worker`) que solo se
//! arranca al traducir y se cierra al acabar o tras 10 minutos sin uso.
//!
//! Protocolo con ese proceso (líneas JSON): al arrancar manda `{"ready": true}` o
//! `{"error": …}`; después, por cada `{"sentences": [...]}` responde
//! `{"out": [...]}` o `{"error": …}`.

pub mod beam;
pub mod model;
pub mod text;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Argumento con el que el ejecutable arranca como proceso de traducción.
pub const WORKER_ARG: &str = "translate-worker";

/// Tiempo sin traducir tras el que se cierra el proceso.
const IDLE: Duration = Duration::from_secs(10 * 60);

/// Un archivo del modelo publicado.
#[derive(Clone, Debug)]
pub struct ModelFile {
    /// Nombre con el que se guarda en la carpeta del traductor.
    pub name: &'static str,
    /// Ruta dentro del repositorio publicado.
    pub remote: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Dónde está publicado el modelo (repositorio de Hugging Face, revisión fija).
pub const BASE_URL: &str = "https://huggingface.co/Keiner-dev/tinta-traductor-en-es/resolve/062c4f1b0c74ea78e55eac717f846c1d67a6b9b5/";

const fn file(name: &'static str, size: u64, sha256: &'static str) -> ModelFile {
    ModelFile { name, remote: name, size, sha256 }
}

/// Modelo (`tools/convert-translator.py`) y licencias.
const COMMON: &[ModelFile] = &[
    file("config.json", 1076, "40cf2a78774927cd8374514a73c96a3fc2285748fae1bcdfe197e1dc1cc54692"),
    file("tokenizer.json", 3666186, "18ae511ea826b7cce603ce26a33c8fe5132055df9d2933a3eeaf8177b5377c97"),
    file("encoder_model_int8.onnx", 133437429, "9b6386d86f582dd791db15aa77166a73fa536b083c7d6994f82400a6e587c22d"),
    file("decoder_model_merged_int8.onnx", 216069411, "dfbecef5058394607cebd0a69fb4bb04fc29e29967860e1c019c705a1a3d18f0"),
    file("LICENSE-modelo.txt", 596, "3c7839c847fcf3b9f75cb46b5bcd83dae9f4e4a9cd6b8dfa5fd2fe6d9a5ed518"),
    ModelFile { name: "LICENSE-onnxruntime.txt", remote: "runtime/LICENSE-onnxruntime.txt", size: 1094, sha256: "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674" },
    ModelFile { name: "ThirdPartyNotices-onnxruntime.txt", remote: "runtime/ThirdPartyNotices-onnxruntime.txt", size: 333022, sha256: "e00f828e0a33de591a355ae6606d2625f5758da7d2c844db7821c9dd3e3647b6" },
];

/// ONNX Runtime 1.23.2 oficial de Microsoft (CPU) para esta plataforma; se carga
/// solo en el proceso de traducción ([`model::RUNTIME`]).
const RUNTIME_FILE: Option<ModelFile> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some(ModelFile { name: model::RUNTIME, remote: "runtime/windows-x64/onnxruntime.dll", size: 14186016, sha256: "dec964ab1ee36cc9b0ae247d13b376627992fc57dec0454354017ab8fd84f1ea" })
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some(ModelFile { name: model::RUNTIME, remote: "runtime/macos-arm64/libonnxruntime.dylib", size: 35138784, sha256: "d306d2bc768540766c7ed8a1e0ff05d2870c77a934ebeee4a7bafa1b732ef299" })
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    Some(ModelFile { name: model::RUNTIME, remote: "runtime/macos-x64/libonnxruntime.dylib", size: 39742608, sha256: "8c9c78de65ea3786f987c0d980e9c1b13a3a5fbc6b3e2965ba05b450e6e4c054" })
} else {
    None
};

/// Todo lo que hay que descargar en esta plataforma.
pub fn files() -> Vec<ModelFile> {
    COMMON.iter().cloned().chain(RUNTIME_FILE).collect()
}

/// Tamaño total de la descarga.
pub fn model_bytes() -> u64 {
    files().iter().map(|f| f.size).sum()
}

/// Progreso de la descarga del modelo.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Download {
    pub downloading: bool,
    pub done: u64,
    pub total: u64,
    pub error: Option<String>,
}

// ── Proceso de traducción ──

/// Bucle del proceso: lee peticiones de `input` y responde por `output` usando
/// `translate`. Separado del arranque para poder probarlo sin modelo.
pub fn serve(input: impl BufRead, mut output: impl Write, mut translate: impl FnMut(&[String]) -> Result<Vec<String>>) -> Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<serde_json::Value>(&line)
            .ok()
            .and_then(|v| serde_json::from_value::<Vec<String>>(v.get("sentences")?.clone()).ok())
        {
            Some(sents) => match translate(&sents) {
                Ok(out) => serde_json::json!({ "out": out }),
                Err(e) => serde_json::json!({ "error": format!("{e:#}") }),
            },
            None => serde_json::json!({ "error": "petición no válida" }),
        };
        writeln!(output, "{reply}")?;
        output.flush()?;
    }
    Ok(())
}

/// Si el ejecutable se lanzó como proceso de traducción, lo ejecuta y devuelve el
/// código de salida; si no, `None` (arranque normal).
pub fn run_worker_if_requested() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != WORKER_ARG {
        return None;
    }
    let dir = PathBuf::from(args.next()?);
    let mut out = std::io::stdout().lock();
    let mut model = match model::Model::load(&dir) {
        Ok(m) => m,
        Err(e) => {
            let _ = writeln!(out, "{}", serde_json::json!({ "error": format!("{e:#}") }));
            return Some(1);
        }
    };
    let _ = writeln!(out, "{}", serde_json::json!({ "ready": true }));
    let _ = out.flush();
    let stdin = std::io::stdin().lock();
    Some(match serve(stdin, out, |s| model.translate(s)) {
        Ok(()) => 0,
        Err(_) => 1,
    })
}

struct Helper {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Helper {
    fn spawn(exe: &Path, dir: &Path) -> Result<Self> {
        let mut cmd = Command::new(exe);
        cmd.arg(WORKER_ARG).arg(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(crate::NO_WINDOW);
        }
        let mut child = cmd.spawn().context("no pude arrancar el proceso de traducción")?;
        let stdin = child.stdin.take().context("sin stdin")?;
        let stdout = BufReader::new(child.stdout.take().context("sin stdout")?);
        let mut h = Helper { child, stdin, stdout };
        let first = h.read_line()?;
        if let Some(err) = first.get("error").and_then(|e| e.as_str()) {
            bail!("No pude cargar el traductor: {err}");
        }
        Ok(h)
    }

    fn read_line(&mut self) -> Result<serde_json::Value> {
        let mut line = String::new();
        if self.stdout.read_line(&mut line)? == 0 {
            bail!("el proceso de traducción se cerró");
        }
        Ok(serde_json::from_str(line.trim())?)
    }

    fn translate(&mut self, sents: &[String]) -> Result<Vec<String>> {
        writeln!(self.stdin, "{}", serde_json::json!({ "sentences": sents }))?;
        self.stdin.flush()?;
        let r = self.read_line()?;
        if let Some(err) = r.get("error").and_then(|e| e.as_str()) {
            bail!("traductor: {err}");
        }
        let out: Vec<String> = serde_json::from_value(r.get("out").cloned().unwrap_or_default())?;
        if out.len() != sents.len() {
            bail!("el traductor devolvió {} frases de {}", out.len(), sents.len());
        }
        Ok(out)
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
}

/// El traductor: descarga del modelo y proceso aparte, cargado solo mientras se usa.
pub struct Translator {
    dir: PathBuf,
    exe: PathBuf,
    base_url: String,
    files: Vec<ModelFile>,
    inner: Mutex<Inner>,
    download: tokio::sync::Mutex<()>,
    progress: Mutex<Download>,
}

impl Translator {
    /// `dir`: carpeta donde guardar el modelo.
    pub fn new(dir: PathBuf) -> Arc<Self> {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("tinta"));
        Self::with(dir, exe, BASE_URL.to_string(), files())
    }

    /// Como [`Translator::new`], con otro ejecutable, origen y archivos (pruebas).
    pub fn with(dir: PathBuf, exe: PathBuf, base_url: String, files: Vec<ModelFile>) -> Arc<Self> {
        Arc::new(Translator {
            dir,
            exe,
            base_url,
            files,
            inner: Mutex::new(Inner { helper: None, last_used: Instant::now(), watchdog: false }),
            download: tokio::sync::Mutex::new(()),
            progress: Mutex::new(Download::default()),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Tamaño total del modelo.
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// ¿Está el modelo descargado? (Se comprueba el tamaño; el SHA-256 se comprobó al descargar.)
    pub fn installed(&self) -> bool {
        self.files.iter().all(|f| std::fs::metadata(self.dir.join(f.name)).is_ok_and(|m| m.len() == f.size))
    }

    pub fn progress(&self) -> Download {
        self.progress.lock().unwrap().clone()
    }

    /// Descarga los archivos que falten. Cada uno se escribe en `.part`, se comprueba
    /// tamaño y SHA-256 y solo entonces se renombra: nunca queda un archivo a medias.
    pub async fn download(&self) -> Result<()> {
        let _guard = self.download.lock().await;
        if self.installed() {
            return Ok(());
        }
        let total = self.bytes();
        *self.progress.lock().unwrap() = Download { downloading: true, done: 0, total, error: None };
        let result = self.download_files(total).await;
        let mut p = self.progress.lock().unwrap();
        p.downloading = false;
        p.error = result.as_ref().err().map(|e| format!("{e:#}"));
        result
    }

    async fn download_files(&self, total: u64) -> Result<()> {
        use tokio::io::AsyncWriteExt;
        std::fs::create_dir_all(&self.dir).with_context(|| format!("no pude crear {}", self.dir.display()))?;
        let client = reqwest::Client::new();
        let mut done = 0u64;
        for f in &self.files {
            let path = self.dir.join(f.name);
            if std::fs::metadata(&path).is_ok_and(|m| m.len() == f.size) {
                done += f.size;
                continue;
            }
            let part = path.with_extension("part");
            let fail = |e: &dyn std::fmt::Display| anyhow!("No pude descargar el traductor: {e}. Revisa la conexión e inténtalo otra vez.");
            let mut resp = client.get(format!("{}{}", self.base_url, f.remote)).send().await.map_err(|e| fail(&e))?;
            if !resp.status().is_success() {
                return Err(fail(&resp.status()));
            }
            let mut file = tokio::fs::File::create(&part).await?;
            let mut hash = Sha256::new();
            let mut got = 0u64;
            let res: Result<()> = async {
                while let Some(chunk) = resp.chunk().await.map_err(|e| fail(&e))? {
                    got += chunk.len() as u64;
                    if got > f.size {
                        bail!("el archivo {} es más grande de lo esperado", f.name);
                    }
                    hash.update(&chunk);
                    file.write_all(&chunk).await?;
                    self.progress.lock().unwrap().done = done + got;
                }
                file.flush().await?;
                Ok(())
            }
            .await;
            drop(file);
            let sha: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if res.is_err() || got != f.size || sha != f.sha256 {
                let _ = std::fs::remove_file(&part);
                res?;
                bail!("El traductor descargado ({}) no coincide con el esperado (SHA-256); no se usará.", f.name);
            }
            std::fs::rename(&part, &path)?;
            done += f.size;
        }
        let _ = total;
        Ok(())
    }

    /// Traduce frases (en orden). Bloquea: usar desde `spawn_blocking`.
    pub fn translate_blocking(self: &Arc<Self>, sents: &[String]) -> Result<Vec<String>> {
        if sents.is_empty() {
            return Ok(vec![]);
        }
        if !self.installed() {
            bail!("El traductor no está descargado.");
        }
        let mut g = self.inner.lock().unwrap();
        g.last_used = Instant::now();
        let mut tries = 0;
        let out = loop {
            if g.helper.is_none() {
                g.helper = Some(Helper::spawn(&self.exe, &self.dir)?);
            }
            match g.helper.as_mut().unwrap().translate(sents) {
                Ok(o) => break o,
                Err(e) => {
                    // Si el proceso murió por el camino, se arranca otro y se reintenta una vez.
                    g.helper = None;
                    tries += 1;
                    if tries > 1 {
                        return Err(e);
                    }
                }
            }
        };
        g.last_used = Instant::now();
        if !g.watchdog {
            g.watchdog = true;
            let me = self.clone();
            std::thread::spawn(move || me.watchdog());
        }
        Ok(out)
    }

    /// Cierra el proceso de traducción. Devuelve si estaba abierto.
    pub fn unload(&self) -> bool {
        self.inner.lock().unwrap().helper.take().is_some()
    }

    /// PID del proceso de traducción, si está abierto.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_proceso_responde_cada_peticion() {
        let input = b"{\"sentences\":[\"hola\",\"mundo\"]}\n\nbasura\n{\"sentences\":[]}\n";
        let mut out = Vec::new();
        serve(&input[..], &mut out, |s| Ok(s.iter().map(|x| x.to_uppercase()).collect())).unwrap();
        let lines: Vec<serde_json::Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines[0]["out"], serde_json::json!(["HOLA", "MUNDO"]));
        assert_eq!(lines[1]["error"], "petición no válida");
        assert_eq!(lines[2]["out"], serde_json::json!([]));
    }

    #[test]
    fn un_error_al_traducir_no_cierra_el_proceso() {
        let input = b"{\"sentences\":[\"a\"]}\n{\"sentences\":[\"b\"]}\n";
        let mut out = Vec::new();
        let mut n = 0;
        serve(&input[..], &mut out, |s| { n += 1; if n == 1 { bail!("falló") } else { Ok(s.to_vec()) } }).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.lines().next().unwrap().contains("falló"));
        assert!(text.lines().nth(1).unwrap().contains("\"out\""));
    }
}
