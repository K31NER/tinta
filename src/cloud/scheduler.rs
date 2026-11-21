//! Planificador de la nube: decide cuándo se respalda cada proyecto (spec, «Ciclo de respaldo»)
//! y guarda el estado que muestra la sección «Nube».
//!
//! - **Un trabajo por proyecto**: cada proyecto tiene un único conductor en marcha. Una petición
//!   que llega mientras corre deja pendiente **una** vuelta más (no se pierde ni se duplica).
//!   La limpieza (`gc`) corre dentro de ese mismo trabajo, nunca a la vez que su sincronización.
//! - Disparadores: «al guardar» (60 s de calma por proyecto), «cada N minutos» (todos), el botón
//!   «Respaldar ahora» (`sync_now`) y, con sincronizar activo, el arranque (todos + descarga de
//!   los proyectos que solo están en la nube).
//! - Los fallos de un destino se reintentan con espera creciente: 1, 2, 5, 10 y 30 min.
//! - El `Mutex` de std nunca se mantiene a través de un `await`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};
use serde_json::{json, Value};
use tokio::sync::{watch, Notify, OwnedMutexGuard};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::backend::Backend;
use super::config::{CloudSettings, CloudStore, Mode};
use super::engine::{self, Ctx, Outcome, SyncReport, Target};
use super::format;
use crate::{paths, projects};

/// Calma tras el último guardado antes de subir (modo «al guardar»).
const QUIET: Duration = Duration::from_secs(60);
/// Esperas entre reintentos tras un fallo, en minutos.
const BACKOFF_MIN: [u64; 5] = [1, 2, 5, 10, 30];
/// La limpieza de un proyecto en un destino corre como mucho una vez cada tanto.
const GC_EVERY: Duration = Duration::from_secs(24 * 3600);
/// El bucle nunca duerme más que esto: así nota los cambios de horario sin que nadie avise.
const MAX_SLEEP: Duration = Duration::from_secs(30);
/// Clave del trabajo «todos los proyectos» (ningún proyecto se llama así).
const ALL: &str = "";
/// Modo visor (teléfono): una vuelta de todos cada tanto, sea cual sea el horario guardado.
const VIEWER_EVERY_MIN: u32 = 15;

/// Un trabajo (un proyecto o «todos»): si corre, si hay otra vuelta pendiente y cuántas
/// vueltas lleva terminadas (los que esperan miran este contador).
struct Job {
    running: bool,
    pending: bool,
    done: watch::Sender<u64>,
}

#[derive(Default)]
struct DestState {
    last_ok: Option<u64>,
    error: Option<String>,
    /// Fallos seguidos (para la espera del siguiente reintento). Cuenta intentos del destino,
    /// no proyectos: los proyectos que fallan mientras ya hay un reintento pendiente se suman a él.
    failures: u32,
    /// Próximo reintento de este destino.
    retry_at: Option<Instant>,
    /// Proyectos que esperan ese reintento.
    waiting: HashSet<String>,
}

#[derive(Default)]
struct Inner {
    /// Proyecto -> último guardado (modo «al guardar»).
    dirty: HashMap<String, Instant>,
    jobs: HashMap<String, Job>,
    /// Cerrojo por proyecto para cualquier operación del motor (sincronizar, resolver…).
    locks: HashMap<String, Arc<tokio::sync::Mutex<()>>>,
    /// Estado por proyecto para la interfaz.
    projects: BTreeMap<String, Value>,
    dests: HashMap<String, DestState>,
    /// Proyectos abiertos (se sincronizan si sincronizar está activo).
    opened: HashSet<String>,
    /// Proyecto -> cuándo reintentar (fallos que no se deben a un destino concreto).
    retries: HashMap<String, Instant>,
    /// Fallos seguidos de un proyecto que no se deben a un destino concreto.
    proj_failures: HashMap<String, u32>,
    /// (id del proyecto, destino) -> última limpieza.
    last_gc: HashMap<(String, String), Instant>,
    /// (intervalo en minutos, próxima vuelta) del modo «cada N minutos».
    next_interval: Option<(u32, Instant)>,
}

