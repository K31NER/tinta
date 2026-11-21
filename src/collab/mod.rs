//! Colaboración en tiempo real: salas `yrs` por archivo y eventos por proyecto
//! (estado de compilación), ambos sobre WebSocket.

pub mod room;
pub mod watch;
pub mod ws;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use serde_json::json;
use tokio::sync::{Notify, broadcast};

use crate::compile::{CompileResult, Compiler};
pub use room::Room;

/// Extensiones que se pueden editar colaborativamente.
pub const TEXT_EXT: &[&str] = &["tex", "bib", "sty", "cls", "txt", "md", "bbx", "cbx", "def", "cfg"];

pub fn is_text_file(rel: &str) -> bool {
    rel.rsplit_once('.')
        .is_some_and(|(_, e)| TEXT_EXT.contains(&e.to_ascii_lowercase().as_str()))
}

const COMPILE_DEBOUNCE: Duration = Duration::from_millis(600);

/// Estado compartido de un proyecto: canal de eventos y compilación automática.
pub struct ProjectHub {
    pub dir: PathBuf,
    pub events: broadcast::Sender<String>,
    pub compile_requested: Notify,
    pub last_result: Mutex<Option<CompileResult>>,
}

impl ProjectHub {
    pub fn send(&self, value: serde_json::Value) {
        let _ = self.events.send(value.to_string());
    }

    pub fn publish_result(&self, r: &CompileResult) {
        *self.last_result.lock().unwrap() = Some(r.clone());
        self.send(json!({ "type": "compiled", "result": r }));
    }
}

pub struct Collab {
    rooms: Mutex<HashMap<(PathBuf, String), Arc<Room>>>,
    hubs: Mutex<HashMap<PathBuf, Arc<ProjectHub>>>,
    compiler: Arc<Compiler>,
    /// Aviso de «proyecto guardado o cambiado en disco» (respaldo en la nube). Lo rellena
    /// `AppState` al arrancar; debe ser barato y no bloquear.
    pub on_saved: OnceLock<OnSaved>,
    /// Aviso de «proyecto abierto» (se crea su hub): con sincronizar activo, se sincroniza.
    pub on_opened: OnceLock<OnSaved>,
}

/// Aviso de proyecto guardado: recibe la carpeta del proyecto.
pub type OnSaved = Arc<dyn Fn(&Path) + Send + Sync>;

impl Collab {
    pub fn new(compiler: Arc<Compiler>) -> Arc<Self> {
        Arc::new(Self { rooms: Mutex::default(), hubs: Mutex::default(), compiler, on_saved: OnceLock::new(), on_opened: OnceLock::new() })
    }

    pub fn compiler(&self) -> &Arc<Compiler> {
        &self.compiler
    }

    /// Devuelve (o crea) el hub del proyecto. Al crearlo arranca su bucle de
    /// compilación automática, que termina cuando el hub deja de usarse.
    pub fn hub(self: &Arc<Self>, dir: &Path) -> Arc<ProjectHub> {
        let mut hubs = self.hubs.lock().unwrap();
        if let Some(h) = hubs.get(dir) {
            return h.clone();
        }
        let (events, _) = broadcast::channel(64);
        let hub = Arc::new(ProjectHub {
            dir: dir.to_path_buf(),
            events,
            compile_requested: Notify::new(),
            last_result: Mutex::new(None),
        });
        hubs.insert(dir.to_path_buf(), hub.clone());
        drop(hubs);
        tokio::spawn(compile_loop(Arc::downgrade(&hub), self.compiler.clone()));
        if let Some(f) = self.on_opened.get() {
            f(dir);
        }
        hub
    }

    pub fn hub_if_exists(&self, dir: &Path) -> Option<Arc<ProjectHub>> {
        self.hubs.lock().unwrap().get(dir).cloned()
    }


    /// Suelta un proyecto antes de renombrarlo o borrarlo. Devuelve `false` si
    /// alguien lo tiene abierto (un archivo en edición o la página del proyecto).
    pub fn release_project(&self, dir: &Path) -> bool {
        let rooms = self.rooms.lock().unwrap();
        if rooms.keys().any(|(d, _)| d == dir) {
            return false;
        }
        let mut hubs = self.hubs.lock().unwrap();
        if hubs.get(dir).is_some_and(|h| Arc::strong_count(h) > 1) {
            return false;
        }
        hubs.remove(dir);
        true
    }
    /// ¿Hay alguien editando ese archivo (o algo dentro de esa carpeta)?
    pub fn in_use(&self, dir: &Path, rel: &str) -> bool {
        let prefix = format!("{rel}/");
        self.rooms.lock().unwrap().keys().any(|(d, r)| d == dir && (r == rel || r.starts_with(&prefix)))
    }

