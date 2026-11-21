//! Modo visor (la app del teléfono): solo baja. Por cada proyecto toma la cabeza más reciente
//! del destino principal y deja la carpeta local igual a ella, con su PDF en
//! `compile::build_dir`. Nunca escribe ni borra nada en ningún destino (ni commits, ni objetos,
//! ni marcas de borrado, ni `tinta/formato.json`, ni limpieza). Aparte del motor de escritorio:
//! allí nada cambia.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use anyhow::{bail, Context, Result};

use super::engine::{check_format, download_names, list_remote, Ctx, Outcome, SyncReport};
use super::fold::Remote;
use super::format::{self, Commit, LocalState};
use super::util::sha256_hex;
use crate::paths;

/// Deja el proyecto `dir` (llamado `name`) igual a la cabeza más reciente del destino principal.
/// Nunca entra en pánico ni devuelve `Err`: los fallos van en `outcome`. Si falla, no escribe nada.
pub async fn view_sync(dir: &Path, name: &str, ctx: &Ctx<'_>) -> SyncReport {
    let mut rep = SyncReport::new(Outcome::UpToDate);
    rep.outcome = match run(dir, name, ctx, &mut rep).await {
        Ok(o) => o,
        Err(e) => Outcome::Error { message: format!("{e:#}") },
    };
    if let Outcome::Error { message } = &rep.outcome {
        tracing::warn!("Nube (visor) de «{name}»: {message}");
    }
    rep
}

async fn run(dir: &Path, name: &str, ctx: &Ctx<'_>, rep: &mut SyncReport) -> Result<Outcome> {
    let primary = ctx.targets.first().context("No hay ningún destino de respaldo configurado")?;
    let dir = paths::canonical(dir)?;
    let mut state = format::load_state(&dir)?;
    let pid = state.project_id.clone();
    // Un destino de una versión más nueva (o dañado) no se lee.
    check_format(primary.backend.as_ref()).await?;
    let mut remote = Remote::new(primary.backend.as_ref());

    if let Some(d) = remote.deleted(&pid).await? {
        // En el teléfono el proyecto es una copia de la nube: se quita sin más.
        let root = dir.parent().context("El proyecto no tiene carpeta de proyectos")?;
        if dir.file_name().and_then(|n| n.to_str()) != Some(name) {
            bail!("La carpeta del proyecto no coincide con su nombre «{name}»");
        }
        crate::projects::trash(root, name)?;
        return Ok(Outcome::DeletedElsewhere { moved_to_trash: true, by: d.device_name });
    }

    // Validados: uno no válido hace fallar la sincronización sin escribir nada.
    let commits = remote.commits(&pid).await?;
    let heads = format::heads(&commits);
    // `heads` va en orden de hora (y de id): la última es la más reciente.
    let Some(head) = heads.last().copied() else { bail!("Este proyecto no está en la nube") };
    rep.several_heads = heads.len() > 1;

    // Primero se reúne (y comprueba) todo lo que hay que escribir; después se toca el disco.
    let scan = format::scan(&dir)?;
    let local: BTreeMap<String, String> = scan.files.into_iter().map(|(p, (r, _))| (p, r.sha256)).collect();
    let mut escribir: Vec<(&String, Arc<Vec<u8>>)> = Vec::new();
    for (p, r) in &head.files {
        if local.get(p) != Some(&r.sha256) {
            escribir.push((p, remote.object(&r.sha256).await?));
        }
    }
    let borrar: Vec<&String> = local.keys().filter(|p| !head.files.contains_key(*p)).collect();
    let pdf = head_pdf(&dir, head, primary.backend.as_ref()).await?;

    let n = escribir.len() + borrar.len();
    for p in borrar {
        remove_file(&dir, p)?;
    }
    for (p, data) in escribir {
        let destino = paths::resolve_for_write(&dir, p)?;
        write_atomic(&destino, &data).with_context(|| format!("No se pudo escribir «{p}»"))?;
    }
    write_pdf(&dir, pdf)?;

    let al_dia = state.bases.get(&primary.id) == Some(&head.id);
    state = LocalState {
        project_id: pid,
        bases: BTreeMap::from([(primary.id.clone(), head.id.clone())]),
        base_files: head.files.clone(),
        last_pdf: head.pdf.as_ref().map(|p| p.sha256.clone()),
        ..Default::default()
    };
    format::save_state(&dir, &state)?;
    Ok(if al_dia && n == 0 { Outcome::UpToDate } else { Outcome::Pulled { files: n } })
}

/// PDF que debe quedar en `build_dir`: `None` si la cabeza no lleva o su objeto ya no está en
/// la nube (no es un error: el proyecto se ve sin PDF). Si ya está en disco, no se baja.
enum Pdf {
    Ninguno,
    YaEsta(String),
    Nuevo(String, Vec<u8>),
}

