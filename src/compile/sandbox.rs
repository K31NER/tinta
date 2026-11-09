//! Copia aislada del proyecto para compilar.
//!
//! Se mantiene una carpeta por proyecto en el directorio temporal del sistema y se
//! sincroniza antes de cada compilación (solo se copian los archivos que cambian).
//! No se copian archivos ocultos (incluida `.tinta/`) ni enlaces simbólicos, así
//! que un enlace dentro del proyecto no puede apuntar fuera.

use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::projects;

pub fn sandbox_dir(project: &Path) -> PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    project.hash(&mut h);
    let name: String = project
        .file_name()
        .map(|n| n.to_string_lossy().chars().filter(|c| c.is_ascii_alphanumeric()).take(24).collect())
        .unwrap_or_default();
    std::env::temp_dir().join("tinta-sandbox").join(format!("{name}-{:016x}", h.finish()))
}

/// Resultado de sincronizar la copia aislada.
pub struct Synced {
    /// Rutas relativas copiadas.
    pub files: Vec<String>,
    /// Todos los PNG se convirtieron a PDF y se escribió `graphics.cfg` para que
    /// LaTeX los cargue como PDF (ver `pngpdf`).
    pub png_fast: bool,
}

/// Contenido de `graphics.cfg` en la copia aislada: lo mismo que hace el de
/// TeX Live con XeTeX (elegir `xetex.def`) y, además, cargar los `.png` como PDF.
const GRAPHICS_CFG: &str = r"\ProvidesFile{graphics.cfg}[2026/11/09 Tinta: PNG como PDF]%
\def\Gin@driver{xetex.def}%
\ExecuteOptions{xetex}%
\AtBeginDocument{\DeclareGraphicsRule{.png}{pdf}{.png}{}\DeclareGraphicsRule{.PNG}{pdf}{.PNG}{}}%
";

fn is_png(rel: &str) -> bool {
    rel.to_ascii_lowercase().ends_with(".png")
}

fn stamp_of(meta: &std::fs::Metadata) -> String {
    let t = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{}:{t}", meta.len())
}

/// Copia un PNG a la copia aislada convertido a PDF (si se puede), solo cuando el
/// original cambia. Devuelve `true` si en la copia hay un PDF.
fn sync_png(src: &Path, dst: &Path, stamp: &Path) -> Result<bool> {
    let meta = std::fs::metadata(src)?;
    let want = stamp_of(&meta);
    if dst.is_file() {
        if let Ok(prev) = std::fs::read_to_string(stamp) {
            if let Some(kind) = prev.strip_prefix(&format!("{want}:")) {
                return Ok(kind == "pdf");
            }
        }
    }
    let data = std::fs::read(src)?;
    let (bytes, kind) = match super::pngpdf::png_to_pdf(&data) {
        Some(pdf) => (pdf, "pdf"),
        None => (data, "raw"),
    };
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(dst, bytes)?;
    if let Some(parent) = stamp.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(stamp, format!("{want}:{kind}"))?;
    Ok(kind == "pdf")
}

/// Sincroniza `project` → `sandbox`. Con `fast_png`, los PNG se convierten a PDF
/// (una vez, con caché) para que generar el PDF final sea mucho más rápido.
pub fn sync(project: &Path, sandbox: &Path, fast_png: bool) -> Result<Synced> {
    std::fs::create_dir_all(sandbox)?;
    // Los fuentes de diagramas (.mmd) no los lee TeX (usa el .png): no se copian,
    // así ni se analizan ni se pueden incluir.
    let files: Vec<_> = projects::list_files(project)?
        .into_iter()
        .filter(|f| !f.path.to_ascii_lowercase().ends_with(".mmd"))
        .collect();
    let wanted: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    // Un graphics.cfg propio del proyecto se respeta: entonces no se convierten los PNG.
    let fast_png = fast_png && !wanted.contains("graphics.cfg");

    let stamps = sandbox.join(".tinta-png");
    let mut pngs = 0usize;
    let mut converted = 0usize;
    for f in &files {
        let src = project.join(&f.path);
        let dst = sandbox.join(&f.path);
        if is_png(&f.path) {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            f.path.hash(&mut h);
            let stamp = stamps.join(format!("{:016x}", h.finish()));
            pngs += 1;
            if fast_png {
                if sync_png(&src, &dst, &stamp)? {
                    converted += 1;
                }
                continue;
            }
            // Sin conversión: el PNG original (y olvidar la conversión hecha).
            if std::fs::read_to_string(&stamp).is_ok_and(|s| s.ends_with(":pdf")) {
                let _ = std::fs::remove_file(&stamp);
                let _ = std::fs::remove_file(&dst);
            }
        }
        // Los archivos pequeños se copian siempre (barato y sin riesgo de quedar
        // desactualizados); los grandes solo si cambian tamaño o fecha.
        let same = match (std::fs::metadata(&src), std::fs::metadata(&dst)) {
            (Ok(a), Ok(b)) => {
                a.len() > 256 * 1024 && a.len() == b.len() && a.modified().ok() == b.modified().ok()
            }
            _ => false,
        };
        if !same {
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&src, &dst)?;
        }
    }

    // Borrar lo que ya no existe en el proyecto.
    for existing in projects::list_files(sandbox)? {
        if !wanted.contains(existing.path.as_str()) {
            let _ = std::fs::remove_file(sandbox.join(&existing.path));
        }
    }
    // LaTeX carga los .png como PDF solo si TODOS se pudieron convertir y el
    // proyecto no trae su propio graphics.cfg.
    if fast_png && converted < pngs {
        // Algún PNG no se pudo convertir: todos tal cual (la regla es para todos los .png).
        return sync(project, sandbox, false);
    }
    let png_fast = fast_png && pngs > 0;
    if png_fast {
        std::fs::write(sandbox.join("graphics.cfg"), GRAPHICS_CFG)?;
    }
    Ok(Synced { files: files.into_iter().map(|f| f.path).collect(), png_fast })
}