pub struct Cloud {
    pub store: CloudStore,
    root: PathBuf,
    /// Backends que sustituyen a los reales por id de destino (pruebas).
    overrides: HashMap<String, Arc<dyn Backend>>,
    quiet: Mutex<Duration>,
    backoff: Mutex<Vec<Duration>>,
    inner: Mutex<Inner>,
    wake: Notify,
    /// Se cancela al cerrar: no empieza ningún trabajo nuevo.
    stopped: CancellationToken,
    /// Guarda lo pendiente del editor de un proyecto y dice si tiene archivos abiertos (ver
    /// `set_editor`). Sin él, ningún proyecto cuenta como abierto.
    editor: OnceLock<EditorHook>,
    /// Modo visor (la app del teléfono): solo baja; nunca sube, marca ni limpia nada.
    viewer: AtomicBool,
}

/// Ver `Cloud::set_editor`.
pub type EditorHook = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Destinos con el principal primero.
type Targets = (Vec<Target>, Vec<(String, String)>);

impl Cloud {
    pub fn new(store: CloudStore, root: PathBuf) -> Arc<Self> {
        Self::with_backends(store, root, HashMap::new())
    }

    /// Como `new`, pero con backends que sustituyen a los reales por id de destino.
    #[doc(hidden)]
    pub fn with_backends(store: CloudStore, root: PathBuf, overrides: HashMap<String, Arc<dyn Backend>>) -> Arc<Self> {
        Arc::new(Self {
            store,
            root,
            overrides,
            quiet: Mutex::new(QUIET),
            backoff: Mutex::new(BACKOFF_MIN.iter().map(|m| Duration::from_secs(m * 60)).collect()),
            inner: Mutex::default(),
            wake: Notify::new(),
            stopped: CancellationToken::new(),
            editor: OnceLock::new(),
            viewer: AtomicBool::new(false),
        })
    }

    /// Lo pone `AppState` al arrancar: antes de sincronizar un proyecto, `f(carpeta)` guarda lo
    /// que el editor aún no ha guardado y devuelve si tiene archivos abiertos. Bloquea (E/S).
    pub fn set_editor(&self, f: EditorHook) {
        let _ = self.editor.set(f);
    }

    /// Modo visor (teléfono): cada vuelta deja cada proyecto igual a la cabeza más reciente
    /// del destino principal (`engine::view_sync`) y baja los que solo están en la nube. Al
    /// arrancar, cada 15 min (sea cual sea el horario guardado) y con `sync_now`; guardar no
    /// programa nada y nunca se sube, se marca ni se limpia nada en la nube.
    pub fn set_viewer(&self, on: bool) {
        self.viewer.store(on, Ordering::SeqCst);
        self.wake.notify_one();
    }

