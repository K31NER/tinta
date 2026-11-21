//! Proyectos: cada subcarpeta de la raíz es un proyecto.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::paths;

/// Carpeta interna de Tinta dentro de cada proyecto (salida de compilación).
pub const INTERNAL_DIR: &str = ".tinta";

pub const TEMPLATE: &str = r"\documentclass[11pt]{article}
\usepackage[spanish]{babel}
\usepackage{amsmath}

\title{Documento nuevo}
\author{}
\date{\today}

\begin{document}
\maketitle

\section{Introducción}
Escribe aquí. La vista previa se actualiza sola.

\[ e^{i\pi} + 1 = 0 \]

\end{document}
";

#[derive(Debug, Serialize, Clone)]
pub struct ProjectInfo {
    pub name: String,
    /// Última modificación (segundos desde epoch).
    pub modified: u64,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// Ruta relativa con `/`.
    pub path: String,
    pub size: u64,
}

fn mtime(p: &Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn list(root: &Path) -> Result<Vec<ProjectInfo>> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else { return Ok(out) };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(ft) = entry.file_type() else { continue };
        if !ft.is_dir() || paths::validate_project_name(&name).is_err() {
            continue;
        }
        out.push(ProjectInfo { modified: mtime(&entry.path()), name });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    Ok(out)
}

pub fn create(root: &Path, name: &str) -> Result<PathBuf> {
    create_with(root, name, TEMPLATE)
}

/// Mueve o renombra un archivo o carpeta dentro del proyecto. No pisa nada: si el
/// destino existe, falla. Crea las carpetas intermedias del destino. Devuelve la
/// ruta nueva.
pub fn move_entry(project: &Path, from: &str, to: &str) -> Result<String> {
    let from = from.trim_end_matches('/');
    let to = to.trim().replace('\\', "/");
    let to = to.trim_matches('/');
    // Origen: la entrada en sí (si es un enlace simbólico, el enlace), en una carpeta del proyecto.
    let relp = paths::validate_rel_path(from)?;
    let parent = paths::canonical(project.join(&relp).parent().ok_or(paths::PathError::Outside)?)?;
    if !parent.starts_with(project) {
        return Err(paths::PathError::Outside.into());
    }
    let src = parent.join(relp.file_name().ok_or(paths::PathError::Outside)?);
    if src.symlink_metadata().is_err() {
        return Err(paths::PathError::NotFound.into());
    }
    if to == from {
        return Ok(to.to_string());
    }
    if to.starts_with(&format!("{from}/")) {
        bail!("no se puede mover una carpeta dentro de sí misma");
    }
    let dst = paths::resolve_for_write(project, to)?;
    // Cambiar solo mayúsculas/minúsculas es el mismo archivo en Windows y macOS.
    let case_only = from.to_lowercase() == to.to_lowercase();
    if !case_only && dst.symlink_metadata().is_ok() {
        bail!("ya existe «{to}»");
    }
    std::fs::rename(&src, &dst)
        .map_err(|e| anyhow::anyhow!("no se pudo mover ({e}). ¿Está abierto en otro programa?"))?;
    Ok(to.to_string())
}

/// Crea un proyecto con `main.tex` = `template`.
pub fn create_with(root: &Path, name: &str, template: &str) -> Result<PathBuf> {
    let name = name.trim();
    paths::validate_project_name(name)?;
    let dir = root.join(name);
    std::fs::create_dir_all(root).with_context(|| format!("no se pudo crear {}", root.display()))?;
    // `create_dir` (no comprobar y luego crear): la descarga automática de la nube también crea
    // carpetas, y ninguna de las dos debe adueñarse de la de la otra.
    match std::fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => bail!("ya existe un proyecto llamado «{name}»"),
        Err(e) => return Err(e).with_context(|| format!("no se pudo crear {}", dir.display())),
    }
    std::fs::write(dir.join("main.tex"), template)?;
    Ok(dir)
}

/// Lista recursivamente los archivos de un proyecto (sin ocultos ni enlaces simbólicos).
pub fn list_files(project: &Path) -> Result<Vec<FileEntry>> {
    Ok(list_tree(project)?.0)
}

/// Archivos y carpetas (también las vacías) de un proyecto, rutas relativas con `/`.
pub fn list_tree(project: &Path) -> Result<(Vec<FileEntry>, Vec<String>)> {
    let mut out = Vec::new();
    let mut dirs = Vec::new();
    walk(project, project, &mut out, &mut dirs, 0)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    dirs.sort();
    Ok((out, dirs))
}