async fn head_pdf(dir: &Path, head: &Commit, b: &dyn super::Backend) -> Result<Pdf> {
    let Some(p) = &head.pdf else { return Ok(Pdf::Ninguno) };
    let archivo = crate::compile::build_dir(dir).join(&p.path);
    if std::fs::read(&archivo).is_ok_and(|d| sha256_hex(&d) == p.sha256) {
        return Ok(Pdf::YaEsta(p.path.clone()));
    }
    let Some(data) = b.get(&format::object_key(&p.sha256)).await? else {
        tracing::warn!("Nube (visor): falta en la nube el PDF de «{}»; se muestra sin PDF", head.name);
        return Ok(Pdf::Ninguno);
    };
    if sha256_hex(&data) != p.sha256 {
        bail!("El PDF descargado de la nube no coincide con su SHA-256; no se usa");
    }
    Ok(Pdf::Nuevo(p.path.clone(), data))
}

/// Escribe el PDF de la cabeza y quita cualquier otro PDF viejo de `build_dir`.
fn write_pdf(dir: &Path, pdf: Pdf) -> Result<()> {
    let build = crate::compile::build_dir(dir);
    let queda = match pdf {
        Pdf::Ninguno => None,
        Pdf::YaEsta(n) => Some(n),
        Pdf::Nuevo(n, data) => {
            std::fs::create_dir_all(&build).context("No se pudo crear la carpeta del PDF")?;
            write_atomic(&build.join(&n), &data).context("No se pudo escribir el PDF")?;
            Some(n)
        }
    };
    let Ok(rd) = std::fs::read_dir(&build) else { return Ok(()) };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".pdf") && Some(&n) != queda.as_ref() && e.path().is_file() {
            std::fs::remove_file(e.path()).with_context(|| format!("No se pudo quitar el PDF viejo «{n}»"))?;
        }
    }
    Ok(())
}

/// Borra un archivo del proyecto y las carpetas que queden vacías por encima.
fn remove_file(dir: &Path, rel: &str) -> Result<()> {
    let full = paths::resolve_existing(dir, rel)?;
    std::fs::remove_file(&full).with_context(|| format!("No se pudo borrar «{rel}»"))?;
    let mut carpeta = full.parent();
    while let Some(c) = carpeta {
        if c == dir || !c.starts_with(dir) || std::fs::remove_dir(c).is_err() {
            break;
        }
        carpeta = c.parent();
    }
    Ok(())
}

fn write_atomic(destino: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut nombre = std::ffi::OsString::from(".");
    nombre.push(destino.file_name().unwrap_or_default());
    nombre.push(".nube-tmp");
    let tmp = destino.with_file_name(nombre);
    std::fs::write(&tmp, data)?;
    if let Err(e) = std::fs::rename(&tmp, destino) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Baja (en modo visor) un proyecto de la nube en `root` (« (2)», « (3)»… si el nombre ya
/// existe). Devuelve el nombre de la carpeta.
pub async fn view_download(root: &Path, project_id: &str, ctx: &Ctx<'_>) -> Result<String> {
    let proyectos = list_remote(ctx).await?;
    let p = proyectos.iter().find(|p| p.id == project_id).context("Ese proyecto no está en la nube")?;
    if p.deleted {
        bail!("Ese proyecto se borró de la nube");
    }
    for nombre in download_names(&p.name) {
        if view_download_as(root, project_id, &nombre, ctx).await?.is_some() {
            return Ok(nombre);
        }
    }
    bail!("No hay ningún nombre libre para el proyecto")
}

/// Baja en modo visor en la carpeta `root/nombre`, que se crea aquí, y devuelve el informe de
/// la sincronización. `Ok(None)` si ya existe (no se toca). Si falla, la carpeta se quita.
/// Quien llama tiene el cerrojo de ese nombre.
pub async fn view_download_as(root: &Path, project_id: &str, nombre: &str, ctx: &Ctx<'_>) -> Result<Option<SyncReport>> {
    paths::validate_project_name(nombre)?;
    let dir = root.join(nombre);
    match std::fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(None),
        Err(e) => return Err(e).context("No se pudo crear la carpeta del proyecto"),
    }
    let state = LocalState { project_id: project_id.to_string(), ..Default::default() };
    if let Err(e) = format::save_state(&dir, &state) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    let rep = view_sync(&dir, nombre, ctx).await;
    let fallo = match &rep.outcome {
        Outcome::Error { message } => Some(message.clone()),
        Outcome::DeletedElsewhere { .. } => Some("Ese proyecto se borró de la nube".to_string()),
        _ => None,
    };
    if let Some(message) = fallo {
        // La carpeta la creó esta llamada: solo contiene lo que se acaba de bajar.
        let _ = std::fs::remove_dir_all(&dir);
        bail!(message);
    }
    Ok(Some(rep))
}
