//! Motor de respaldo y sincronización por proyecto (spec, «Ciclo de respaldo» y «Unión de
//! tres versiones»). Ante la duda, conflicto: nada sobrescribe un cambio local que el usuario
//! no haya elegido descartar.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::backend::Backend;
use super::fold::{self, Entry, Remote, Src, Work};
use super::format::{self, Commit, Deleted, FileRef, LocalState, PdfRef, PREFIX};
use super::merge::{self, Chunk, Pick};
use super::util::sha256_hex;
use crate::paths;

pub use super::viewer::{view_download, view_download_as, view_sync};

/// Un destino de respaldo.
pub struct Target {
    pub id: String,
    pub backend: Arc<dyn Backend>,
}

pub struct Ctx<'a> {
    /// El primero es el principal (del que se sincroniza).
    pub targets: &'a [Target],
    pub sync: bool,
    pub device: &'a str,
    pub device_name: &'a str,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Outcome {
    UpToDate,
    Uploaded { files: usize },
    Pulled { files: usize },
    Conflict { files: Vec<String> },
    DeletedElsewhere { moved_to_trash: bool, by: String },
    Error { message: String },
}

/// Resultado de una sincronización: el estado, los archivos omitidos por nombre no admitido y
/// los destinos que fallaron (id, mensaje).
#[derive(Serialize, Clone, Debug)]
pub struct SyncReport {
    pub outcome: Outcome,
    pub skipped: Vec<String>,
    pub target_errors: Vec<(String, String)>,
    /// Modo visor: el principal tiene varias cabezas y se muestra la más reciente.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub several_heads: bool,
}