/// Empaqueta el proyecto en un .zip (sin archivos ocultos ni `.tinta/`), dentro
/// de una carpeta con el nombre del proyecto. Se puede volver a importar.
pub fn export_zip(project: &Path, name: &str) -> Result<Vec<u8>> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);
    let (files, dirs) = list_tree(project)?;
    for d in dirs {
        zip.add_directory(format!("{name}/{d}/"), opts)?;
    }
    for f in files {
        let data = std::fs::read(project.join(&f.path)).with_context(|| f.path.clone())?;
        zip.start_file(format!("{name}/{}", f.path), opts)?;
        zip.write_all(&data)?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Crea una carpeta (y sus padres) dentro del proyecto.
pub fn create_folder(project: &Path, rel: &str) -> Result<String> {
    let rel = rel.trim().replace('\\', "/");
    let rel = rel.trim_end_matches('/');
    let full = paths::resolve_for_write(project, rel)?;
    if full.exists() {
        bail!("ya existe «{rel}»");
    }
    std::fs::create_dir(&full).with_context(|| format!("no se pudo crear {rel}"))?;
    Ok(rel.to_string())
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<FileEntry>, dirs: &mut Vec<String>, depth: usize) -> Result<()> {
    if depth > 16 {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let path = entry.path();
        if ft.is_dir() {
            if let Some(rel) = paths::to_rel(root, &path) {
                if paths::validate_rel_path(&rel).is_ok() {
                    dirs.push(rel);
                }
            }
            walk(root, &path, out, dirs, depth + 1)?;
        } else if ft.is_file() {
            if let Some(rel) = paths::to_rel(root, &path) {
                if paths::validate_rel_path(&rel).is_ok() {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    out.push(FileEntry { path: rel, size });
                }
            }
        }
    }
    Ok(())
}

/// Elige el archivo principal: `main.tex` si existe; si no, el primer `.tex` de la
/// raíz del proyecto que contenga `\documentclass`.
pub fn main_file(project: &Path) -> Option<String> {
    if project.join("main.tex").is_file() {
        return Some("main.tex".into());
    }
    let mut cands: Vec<_> = std::fs::read_dir(project)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            (n.ends_with(".tex") && !n.starts_with('.')).then_some(n)
        })
        .collect();
    cands.sort();
    cands.into_iter().find(|n| {
        std::fs::read_to_string(project.join(n)).map(|t| t.contains("\\documentclass")).unwrap_or(false)
    })
}

/// Renombra un proyecto. Admite cambiar solo mayúsculas/minúsculas (en Windows y
/// macOS el sistema de archivos no distingue y hay que pasar por un nombre temporal).
pub fn rename(root: &Path, old: &str, new: &str) -> Result<PathBuf> {
    let new = new.trim();
    paths::validate_project_name(new)?;
    let from = paths::project_dir(root, old)?;
    if old == new {
        return Ok(from);
    }
    let to = root.join(new);
    let case_only = old.to_lowercase() == new.to_lowercase();
    if !case_only && to.symlink_metadata().is_ok() {
        bail!("ya existe un proyecto llamado «{new}»");
    }
    let busy = |e: std::io::Error| {
        anyhow::anyhow!("no se pudo renombrar ({e}). ¿Hay algún archivo del proyecto abierto en otro programa?")
    };
    if case_only {
        let tmp = root.join(format!(".tinta-renombrando-{}", std::process::id()));
        std::fs::rename(&from, &tmp).map_err(busy)?;
        if let Err(e) = std::fs::rename(&tmp, &to) {
            let _ = std::fs::rename(&tmp, &from);
            return Err(busy(e));
        }
    } else {
        std::fs::rename(&from, &to).map_err(busy)?;
    }
    let _ = std::fs::remove_dir_all(crate::compile::sandbox::sandbox_dir(&from));
    Ok(to)
}

/// Mueve un archivo o carpeta del proyecto a la papelera del sistema. Se borra la
/// entrada en sí (si es un enlace simbólico, el enlace, no su destino), tras
/// comprobar que su carpeta está dentro del proyecto. Devuelve la ruta relativa.
pub fn trash_entry(project: &Path, rel: &str) -> Result<String> {
    let rel = rel.trim_end_matches('/');
    let relp = paths::validate_rel_path(rel)?;
    let full = project.join(&relp);
    let parent = full.parent().ok_or(paths::PathError::Outside)?;
    let parent = paths::canonical(parent)?;
    if !parent.starts_with(project) {
        return Err(paths::PathError::Outside.into());
    }
    let entry = parent.join(relp.file_name().ok_or(paths::PathError::Outside)?);
    if entry.symlink_metadata().is_err() {
        return Err(paths::PathError::NotFound.into());
    }
    to_recycle_bin(&entry).map_err(|e| {
        anyhow::anyhow!("no se pudo mover a la papelera ({e}). ¿Está abierto en otro programa?")
    })?;
    Ok(rel.to_string())
}

/// Mueve un proyecto a la papelera del sistema (se puede recuperar desde ahí).
pub fn trash(root: &Path, name: &str) -> Result<()> {
    let dir = paths::project_dir(root, name)?;
    to_recycle_bin(&dir).map_err(|e| {
        anyhow::anyhow!("no se pudo mover a la papelera ({e}). ¿Hay algún archivo del proyecto abierto en otro programa?")
    })?;
    let _ = std::fs::remove_dir_all(crate::compile::sandbox::sandbox_dir(&dir));
    Ok(())
}

/// Papelera del sistema. En macOS con `NSFileManager`, no con Finder por AppleScript: no pide
/// permiso para controlar Finder y no se queda colgado (en el CI tardaba 120 s y fallaba).
/// En Android no hay papelera: allí los proyectos son una copia de la nube (solo lectura), así
/// que se borran sin más.
#[cfg(not(target_os = "android"))]
fn to_recycle_bin(p: &Path) -> std::result::Result<(), trash::Error> {
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut ctx = trash::TrashContext::default();
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete(p)
    }
    #[cfg(not(target_os = "macos"))]
    {
        trash::delete(p)
    }
}

#[cfg(target_os = "android")]
fn to_recycle_bin(p: &Path) -> std::io::Result<()> {
    if p.symlink_metadata()?.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }
}