    pub fn viewer(&self) -> bool {
        self.viewer.load(Ordering::SeqCst)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Pruebas: sustituye los 60 s de calma del modo «al guardar».
    pub fn set_quiet(&self, d: Duration) {
        *self.quiet.lock().unwrap_or_else(|e| e.into_inner()) = d;
        self.wake.notify_one();
    }

    /// Pruebas: sustituye las esperas entre reintentos (la última se repite).
    #[doc(hidden)]
    pub fn set_backoff(&self, steps: Vec<Duration>) {
        if !steps.is_empty() {
            *self.backoff.lock().unwrap_or_else(|e| e.into_inner()) = steps;
        }
    }

    fn backoff_for(&self, failures: u32) -> Duration {
        let b = self.backoff.lock().unwrap_or_else(|e| e.into_inner());
        b[(failures.max(1) as usize - 1).min(b.len() - 1)]
    }

    /// Despierta el bucle (p. ej. tras cambiar el horario).
    pub fn kick(&self) {
        self.wake.notify_one();
    }

    /// Un proyecto se guardó o cambió en disco. Barato y no bloquea: solo apunta la hora.
    pub fn saved(&self, project_dir: &Path) {
        if self.viewer() {
            return;
        }
        let Some(name) = self.name_of(project_dir) else { return };
        self.lock().dirty.insert(name, Instant::now());
        self.wake.notify_one();
    }

    /// Se abrió un proyecto: con sincronizar activo, se sincroniza. Barato y no bloquea.
    pub fn opened(&self, project_dir: &Path) {
        if let Some(name) = self.name_of(project_dir) {
            self.lock().opened.insert(name);
            self.wake.notify_one();
        }
    }

    fn name_of(&self, project_dir: &Path) -> Option<String> {
        if project_dir.parent() != Some(self.root.as_path()) {
            return None;
        }
        project_dir.file_name().and_then(|n| n.to_str()).map(str::to_string)
    }

    /// Olvida el estado de un proyecto que ya no existe aquí (se borró).
    pub fn forget(&self, name: &str) {
        self.lock().projects.remove(name);
    }

    /// Cerrojo de un proyecto: quien use el motor sobre él (resolver, borrar…) lo toma antes,
    /// igual que los trabajos del planificador.
    pub async fn lock_project(&self, name: &str) -> OwnedMutexGuard<()> {
        let m = self.lock().locks.entry(name.to_string()).or_default().clone();
        m.lock_owned().await
    }

    /// Un proyecto se renombró (quien llama tiene el cerrojo del nombre viejo): sus ajustes y
    /// su estado pasan al nombre nuevo.
    pub fn renamed(&self, old: &str, new: &str) {
        if old == new {
            return;
        }
        if self.store.load().excluded.iter().any(|p| p == old)
            && let Err(e) = self.store.rename_excluded(old, new)
        {
            tracing::warn!("Respaldo en la nube: no se pudo actualizar «No respaldar» de «{old}»: {e:#}");
        }
        let mut g = self.lock();
        if let Some(v) = g.projects.remove(old) {
            g.projects.insert(new.to_string(), v);
        }
        if let Some(t) = g.dirty.remove(old) {
            g.dirty.insert(new.to_string(), t);
        }
        if g.opened.remove(old) {
            g.opened.insert(new.to_string());
        }
        if let Some(t) = g.retries.remove(old) {
            g.retries.insert(new.to_string(), t);
        }
        if let Some(n) = g.proj_failures.remove(old) {
            g.proj_failures.insert(new.to_string(), n);
        }
        for d in g.dests.values_mut() {
            if d.waiting.remove(old) {
                d.waiting.insert(new.to_string());
            }
        }
    }

    /// Respalda ahora un proyecto (o todos con `None`, más la descarga de los nuevos si
    /// sincronizar está activo) y espera a que termine. Si ya había un trabajo en marcha, espera
    /// a la vuelta siguiente, que verá los cambios hechos mientras tanto. Los fallos de la
    /// sincronización quedan en `status()`.
    pub async fn sync_now(self: &Arc<Self>, project: Option<String>) -> Result<()> {
        let key = match project {
            Some(name) => {
                if let Err(e) = paths::project_dir(&self.root, &name) {
                    bail!("Proyecto «{name}»: {e}");
                }
                if self.store.load().excluded.contains(&name) {
                    bail!("Este proyecto está marcado «No respaldar» en este equipo");
                }
                name
            }
            None => ALL.to_string(),
        };
        let (mut rx, target) = self.request(&key);
        let _ = rx.wait_for(|c| *c >= target).await;
        if self.stopped.is_cancelled() {
            bail!("Tinta se está cerrando");
        }
        Ok(())
    }

    /// Pide una vuelta del trabajo `key`. Devuelve el contador que hay que esperar.
    fn request(self: &Arc<Self>, key: &str) -> (watch::Receiver<u64>, u64) {
        let mut g = self.lock();
        let job = g
            .jobs
            .entry(key.to_string())
            .or_insert_with(|| Job { running: false, pending: false, done: watch::Sender::new(0) });
        let done = *job.done.borrow();
        let rx = job.done.subscribe();
        let start = !job.running;
        let target = if job.running {
            // La vuelta en curso termina (+1) y luego corre una más (+1).
            job.pending = true;
            done + 2
        } else {
            job.running = true;
            done + 1
        };
        drop(g);
        if start {
            tokio::spawn(self.clone().drive(key.to_string()));
        }
        (rx, target)
    }

    /// Conductor de un trabajo: corre vueltas mientras haya alguna pendiente.
    async fn drive(self: Arc<Self>, key: String) {
        loop {
            if !self.stopped.is_cancelled() {
                let me = self.clone();
                let k = key.clone();
                // En su propia tarea: si algo entrara en pánico, el trabajo no queda colgado.
                let r = tokio::spawn(async move {
                    if k == ALL {
                        me.run_all().await
                    } else {
                        me.run_project(&k).await
                    }
                })
                .await;
                if let Err(e) = r {
                    tracing::error!("Respaldo en la nube: el trabajo «{key}» falló: {e}");
                }
            }
            let mut g = self.lock();
            let Some(job) = g.jobs.get_mut(&key) else { return };
            job.done.send_modify(|c| *c += 1);
            if job.pending && !self.stopped.is_cancelled() {
                job.pending = false;
                continue;
            }
            job.pending = false;
            job.running = false;
            return;
        }
    }

    /// Construye los destinos (el principal primero). Si el principal no se puede construir,
    /// `Err((id, mensaje))`; los secundarios que fallan van en la segunda lista.
    fn targets(&self, s: &CloudSettings) -> Result<Targets, (String, String)> {
        let mut ds: Vec<_> = s.destinations.iter().collect();
        ds.sort_by_key(|d| !d.primary);
        let mut targets = Vec::new();
        let mut errs = Vec::new();
        for (i, d) in ds.into_iter().enumerate() {
            let b = match self.overrides.get(&d.id) {
                Some(b) => Ok(b.clone()),
                None => CloudSettings::backend(d),
            };
            match b {
                Ok(backend) => targets.push(Target { id: d.id.clone(), backend }),
                Err(e) if i == 0 => return Err((d.id.clone(), format!("{e:#}"))),
                Err(e) => errs.push((d.id.clone(), format!("{e:#}"))),
            }
        }
        Ok((targets, errs))
    }

    /// Destinos listos para el motor (el principal primero). Falla si el principal no se puede
    /// construir; sin destinos devuelve una lista vacía (el motor lo avisa).
    pub(crate) fn build_targets(&self, s: &CloudSettings) -> Result<Vec<Target>> {
        self.targets(s).map(|(t, _)| t).map_err(|(_, m)| anyhow::anyhow!(m))
    }

    /// Backend de un destino (el de pruebas si lo hay para su id).
    pub(crate) fn backend_of(&self, d: &super::config::Destination) -> Result<Arc<dyn Backend>> {
        match self.overrides.get(&d.id) {
            Some(b) => Ok(b.clone()),
            None => CloudSettings::backend(d),
        }
    }

    /// Baja un proyecto de la nube a una carpeta nueva, con el cerrojo del nombre final mientras
    /// se baja. Devuelve el nombre de la carpeta.
    pub async fn download(&self, project_id: &str) -> Result<String> {
        let s = self.store.load();
        let targets = self.build_targets(&s)?;
        let ctx = Ctx { targets: &targets, sync: true, device: &s.device_id, device_name: &s.device_name };
        let remotos = engine::list_remote(&ctx).await?;
        let Some(p) = remotos.iter().find(|p| p.id == project_id) else { bail!("Ese proyecto no está en la nube") };
        if p.deleted {
            bail!("Ese proyecto se borró de la nube");
        }
        for nombre in engine::download_names(&p.name) {
            let _cerrojo = self.lock_project(&nombre).await;
            if self.viewer() {
                if let Some(rep) = engine::view_download_as(&self.root, project_id, &nombre, &ctx).await? {
                    self.record(&nombre, &rep, &self.dest_ids(&s));
                    return Ok(nombre);
                }
            } else if engine::download_as(&self.root, project_id, &nombre, &ctx).await? {
                self.lock().projects.insert(nombre.clone(), json!({ "state": "pulled", "files": 0, "skipped": [] }));
                return Ok(nombre);
            }
        }
        bail!("No hay ningún nombre libre para el proyecto")
    }

    async fn run_project(&self, name: &str) {
        let s = self.store.load();
        if s.destinations.is_empty() || s.excluded.iter().any(|p| p == name) {
            return;
        }
        let _cerrojo = self.lock_project(name).await;
        let Ok(dir) = paths::project_dir(&self.root, name) else {
            // Ya no existe (borrado o renombrado).
            self.lock().projects.remove(name);
            return;
        };
        {
            let mut g = self.lock();
            let v = g.projects.entry(name.to_string()).or_insert_with(|| json!({ "skipped": [] }));
            v["state"] = json!("running");
        }
        let rep = match self.targets(&s) {
            Err((id, message)) => SyncReport {
                target_errors: vec![(id, message.clone())],
                ..SyncReport::new(Outcome::Error { message })
            },
            Ok((targets, mut errs)) => {
                let ctx = Ctx { targets: &targets, sync: s.sync, device: &s.device_id, device_name: &s.device_name };
                if self.viewer() {
                    // Solo baja: ni editor que guardar, ni subidas, ni limpieza.
                    let mut rep = engine::view_sync(&dir, name, &ctx).await;
                    rep.target_errors.append(&mut errs);
                    let ids = self.dest_ids(&s);
                    self.record(name, &rep, &ids);
                    return;
                }
                // Lo escrito en el editor cuenta, y un proyecto abierto no va a la papelera.
                let en_editor = match self.editor.get().cloned() {
                    Some(f) => {
                        let d = dir.clone();
                        tokio::task::spawn_blocking(move || f(&d)).await.unwrap_or(true)
                    }
                    None => false,
                };
                let mut rep = engine::sync_project_open(&dir, name, &ctx, en_editor).await;
                rep.target_errors.append(&mut errs);
                // Solo una subida deja commits viejos que limpiar.
                if matches!(rep.outcome, Outcome::Uploaded { .. }) {
                    self.gc(&dir, &targets, &rep).await;
                }
                rep
            }
        };
        let ids = self.dest_ids(&s);
        self.record(name, &rep, &ids);
    }

    /// Ids de los destinos, el principal primero.
    fn dest_ids(&self, s: &CloudSettings) -> Vec<String> {
        let mut ids: Vec<_> = s.destinations.iter().collect();
        ids.sort_by_key(|d| !d.primary);
        ids.into_iter().map(|d| d.id.clone()).collect()
    }

    /// Limpieza de cada destino que respondió, como mucho una vez al día por proyecto y destino.
    /// Corre dentro del trabajo del proyecto: nunca a la vez que su sincronización.
    async fn gc(&self, dir: &Path, targets: &[Target], rep: &SyncReport) {
        let Ok(st) = format::load_state(dir) else { return };
        let protected: Vec<String> = st.bases.values().cloned().collect();
        for t in targets {
            if rep.target_errors.iter().any(|(id, _)| *id == t.id) {
                continue;
            }
            let key = (st.project_id.clone(), t.id.clone());
            {
                let mut g = self.lock();
                if g.last_gc.get(&key).is_some_and(|w| w.elapsed() < GC_EVERY) {
                    continue;
                }
                g.last_gc.insert(key, Instant::now());
            }
            if let Err(e) = engine::gc(&st.project_id, t, &protected).await {
                tracing::warn!("Limpieza de la nube en el destino «{}»: {e:#}", t.id);
            }
        }
    }

    /// Tras resolver conflictos desde la interfaz: el estado del proyecto pasa a ser el
    /// resultado (si no, seguiría diciendo «conflicto» hasta la vuelta siguiente). Si la
    /// resolución falla (p. ej. no se pudo subir), el conflicto se sigue mostrando, con el error:
    /// la base no avanzó y la vuelta siguiente lo volverá a ver.
    pub fn resolved(&self, name: &str, outcome: &Outcome) {
        let mut g = self.lock();
        let previo = g.projects.get(name).cloned().unwrap_or_else(|| json!({}));
        let skipped = previo.get("skipped").cloned().unwrap_or_else(|| json!([]));
        let v = match outcome {
            Outcome::Error { message } => {
                let files = previo.get("files").filter(|f| f.is_array()).cloned().unwrap_or_else(|| json!([]));
                json!({ "state": "conflict", "files": files, "message": message, "skipped": skipped })
            }
            _ => {
                let mut v = serde_json::to_value(outcome).unwrap_or_else(|_| json!({ "state": "error" }));
                v["skipped"] = skipped;
                v
            }
        };
        g.projects.insert(name.to_string(), v);
    }

    /// Apunta el resultado de una vuelta: estado del proyecto, de los destinos y reintento.
    fn record(&self, name: &str, rep: &SyncReport, dest_ids: &[String]) {
        let now = unix_now();
        let ahora = Instant::now();
        let fallo = matches!(rep.outcome, Outcome::Error { .. });
        // Con el estado completo, todos los destinos sin error respondieron.
        let completo = matches!(rep.outcome, Outcome::UpToDate | Outcome::Uploaded { .. } | Outcome::Pulled { .. });
        let mut g = self.lock();
        for (i, id) in dest_ids.iter().enumerate() {
            let d = g.dests.entry(id.clone()).or_default();
            if let Some((_, m)) = rep.target_errors.iter().find(|(t, _)| t == id) {
                d.error = Some(m.clone());
                // Un intento nuevo del destino (no hay reintento pendiente, o este era el
                // reintento): la espera crece. Si ya hay uno pendiente, este proyecto se suma.
                if d.retry_at.is_none_or(|t| t <= ahora) {
                    d.failures += 1;
                    d.retry_at = Some(ahora + self.backoff_for(d.failures));
                }
                d.waiting.insert(name.to_string());
            } else if (i == 0 && !fallo) || completo {
                d.error = None;
                d.failures = 0;
                d.last_ok = Some(now);
                d.waiting.remove(name);
                // El destino volvió: los proyectos que esperaban se reintentan ya.
                d.retry_at = if d.waiting.is_empty() { None } else { Some(ahora) };
            }
        }
        let mut v = serde_json::to_value(&rep.outcome).unwrap_or_else(|_| json!({ "state": "error" }));
        v["skipped"] = json!(rep.skipped);
        if rep.several_heads {
            // Modo visor: la interfaz avisa de que se muestra la versión más reciente.
            v["several_heads"] = json!(true);
        }
        g.projects.insert(name.to_string(), v);

        if fallo && rep.target_errors.is_empty() {
            // Fallo del proyecto, no de un destino: espera propia.
            let c = g.proj_failures.entry(name.to_string()).or_insert(0);
            *c += 1;
            let espera = self.backoff_for(*c);
            g.retries.insert(name.to_string(), ahora + espera);
        } else {
            g.retries.remove(name);
            g.proj_failures.remove(name);
        }
        drop(g);
        // El bucle recalcula cuánto dormir.
        self.wake.notify_one();
    }

    /// Todos los proyectos (uno tras otro) y, con sincronizar activo, la descarga de los nuevos.
    async fn run_all(self: &Arc<Self>) {
        let s = self.store.load();
        if s.destinations.is_empty() {
            return;
        }
        let nombres: Vec<String> = projects::list(&self.root)
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.name)
            .filter(|n| !s.excluded.contains(n))
            .collect();
        for n in nombres {
            if self.stopped.is_cancelled() {
                return;
            }
            let (mut rx, target) = self.request(&n);
            let _ = rx.wait_for(|c| *c >= target).await;
        }
        if (s.sync || self.viewer()) && !self.stopped.is_cancelled() {
            self.download_new(&s).await;
        }
    }

