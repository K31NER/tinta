//! Historial de versiones: copias locales de cada archivo de texto.
//!
//! Se guardan en `.tinta/history/<archivo>/<segundos>.txt`, dentro del proyecto.
//! Se toma una copia al abrir un archivo y, mientras se edita, como mucho una cada
//! [`SPACING`]; así, si un colaborador o el asistente estropean algo, siempre hay
//! un estado reciente al que volver. Nunca salen del equipo y los invitados no
//! tienen acceso.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use similar::{ChangeTag, TextDiff};

use crate::projects::INTERNAL_DIR;

/// Separación mínima entre dos copias del mismo archivo mientras se edita.
const SPACING: Duration = Duration::from_secs(5 * 60);
/// Copias que se conservan por archivo (se borran las más antiguas).
const KEEP: usize = 120;
/// No se guardan copias de archivos más grandes que esto.
const MAX_SIZE: usize = 2 << 20;

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct Version {
    /// Momento de la copia (segundos desde epoch); identifica la versión.
    pub id: u64,
    pub size: u64,
}

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct DiffLine {
    /// "eq" (igual), "del" (estaba en la versión y ya no) o "ins" (está ahora y no en la versión).
    pub tag: &'static str,
    pub text: String,
}

fn dir_of(project: &Path, rel: &str) -> PathBuf {
    project.join(INTERNAL_DIR).join("history").join(utf8_percent_encode(rel, NON_ALPHANUMERIC).to_string())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Versiones guardadas de un archivo, de la más reciente a la más antigua.
pub fn list(project: &Path, rel: &str) -> Vec<Version> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir_of(project, rel)) else { return out };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(id) = name.strip_suffix(".txt").and_then(|s| s.parse::<u64>().ok()) else { continue };
        out.push(Version { id, size: e.metadata().map(|m| m.len()).unwrap_or(0) });
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

pub fn read(project: &Path, rel: &str, id: u64) -> Option<String> {
    std::fs::read_to_string(dir_of(project, rel).join(format!("{id}.txt"))).ok()
}

/// Guarda una copia de `content` si toca: no hay ninguna reciente (o `force`) y
/// es distinta de la última. Los fallos se ignoran: el historial es una ayuda,
/// nunca debe impedir guardar.
pub fn snapshot(project: &Path, rel: &str, content: &str, force: bool) {
    if content.len() > MAX_SIZE {
        return;
    }
    let versions = list(project, rel);
    let t = now();
    if let Some(last) = versions.first() {
        if !force && t.saturating_sub(last.id) < SPACING.as_secs() {
            return;
        }
        if read(project, rel, last.id).as_deref() == Some(content) {
            return;
        }
    }
    let dir = dir_of(project, rel);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    // Si ya hay una de este mismo segundo, la siguiente libre.
    let id = (t..t + 60).find(|i| !dir.join(format!("{i}.txt")).exists()).unwrap_or(t);
    let _ = std::fs::write(dir.join(format!("{id}.txt")), content);
    for old in versions.iter().skip(KEEP - 1) {
        let _ = std::fs::remove_file(dir.join(format!("{}.txt", old.id)));
    }
}

/// Diferencias por líneas entre una versión guardada (`old`) y el texto actual (`new`).
pub fn diff(old: &str, new: &str) -> Vec<DiffLine> {
    TextDiff::from_lines(old, new)
        .iter_all_changes()
        .map(|c| DiffLine {
            tag: match c.tag() {
                ChangeTag::Equal => "eq",
                ChangeTag::Delete => "del",
                ChangeTag::Insert => "ins",
            },
            text: c.value().trim_end_matches(['\n', '\r']).to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_are_spaced_and_deduplicated() {
        let t = tempfile::tempdir().unwrap();
        snapshot(t.path(), "cap/intro.tex", "uno", false);
        // Reciente: no se guarda otra salvo que se fuerce; e igual a la última, tampoco.
        snapshot(t.path(), "cap/intro.tex", "dos", false);
        snapshot(t.path(), "cap/intro.tex", "uno", true);
        assert_eq!(list(t.path(), "cap/intro.tex").len(), 1);
        snapshot(t.path(), "cap/intro.tex", "dos", true);
        let v = list(t.path(), "cap/intro.tex");
        assert_eq!(v.len(), 2);
        assert_eq!(read(t.path(), "cap/intro.tex", v[0].id).as_deref(), Some("dos"));
        assert!(list(t.path(), "otro.tex").is_empty());
    }

    #[test]
    fn diff_marks_changed_lines() {
        let d = diff("a\nb\nc\n", "a\nB\nc\n");
        let tags: Vec<_> = d.iter().map(|l| (l.tag, l.text.as_str())).collect();
        assert_eq!(tags, vec![("eq", "a"), ("del", "b"), ("ins", "B"), ("eq", "c")]);
    }
}
