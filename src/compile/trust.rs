//! Archivos de apoyo de confianza (clases, estilos, estilos de bibliografía).
//!
//! Las plantillas de las revistas (`sn-jnl.cls`, `sn-nature.bst`, `elsarticle.cls`…)
//! usan primitivas que `texcheck` prohíbe (`\csname`, `\catcode`). Solo el usuario
//! local puede marcar uno de estos archivos como de confianza: se guarda el SHA-256
//! de su contenido en `.tinta/confianza.json` (carpeta a la que los invitados no
//! tienen acceso). Si el archivo cambia, por ejemplo porque un invitado lo edita o
//! sube otro con el mismo nombre, el hash deja de coincidir y vuelve a analizarse.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::projects;

/// Extensiones que se pueden marcar como de confianza: archivos de apoyo, nunca
/// el documento en sí (`.tex`), que es lo que se edita a diario.
pub const TRUSTABLE_EXT: &[&str] = &["cls", "sty", "bst", "clo", "cfg", "def", "bbx", "cbx", "lbx", "dbx"];

pub fn is_trustable(path: &str) -> bool {
    path.rsplit_once('.')
        .map(|(_, e)| TRUSTABLE_EXT.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Ruta relativa → SHA-256 (hex) del contenido aceptado.
pub type TrustMap = BTreeMap<String, String>;

fn store(project: &Path) -> PathBuf {
    project.join(projects::INTERNAL_DIR).join("confianza.json")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn load(project: &Path) -> TrustMap {
    std::fs::read(store(project))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// ¿Coincide este contenido con el que se aceptó para `rel`?
pub fn is_trusted(map: &TrustMap, rel: &str, bytes: &[u8]) -> bool {
    is_trustable(rel) && map.get(rel).is_some_and(|h| *h == sha256_hex(bytes))
}

/// Marca como de confianza el contenido actual de `rel` (ruta relativa ya validada).
pub fn trust(project: &Path, rel: &str) -> anyhow::Result<()> {
    if !is_trustable(rel) {
        anyhow::bail!("Solo se pueden marcar como de confianza archivos de clase o estilo ({})", TRUSTABLE_EXT.join(", "));
    }
    let bytes = std::fs::read(project.join(rel))?;
    let mut map = load(project);
    map.insert(rel.to_string(), sha256_hex(&bytes));
    let path = store(project);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(&map)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_archivos_de_apoyo() {
        assert!(is_trustable("sn-jnl.cls"));
        assert!(is_trustable("estilos/sn-nature.BST"));
        assert!(!is_trustable("main.tex"));
        assert!(!is_trustable("main.bbl"));
    }

    #[test]
    fn el_hash_debe_coincidir() {
        let mut m = TrustMap::new();
        m.insert("a.cls".into(), sha256_hex(b"\\csname x\\endcsname"));
        assert!(is_trusted(&m, "a.cls", b"\\csname x\\endcsname"));
        assert!(!is_trusted(&m, "a.cls", b"\\csname y\\endcsname"));
        assert!(!is_trusted(&m, "b.cls", b"\\csname x\\endcsname"));
    }

    #[test]
    fn guardar_y_cargar() {
        let dir = std::env::temp_dir().join(format!("tinta-trust-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("x.cls"), b"\\catcode`\\@=11").unwrap();
        trust(&dir, "x.cls").unwrap();
        assert!(trust(&dir, "main.tex").is_err());
        let m = load(&dir);
        assert!(is_trusted(&m, "x.cls", b"\\catcode`\\@=11"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