impl SyncReport {
    pub(crate) fn new(outcome: Outcome) -> Self {
        Self { outcome, skipped: Vec::new(), target_errors: Vec::new(), several_heads: false }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FileConflict {
    Text { path: String, chunks: Vec<Chunk>, remote_device: String, remote_time: u64 },
    /// Archivo binario distinto en los dos lados, o borrado en un lado y cambiado en el otro
    /// (el lado borrado es `None`).
    Binary { path: String, local: Option<FileRef>, remote: Option<FileRef>, remote_device: String, remote_time: u64 },
}

impl FileConflict {
    pub fn path(&self) -> &str {
        match self {
            FileConflict::Text { path, .. } | FileConflict::Binary { path, .. } => path,
        }
    }
}

/// Mensaje de `resolve` cuando los conflictos ya no son los que vio el usuario (la API responde 409).
pub const STALE: &str = "El proyecto cambió mientras tanto: revisa de nuevo los conflictos antes de aplicar";

/// Error de un destino escrito por una versión más nueva de Tinta: no se escribe ni se limpia.
pub const NEWER_FORMAT: &str = "Este destino usa un formato más nuevo de Tinta; actualiza la aplicación";

/// Lee `tinta/formato.json` del destino: `Ok(true)` si está y esta versión lo entiende,
/// `Ok(false)` si falta. Si es de una versión más nueva o está dañado, falla (y quien llama no
/// escribe ni borra nada en ese destino; el archivo nunca se sobrescribe).
pub(crate) async fn check_format(b: &dyn Backend) -> Result<bool> {
    #[derive(Deserialize)]
    struct Formato {
        version: u64,
    }
    let Some(d) = b.get(format::FORMAT_KEY).await? else { return Ok(false) };
    let f: Formato = serde_json::from_slice(&d)
        .map_err(|_| anyhow::anyhow!("El archivo tinta/formato.json del destino está dañado; no se escribe nada en él"))?;
    if f.version > format::FORMAT_VERSION {
        bail!("{NEWER_FORMAT}");
    }
    Ok(true)
}

/// Escribe `tinta/formato.json` si falta (antes de la primera escritura en el destino).
async fn write_format(b: &dyn Backend) -> Result<()> {
    let v = serde_json::json!({ "version": format::FORMAT_VERSION });
    b.put(format::FORMAT_KEY, serde_json::to_vec(&v)?).await
}

/// Error cuando el proyecto local se queda sin archivos y la nube sí los tiene.
pub const EMPTY: &str = "El proyecto quedó vacío; no se sube para no borrarlo en otros equipos";

/// Decisión del usuario para una ruta: `picks` (un `Pick` por bloque en conflicto, en orden)
/// para texto; `binary` para un archivo binario o un borrado contra un cambio.
#[derive(Deserialize, Clone, Debug)]
pub struct Resolution {
    pub path: String,
    #[serde(default)]
    pub picks: Vec<Pick>,
    #[serde(default)]
    pub binary: Option<Pick>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RemoteProject {
    pub id: String,
    pub name: String,
    pub time: u64,
    pub device_name: String,
    pub deleted: bool,
}

/// Identificador de equipo apto para el id de un commit: `[0-9a-z-]`, hasta 40 caracteres.
fn device_id(d: &str) -> String {
    let s: String = d
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| if c.is_ascii_digit() || c.is_ascii_lowercase() || c == '-' { c } else { '-' })
        .take(40)
        .collect();
    if s.is_empty() { "equipo".into() } else { s }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Rutas que difieren entre dos estados (cambiadas, nuevas o borradas).
fn diff_count(a: &BTreeMap<String, FileRef>, b: &BTreeMap<String, FileRef>) -> usize {
    let cambiadas = a.iter().filter(|(p, r)| b.get(*p).map(|x| &x.sha256) != Some(&r.sha256)).count();
    cambiadas + b.keys().filter(|p| !a.contains_key(*p)).count()
}

/// Respalda (y, si `ctx.sync`, sincroniza) un proyecto. Nunca entra en pánico ni devuelve
/// `Err`: los fallos van en `outcome` y en `target_errors`.
///
/// Quien llama (Task 9) debe serializar los trabajos de un mismo proyecto (sync, resolve,
/// download) y no ejecutar `gc` a la vez que una sincronización de ese destino.
pub async fn sync_project(dir: &Path, name: &str, ctx: &Ctx<'_>) -> SyncReport {
    sync_project_open(dir, name, ctx, false).await
}

/// Como `sync_project`; `en_editor`: el proyecto tiene archivos abiertos en el editor (ya
/// guardados por quien llama). Así, si lo borraron en otro equipo, no va a la papelera.
pub async fn sync_project_open(dir: &Path, name: &str, ctx: &Ctx<'_>, en_editor: bool) -> SyncReport {
    let mut rep = SyncReport::new(Outcome::UpToDate);
    rep.outcome = match run(dir, name, ctx, None, en_editor, &mut rep).await {
        Ok(o) => o,
        Err(e) => Outcome::Error { message: format!("{e:#}") },
    };
    if let Outcome::Error { message } = &rep.outcome {
        tracing::warn!("Respaldo en la nube de «{name}»: {message}");
    }
    rep
}

/// Conflictos actuales, recalculados contra el disco y la nube, y cuántos archivos se unen
/// solos (se escribirían sin preguntar).
pub async fn conflicts(dir: &Path, ctx: &Ctx<'_>) -> Result<(Vec<FileConflict>, usize)> {
    let dir = paths::canonical(dir)?;
    let primary = ctx.targets.first().context("No hay ningún destino de respaldo configurado")?;
    let state = format::load_state(&dir)?;
    let (local, l0) = snapshot(&dir)?.0;
    let mut remote = Remote::new(primary.backend.as_ref());
    let commits = remote.commits(&state.project_id).await?;
    let f = fold::fold(&dir, &mut remote, &commits, base_commit(&state, ctx), &state.base_files, local, None).await?;
    let solos = diff_count(&fold::refs(&f.work), &l0);
    Ok((f.conflicts, solos))
}

/// Contenido en la nube de la versión remota de un conflicto binario actual (vista previa en
/// la vista de conflictos). `None` si `sha` no es la versión remota de ningún conflicto de ahora:
/// así no se puede pedir cualquier objeto del destino. El contenido se comprueba con su SHA-256.
pub async fn conflict_object(dir: &Path, ctx: &Ctx<'_>, sha: &str) -> Result<Option<Vec<u8>>> {
    let (conflicts, _) = self::conflicts(dir, ctx).await?;
    let es_remota = conflicts.iter().any(|c| matches!(c, FileConflict::Binary { remote: Some(r), .. } if r.sha256 == sha));
    if !es_remota {
        return Ok(None);
    }
    let primary = ctx.targets.first().context("No hay ningún destino de respaldo configurado")?;
    let data = Remote::new(primary.backend.as_ref()).object(sha).await?;
    Ok(Some(data.as_ref().clone()))
}

/// Aplica las decisiones del usuario, escribe el resultado y sube el commit de unión. Si los
/// conflictos actuales no son los que vio el usuario (`seen`), no hace nada y falla.
///
/// Se serializa con el resto de trabajos del proyecto (ver `sync_project`).
pub async fn resolve(dir: &Path, name: &str, ctx: &Ctx<'_>, res: &[Resolution], seen: &[FileConflict]) -> Result<Outcome> {
    let mut rep = SyncReport::new(Outcome::UpToDate);
    // Quien resuelve está trabajando en el proyecto: si lo borraron en otro equipo, no se tira.
    run(dir, name, ctx, Some((res, seen)), true, &mut rep).await
}

fn base_commit<'s>(state: &'s LocalState, ctx: &Ctx<'_>) -> Option<&'s str> {
    ctx.targets.first().and_then(|t| state.bases.get(&t.id)).map(String::as_str)
}

type Snapshot = ((Work, BTreeMap<String, FileRef>), Vec<String>);

/// PDF compilado del proyecto, leído una sola vez (puede ser grande).
struct LocalPdf {
    r: PdfRef,
    data: Arc<Vec<u8>>,
}

/// Tamaño máximo del PDF que se respalda.
const MAX_PDF: u64 = 100 * 1024 * 1024;

/// `compile::build_dir(proyecto)/<principal sin .tex>.pdf`: `Ok(None)` si no hay; `Err` si hay
/// uno que esta vez no se sube (incompleto o demasiado grande), y entonces tampoco se da por
/// sincronizado. Tectonic escribe el PDF en su sitio: a mitad de compilación le falta el final.
fn local_pdf(dir: &Path) -> std::result::Result<Option<LocalPdf>, ()> {
    let Some(main) = crate::projects::main_file(dir) else { return Ok(None) };
    let path = format!("{}.pdf", main.trim_end_matches(".tex"));
    if !format::pdf_name_ok(&path) {
        return Ok(None);
    }
    let archivo = crate::compile::build_dir(dir).join(&path);
    match std::fs::metadata(&archivo) {
        Err(_) => return Ok(None),
        Ok(m) if m.len() > MAX_PDF => {
            tracing::warn!("Respaldo en la nube: el PDF compilado ocupa más de 100 MB; no se sube");
            return Err(());
        }
        Ok(_) => {}
    }
    let Ok(data) = std::fs::read(&archivo) else { return Err(()) };
    let cola = &data[data.len().saturating_sub(1024)..];
    if data.len() as u64 > MAX_PDF || !data.starts_with(b"%PDF-") || !cola.windows(5).any(|w| w == b"%%EOF") {
        return Err(());
    }
    let r = PdfRef { path, sha256: sha256_hex(&data), size: data.len() as u64 };
    Ok(Some(LocalPdf { r, data: Arc::new(data) }))
}

/// Qué PDF lleva un commit nuevo. Con padre: el recién compilado (`nuevo`) o, si no hay, el
/// del padre. Sin padre (primer commit en un destino, o su base desapareció): el local, aunque
/// ya se hubiera subido a otro sitio.
#[derive(Clone, Copy)]
struct PdfSel<'a> {
    nuevo: Option<&'a PdfRef>,
    local: Option<&'a PdfRef>,
}

impl PdfSel<'_> {
    fn con_padre(&self, padre: Option<&PdfRef>) -> Option<PdfRef> {
        self.nuevo.or(padre).cloned()
    }
    fn sin_padre(&self) -> Option<PdfRef> {
        self.local.cloned()
    }
}

fn snapshot(dir: &Path) -> Result<Snapshot> {
    let s = format::scan(dir)?;
    let l0: BTreeMap<String, FileRef> = s.files.iter().map(|(p, (r, _))| (p.clone(), r.clone())).collect();
    let work: Work = s.files.into_iter().map(|(p, (r, path))| (p, Entry { r, src: Src::Disk(path) })).collect();
    Ok(((work, l0), s.skipped))
}

async fn run(
    dir: &Path,
    name: &str,
    ctx: &Ctx<'_>,
    resolution: Option<(&[Resolution], &[FileConflict])>,
    en_editor: bool,
    rep: &mut SyncReport,
) -> Result<Outcome> {
    let primary = ctx.targets.first().context("No hay ningún destino de respaldo configurado")?;
    let dir = paths::canonical(dir)?;
    let mut state = format::load_state(&dir)?;
    let ((local, l0), skipped) = snapshot(&dir)?;
    rep.skipped = skipped;
    // El PDF solo sustituye al de la nube si se compiló de nuevo desde la última sincronización;
    // si no (o no hay), el commit nuevo lleva el de su padre.
    let pdf_leido = local_pdf(&dir);
    let pdf_omitido = pdf_leido.is_err();
    let pdf = pdf_leido.unwrap_or(None);
    let pdf_sel = PdfSel {
        nuevo: pdf.as_ref().map(|p| &p.r).filter(|r| state.last_pdf.as_ref() != Some(&r.sha256)),
        local: pdf.as_ref().map(|p| &p.r),
    };
    let pid = state.project_id.clone();
    let mut remote = Remote::new(primary.backend.as_ref());

    // Tras un borrado con cambios sin subir no se sincroniza ni se sube nada, a ningún
    // destino, aunque el principal no responda o ya no tenga la marca.
    if state.unsynced_after_delete {
        let by = match remote.deleted(&pid).await {
            Ok(Some(d)) => d.device_name,
            _ => String::new(),
        };
        return Ok(Outcome::DeletedElsewhere { moved_to_trash: false, by });
    }

    // Lectura del principal: marca de borrado y, si toca unir, sus commits. Con un conflicto
    // pendiente se recalcula aunque no se sincronice: mientras siga, el proyecto no sube nada.
    let unir = ctx.sync || resolution.is_some() || state.conflict;
    // Un principal con un formato más nuevo (o dañado) cuenta como caído: no se lee ni se escribe.
    let leido: Result<(bool, Option<Deleted>, Vec<Commit>)> = async {
        let formato = check_format(primary.backend.as_ref()).await?;
        let marca = remote.deleted(&pid).await?;
        let commits = if unir && marca.is_none() { remote.commits(&pid).await? } else { Vec::new() };
        Ok((formato, marca, commits))
    }
    .await;
    let (commits, principal_caido, formato_principal) = match leido {
        Ok((_, Some(d), _)) => {
            // Abierto en el editor cuenta como cambio sin subir: no se tira lo que alguien edita.
            let sin_subir = !rep.skipped.is_empty() || en_editor;
            return borrado_en_otro_equipo(&dir, name, &mut state, &d, &l0, primary, sin_subir).await;
        }
        Ok((f, None, c)) => (c, None, f),
        // Sin poder leer el principal no se une ni se escribe nada, pero los secundarios
        // reciben el estado local (salvo con un conflicto pendiente o al resolver).
        Err(e) if state.conflict || resolution.is_some() => return Err(e),
        Err(e) => (Vec::new(), Some(format!("{e:#}")), false),
    };

    let folded = if unir && principal_caido.is_none() {
        let base = base_commit(&state, ctx).map(str::to_string);
        let base = base.as_deref();
        let actual = fold::fold(&dir, &mut remote, &commits, base, &state.base_files, local.clone(), None).await?;
        match resolution {
            None => actual,
            Some((res, seen)) => {
                if actual.conflicts != seen {
                    bail!("{STALE}");
                }
                fold::fold(&dir, &mut remote, &commits, base, &state.base_files, local, Some(res)).await?
            }
        }
    } else {
        fold::Folded { work: local, merged: Vec::new(), conflicts: Vec::new() }
    };
    let quedan: Vec<String> = folded.conflicts.iter().map(|c| c.path().to_string()).collect();
    if resolution.is_none() && !quedan.is_empty() {
        // Con conflicto no se escribe ni se sube nada; en disco queda la versión local.
        if !state.conflict {
            state.conflict = true;
            format::save_state(&dir, &state)?;
        }
        return Ok(Outcome::Conflict { files: quedan });
    }

    // Un proyecto que se queda sin ningún archivo (p. ej. una carpeta recreada con solo
    // `.tinta/` tras renombrarlo) no se sube: ese commit lo borraría en los demás equipos.
    if folded.work.is_empty() && !state.base_files.is_empty() {
        bail!("{EMPTY}");
    }

    // Escribir en disco (solo si todo lo unido está limpio).
    let pulled = write_changes(&dir, &folded.work, &l0, &mut remote).await?;
    let files = fold::refs(&folded.work);

    // Subir a cada destino; un destino caído no impide los demás.
    let device = device_id(ctx.device);
    let old_base: HashSet<String> = state.base_files.values().map(|r| r.sha256.clone()).collect();
    let mut primary_error = None;
    let mut primary_up = None;
    let mut otros_up = 0;
    let mut primary_advanced = false;
    if let Some(m) = &principal_caido {
        tracing::warn!("Respaldo en la nube de «{name}»: no se pudo leer el destino principal: {m}");
        primary_error = Some(m.clone());
        rep.target_errors.push((primary.id.clone(), m.clone()));
    }
    for (i, t) in ctx.targets.iter().enumerate() {
        if i == 0 && principal_caido.is_some() {
            continue;
        }
        // `tinta/formato.json` de este destino: si es más nuevo o está dañado, no se toca.
        let formato = if i == 0 { Ok(formato_principal) } else { check_format(t.backend.as_ref()).await };
        let formato_presente = matches!(formato, Ok(true));
        let plan = match formato {
            Err(e) => Err(e),
            Ok(_) if i == 0 && unir => Ok(plan_from_heads(&commits, &folded.merged, &files, pdf_sel)),
            Ok(_) if i == 0 => plan_from_base(t, &pid, state.bases.get(&t.id), &files, pdf_sel).await,
            Ok(_) => secondary_plan(t, &pid, state.bases.get(&t.id), &files, pdf_sel).await,
        };
        let r = match plan {
            Ok(Plan::Nothing) => Ok(None),
            Ok(Plan::Adopt(id)) => {
                state.bases.insert(t.id.clone(), id);
                Ok(None)
            }
            Ok(Plan::Upload { parents, parent_time, prev, pdf: con_pdf }) => {
                let nuevo = NewCommit { project: &pid, name, device: &device, device_name: ctx.device_name, parents, parent_time };
                let c = async {
                    if !formato_presente {
                        write_format(t.backend.as_ref()).await?;
                    }
                    upload(t, &dir, nuevo, &files, con_pdf, pdf.as_ref()).await
                }
                .await;
                c.map(|id| {
                    state.bases.insert(t.id.clone(), id);
                    Some(diff_count(&files, &prev))
                })
            }
            Err(e) => Err(e),
        };
        match r {
            Ok(n) => {
                if i == 0 {
                    primary_advanced = true;
                    primary_up = n;
                } else if let Some(n) = n {
                    otros_up = otros_up.max(n);
                }
            }
            Err(e) => {
                let m = format!("{e:#}");
                tracing::warn!("Respaldo en la nube de «{name}» en el destino «{}»: {m}", t.id);
                if i == 0 {
                    primary_error = Some(m.clone());
                }
                rep.target_errors.push((t.id.clone(), m));
            }
        }
    }

    // Con el principal al día, su base es exactamente `files`.
    if primary_advanced && state.base_files != files {
        // Textos base nuevos (los binarios solo se recuerdan por su huella).
        for (p, r) in &files {
            if old_base.contains(&r.sha256) || format::read_base_text(&dir, &r.sha256).is_some() {
                continue;
            }
            if let Ok(d) = std::fs::read(dir.join(p))
                && sha256_hex(&d) == r.sha256
                && merge::is_text(&d)
            {
                let _ = format::save_base_text(&dir, &r.sha256, &d);
            }
        }
        format::prune_base_texts(&dir, &files.values().map(|r| r.sha256.clone()).collect());
        state.base_files = files.clone();
    }
    if primary_advanced && !pdf_omitido {
        state.last_pdf = pdf.as_ref().map(|p| p.r.sha256.clone());
    }
    state.conflict = !quedan.is_empty();
    format::save_state(&dir, &state)?;

    Ok(if !quedan.is_empty() {
        Outcome::Conflict { files: quedan }
    } else if let Some(message) = primary_error {
        Outcome::Error { message }
    } else if let Some(n) = primary_up {
        Outcome::Uploaded { files: n }
    } else if pulled > 0 {
        Outcome::Pulled { files: pulled }
    } else if otros_up > 0 {
        Outcome::Uploaded { files: otros_up }
    } else {
        Outcome::UpToDate
    })
}

/// El proyecto lleva marca de borrado en el principal. Sin cambios sin subir (el estado local
/// es el `last_commit` de la marca o la base) va a la papelera; si no (o si `con_omitidos`:
/// archivos sin respaldar o abiertos en el editor), no se toca, se deja de sincronizar y se
/// recuerda en el estado local. Nunca sube nada.
async fn borrado_en_otro_equipo(
    dir: &Path,
    name: &str,
    state: &mut LocalState,
    d: &Deleted,
    l0: &BTreeMap<String, FileRef>,
    primary: &Target,
    con_omitidos: bool,
) -> Result<Outcome> {
    let by = d.device_name.clone();
    // Un archivo omitido (nombre no admitido) nunca se respaldó: cuenta como cambio sin subir.
    let mut limpio = !con_omitidos && &state.base_files == l0;
    if !limpio
        && !con_omitidos
        && let Some(id) = &d.last_commit
        // Si el commit ya no está (limpieza), no se puede afirmar que esté limpio.
        && let Some(bytes) = primary.backend.get(&format::commit_key(&state.project_id, id)).await?
        && let Ok(c) = serde_json::from_slice::<Commit>(&bytes)
    {
        limpio = &c.files == l0;
    }
    if limpio {
        let root = dir.parent().context("El proyecto no tiene carpeta de proyectos")?;
        if dir.file_name().and_then(|n| n.to_str()) != Some(name) {
            bail!("La carpeta del proyecto no coincide con su nombre «{name}»");
        }
        crate::projects::trash(root, name)?;
        return Ok(Outcome::DeletedElsewhere { moved_to_trash: true, by });
    }
    state.unsynced_after_delete = true;
    format::save_state(dir, state)?;
    Ok(Outcome::DeletedElsewhere { moved_to_trash: false, by })
}

/// Escribe en el proyecto lo que difiere entre `work` y la instantánea `l0`. Primero reúne
/// (y comprueba) todo el contenido; después, antes de tocar cada archivo, comprueba que en
/// disco sigue lo de la instantánea, para no pisar una edición hecha mientras tanto.
/// Devuelve cuántas rutas cambió.
async fn write_changes(dir: &Path, work: &Work, l0: &BTreeMap<String, FileRef>, remote: &mut Remote<'_>) -> Result<usize> {
    let mut escribir: Vec<(&String, Arc<Vec<u8>>)> = Vec::new();
    for (p, e) in work {
        if l0.get(p).map(|r| &r.sha256) != Some(&e.r.sha256) {
            escribir.push((p, fold::bytes(e, remote).await?));
        }
    }
    let borrar: Vec<&String> = l0.keys().filter(|p| !work.contains_key(*p)).collect();
    let n = escribir.len() + borrar.len();
    let sin_cambios = |p: &str| -> Result<()> {
        let ahora = match std::fs::read(dir.join(p)) {
            Ok(d) => Some(sha256_hex(&d)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e).with_context(|| format!("No se pudo leer «{p}»")),
        };
        if ahora.as_ref() != l0.get(p).map(|r| &r.sha256) {
            bail!("«{p}» cambió durante la sincronización; se reintentará");
        }
        Ok(())
    };
    for p in borrar {
        sin_cambios(p)?;
        crate::projects::trash_entry(dir, p)?;
    }
    for (p, data) in escribir {
        sin_cambios(p)?;
        let destino = paths::resolve_for_write(dir, p)?;
        let mut tmp_nombre = std::ffi::OsString::from(".");
        tmp_nombre.push(destino.file_name().unwrap_or_default());
        tmp_nombre.push(".nube-tmp");
        let tmp = destino.with_file_name(tmp_nombre);
        std::fs::write(&tmp, data.as_slice()).with_context(|| format!("No se pudo escribir «{p}»"))?;
        if let Err(e) = std::fs::rename(&tmp, &destino) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e).with_context(|| format!("No se pudo escribir «{p}»"));
        }
    }
    Ok(n)
}

