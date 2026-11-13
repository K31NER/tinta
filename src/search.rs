//! Búsqueda de texto en todos los archivos de texto de un proyecto.

use std::path::Path;

use serde::Serialize;

use crate::collab::{self, Collab};
use crate::projects;

/// Tope de resultados (la interfaz avisa si se alcanzó).
pub const MAX_HITS: usize = 300;
const MAX_FILE: u64 = 4 << 20;

#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct Hit {
    pub file: String,
    /// Línea (desde 1) y columna (en caracteres, desde 0) de la coincidencia.
    pub line: usize,
    pub col: usize,
    /// La línea, recortada alrededor de la coincidencia.
    pub text: String,
    /// Dónde empieza y cuánto mide la coincidencia dentro de `text` (en caracteres).
    pub at: usize,
    pub len: usize,
}

/// Busca `query` sin distinguir mayúsculas. Los archivos abiertos en el editor se
/// leen de su sala (lo que se ve en pantalla), no del disco.
pub fn search(project: &Path, collab: &Collab, query: &str) -> Vec<Hit> {
    let needle: Vec<char> = query.to_lowercase().chars().collect();
    let mut hits = Vec::new();
    if needle.is_empty() {
        return hits;
    }
    let Ok(files) = projects::list_files(project) else { return hits };
    for f in files {
        if !collab::is_text_file(&f.path) || f.size > MAX_FILE {
            continue;
        }
        let text = match collab.room_if_open(project, &f.path) {
            Some(room) => room.content(),
            None => match std::fs::read(project.join(&f.path)) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(_) => continue,
            },
        };
        for (i, line) in text.lines().enumerate() {
            let chars: Vec<char> = line.chars().collect();
            let lower: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
            let mut from = 0;
            while from + needle.len() <= lower.len() {
                let Some(pos) = lower[from..].windows(needle.len()).position(|w| w == needle.as_slice()) else { break };
                let col = from + pos;
                // Contexto: hasta 40 caracteres antes y 120 después.
                let start = col.saturating_sub(40);
                let end = (col + needle.len() + 120).min(chars.len());
                let mut text: String = chars[start..end].iter().collect();
                let mut at = col - start;
                if start > 0 {
                    text.insert(0, '…');
                    at += 1;
                }
                if end < chars.len() {
                    text.push('…');
                }
                hits.push(Hit { file: f.path.clone(), line: i + 1, col, text, at, len: needle.len() });
                if hits.len() >= MAX_HITS {
                    return hits;
                }
                from = col + needle.len();
            }
        }
    }
    hits
}
