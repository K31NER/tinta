//! Compilación con Tectonic como proceso externo.

pub mod logparse;
pub mod pngpdf;
pub mod sandbox;
pub mod texcheck;
pub mod trust;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::projects;
use logparse::{Diagnostic, Severity};

#[derive(Debug, Clone, Serialize)]
pub struct CompileResult {
    pub ok: bool,
    pub diagnostics: Vec<Diagnostic>,
    /// Salida completa de Tectonic (recortada).
    pub log: String,
    pub duration_ms: u64,
    /// Nombre del PDF generado (relativo a la carpeta de build), si existe.
    pub pdf: Option<String>,
}

impl CompileResult {
    fn fail(msg: impl Into<String>, started: Instant) -> Self {
        Self {
            ok: false,
            diagnostics: vec![Diagnostic { severity: Severity::Error, file: None, line: None, message: msg.into() }],
            log: String::new(),
            duration_ms: started.elapsed().as_millis() as u64,
            pdf: None,
        }
    }
}

pub struct Compiler {
    locks: Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>,
    timeout: Duration,
    tex_check: bool,
    /// Proyectos cuya última compilación salió bien (sus .aux sirven de punto de partida).
    last_ok: Mutex<HashSet<PathBuf>>,
    /// Proyectos en los que convertir los PNG a PDF no funcionó.
    no_fast_png: Mutex<HashSet<PathBuf>>,
    /// Resultado de la validación de seguridad por archivo de la copia aislada,
    /// con el hash de su contenido: lo que no cambió no se vuelve a analizar.
    checked: Arc<Mutex<HashMap<PathBuf, (u64, Vec<texcheck::Violation>)>>>,
    /// En el teléfono no se compila (ver `disable`).
    disabled: std::sync::atomic::AtomicBool,
}

/// Mensaje al pedir una compilación en el teléfono.
pub const NO_COMPILE_MOBILE: &str = "No se compila en el teléfono";

/// Archivos intermedios de LaTeX que se reaprovechan entre compilaciones.
const SEED_EXT: &[&str] = &["aux", "out", "toc", "lof", "lot", "loa", "lol", "bbl", "nav", "snm", "vrb"];

/// Copia a la copia aislada los intermedios (.aux, .toc…) de la última compilación
/// correcta, para que TeX no tenga que repetir pasadas. No pisa archivos del
/// proyecto y pasan la misma validación de seguridad que el código: si alguno no
/// la pasa, no se usa ninguno. Devuelve los nombres copiados.
fn seed_intermediates(out_dir: &Path, sandbox: &Path, project_files: &[String], check: bool) -> Vec<String> {
    let own: HashSet<&str> = project_files.iter().map(String::as_str).collect();
    let mut seeded = Vec::new();
    let Ok(rd) = std::fs::read_dir(out_dir) else { return seeded };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let ext = name.rsplit_once('.').map(|(_, x)| x.to_ascii_lowercase()).unwrap_or_default();
        if name.starts_with('.') || !SEED_EXT.contains(&ext.as_str()) || own.contains(name.as_str()) {
            continue;
        }
        let Ok(bytes) = std::fs::read(e.path()) else { continue };
        if bytes.len() > 8 << 20 {
            continue;
        }
        let bad = check && !texcheck::check_source(&name, &String::from_utf8_lossy(&bytes)).is_empty();
        if bad || std::fs::write(sandbox.join(&name), &bytes).is_err() {
            for f in &seeded {
                let _ = std::fs::remove_file(sandbox.join(f));
            }
            return Vec::new();
        }
        seeded.push(name);
    }
    seeded
}

/// Carpeta de salida dentro del proyecto.
pub fn build_dir(project: &Path) -> PathBuf {
    project.join(projects::INTERNAL_DIR).join("build")
}

