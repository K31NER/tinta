//! Una sala colaborativa = un archivo de texto de un proyecto.
//!
//! El documento `yrs` contiene un único `Y.Text` llamado `content`. El disco es la
//! fuente de verdad persistente: al abrir la sala se carga el archivo, y cada
//! cambio se guarda con debounce.
//!
//! ## Cambios externos en disco (fusión a tres bandas)
//!
//! Guardamos la **base**: el estado CRDT del documento en el último momento en que
//! coincidía con el disco. Cuando otra herramienta modifica el archivo:
//!
//! 1. Se crea una copia de la base y se le aplica el diff `base → disco nuevo`.
//! 2. La actualización resultante se fusiona en el documento vivo.
//!
//! Como el diff se calcula contra la base (y no contra el texto actual), lo que los
//! usuarios hayan escrito y aún no esté guardado **no se pierde**: el CRDT combina
//! ambas ramas. El guardado y la fusión se serializan con un cerrojo, y la base se
//! actualiza antes de escribir, de modo que nuestras propias escrituras se
//! reconocen (mismo hash) y nunca se aplican dos veces.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use similar::{Algorithm, DiffTag, TextDiff};
use tokio::sync::{Notify, broadcast};
use yrs::sync::{Awareness, Message, SyncMessage};
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Doc, GetString, ReadTxn, StateVector, Text, TextRef, Transact, TransactionMut, Update};

pub const TEXT_NAME: &str = "content";
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(400);

/// Hash rápido de contenido (para reconocer nuestras propias escrituras).
pub fn content_hash(s: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Último estado conocido en común con el disco.
struct DiskBase {
    hash: u64,
    /// Estado CRDT completo (update v1) cuando el documento coincidía con el disco.
    state: Vec<u8>,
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
    disk: Mutex<DiskBase>,
    /// Serializa guardados y fusiones de cambios externos.
    io: Mutex<()>,
    pub conns: AtomicUsize,
}

/// Aplica a `text` las operaciones que convierten `old` en `new` (diff por caracteres).
/// Los desplazamientos son en bytes UTF-8 (`OffsetKind::Bytes`, el valor por defecto).
pub fn apply_diff(text: &TextRef, txn: &mut TransactionMut, old: &str, new: &str) {
    let diff = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .deadline(Instant::now() + Duration::from_millis(300))
        .diff_chars(old, new);
    let off = |s: &str| -> Vec<usize> { s.char_indices().map(|(i, _)| i).chain(std::iter::once(s.len())).collect() };
    let (oo, no) = (off(old), off(new));
    // En orden inverso, para que las posiciones anteriores no se desplacen.
    for op in diff.ops().iter().rev() {
        let (tag, o, n) = op.as_tag_tuple();
        let at = oo[o.start] as u32;
        match tag {
            DiffTag::Equal => {}
            DiffTag::Delete => text.remove_range(txn, at, (oo[o.end] - oo[o.start]) as u32),
            DiffTag::Insert => text.insert(txn, at, &new[no[n.start]..no[n.end]]),
            DiffTag::Replace => {
                text.remove_range(txn, at, (oo[o.end] - oo[o.start]) as u32);
                text.insert(txn, at, &new[no[n.start]..no[n.end]]);
            }
        }
    }
}

impl Room {
    pub fn open(project: &Path, rel: &str, path: &Path) -> std::io::Result<Arc<Self>> {
        let bytes = std::fs::read(path)?;
        let initial = String::from_utf8(bytes.clone())
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "el archivo no es UTF-8"))?;
        // Historial: el estado con el que se empieza a editar.
        crate::history::snapshot(project, rel, &initial, false);
        let doc = Doc::new();
        let text = doc.get_or_insert_text(TEXT_NAME);
        {
            let mut txn = doc.transact_mut();
            text.insert(&mut txn, 0, &initial);
        }
        let state = doc.transact().encode_state_as_update_v1(&StateVector::default());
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
            .expect("no se pudo observar el documento");
        }
        Ok(Arc::new(Self {
            project: project.to_path_buf(),
            rel: rel.to_string(),
            path: path.to_path_buf(),
            awareness: Mutex::new(Awareness::new(doc)),
            text,
            tx,
            changed,
            disk: Mutex::new(DiskBase { hash: content_hash(&bytes), state }),
            io: Mutex::new(()),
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

    /// Fusiona un contenido de disco nuevo (escrito por otra herramienta).
    /// Devuelve `true` si había cambios que aplicar.
    pub fn apply_external(&self, new: &str) -> bool {
        let _io = self.io.lock().unwrap();
        self.apply_external_locked(new)
    }

    fn apply_external_locked(&self, new: &str) -> bool {
        let mut base = self.disk.lock().unwrap();
        let h = content_hash(new.as_bytes());
        if h == base.hash {
            return false; // nuestra propia escritura, o sin cambios
        }
        // 1. Copia de la base + diff base → disco.
        let fork = Doc::new();
        let ftext = fork.get_or_insert_text(TEXT_NAME);
        let Ok(base_update) = Update::decode_v1(&base.state) else { return false };
        if fork.transact_mut().apply_update(base_update).is_err() {
            return false;
        }
        let old = ftext.get_string(&fork.transact());
        let update = {
            let mut txn = fork.transact_mut();
            apply_diff(&ftext, &mut txn, &old, new);
            txn.encode_update_v1()
        };
        // 2. Fusión en el documento vivo (el observador lo difunde a los navegadores).
        let Ok(u) = Update::decode_v1(&update) else { return false };
        let doc = self.doc();
        if doc.transact_mut().apply_update(u).is_err() {
            return false;
        }
        base.hash = h;
        base.state = fork.transact().encode_state_as_update_v1(&StateVector::default());
        true
    }

    /// Escribe el contenido actual en disco si difiere de lo último conocido.
    /// Si el disco cambió por fuera desde la última sincronización, primero se
    /// fusiona ese cambio (nunca se pisa). Devuelve `true` si escribió.
    pub fn save(&self) -> std::io::Result<bool> {
        let _io = self.io.lock().unwrap();
        if let Ok(bytes) = std::fs::read(&self.path) {
            if let Ok(disk) = String::from_utf8(bytes) {
                self.apply_external_locked(&disk);
            }
        }
        let (content, state) = {
            let doc = self.doc();
            let txn = doc.transact();
            (self.text.get_string(&txn), txn.encode_state_as_update_v1(&StateVector::default()))
        };
        let h = content_hash(content.as_bytes());
        let previous = {
            let mut base = self.disk.lock().unwrap();
            if base.hash == h {
                base.state = state; // base más reciente con el mismo texto
                return Ok(false);
            }
            // Actualizar la base ANTES de escribir: el vigilante reconocerá la escritura.
            std::mem::replace(&mut *base, DiskBase { hash: h, state })
        };
        // Escritura atómica: archivo temporal oculto en la misma carpeta + rename.
        let tmp = self.path.with_file_name(format!(
            ".{}.tinta-tmp",
            self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        ));
        let mut result = std::fs::write(&tmp, content.as_bytes()).and_then(|_| std::fs::rename(&tmp, &self.path));
        if result.is_err() {
            // En Windows el rename falla si otro programa tiene el archivo abierto.
            let _ = std::fs::remove_file(&tmp);
            result = std::fs::write(&self.path, content.as_bytes());
        }
        if let Err(e) = result {
            *self.disk.lock().unwrap() = previous;
            return Err(e);
        }
        crate::history::snapshot(&self.project, &self.rel, &content, false);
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
