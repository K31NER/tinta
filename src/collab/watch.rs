//! Vigilante de disco: refleja en los documentos abiertos los cambios hechos por
//! otras herramientas (otro editor, Claude Code, git…).
//!
//! - Los eventos se agrupan (debounce) y se procesan en lote.
//! - Se ignoran archivos ocultos y la carpeta `.tinta/` (salida de compilación,
//!   temporales de guardado).
//! - Nuestras propias escrituras se reconocen por hash dentro de
//!   [`Room::apply_external`](super::Room::apply_external) y no se reaplican.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::json;
use tokio::sync::mpsc;

use super::Collab;
use crate::paths;

const QUIET: Duration = Duration::from_millis(150);

/// Arranca el vigilante sobre la raíz de proyectos. Hay que mantener vivo el
/// valor devuelto mientras se quiera vigilar.
pub fn spawn(root: PathBuf, collab: Arc<Collab>) -> notify::Result<RecommendedWatcher> {
    let (tx, mut rx) = mpsc::unbounded_channel::<PathBuf>();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            if matches!(ev.kind, notify::EventKind::Access(_)) {
                return;
            }
            for p in ev.paths {
                let _ = tx.send(p);
            }
        }
    })?;
    watcher.watch(&root, RecursiveMode::Recursive)?;

    tokio::spawn(async move {
        while let Some(first) = rx.recv().await {
            let mut batch = HashSet::from([first]);
            while let Ok(Some(p)) = tokio::time::timeout(QUIET, rx.recv()).await {
                batch.insert(p);
            }
            let (root, collab) = (root.clone(), collab.clone());
            let _ = tokio::task::spawn_blocking(move || process(&root, &collab, batch)).await;
        }
    });
    Ok(watcher)
}

/// Divide una ruta absoluta en (nombre de proyecto, ruta relativa con `/`).
/// Devuelve `None` para rutas ocultas, internas o fuera de la raíz.
pub fn classify(root: &Path, path: &Path) -> Option<(String, String)> {
    let rel = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    if parts.len() < 2 || parts.iter().any(|p| p.starts_with('.')) {
        return None;
    }
    Some((parts[0].clone(), parts[1..].join("/")))
}

fn process(root: &Path, collab: &Arc<Collab>, batch: HashSet<PathBuf>) {
    // proyecto → ¿hay que recompilar?
    let mut touched: HashMap<PathBuf, bool> = HashMap::new();
    for path in batch {
        let Some((name, rel)) = classify(root, &path) else { continue };
        let Ok(dir) = paths::project_dir(root, &name) else { continue };
        let mut external = true;
        if let Some(room) = collab.room_if_open(&dir, &rel) {
            external = false;
            if let Ok(bytes) = std::fs::read(&room.path) {
                if let Ok(text) = String::from_utf8(bytes) {
                    if room.apply_external(&text) {
                        tracing::info!("cambio externo fusionado: {name}/{rel}");
                        if let Some(hub) = collab.hub_if_exists(&dir) {
                            hub.send(json!({ "type": "external_change", "path": rel }));
                        }
                        external = true;
                    }
                }
            }
        }
        let e = touched.entry(dir).or_insert(false);
        *e |= external;
    }
    for (dir, external) in touched {
        if !external {
            continue; // solo eran nuestras propias escrituras
        }
        if let Some(f) = collab.on_saved.get() {
            f(&dir);
        }
        if let Some(hub) = collab.hub_if_exists(&dir) {
            hub.send(json!({ "type": "files_changed" }));
            hub.compile_requested.notify_one();
        }
    }
}
