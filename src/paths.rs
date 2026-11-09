//! Validación de nombres y rutas: toda ruta que venga del cliente pasa por aquí.
//!
//! Dos capas:
//! 1. Validación léxica (sin tocar el disco): solo componentes "normales", sin `..`,
//!    sin rutas absolutas, sin unidades de Windows, sin `:` (flujos alternativos NTFS),
//!    sin archivos ocultos y sin nombres reservados de Windows.
//! 2. Canonicalización: se resuelven enlaces simbólicos y se verifica que el
//!    resultado queda dentro de la carpeta del proyecto.

use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PathError {
    #[error("nombre o ruta no válida: {0}")]
    Invalid(String),
    #[error("la ruta sale de la carpeta permitida")]
    Outside,
    #[error("no existe")]
    NotFound,
}

const WINDOWS_RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Valida un único componente de ruta (nombre de archivo o carpeta).
fn validate_component(c: &str) -> Result<(), PathError> {
    let bad = |why: &str| Err(PathError::Invalid(format!("«{c}»: {why}")));
    if c.is_empty() {
        return bad("vacío");
    }
    if c.len() > 128 {
        return bad("demasiado largo");
    }
    if c.chars().any(|ch| {
        ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '%' | '~' | '#' | '{' | '}' | '$' | '^' | '&')
    }) {
        return bad("contiene caracteres no permitidos (/ \\ : * ? \" < > | % ~ # { } $ ^ &)");
    }
    if c == "." || c == ".." {
        return bad("no se permiten . ni ..");
    }
    if c.starts_with('.') {
        return bad("no se permiten archivos ocultos");
    }
    if c.ends_with('.') || c.ends_with(' ') || c.starts_with(' ') {
        return bad("no puede empezar o terminar en espacio, ni terminar en punto");
    }
    let stem = c.split('.').next().unwrap_or("").to_ascii_lowercase();
    if WINDOWS_RESERVED.contains(&stem.as_str()) {
        return bad("nombre reservado en Windows");
    }
    Ok(())
}

/// Nombre de proyecto: un único componente de ruta.
pub fn validate_project_name(name: &str) -> Result<(), PathError> {
    if name.len() > 64 {
        return Err(PathError::Invalid("nombre demasiado largo (máx. 64)".into()));
    }
    validate_component(name)
}

/// Ruta relativa dentro de un proyecto, con `/` como separador.
/// Devuelve la ruta como `PathBuf` construida componente a componente.
pub fn validate_rel_path(rel: &str) -> Result<PathBuf, PathError> {
    if rel.is_empty() || rel.len() > 512 {
        return Err(PathError::Invalid("ruta vacía o demasiado larga".into()));
    }
    if rel.contains('\\') {
        return Err(PathError::Invalid("usa / como separador".into()));
    }
    let mut out = PathBuf::new();
    for comp in rel.split('/') {
        validate_component(comp)?;
        out.push(comp);
    }
    Ok(out)
}

/// Canonicaliza sin el prefijo `\\?\` en Windows cuando no hace falta.
pub fn canonical(p: &Path) -> Result<PathBuf, PathError> {
    dunce::canonicalize(p).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => PathError::NotFound,
        _ => PathError::Invalid(e.to_string()),
    })
}

/// Resuelve una ruta existente dentro de `root` (que debe estar canonicalizada).
pub fn resolve_existing(root: &Path, rel: &str) -> Result<PathBuf, PathError> {
    let rel = validate_rel_path(rel)?;
    let full = canonical(&root.join(rel))?;
    if !full.starts_with(root) {
        return Err(PathError::Outside);
    }
    Ok(full)
}

/// Resuelve una ruta para escribir dentro de `root` (canonicalizada), creando las
/// carpetas intermedias si hace falta. Verifica que ni la carpeta padre ni el
/// archivo (si ya existe, p. ej. un enlace simbólico) salgan de `root`.
pub fn resolve_for_write(root: &Path, rel: &str) -> Result<PathBuf, PathError> {
    let relp = validate_rel_path(rel)?;
    let file_name = relp.file_name().ok_or_else(|| PathError::Invalid(rel.into()))?.to_owned();
    // Comprobar cada carpeta intermedia antes de crearla.
    let mut dir = root.to_path_buf();
    if let Some(parent) = relp.parent() {
        for comp in parent.components() {
            dir.push(comp);
            if !dir.exists() {
                std::fs::create_dir(&dir).map_err(|e| PathError::Invalid(e.to_string()))?;
            }
            dir = canonical(&dir)?;
            if !dir.starts_with(root) {
                return Err(PathError::Outside);
            }
        }
    }
    let full = dir.join(file_name);
    if full.symlink_metadata().is_ok() {
        let real = canonical(&full)?;
        if !real.starts_with(root) {
            return Err(PathError::Outside);
        }
    }
    Ok(full)
}

/// Carpeta de un proyecto, canonicalizada y verificada dentro de la raíz.
pub fn project_dir(projects_root: &Path, name: &str) -> Result<PathBuf, PathError> {
    validate_project_name(name)?;
    let dir = canonical(&projects_root.join(name))?;
    if !dir.starts_with(projects_root) || !dir.is_dir() || dir == projects_root {
        return Err(PathError::Outside);
    }
    Ok(dir)
}

/// Convierte una ruta absoluta dentro de `root` a ruta relativa con `/`.
pub fn to_rel(root: &Path, full: &Path) -> Option<String> {
    let rel = full.strip_prefix(root).ok()?;
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    if parts.is_empty() { None } else { Some(parts.join("/")) }
}