enum Plan {
    /// El destino ya tiene este estado.
    Nothing,
    /// La única cabeza ya es este estado: se toma como base sin subir nada.
    Adopt(String),
    /// `prev`: archivos del primer padre (para contar cambios). `pdf`: el que lleva el commit.
    Upload { parents: Vec<String>, parent_time: u64, prev: BTreeMap<String, FileRef>, pdf: Option<PdfRef> },
}

/// Principal sincronizado: los padres son las cabezas unidas. El PDF (ver `PdfSel`) es el
/// recién compilado o, si no hay, el de la cabeza más reciente que lleve uno.
fn plan_from_heads(commits: &[Commit], merged: &[String], files: &BTreeMap<String, FileRef>, pdf_sel: PdfSel<'_>) -> Plan {
    let padres: Vec<&Commit> = merged.iter().filter_map(|id| commits.iter().find(|c| &c.id == id)).collect();
    // `merged` va en orden de hora: la última cabeza es la más reciente.
    let pdf = if padres.is_empty() {
        pdf_sel.sin_padre()
    } else {
        pdf_sel.con_padre(padres.iter().rev().find_map(|c| c.pdf.as_ref()))
    };
    if let [h] = padres[..]
        && &h.files == files
        && h.pdf == pdf
    {
        return Plan::Adopt(h.id.clone());
    }
    Plan::Upload {
        parents: padres.iter().map(|c| c.id.clone()).collect(),
        parent_time: padres.iter().map(|c| c.time).max().unwrap_or(0),
        prev: padres.first().map(|c| c.files.clone()).unwrap_or_default(),
        pdf,
    }
}

