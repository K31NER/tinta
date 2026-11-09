//! Una sala colaborativa = un archivo de texto de un proyecto.
//!
//! El documento `yrs` contiene un único `Y.Text` llamado `content`. El disco es la
//! fuente de verdad persistente: al abrir la sala se carga el archivo, y cada
//! cambio se guarda con debounce.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{Notify, broadcast};
use yrs::sync::{Awareness, Message, SyncMessage};
use yrs::updates::encoder::Encode;
use yrs::{Doc, GetString, Text, TextRef, Transact};

pub const TEXT_NAME: &str = "content";
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

/// Hash rápido de contenido (para reconocer nuestras propias escrituras).
pub fn content_hash(s: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

pub struct Room {
    pub project: PathBuf,
    pub rel: String,
    pub path: PathBuf,
    pub awareness: Mutex<Awareness>,
    pub text: TextRef,
    /// Mensajes ya codificados para todos los clientes conectados.
    pub tx: broadcast::Sender<Arc<Vec<u8>>>,
    /// Se notifica en cada cambio del documento (para guardar).
    pub changed: Arc<Notify>,
    /// Hash del último contenido que coincide con el disco (leído o escrito por nosotros).
    pub disk_hash: Mutex<u64>,
    pub conns: AtomicUsize,
}

impl Room {
    pub fn open(project: &Path, rel: &str, path: &Path) -> std::io::Result<Arc<Self>> {
        let bytes = std::fs::read(path)?;
        let initial = String::from_utf8(bytes.clone())
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "el archivo no es UTF-8"))?;
        let doc = Doc::new();
        let text = doc.get_or_insert_text(TEXT_NAME);
        {
            let mut txn = doc.transact_mut();
            text.insert(&mut txn, 0, &initial);
        }
        let (tx, _) = broadcast::channel(1024);
        let changed = Arc::new(Notify::new());
        {
            let tx = tx.clone();
            let changed = changed.clone();
            doc.observe_update_v1("tinta", move |_, e| {
                let msg = Message::Sync(SyncMessage::Update(e.update.clone())).encode_v1();
                let _ = tx.send(Arc::new(msg));
                changed.notify_one();
            })
            .expect("no se pudo observar el documento")
        };
        Ok(Arc::new(Self {
            project: project.to_path_buf(),
            rel: rel.to_string(),
            path: path.to_path_buf(),
            awareness: Mutex::new(Awareness::new(doc)),
            text,
            tx,
            changed,
            disk_hash: Mutex::new(content_hash(&bytes)),
            conns: AtomicUsize::new(0),
        }))
    }

    pub fn doc(&self) -> Doc {
        self.awareness.lock().unwrap().doc().clone()
    }

    pub fn content(&self) -> String {
        let doc = self.doc();
        let txn = doc.transact();
        self.text.get_string(&txn)
    }

    /// Escribe el contenido actual en disco si difiere de lo último conocido.
    /// Devuelve `true` si escribió.
    pub fn save(&self) -> std::io::Result<bool> {
        let content = self.content();
        let h = content_hash(content.as_bytes());
        {
            let mut last = self.disk_hash.lock().unwrap();
            if *last == h {
                return Ok(false);
            }
            *last = h;
        }
        // Escritura atómica: archivo temporal en la misma carpeta + rename.
        let tmp = self.path.with_file_name(format!(
            ".{}.tinta-tmp",
            self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        ));
        std::fs::write(&tmp, content.as_bytes())?;
        if std::fs::rename(&tmp, &self.path).is_err() {
            // En Windows el rename falla si otro programa tiene el archivo abierto:
            // se escribe directamente.
            let _ = std::fs::remove_file(&tmp);
            if let Err(e) = std::fs::write(&self.path, content.as_bytes()) {
                *self.disk_hash.lock().unwrap() = 0;
                return Err(e);
            }
        }
        Ok(true)
    }

    pub fn add_conn(&self) {
        self.conns.fetch_add(1, Ordering::SeqCst);
    }

    /// Devuelve el número de conexiones restantes.
    pub fn remove_conn(&self) -> usize {
        self.conns.fetch_sub(1, Ordering::SeqCst) - 1
    }
}
