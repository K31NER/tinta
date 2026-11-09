//! Compilación con Tectonic como proceso externo.

pub mod logparse;
pub mod sandbox;
pub mod texcheck;

use std::collections::HashMap;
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
}

/// Carpeta de salida dentro del proyecto.
pub fn build_dir(project: &Path) -> PathBuf {
    project.join(projects::INTERNAL_DIR).join("build")
}

impl Compiler {
    pub fn new(timeout: Duration, tex_check: bool) -> Self {
        Self { locks: Mutex::new(HashMap::new()), timeout, tex_check }
    }

    fn lock_for(&self, project: &Path) -> Arc<tokio::sync::Mutex<()>> {
        self.locks.lock().unwrap().entry(project.to_path_buf()).or_default().clone()
    }

    /// Compila el proyecto. Solo una compilación a la vez por proyecto: las
    /// siguientes esperan su turno.
    pub async fn compile(&self, project: &Path) -> CompileResult {
        let lock = self.lock_for(project);
        let _guard = lock.lock().await;
        let started = Instant::now();

        let Some(main) = projects::main_file(project) else {
            return CompileResult::fail("No hay main.tex ni ningún .tex con \\documentclass en la raíz del proyecto", started);
        };

        // 1. Copia aislada.
        let sandbox = sandbox::sandbox_dir(project);
        let proj = project.to_path_buf();
        let sb = sandbox.clone();
        let files = match tokio::task::spawn_blocking(move || sandbox::sync(&proj, &sb)).await {
            Ok(Ok(f)) => f,
            Ok(Err(e)) => return CompileResult::fail(format!("No se pudo preparar la copia aislada: {e}"), started),
            Err(e) => return CompileResult::fail(e.to_string(), started),
        };

        // 2. Validación estática.
        if self.tex_check {
            let sb = sandbox.clone();
            let violations = tokio::task::spawn_blocking(move || {
                let mut v = Vec::new();
                for f in files.iter().filter(|f| !texcheck::is_binary_ext(f)) {
                    if let Ok(bytes) = std::fs::read(sb.join(f)) {
                        v.extend(texcheck::check_source(f, &String::from_utf8_lossy(&bytes)));
                    }
                }
                v
            })
            .await
            .unwrap_or_default();
            if !violations.is_empty() {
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
        let out_dir = build_dir(project);
        if let Err(e) = std::fs::create_dir_all(&out_dir) {
            return CompileResult::fail(format!("No se pudo crear {}: {e}", out_dir.display()), started);
        }
        let mut cmd = tokio::process::Command::new("tectonic");
        cmd.args(["-X", "compile", "--untrusted", "--synctex", "--keep-logs", "-o"])
            .arg(&out_dir)
            .arg(&main)
            .current_dir(&sandbox)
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
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return CompileResult::fail(format!("No se encontró Tectonic, el compilador de LaTeX. Instálalo y vuelve a abrir Tinta:\n{}", crate::deps::install_hint("tectonic")), started),
            Err(e) => return CompileResult::fail(format!("No se pudo ejecutar tectonic: {e}"), started),
        };
        let output = match tokio::time::timeout(self.timeout, child.wait_with_output()).await {
            Ok(Ok(o)) => o,
            Ok(Err(e)) => return CompileResult::fail(format!("Error al esperar a tectonic: {e}"), started),
            // Al soltar el futuro se suelta el hijo y kill_on_drop lo mata.
            Err(_) => {
                return CompileResult::fail(
                    format!("La compilación superó el tiempo máximo ({} s) y se canceló", self.timeout.as_secs()),
                    started,
                );
            }
        };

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