/// Destino secundario: como `plan_from_base`, pero antes mira su propia marca de borrado.
async fn secondary_plan(
    t: &Target,
    project: &str,
    base: Option<&String>,
    files: &BTreeMap<String, FileRef>,
    pdf_sel: PdfSel<'_>,
) -> Result<Plan> {
    if t.backend.get(&format::deleted_key(project)).await?.is_some() {
        bail!("El proyecto está marcado como borrado en este destino; no se sube");
    }
    plan_from_base(t, project, base, files, pdf_sel).await
}

/// Sin sincronizar (o destino secundario): el padre es la base de ese destino (PDF: ver `PdfSel`).
async fn plan_from_base(
    t: &Target,
    project: &str,
    base: Option<&String>,
    files: &BTreeMap<String, FileRef>,
    pdf_sel: PdfSel<'_>,
) -> Result<Plan> {
    let anterior = match base {
        None => None,
        Some(id) => match t.backend.get(&format::commit_key(project, id)).await? {
            // Si la base ya no está (limpieza de otro equipo), se sube sin padre.
            None => None,
            Some(d) => {
                let c: Commit = serde_json::from_slice(&d).context("El commit base del destino no se puede leer")?;
                format::validate_commit(&c).context("El commit base del destino no es válido")?;
                Some(c)
            }
        },
    };
    Ok(match anterior {
        Some(c) => {
            let pdf = pdf_sel.con_padre(c.pdf.as_ref());
            if &c.files == files && pdf == c.pdf {
                Plan::Nothing
            } else {
                Plan::Upload { parents: vec![c.id], parent_time: c.time, prev: c.files, pdf }
            }
        }
        None => Plan::Upload { parents: Vec::new(), parent_time: 0, prev: BTreeMap::new(), pdf: pdf_sel.sin_padre() },
    })
}

