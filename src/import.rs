//! Importar un proyecto desde archivos sueltos (`.tex`, `.bib`, imágenes…) o
//! desde un `.zip` (por ejemplo, la exportación de Overleaf).
//!
//! Cada ruta pasa por la misma validación que el resto de Tinta: no se puede
//! escribir fuera de la carpeta nueva (protección contra *zip slip*), se omiten
//! archivos ocultos y hay límites de número y tamaño (contra *zip bombs*).

use std::io::{Cursor, Read};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::{paths, projects};

pub const MAX_FILES: usize = 5000;
pub const MAX_TOTAL_BYTES: u64 = 500 * 1024 * 1024;

pub struct Upload {
    pub filename: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub name: String,
    pub files: usize,
    pub skipped: Vec<String>,
    pub main: Option<String>,
}

struct Ctx<'a> {
    max_total: u64,
    dir: &'a Path,
    report: Report,
    total: u64,
}

impl Ctx<'_> {
    fn write(&mut self, rel: &str, data: &[u8]) -> Result<()> {
        if self.report.files >= MAX_FILES {
            bail!("demasiados archivos (máximo {MAX_FILES})");
        }
        self.total += data.len() as u64;
        if self.total > self.max_total {
            bail!("el proyecto es demasiado grande (máximo {} MB)", self.max_total / 1024 / 1024);
        }
        let full = match paths::resolve_for_write(self.dir, rel) {
            Ok(p) => p,
            Err(_) => {
                self.report.skipped.push(rel.to_string());
                return Ok(());
            }
        };
        if full.exists() {
            self.report.skipped.push(format!("{rel} (repetido)"));
            return Ok(());
        }
        std::fs::write(&full, data).with_context(|| format!("no se pudo escribir {rel}"))?;
        self.report.files += 1;
        Ok(())
    }

    fn zip(&mut self, data: &[u8]) -> Result<()> {
        let mut zip = zip::ZipArchive::new(Cursor::new(data)).context("el .zip está dañado o no es un zip")?;
        // Nombres útiles (sin carpetas, sin ocultos ni basura de macOS).
        let mut entries: Vec<(usize, String)> = Vec::new();
        for i in 0..zip.len() {
            let f = zip.by_index(i)?;
            if f.is_dir() {
                continue;
            }
            let name = f.name()?.replace('\\', "/");
            // Rutas peligrosas (salir de la carpeta, absolutas, unidades de Windows): se
            // rechazan y se informa. Las ocultas y la basura de macOS se ignoran sin más.
            let unsafe_path = name.starts_with('/') || name.contains(':') || name.split('/').any(|c| c == "..");
            if unsafe_path {
                self.report.skipped.push(name);
                continue;
            }
            let hidden = name.split('/').any(|c| c.starts_with('.') || c == "__MACOSX");
            if hidden {
                continue;
            }
            entries.push((i, name));
        }
        if entries.len() > MAX_FILES {
            bail!("el .zip tiene demasiados archivos (máximo {MAX_FILES})");
        }
        // Si todo cuelga de una única carpeta raíz, se quita (zip "proyecto/…").
        let first = |n: &str| n.split_once('/').map(|(a, _)| a.to_string());
        let strip = match entries.first().and_then(|(_, n)| first(n)) {
            Some(top) if entries.iter().all(|(_, n)| first(n).as_deref() == Some(top.as_str())) => top.len() + 1,
            _ => 0,
        };
        for (i, name) in entries {
            let rel = name[strip..].trim_start_matches('/').to_string();
            if paths::validate_rel_path(&rel).is_err() {
                self.report.skipped.push(name);
                continue;
            }
            let f = zip.by_index(i)?;
            // Leer como mucho lo que queda de cupo (+1 para detectar el exceso),
            // sin fiarse del tamaño que declara el zip.
            let remaining = self.max_total.saturating_sub(self.total);
            let mut buf = Vec::new();
            f.take(remaining + 1).read_to_end(&mut buf).with_context(|| format!("no se pudo leer {name} del .zip"))?;
            self.write(&rel, &buf)?;
        }
        Ok(())
    }
}

/// Nombre de archivo sin carpetas (los navegadores pueden mandar rutas).
fn base_name(filename: &str) -> &str {
    filename.rsplit(['/', '\\']).next().unwrap_or(filename)
}

/// Crea el proyecto `name` con los archivos subidos. Si algo falla, no deja nada a medias.
pub fn import(root: &Path, name: &str, uploads: Vec<Upload>) -> Result<Report> {
    import_limited(root, name, uploads, MAX_TOTAL_BYTES)
}

/// Como [`import`], con un tamaño total máximo propio (para las pruebas).
pub fn import_limited(root: &Path, name: &str, uploads: Vec<Upload>, max_total: u64) -> Result<Report> {
    let name = name.trim();
    paths::validate_project_name(name)?;
    let dir = root.join(name);
    if dir.symlink_metadata().is_ok() {
        bail!("ya existe un proyecto llamado «{name}»");
    }
    if uploads.is_empty() {
        bail!("no se ha recibido ningún archivo");
    }
    std::fs::create_dir(&dir).with_context(|| format!("no se pudo crear {}", dir.display()))?;
    let result = (|| {
        let dir = paths::canonical(&dir)?;
        let mut ctx = Ctx { max_total, dir: &dir, report: Report { name: name.into(), files: 0, skipped: vec![], main: None }, total: 0 };
        for up in uploads {
            let base = base_name(&up.filename);
            if base.to_ascii_lowercase().ends_with(".zip") {
                ctx.zip(&up.data)?;
            } else {
                ctx.write(base, &up.data)?;
            }
        }
        let has_tex = projects::list_files(&dir)?.iter().any(|f| f.path.to_ascii_lowercase().ends_with(".tex"));
        if !has_tex {
            bail!("no hay ningún archivo .tex que importar");
        }
        ctx.report.main = projects::main_file(&dir);
        Ok(ctx.report)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}
