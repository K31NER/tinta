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

/// Sincroniza `project` → `sandbox`. Devuelve la lista de rutas relativas copiadas.
pub fn sync(project: &Path, sandbox: &Path) -> Result<Vec<String>> {
    std::fs::create_dir_all(sandbox)?;
    // Los fuentes de diagramas (.mmd) no los lee TeX (usa el .png): no se copian,
    // así ni se analizan ni se pueden incluir.
    let files: Vec<_> = projects::list_files(project)?
        .into_iter()
        .filter(|f| !f.path.to_ascii_lowercase().ends_with(".mmd"))
        .collect();
    let wanted: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();

    for f in &files {
        let src = project.join(&f.path);
        let dst = sandbox.join(&f.path);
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
    Ok(files.into_iter().map(|f| f.path).collect())
}