impl Compiler {
    pub fn new(timeout: Duration, tex_check: bool) -> Self {
        Self {
            disabled: std::sync::atomic::AtomicBool::new(false),
            locks: Mutex::new(HashMap::new()),
            timeout,
            tex_check,
            last_ok: Mutex::new(HashSet::new()),
            no_fast_png: Mutex::new(HashSet::new()),
            checked: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn flag(&self, set: &Mutex<HashSet<PathBuf>>, project: &Path) -> bool {
        set.lock().unwrap().contains(project)
    }

    fn set_flag(&self, set: &Mutex<HashSet<PathBuf>>, project: &Path, on: bool) {
        let mut s = set.lock().unwrap();
        if on { s.insert(project.to_path_buf()); } else { s.remove(project); }
    }

    /// Ejecuta Tectonic en la copia aislada. `Err` con un mensaje para el usuario.
    async fn run_tectonic(&self, sandbox: &Path, out_dir: &Path, main: &str) -> Result<std::process::Output, String> {
        let mut cmd = tokio::process::Command::new("tectonic");
        cmd.args(["-X", "compile", "--untrusted", "--synctex", "--keep-logs", "--keep-intermediates", "-o"])
            .arg(out_dir)
            .arg(main)
            .current_dir(sandbox)
            .env("TECTONIC_UNTRUSTED_MODE", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // Sin ventana de consola en Windows (la app de escritorio no tiene consola
        // y Windows abriría una por cada compilación).
        #[cfg(windows)]
        cmd.creation_flags(crate::NO_WINDOW);
        let child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(format!("No se encontró Tectonic, el compilador de LaTeX. Instálalo y vuelve a abrir Tinta:\n{}", crate::deps::install_hint("tectonic"))),
            Err(e) => return Err(format!("No se pudo ejecutar tectonic: {e}")),
        };
        match tokio::time::timeout(self.timeout, child.wait_with_output()).await {
            Ok(Ok(o)) => Ok(o),
            Ok(Err(e)) => Err(format!("Error al esperar a tectonic: {e}")),
            // Al soltar el futuro se suelta el hijo y kill_on_drop lo mata.
            Err(_) => Err(format!("La compilación superó el tiempo máximo ({} s) y se canceló", self.timeout.as_secs())),
        }
    }

    fn lock_for(&self, project: &Path) -> Arc<tokio::sync::Mutex<()>> {
        self.locks.lock().unwrap().entry(project.to_path_buf()).or_default().clone()
    }

    /// App del teléfono: no hay TeX y el PDF viene de la nube. Nunca se ejecuta Tectonic ni
    /// se toca la carpeta de salida (ni siquiera por la compilación automática).
    pub fn disable(&self) {
        self.disabled.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Compila el proyecto. Solo una compilación a la vez por proyecto: las
    /// siguientes esperan su turno.
    pub async fn compile(&self, project: &Path) -> CompileResult {
        if self.is_disabled() {
            return CompileResult::fail(NO_COMPILE_MOBILE, Instant::now());
        }
        let lock = self.lock_for(project);
        let _guard = lock.lock().await;
        let started = Instant::now();

        let Some(main) = projects::main_file(project) else {
            return CompileResult::fail("No hay main.tex ni ningún .tex con \\documentclass en la raíz del proyecto", started);
        };

        // Atajos para recompilar rápido (ver README, «Velocidad»):
        // - PNG convertidos a PDF en la copia aislada (generar el PDF es mucho más rápido);
        // - los .aux/.toc/… de la última compilación correcta, para no repetir pasadas de TeX.
        // Si con ellos la compilación falla, se repite una vez sin ellos: el resultado
        // final es siempre el mismo que sin atajos.
        let out_dir = build_dir(project);
        if let Err(e) = std::fs::create_dir_all(&out_dir) {
            return CompileResult::fail(format!("No se pudo crear {}: {e}", out_dir.display()), started);
        }
        let sandbox = sandbox::sandbox_dir(project);
        let mut fast_png = !self.flag(&self.no_fast_png, project);
        let mut seed = self.flag(&self.last_ok, project);
        let mut attempt = 0;
        let output = loop {
            attempt += 1;
            // 1. Copia aislada.
            let (proj, sb) = (project.to_path_buf(), sandbox.clone());
            let synced = match tokio::task::spawn_blocking(move || sandbox::sync(&proj, &sb, fast_png)).await {
                Ok(Ok(f)) => f,
                Ok(Err(e)) => return CompileResult::fail(format!("No se pudo preparar la copia aislada: {e}"), started),
                Err(e) => return CompileResult::fail(e.to_string(), started),
            };
            let seeded = if seed { seed_intermediates(&out_dir, &sandbox, &synced.files, self.tex_check) } else { Vec::new() };

            // 2. Validación estática.
            if self.tex_check {
                let sb = sandbox.clone();
                let files = synced.files.clone();
                let checked = self.checked.clone();
                let proj = project.to_path_buf();
                let violations = tokio::task::spawn_blocking(move || {
                    let trusted = trust::load(&proj);
                    let mut v = Vec::new();
                    for f in files.iter().filter(|f| !texcheck::is_binary_ext(f)) {
                        let path = sb.join(f);
                        let Ok(bytes) = std::fs::read(&path) else { continue };
                        // Clase o estilo que el usuario local aceptó con este mismo contenido.
                        if trust::is_trusted(&trusted, f, &bytes) {
                            continue;
                        }
                        let hash = crate::collab::room::content_hash(&bytes);
                        let hit = checked.lock().unwrap().get(&path).filter(|(h, _)| *h == hash).map(|(_, found)| found.clone());
                        let found = hit.unwrap_or_else(|| {
                            let found = texcheck::check_source(f, &String::from_utf8_lossy(&bytes));
                            checked.lock().unwrap().insert(path, (hash, found.clone()));
                            found
                        });
                        v.extend(found);
                    }
                    v
                })
                .await
                .unwrap_or_default();
                if !violations.is_empty() {
                    self.set_flag(&self.last_ok, project, false);
                    return CompileResult {
                        ok: false,
                        diagnostics: violations
                            .into_iter()
                            .map(|v| Diagnostic {
                                severity: Severity::Error,
                                file: Some(v.file),
                                line: Some(v.line),
                                message: format!("Seguridad: {}", v.message),
                            })
                            .collect(),
                        log: "Compilación bloqueada por la validación de seguridad (ver README).".into(),
                        duration_ms: started.elapsed().as_millis() as u64,
                        pdf: None,
                    };
                }
            }

            // 3. Tectonic.
            let output = match self.run_tectonic(&sandbox, &out_dir, &main).await {
                Ok(o) => o,
                Err(msg) => {
                    self.set_flag(&self.last_ok, project, false);
                    return CompileResult::fail(msg, started);
                }
            };
            let shortcuts = !seeded.is_empty() || synced.png_fast;
            if output.status.success() || !shortcuts || attempt > 1 {
                if attempt > 1 && output.status.success() && !fast_png {
                    // Falló con los PNG convertidos y funcionó sin ellos (p. ej. \XeTeXpicfile):
                    // no volver a intentarlo con este proyecto en esta sesión.
                    self.set_flag(&self.no_fast_png, project, true);
                }
                break output;
            }
            // Falló con atajos: repetir sin ellos.
            let text = String::from_utf8_lossy(&output.stderr);
            if synced.png_fast && text.contains("Unable to load picture") {
                fast_png = false;
            }
            seed = false;
            for f in &seeded {
                let _ = std::fs::remove_file(sandbox.join(f));
            }
            tracing::info!("compilación con atajos fallida; se repite sin ellos");
        };
        self.set_flag(&self.last_ok, project, output.status.success());

        let mut log = String::from_utf8_lossy(&output.stdout).into_owned();
        log.push_str(&String::from_utf8_lossy(&output.stderr));
        let mut diagnostics = logparse::parse(&log);
        // Tectonic repite los avisos en cada pasada de TeX.
        let mut seen = std::collections::HashSet::new();
        diagnostics.retain(|d| seen.insert(format!("{:?}|{:?}|{:?}|{}", d.severity, d.file, d.line, d.message)));
        // Avisos de LaTeX que solo quedan en el .log (no en la salida de Tectonic).
        let tex_log = out_dir.join(format!("{}.log", main.trim_end_matches(".tex")));
        if let Ok(bytes) = std::fs::read(&tex_log) {
            for d in logparse::parse_tex_log(&String::from_utf8_lossy(&bytes)) {
                let dup = diagnostics.iter().any(|e| e.message.contains(&d.message) || d.message.contains(&e.message));
                if !dup && diagnostics.len() < 200 {
                    diagnostics.push(d);
                }
            }
        }
        // TeX nombra los archivos como se escribieron en \input{cap1}: sin «.tex».
        // Se completa la ruta si así existe en el proyecto (para saltar al error y autoreparar).
        if let Ok(files) = projects::list_files(project) {
            let names: std::collections::HashSet<String> = files.into_iter().map(|f| f.path).collect();
            for d in &mut diagnostics {
                if let Some(f) = d.file.as_mut() {
                    let clean = f.trim_start_matches("./").to_string();
                    if names.contains(&clean) {
                        *f = clean;
                    } else if names.contains(&format!("{clean}.tex")) {
                        *f = format!("{clean}.tex");
                    }
                }
            }
        }
        if log.len() > 64 * 1024 {
            let cut = log.len() - 64 * 1024;
            let cut = (cut..log.len()).find(|&i| log.is_char_boundary(i)).unwrap_or(cut);
            log = format!("…\n{}", &log[cut..]);
        }
        let pdf_name = format!("{}.pdf", main.trim_end_matches(".tex"));
        let ok = output.status.success();
        CompileResult {
            ok,
            diagnostics,
            log,
            duration_ms: started.elapsed().as_millis() as u64,
            pdf: (ok && out_dir.join(&pdf_name).is_file()).then_some(pdf_name),
        }
    }
}