struct NewCommit<'a> {
    project: &'a str,
    name: &'a str,
    device: &'a str,
    device_name: &'a str,
    parents: Vec<String>,
    parent_time: u64,
}

/// Sube los objetos que falten y después el commit. Devuelve el id del commit. Comprueba
/// todos los objetos que referencia el commit (no da por hecho que estén los del padre): si
/// alguno desapareció de la nube, se vuelve a subir. El PDF sale de `local` (leído una sola
/// vez); si es el heredado del padre y falta en el destino, el commit se sube sin PDF.
async fn upload(
    t: &Target,
    dir: &Path,
    c: NewCommit<'_>,
    files: &BTreeMap<String, FileRef>,
    pdf: Option<PdfRef>,
    local: Option<&LocalPdf>,
) -> Result<String> {
    let b = t.backend.as_ref();
    let mut subidos = HashSet::new();
    for (p, r) in files {
        if !subidos.insert(r.sha256.clone()) {
            continue;
        }
        let key = format::object_key(&r.sha256);
        if b.exists(&key).await? {
            continue;
        }
        let data = std::fs::read(dir.join(p)).with_context(|| format!("No se pudo leer «{p}»"))?;
        if sha256_hex(&data) != r.sha256 {
            bail!("«{p}» cambió durante el respaldo; se reintentará");
        }
        b.put(&key, data).await?;
    }
    let pdf = match pdf {
        Some(p) if b.exists(&format::object_key(&p.sha256)).await? => Some(p),
        Some(p) => match local.filter(|l| l.r.sha256 == p.sha256) {
            Some(l) => {
                b.put(&format::object_key(&p.sha256), l.data.as_ref().clone()).await?;
                Some(p)
            }
            None => {
                tracing::warn!("Respaldo en la nube: falta en el destino «{}» el PDF heredado; el commit va sin PDF", t.id);
                None
            }
        },
        None => None,
    };
    // Siempre posterior a sus padres (aunque el reloj vaya atrasado) y nunca sobre otro commit.
    let mut time = now().max(c.parent_time + 1);
    let (id, key) = loop {
        let id = format::new_commit_id(time, c.device, files);
        let key = format::commit_key(c.project, &id);
        if !c.parents.contains(&id) && !b.exists(&key).await? {
            break (id, key);
        }
        time += 1;
    };
    let commit = Commit {
        id: id.clone(),
        parents: c.parents,
        name: c.name.to_string(),
        device: c.device.to_string(),
        device_name: c.device_name.to_string(),
        time,
        files: files.clone(),
        pdf,
    };
    format::validate_commit(&commit)?;
    b.put(&key, serde_json::to_vec(&commit)?).await?;
    Ok(id)
}