    /// Guarda ya en disco lo que los editores abiertos de un proyecto aún no han guardado
    /// (sin esperar al debounce). Lo usa la nube antes de mirar o resolver conflictos, para
    /// que lo escrito en el editor cuente y no se resuelva sobre una versión vieja.
    pub fn save_project(&self, dir: &Path) -> std::io::Result<()> {
        let abiertas: Vec<Arc<Room>> = self.rooms.lock().unwrap().iter().filter(|((d, _), _)| d == dir).map(|(_, r)| r.clone()).collect();
        for r in abiertas {
            r.save()?;
        }
        Ok(())
    }

    /// Para la nube, antes de sincronizar: guarda lo que el editor aún no ha guardado y dice
    /// si el proyecto tiene archivos abiertos (entonces no se tira aunque lo borren en otro
    /// equipo). Si no se puede guardar, lo registra y lo da igualmente por abierto.
    pub fn flush_for_cloud(&self, dir: &Path) -> bool {
        let abierto = self.rooms.lock().unwrap().keys().any(|(d, _)| d == dir);
        if abierto && let Err(e) = self.save_project(dir) {
            tracing::error!("no se pudo guardar {} antes de respaldar: {e}", dir.display());
        }
        abierto
    }

    /// Salas abiertas (para el vigilante de disco).
    pub fn rooms(&self) -> Vec<Arc<Room>> {
        self.rooms.lock().unwrap().values().cloned().collect()
    }

    pub fn room_if_open(&self, dir: &Path, rel: &str) -> Option<Arc<Room>> {
        self.rooms.lock().unwrap().get(&(dir.to_path_buf(), rel.to_string())).cloned()
    }

    /// Abre (o reutiliza) la sala de un archivo y registra una conexión.
    pub fn join(self: &Arc<Self>, dir: &Path, rel: &str, path: &Path) -> std::io::Result<Arc<Room>> {
        let key = (dir.to_path_buf(), rel.to_string());
        let mut rooms = self.rooms.lock().unwrap();
        if let Some(r) = rooms.get(&key) {
            r.add_conn();
            return Ok(r.clone());
        }
        let room = Room::open(dir, rel, path)?;
        room.add_conn();
        rooms.insert(key, room.clone());
        drop(rooms);
        tokio::spawn(save_loop(Arc::downgrade(&room), self.hub(dir), self.on_saved.get().cloned()));
        Ok(room)
    }

    /// Una conexión se va. Si era la última, guarda y cierra la sala.
    pub fn leave(&self, room: &Arc<Room>) {
        if room.remove_conn() == 0 {
            let key = (room.project.clone(), room.rel.clone());
            let mut rooms = self.rooms.lock().unwrap();
            if room.conns.load(std::sync::atomic::Ordering::SeqCst) == 0 {
                rooms.remove(&key);
                drop(rooms);
                if let Err(e) = room.save() {
                    tracing::error!("no se pudo guardar {}: {e}", room.path.display());
                }
                room.changed.notify_one(); // despierta el bucle de guardado para que termine
            }
        }
    }
}

/// Guarda la sala en disco con debounce y pide compilar el proyecto.
async fn save_loop(room: Weak<Room>, hub: Arc<ProjectHub>, on_saved: Option<OnSaved>) {
    loop {
        let Some(changed) = room.upgrade().map(|r| r.changed.clone()) else { return };
        changed.notified().await;
        // Debounce: esperar a que dejen de llegar cambios.
        loop {
            match tokio::time::timeout(room::SAVE_DEBOUNCE, changed.notified()).await {
                Ok(()) => continue,
                Err(_) => break,
            }
        }
        let Some(r) = room.upgrade() else { return };
        let closed = r.conns.load(std::sync::atomic::Ordering::SeqCst) == 0;
        let r2 = r.clone();
        match tokio::task::spawn_blocking(move || r2.save()).await {
            Ok(Ok(true)) => {
                hub.send(json!({ "type": "saved", "path": r.rel }));
                hub.compile_requested.notify_one();
                if let Some(f) = &on_saved {
                    f(&hub.dir);
                }
            }
            Ok(Ok(false)) => {}
            Ok(Err(e)) => {
                tracing::error!("no se pudo guardar {}: {e}", r.path.display());
                hub.send(json!({ "type": "error", "message": format!("No se pudo guardar {}: {e}", r.rel) }));
            }
            Err(e) => tracing::error!("{e}"),
        }
        if closed {
            return;
        }
    }
}

/// Compila cuando se pide, agrupando peticiones seguidas.
async fn compile_loop(hub: Weak<ProjectHub>, compiler: Arc<Compiler>) {
    loop {
        let Some(h) = hub.upgrade() else { return };
        // Esperar una petición sin mantener el hub vivo para siempre.
        let notified = tokio::time::timeout(Duration::from_secs(30), h.compile_requested.notified());
        // En el teléfono no se compila: el PDF lo trae la nube.
        if notified.await.is_err() || compiler.is_disabled() {
            continue;
        }
        tokio::time::sleep(COMPILE_DEBOUNCE).await;
        h.send(json!({ "type": "compiling" }));
        let r = compiler.compile(&h.dir).await;
        h.publish_result(&r);
    }
}
