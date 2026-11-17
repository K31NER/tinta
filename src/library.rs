//! Biblioteca de papers: PDF con título, tema, URL y cita, y su traducción.
//!
//! Cada paper vive en `<carpeta de proyectos>/.biblioteca/<id>/`:
//!
//! - `original.pdf`: el PDF subido.
//! - `traducido.pdf`: la traducción, cuando existe.
//! - `paper.json`: los datos ([`Paper`]).
//! - `traduccion.json`: frases ya traducidas (para reanudar si se corta).
//!
//! La carpeta empieza por punto, así que no aparece como proyecto.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

pub const DIR: &str = ".biblioteca";
pub const ORIGINAL: &str = "original.pdf";
pub const TRANSLATED: &str = "traducido.pdf";
pub const META: &str = "paper.json";
pub const SENTENCES: &str = "traduccion.json";

pub struct NewPaper {
    pub title: String,
    pub topic: String,
    pub url: Option<String>,
    pub cite: Option<String>,
    pub pdf: Vec<u8>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Paper {
    pub id: String,
    pub title: String,
    pub topic: String,
    pub url: Option<String>,
    pub cite: Option<String>,
    pub added: u64,
    #[serde(default)]
    pub translation: TranslationState,
}

/// Estado de la traducción: `"none"`, `"running"`, `"translated"` o `"error"`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TranslationState {
    pub state: String,
    pub done: usize,
    pub total: usize,
    pub error: Option<String>,
}

impl Default for TranslationState {
    fn default() -> Self {
        TranslationState { state: "none".into(), done: 0, total: 0, error: None }
    }
}

/// Milisegundos desde 1970 (orden de la lista).
fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Limpia y valida los datos editables. Devuelve (título, tema, url, cita).
fn clean(title: &str, topic: &str, url: Option<&str>, cite: Option<&str>) -> Result<(String, String, Option<String>, Option<String>)> {
    let one_line = |s: &str, max: usize| -> String {
        s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
    };
    let title = one_line(title, 300);
    let topic = one_line(topic, 60);
    if title.is_empty() {
        bail!("El título es obligatorio.");
    }
    if topic.is_empty() {
        bail!("El tema es obligatorio.");
    }
    let url = url.map(str::trim).filter(|u| !u.is_empty()).map(String::from);
    if let Some(u) = &url {
        let ok = reqwest::Url::parse(u).is_ok_and(|p| matches!(p.scheme(), "http" | "https") && p.host_str().is_some());
        if !ok || u.len() > 2000 {
            bail!("La URL tiene que empezar por http:// o https://.");
        }
    }
    let cite = cite.map(str::trim).filter(|c| !c.is_empty()).map(|c| c.chars().take(10_000).collect());
    Ok((title, topic, url, cite))
}

fn write_meta(dir: &Path, p: &Paper) -> Result<()> {
    let tmp = dir.join(format!("{META}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(p)?)?;
    std::fs::rename(&tmp, dir.join(META))?;
    Ok(())
}

/// Guarda un paper nuevo. Si algo falla, no deja nada a medias.
pub fn create(root: &Path, p: NewPaper) -> Result<Paper> {
    let (title, topic, url, cite) = clean(&p.title, &p.topic, p.url.as_deref(), p.cite.as_deref())?;
    if !p.pdf.starts_with(b"%PDF-") {
        bail!("El archivo no es un PDF.");
    }
    let base = root.join(DIR);
    std::fs::create_dir_all(&base)?;
    let id = crate::remote::random_token()[..12].to_string();
    let dir = base.join(&id);
    std::fs::create_dir(&dir)?;
    let paper = Paper { id, title, topic, url, cite, added: now_ms(), translation: TranslationState::default() };
    let r = (|| -> Result<()> {
        std::fs::write(dir.join(ORIGINAL), &p.pdf)?;
        write_meta(&dir, &paper)
    })();
    if let Err(e) = r {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(paper)
}

/// Todos los papers, los más recientes primero (los que no se pueden leer se omiten).
pub fn list(root: &Path) -> Result<Vec<Paper>> {
    let Ok(rd) = std::fs::read_dir(root.join(DIR)) else { return Ok(vec![]) };
    let mut out: Vec<Paper> = rd
        .flatten()
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path().join(META)).ok()?).ok())
        .collect();
    out.sort_by(|a, b| b.added.cmp(&a.added));
    Ok(out)
}

/// Carpeta de un paper (valida el id: solo letras, números, `-` y `_`).
pub fn dir(root: &Path, id: &str) -> Result<PathBuf> {
    if id.is_empty() || id.len() > 32 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        bail!("Ese paper no existe.");
    }
    Ok(root.join(DIR).join(id))
}

pub fn get(root: &Path, id: &str) -> Result<Paper> {
    let d = dir(root, id)?;
    let data = std::fs::read(d.join(META)).map_err(|_| anyhow::anyhow!("Ese paper no existe."))?;
    Ok(serde_json::from_slice(&data)?)
}