/// Proyectos del destino principal, con los datos de su commit más reciente.
pub async fn list_remote(ctx: &Ctx<'_>) -> Result<Vec<RemoteProject>> {
    let primary = ctx.targets.first().context("No hay ningún destino de respaldo configurado")?;
    let b = primary.backend.as_ref();
    let prefijo = format!("{PREFIX}proyectos/");
    // Proyecto -> (clave del commit más reciente, tiene marca de borrado).
    let mut por_proyecto: BTreeMap<String, (Option<String>, bool)> = BTreeMap::new();
    for k in b.list(&prefijo).await? {
        let Some((pid, resto)) = k.strip_prefix(&prefijo).and_then(|r| r.split_once('/')) else { continue };
        let e = por_proyecto.entry(pid.to_string()).or_default();
        if resto == "borrado.json" {
            e.1 = true;
        } else if fold::commit_id_of_key(&format!("{prefijo}{pid}/"), &k).is_some() && e.0.as_ref().is_none_or(|x| *x < k) {
            // Los ids empiezan por la hora con 10 dígitos: el mayor es el más reciente.
            e.0 = Some(k.clone());
        }
    }
    let mut out = Vec::new();
    for (id, (ultimo, deleted)) in por_proyecto {
        let mut p = RemoteProject { id, name: String::new(), time: 0, device_name: String::new(), deleted };
        if let Some(k) = ultimo
            && let Some(d) = b.get(&k).await?
            && let Ok(c) = serde_json::from_slice::<Commit>(&d)
        {
            p.name = c.name;
            p.time = c.time;
            p.device_name = c.device_name;
        }
        out.push(p);
    }
    Ok(out)
}

