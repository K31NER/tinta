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
    let name = name.trim();
    paths::validate_project_name(name)?;
    let dir = root.join(name);
    if dir.exists() {
        bail!("ya existe un proyecto llamado «{name}»");
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("no se pudo crear {}", dir.display()))?;
    std::fs::write(dir.join("main.tex"), TEMPLATE)?;
    Ok(dir)
}

/// Lista recursivamente los archivos de un proyecto (sin ocultos ni enlaces simbólicos).
pub fn list_files(project: &Path) -> Result<Vec<FileEntry>> {
    let mut out = Vec::new();
    walk(project, project, &mut out, 0)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<FileEntry>, depth: usize) -> Result<()> {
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
            walk(root, &path, out, depth + 1)?;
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