pub fn update(root: &Path, id: &str, title: &str, topic: &str, url: Option<&str>, cite: Option<&str>) -> Result<Paper> {
    let mut p = get(root, id)?;
    (p.title, p.topic, p.url, p.cite) = clean(title, topic, url, cite)?;
    write_meta(&dir(root, id)?, &p)?;
    Ok(p)
}

pub fn delete(root: &Path, id: &str) -> Result<()> {
    get(root, id)?;
    std::fs::remove_dir_all(dir(root, id)?)?;
    Ok(())
}

pub fn set_translation(root: &Path, id: &str, t: &TranslationState) -> Result<()> {
    let mut p = get(root, id)?;
    p.translation = t.clone();
    write_meta(&dir(root, id)?, &p)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PDF: &[u8] = b"%PDF-1.4\n% prueba\n";

    fn new(title: &str, topic: &str) -> NewPaper {
        NewPaper { title: title.into(), topic: topic.into(), url: None, cite: None, pdf: PDF.to_vec() }
    }

    #[test]
    fn crea_y_lee_un_paper() {
        let t = tempfile::tempdir().unwrap();
        let mut n = new("  Attention is all you need ", " IA ");
        n.url = Some("https://arxiv.org/abs/1706.03762".into());
        n.cite = Some("@article{vaswani2017}".into());
        let p = create(t.path(), n).unwrap();
        assert_eq!(p.title, "Attention is all you need");
        assert_eq!(p.topic, "IA");
        assert_eq!(p.translation.state, "none");
        assert_eq!(get(t.path(), &p.id).unwrap(), p);
        assert_eq!(std::fs::read(dir(t.path(), &p.id).unwrap().join(ORIGINAL)).unwrap(), PDF);
    }

    #[test]
    fn titulo_tema_y_pdf_son_obligatorios() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(create(t.path(), new("  ", "IA")).unwrap_err().to_string(), "El título es obligatorio.");
        assert_eq!(create(t.path(), new("X", "")).unwrap_err().to_string(), "El tema es obligatorio.");
        let mut n = new("X", "IA");
        n.pdf = b"<html>no soy un pdf".to_vec();
        assert_eq!(create(t.path(), n).unwrap_err().to_string(), "El archivo no es un PDF.");
        // Nada quedó a medias.
        assert!(list(t.path()).unwrap().is_empty());
        assert!(std::fs::read_dir(t.path().join(DIR)).map(|d| d.count()).unwrap_or(0) == 0);
    }

    #[test]
    fn la_url_solo_puede_ser_http() {
        let t = tempfile::tempdir().unwrap();
        for bad in ["javascript:alert(1)", "ftp://x.org/a.pdf", "file:///C:/x.pdf", "arxiv.org/abs/1"] {
            let mut n = new("X", "IA");
            n.url = Some(bad.into());
            assert!(create(t.path(), n).is_err(), "{bad}");
        }
        let mut n = new("X", "IA");
        n.url = Some("   ".into()); // vacía = sin URL
        assert_eq!(create(t.path(), n).unwrap().url, None);
    }

    #[test]
    fn los_ids_no_permiten_salir_de_la_carpeta() {
        let t = tempfile::tempdir().unwrap();
        for bad in ["..", "../x", "a/b", "a\\b", "", ".biblioteca"] {
            assert!(get(t.path(), bad).is_err(), "{bad}");
            assert!(delete(t.path(), bad).is_err(), "{bad}");
            assert!(dir(t.path(), bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn lista_los_mas_recientes_primero_y_no_es_un_proyecto() {
        let t = tempfile::tempdir().unwrap();
        let a = create(t.path(), new("A", "IA")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1100));
        let b = create(t.path(), new("B", "Sistemas")).unwrap();
        let ids: Vec<String> = list(t.path()).unwrap().into_iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![b.id, a.id]);
        assert!(crate::projects::list(t.path()).unwrap().is_empty());
    }

    #[test]
    fn edita_traduce_y_borra() {
        let t = tempfile::tempdir().unwrap();
        let p = create(t.path(), new("A", "IA")).unwrap();
        let e = update(t.path(), &p.id, "A (2017)", "Redes", Some("https://x.org"), Some("cita")).unwrap();
        assert_eq!((e.title.as_str(), e.topic.as_str(), e.url.as_deref(), e.cite.as_deref()), ("A (2017)", "Redes", Some("https://x.org"), Some("cita")));
        assert!(update(t.path(), &p.id, "", "Redes", None, None).is_err());
        let st = TranslationState { state: "running".into(), done: 3, total: 10, error: None };
        set_translation(t.path(), &p.id, &st).unwrap();
        assert_eq!(get(t.path(), &p.id).unwrap().translation, st);
        delete(t.path(), &p.id).unwrap();
        assert!(get(t.path(), &p.id).is_err());
        assert!(list(t.path()).unwrap().is_empty());
    }
}