/// Descarga un proyecto de la nube en `root` (« (2)», « (3)»… si el nombre ya existe) y lo
/// deja sincronizado. Devuelve el nombre de la carpeta.
///
/// Quien llama (Task 9) serializa los trabajos por proyecto, como en `sync_project`.
pub async fn download(root: &Path, project_id: &str, ctx: &Ctx<'_>) -> Result<String> {
    let proyectos = list_remote(ctx).await?;
    let p = proyectos.iter().find(|p| p.id == project_id).context("Ese proyecto no está en la nube")?;
    if p.deleted {
        bail!("Ese proyecto se borró de la nube");
    }
    for nombre in download_names(&p.name) {
        if download_as(root, project_id, &nombre, ctx).await? {
            return Ok(nombre);
        }
    }
    bail!("No hay ningún nombre libre para el proyecto")
}

/// Nombres posibles para bajar un proyecto llamado `name`: el suyo y luego « (2)», « (3)»…
/// (solo los válidos; «Proyecto» si el suyo no lo es).
pub fn download_names(name: &str) -> impl Iterator<Item = String> {
    let base = if paths::validate_project_name(name).is_ok() { name.to_string() } else { "Proyecto".to_string() };
    (1..10_000)
        .map(move |n| if n == 1 { base.clone() } else { format!("{} ({n})", base.chars().take(56).collect::<String>()) })
        .filter(|n| paths::validate_project_name(n).is_ok())
}

/// Error al bajar un proyecto cuyas cabezas chocan en la nube.
pub const DOWNLOAD_CONFLICT: &str = "El proyecto tiene cambios en conflicto en la nube; ábrelo primero en el equipo que lo respaldó, resuelve los conflictos allí y vuelve a bajarlo";

/// Baja un proyecto en la carpeta `root/nombre`, que se crea aquí. `Ok(false)` si ya existe
/// (no se toca). Quien llama tiene el cerrojo de ese nombre mientras tanto.
pub async fn download_as(root: &Path, project_id: &str, nombre: &str, ctx: &Ctx<'_>) -> Result<bool> {
    paths::validate_project_name(nombre)?;
    let dir = root.join(nombre);
    // `create_dir` (no `create_dir_all`): la carpeta es de esta llamada o no se usa.
    match std::fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e).context("No se pudo crear la carpeta del proyecto"),
    }
    let state = LocalState { project_id: project_id.to_string(), ..Default::default() };
    if let Err(e) = format::save_state(&dir, &state) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    let ctx_sync = Ctx { targets: ctx.targets, sync: true, device: ctx.device, device_name: ctx.device_name };
    let rep = sync_project(&dir, nombre, &ctx_sync).await;
    let fallo = match rep.outcome {
        Outcome::Error { message } => Some(message),
        // Con las cabezas en conflicto no se escribe nada: quedaría una carpeta vacía que,
        // borrada con la nube, marcaría como borrado el proyecto de verdad.
        Outcome::Conflict { .. } => Some(DOWNLOAD_CONFLICT.to_string()),
        _ => None,
    };
    if let Some(message) = fallo {
        // La carpeta la creó esta llamada: solo contiene lo que se acaba de bajar.
        let _ = std::fs::remove_dir_all(&dir);
        bail!(message);
    }
    Ok(true)
}