    /// Baja los proyectos de la nube que no están aquí, ni ignorados, ni borrados.
    async fn download_new(&self, s: &CloudSettings) {
        let Ok((targets, _)) = self.targets(s) else { return };
        let ctx = Ctx { targets: &targets, sync: true, device: &s.device_id, device_name: &s.device_name };
        let remotos = match engine::list_remote(&ctx).await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("Respaldo en la nube: no se pudo listar los proyectos de la nube: {e:#}");
                return;
            }
        };
        let mut locales = HashSet::new();
        for p in projects::list(&self.root).unwrap_or_default() {
            let dir = self.root.join(&p.name);
            match format::load_state(&dir) {
                Ok(st) => {
                    locales.insert(st.project_id);
                }
                Err(e) => {
                    // Sin saber qué id tiene, bajar podría duplicar ese proyecto.
                    tracing::warn!("Respaldo en la nube: no se bajan proyectos nuevos: «{}»: {e:#}", p.name);
                    return;
                }
            }
        }
        for r in remotos {
            if r.deleted || s.ignored.contains(&r.id) || locales.contains(&r.id) || s.excluded.contains(&r.name) {
                continue;
            }
            for nombre in engine::download_names(&r.name) {
                if self.stopped.is_cancelled() {
                    return;
                }
                // Con el cerrojo de ese nombre: nadie sincroniza la carpeta mientras se baja
                // (ni mientras se borra si la descarga falla).
                let _cerrojo = self.lock_project(&nombre).await;
                // En modo visor, el informe (con el aviso de varias cabezas) queda en el estado.
                let bajado = if self.viewer() {
                    engine::view_download_as(&self.root, &r.id, &nombre, &ctx).await.map(|r| r.map(Some))
                } else {
                    engine::download_as(&self.root, &r.id, &nombre, &ctx).await.map(|b| b.then_some(None))
                };
                match bajado {
                    Ok(None) => continue,
                    Ok(Some(rep)) => {
                        tracing::info!("Respaldo en la nube: proyecto «{nombre}» bajado de la nube");
                        match rep {
                            Some(rep) => self.record(&nombre, &rep, &self.dest_ids(s)),
                            None => {
                                self.lock().projects.insert(nombre, json!({ "state": "pulled", "files": 0, "skipped": [] }));
                            }
                        }
                    }
                    Err(e) => tracing::warn!("Respaldo en la nube: no se pudo bajar «{}»: {e:#}", r.name),
                }
                break;
            }
        }
    }

    /// Bucle de fondo: «al guardar», «cada N minutos», reintentos y, al arrancar con
    /// sincronizar activo, todos los proyectos. Termina al cancelarse `shutdown`.
    pub async fn run(self: Arc<Self>, shutdown: CancellationToken) {
        let s = self.store.load();
        if (s.sync || self.viewer()) && !s.destinations.is_empty() {
            self.request(ALL);
        }
        loop {
            let espera = self.tick();
            tokio::select! {
                _ = shutdown.cancelled() => {
                    self.stopped.cancel();
                    return;
                }
                _ = self.wake.notified() => {}
                _ = tokio::time::sleep(espera) => {}
            }
        }
    }

    /// Lanza lo que toca ahora y devuelve cuánto dormir hasta lo siguiente.
    fn tick(self: &Arc<Self>) -> Duration {
        let s = self.store.load();
        let viewer = self.viewer();
        let now = Instant::now();
        let quiet = *self.quiet.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = now + MAX_SLEEP;
        let mut due: Vec<String> = Vec::new();
        let mut todos = false;
        {
            let mut g = self.lock();
            // El visor no mira el horario guardado: siempre cada `VIEWER_EVERY_MIN`.
            let activo = !s.destinations.is_empty() && (viewer || s.mode != Mode::Manual);
            if activo && !viewer && s.mode == Mode::Save {
                let listos: Vec<String> = g.dirty.iter().filter(|(_, t)| **t + quiet <= now).map(|(n, _)| n.clone()).collect();
                for n in listos {
                    g.dirty.remove(&n);
                    due.push(n);
                }
                if let Some(t) = g.dirty.values().min() {
                    next = next.min(*t + quiet);
                }
            } else {
                g.dirty.clear();
            }
            if activo && (viewer || s.mode == Mode::Interval) {
                let mins = if viewer { VIEWER_EVERY_MIN } else { s.interval_min };
                let every = Duration::from_secs(60 * u64::from(mins.max(1)));
                let at = match g.next_interval {
                    Some((m, at)) if m == mins => at,
                    _ => now + every,
                };
                let at = if at <= now {
                    todos = true;
                    now + every
                } else {
                    at
                };
                g.next_interval = Some((mins, at));
                next = next.min(at);
            } else {
                g.next_interval = None;
            }
            if activo {
                let listos: Vec<String> = g.retries.iter().filter(|(_, t)| **t <= now).map(|(n, _)| n.clone()).collect();
                for n in listos {
                    g.retries.remove(&n);
                    due.push(n);
                }
                if let Some(t) = g.retries.values().min() {
                    next = next.min(*t);
                }
                for d in g.dests.values_mut() {
                    match d.retry_at {
                        Some(t) if t <= now => {
                            d.retry_at = None;
                            due.extend(d.waiting.drain());
                        }
                        Some(t) => next = next.min(t),
                        None => {}
                    }
                }
            } else {
                g.retries.clear();
                for d in g.dests.values_mut() {
                    d.retry_at = None;
                    d.waiting.clear();
                }
            }
            if (s.sync || viewer) && !s.destinations.is_empty() {
                due.extend(g.opened.drain());
            } else {
                g.opened.clear();
            }
        }
        if todos {
            self.request(ALL);
        }
        due.sort();
        due.dedup();
        for n in due {
            if !s.excluded.contains(&n) {
                self.request(&n);
            }
        }
        next.saturating_duration_since(now)
    }

    /// Estado para la interfaz:
    /// `{ health, destinations: [{id, ok, last_ok, error}], projects: { nombre: {state, …} }, pending: [nombre], viewer }`.
    pub fn status(&self) -> Value {
        let health = self.store.health();
        let s = self.store.load();
        let g = self.lock();
        let destinations: Vec<Value> = s
            .destinations
            .iter()
            .map(|d| {
                let st = g.dests.get(&d.id);
                let error = st.and_then(|x| x.error.clone());
                json!({
                    "id": d.id,
                    "ok": error.is_none(),
                    "last_ok": st.and_then(|x| x.last_ok),
                    "error": error,
                })
            })
            .collect();
        let projects: serde_json::Map<String, Value> = g.projects.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        // Guardados que esperan la pausa del modo «al guardar» para subir.
        let mut pending: Vec<&String> = g.dirty.keys().collect();
        pending.sort();
        json!({ "health": health, "destinations": destinations, "projects": projects, "pending": pending, "viewer": self.viewer() })
    }
}
