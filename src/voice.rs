//! Dictado por voz con Whistle (paquete de Python `cactus-needle`).
//!
//! El modelo vive en un proceso de Python aparte que solo se arranca la primera vez
//! que se pulsa el micrófono y se mata al salir del proyecto (o tras un rato sin uso),
//! así no ocupa memoria mientras no se dicta.
//!
//! Protocolo con el proceso: Tinta escribe en su stdin `u32` (little-endian) con la
//! longitud y luego las muestras (float32 LE, 16 kHz, mono, ≤ 30 s); el proceso
//! responde una línea JSON `{"text": …}` o `{"error": …}`. Al arrancar manda
//! `{"ready": true}` (o `{"error": …}` si no puede cargar el modelo).

use anyhow::{anyhow, bail, Context, Result};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SCRIPT: &str = r#"
import sys, json, struct
out = sys.stdout.buffer
sys.stdout = sys.stderr  # lo que imprima la librería no debe mezclarse con el protocolo
def send(o):
    out.write((json.dumps(o, ensure_ascii=False) + "\n").encode("utf-8")); out.flush()
try:
    from needle import Whistle
    w = Whistle()
except Exception as e:
    send({"error": type(e).__name__ + ": " + str(e)}); sys.exit(1)
send({"ready": True})
inp = sys.stdin.buffer
while True:
    head = inp.read(4)
    if len(head) < 4: break
    n = struct.unpack("<I", head)[0]
    data = inp.read(n)
    try:
        send({"text": (w.transcribe(data, language="es") or {}).get("text", "")})
    except Exception as e:
        send({"error": str(e)})
"#;

/// Muestras por trozo: Whistle acepta como mucho 30 s; se corta un poco antes.
const CHUNK_SAMPLES: usize = 16_000 * 29;
/// Tiempo sin dictar tras el que se descarga el modelo aunque no se haya salido.
const IDLE: Duration = Duration::from_secs(10 * 60);

struct Helper {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Helper {
    fn spawn() -> Result<Self> {
        let python = std::env::var("TINTA_PYTHON").unwrap_or_else(|_| if cfg!(windows) { "py".into() } else { "python3".into() });
        let mut cmd = Command::new(&python);
        cmd.args(["-I", "-c", SCRIPT])
            .env("NEEDLE_TELEMETRY", "0")
            .env("DO_NOT_TRACK", "1")
            .env("PYTHONIOENCODING", "utf-8")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(crate::NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                anyhow!("No encontré Python («{python}»). Instálalo desde python.org y luego ejecuta: {python} -m pip install cactus-needle")
            } else {
                anyhow!("No pude arrancar Python («{python}»): {e}")
            }
        })?;
        let stdin = child.stdin.take().context("sin stdin")?;
        let stdout = BufReader::new(child.stdout.take().context("sin stdout")?);
        let mut h = Helper { child, stdin, stdout };
        let first = h.read_line()?;
        if let Some(err) = first.get("error").and_then(|e| e.as_str()) {
            if err.contains("No module named") {
                bail!("Falta Whistle. Instálalo con: {python} -m pip install cactus-needle");
            }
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
}

/// El modelo de voz, cargado solo mientras se usa.
#[derive(Clone)]
pub struct Voice(Arc<Mutex<Inner>>);

impl Default for Voice {
    fn default() -> Self {
        Voice(Arc::new(Mutex::new(Inner { helper: None, last_used: Instant::now(), watchdog: false })))
    }
}

impl Voice {
    /// Transcribe audio (float32 LE, 16 kHz, mono). Bloquea: llamar desde `spawn_blocking`.
    pub fn transcribe(&self, pcm: &[u8]) -> Result<String> {
        if pcm.len() % 4 != 0 {
            bail!("audio con tamaño inválido");
        }
        let mut g = self.0.lock().unwrap();
        g.last_used = Instant::now();
        let mut texts = Vec::new();
        for chunk in pcm.chunks(CHUNK_SAMPLES * 4) {
            // Si el proceso murió por el camino, se arranca otro y se reintenta una vez.
            let mut tries = 0;
            let text = loop {
                if g.helper.is_none() {
                    g.helper = Some(Helper::spawn()?);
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

    /// Descarga el modelo (mata el proceso). Devuelve si estaba cargado.
    pub fn unload(&self) -> bool {
        let helper = self.0.lock().unwrap().helper.take();
        helper.is_some()
    }

    /// PID del proceso de voz, si está cargado.
    pub fn pid(&self) -> Option<u32> {
        self.0.lock().unwrap().helper.as_ref().map(|h| h.child.id())
    }

    fn watchdog(&self) {
        loop {
            std::thread::sleep(Duration::from_secs(30));
            let mut g = self.0.lock().unwrap();
            if g.helper.is_none() {
                g.watchdog = false;
                return;
            }
            if g.last_used.elapsed() > IDLE {
                g.helper = None;
                g.watchdog = false;
                return;
            }
        }
    }
}