/// Escribe la marca de borrado en cada destino.
pub async fn mark_deleted(dir: &Path, ctx: &Ctx<'_>) -> Result<()> {
    let state = format::load_state(dir)?;
    let mut fallos = Vec::new();
    for t in ctx.targets {
        let marca = Deleted {
            time: now(),
            device: device_id(ctx.device),
            device_name: ctx.device_name.to_string(),
            last_commit: state.bases.get(&t.id).cloned(),
        };
        let r = t.backend.put(&format::deleted_key(&state.project_id), serde_json::to_vec(&marca)?).await;
        if let Err(e) = r {
            fallos.push(format!("{}: {e:#}", t.id));
        }
    }
    if !fallos.is_empty() {
        bail!("No se pudo marcar el proyecto como borrado en: {}", fallos.join("; "));
    }
    Ok(())
}

/// Commits que se conservan en cada limpieza (más cabezas, ancestros comunes y bases).
const KEEP: usize = 20;

/// Ids cuyo PDF se conserva: los `KEEP` más recientes, las cabezas y los `protected`.
fn pdf_keep<'a>(commits: &'a [Commit], protected: &'a [String]) -> HashSet<&'a str> {
    let mut orden: Vec<&Commit> = commits.iter().collect();
    orden.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.id.cmp(&a.id)));
    let mut out: HashSet<&str> = orden.iter().take(KEEP).map(|c| c.id.as_str()).collect();
    out.extend(format::heads(commits).iter().map(|c| c.id.as_str()));
    out.extend(protected.iter().map(String::as_str));
    out
}

/// Limpieza de un proyecto en un destino: borra los commits que no se conservan (ver
/// `format::to_keep`; `protected` = bases registradas de los destinos) y, de los objetos que
/// referenciaban (archivos y PDF), los que ya no usa ningún commit conservado ni de otro proyecto.
/// De los commits conservados fuera de `pdf_keep`, su PDF también se borra si nadie más lo usa
/// (ni como archivo). Nunca borra un objeto que no referenciaba un commit (p. ej. de una subida
/// en curso); los huérfanos de subidas fallidas se quedan. Si algo no se puede leer, no borra nada.
///
/// Quien llama (Task 9) no debe ejecutarla a la vez que una sincronización de ese destino.
pub async fn gc(project_id: &str, target: &Target, protected: &[String]) -> Result<()> {
    let b = target.backend.as_ref();
    // Un destino de una versión más nueva (o con el formato dañado) no se limpia.
    if !check_format(b).await? {
        write_format(b).await?;
    }
    let prefijo = format!("{PREFIX}proyectos/");
    let mut por_proyecto: HashMap<String, Vec<Commit>> = HashMap::new();
    for k in b.list(&prefijo).await? {
        let Some((pid, _)) = k.strip_prefix(&prefijo).and_then(|r| r.split_once('/')) else { continue };
        let Some(id) = fold::commit_id_of_key(&format!("{prefijo}{pid}/"), &k) else { continue };
        let d = b.get(&k).await?.with_context(|| format!("El commit «{id}» desapareció durante la limpieza"))?;
        let c: Commit = serde_json::from_slice(&d).with_context(|| format!("El commit «{id}» no se puede leer; no se limpia nada"))?;
        por_proyecto.entry(pid.to_string()).or_default().push(c);
    }
    let mios = por_proyecto.remove(project_id).unwrap_or_default();
    let keep = format::to_keep(&mios, KEEP, protected);
    let (conservados, borrados): (Vec<&Commit>, Vec<&Commit>) = mios.iter().partition(|c| keep.contains(&c.id));
    // El PDF solo se guarda para los `KEEP` commits más recientes, las cabezas y las bases
    // protegidas: en una bifurcación permanente se conservan muchos commits y los PDF pesan.
    // Los demás commits conservados siguen nombrando su PDF; quien lo lea y no esté, «sin PDF».
    let con_pdf = pdf_keep(&mios, protected);
    let archivos = |c: &Commit| c.files.values().map(|r| r.sha256.clone()).collect::<Vec<_>>();
    let pdf = |c: &Commit| c.pdf.iter().map(|p| p.sha256.clone()).collect::<Vec<_>>();
    let mut usados: HashSet<String> = HashSet::new();
    for c in por_proyecto.values().flatten() {
        usados.extend(archivos(c).into_iter().chain(pdf(c)));
    }
    let mut candidatos: HashSet<String> = HashSet::new();
    for c in &conservados {
        usados.extend(archivos(c));
        if con_pdf.contains(c.id.as_str()) {
            usados.extend(pdf(c));
        } else {
            candidatos.extend(pdf(c));
        }
    }
    for c in &borrados {
        candidatos.extend(archivos(c).into_iter().chain(pdf(c)));
    }
    for c in &borrados {
        b.delete(&format::commit_key(project_id, &c.id)).await?;
    }
    for sha in candidatos.difference(&usados) {
        b.delete(&format::object_key(sha)).await?;
    }
    Ok(())
}
