//! Unión de las cabezas de la nube con el estado local, ruta por ruta (tabla de la spec,
//! «Unión de tres versiones»). Todo ocurre en memoria: el disco no se toca aquí.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{bail, Context, Result};

use super::backend::Backend;
use super::engine::{FileConflict, Resolution};
use super::format::{self, Commit, Deleted, FileRef, PREFIX};
use super::merge::{self, Chunk, Merged, Pick};
use super::util::sha256_hex;

/// De dónde sale el contenido de una entrada.
#[derive(Clone)]
pub(crate) enum Src {
    /// Archivo del proyecto tal como estaba al calcular la instantánea.
    Disk(PathBuf),
    /// Resultado de una unión o de una resolución.
    Mem(Arc<Vec<u8>>),
    /// Objeto de la nube (se baja y se comprueba al necesitarlo).
    Remote,
}

#[derive(Clone)]
pub(crate) struct Entry {
    pub r: FileRef,
    pub src: Src,
}

/// Estado del proyecto en construcción: ruta -> contenido.
pub(crate) type Work = BTreeMap<String, Entry>;

pub(crate) fn refs(w: &Work) -> BTreeMap<String, FileRef> {
    w.iter().map(|(p, e)| (p.clone(), e.r.clone())).collect()
}

/// Lector de un destino con caché de los objetos ya comprobados.
pub(crate) struct Remote<'a> {
    pub backend: &'a dyn Backend,
    cache: HashMap<String, Arc<Vec<u8>>>,
}

impl<'a> Remote<'a> {
    pub fn new(backend: &'a dyn Backend) -> Self {
        Self { backend, cache: HashMap::new() }
    }

    /// Baja un objeto y comprueba que su contenido corresponde a su huella.
    pub async fn object(&mut self, sha: &str) -> Result<Arc<Vec<u8>>> {
        if let Some(d) = self.cache.get(sha) {
            return Ok(d.clone());
        }
        let corto = &sha[..sha.len().min(12)];
        let Some(data) = self.backend.get(&format::object_key(sha)).await? else {
            bail!("Falta en la nube el objeto {corto}…");
        };
        if sha256_hex(&data) != sha {
            bail!("El objeto {corto}… descargado de la nube no coincide con su SHA-256; no se usa");
        }
        let data = Arc::new(data);
        self.cache.insert(sha.to_string(), data.clone());
        Ok(data)
    }

    /// Todos los commits del proyecto, validados. Uno ilegible o no válido es un error: no se
    /// une nada con datos dudosos.
    pub async fn commits(&self, project: &str) -> Result<Vec<Commit>> {
        let prefijo = format!("{PREFIX}proyectos/{project}/");
        let mut out = Vec::new();
        for k in self.backend.list(&prefijo).await? {
            let Some(id) = commit_id_of_key(&prefijo, &k) else { continue };
            let Some(data) = self.backend.get(&k).await? else { continue };
            let c: Commit = serde_json::from_slice(&data)
                .with_context(|| format!("El commit «{id}» de la nube no se puede leer"))?;
            format::validate_commit(&c).with_context(|| format!("El commit «{id}» de la nube no es válido"))?;
            if c.id != id {
                bail!("El commit «{id}» de la nube no corresponde a su nombre");
            }
            out.push(c);
        }
        Ok(out)
    }

    pub async fn deleted(&self, project: &str) -> Result<Option<Deleted>> {
        match self.backend.get(&format::deleted_key(project)).await? {
            None => Ok(None),
            Some(d) => Ok(Some(
                serde_json::from_slice(&d).context("La marca de borrado del proyecto en la nube no se puede leer")?,
            )),
        }
    }
}

/// `<prefijo><id>.json` -> id. Ignora `borrado.json`, subcarpetas y lo que no es `.json`.
pub(crate) fn commit_id_of_key<'k>(prefijo: &str, key: &'k str) -> Option<&'k str> {
    let nombre = key.strip_prefix(prefijo)?;
    let id = nombre.strip_suffix(".json")?;
    (!id.is_empty() && !id.contains('/') && nombre != "borrado.json").then_some(id)
}

/// Contenido de una entrada; si viene del disco, comprueba que no cambió desde la instantánea.
pub(crate) async fn bytes(e: &Entry, remote: &mut Remote<'_>) -> Result<Arc<Vec<u8>>> {
    match &e.src {
        Src::Mem(b) => Ok(b.clone()),
        Src::Remote => remote.object(&e.r.sha256).await,
        Src::Disk(p) => {
            let d = std::fs::read(p).with_context(|| format!("No se pudo leer «{}»", p.display()))?;
            if sha256_hex(&d) != e.r.sha256 {
                bail!("Un archivo cambió durante la sincronización; se reintentará");
            }
            Ok(Arc::new(d))
        }
    }
}

/// Contenido de un archivo de la base: la copia local de `.tinta/nube/base/` o el objeto.
async fn base_bytes(dir: &Path, r: &FileRef, remote: &mut Remote<'_>) -> Result<Arc<Vec<u8>>> {
    if let Some(d) = format::read_base_text(dir, &r.sha256).filter(|d| sha256_hex(d) == r.sha256) {
        return Ok(Arc::new(d));
    }
    remote.object(&r.sha256).await
}

/// Resultado de unir las cabezas, una a una, hasta la primera que deja conflictos.
pub(crate) struct Folded {
    /// Estado unido con las cabezas de `merged` (sin la que dejó conflictos).
    pub work: Work,
    pub merged: Vec<String>,
    /// Conflictos con la primera cabeza que no se unió sola (vacío si se unieron todas).
    pub conflicts: Vec<FileConflict>,
}

/// Une `local` con cada cabeza de `commits`, en orden de `time`. La base de cada unión es el
/// ancestro común más reciente entre la cabeza y lo ya unido (la base local o las cabezas
/// anteriores); si no se encuentra, la copia local de la base (`base_files`) o, sin base,
/// nada («nuevo en los dos lados»). Con `res`, los conflictos de la primera cabeza que los
/// tenga se resuelven con esas decisiones.
pub(crate) async fn fold(
    dir: &Path,
    remote: &mut Remote<'_>,
    commits: &[Commit],
    base_commit: Option<&str>,
    base_files: &BTreeMap<String, FileRef>,
    local: Work,
    mut res: Option<&[Resolution]>,
) -> Result<Folded> {
    let mut work = local;
    let mut merged: Vec<String> = Vec::new();
    for h in format::heads(commits) {
        let unidos = base_commit.into_iter().chain(merged.iter().map(String::as_str));
        let ancestro = unidos
            .filter_map(|c| format::common_ancestor(commits, c, &h.id))
            .max_by(|x, y| x.time.cmp(&y.time).then_with(|| x.id.cmp(&y.id)));
        let base = match ancestro {
            Some(a) => a.files.clone(),
            None if base_commit.is_some() => base_files.clone(),
            None => BTreeMap::new(),
        };
        let (mut next, conflicts) = merge_head(dir, remote, &work, &base, h).await?;
        if !conflicts.is_empty() {
            match res.take() {
                Some(r) => apply(&mut next, &conflicts, r)?,
                None => return Ok(Folded { work, merged, conflicts }),
            }
        }
        work = next;
        merged.push(h.id.clone());
    }
    if res.is_some_and(|r| !r.is_empty()) {
        bail!("El proyecto cambió mientras tanto: ya no hay conflictos que resolver");
    }
    Ok(Folded { work, merged, conflicts: Vec::new() })
}

fn same(a: Option<&FileRef>, b: Option<&FileRef>) -> bool {
    a.map(|x| &x.sha256) == b.map(|x| &x.sha256)
}

fn lineas(t: &str) -> Vec<String> {
    t.split_inclusive('\n').map(str::to_string).collect()
}

/// Une una cabeza con el estado actual. Las rutas en conflicto quedan con la versión local.
async fn merge_head(
    dir: &Path,
    remote: &mut Remote<'_>,
    work: &Work,
    base: &BTreeMap<String, FileRef>,
    h: &Commit,
) -> Result<(Work, Vec<FileConflict>)> {
    let mut next = work.clone();
    let mut conflicts = Vec::new();
    let rutas: BTreeSet<&String> = work.keys().chain(base.keys()).chain(h.files.keys()).collect();
    for p in rutas {
        let (l, b, r) = (work.get(p), base.get(p), h.files.get(p));
        let lr = l.map(|e| &e.r);
        if same(lr, r) || same(r, b) {
            continue;
        }
        if same(lr, b) {
            // Solo cambió la nube: su versión tal cual (o se borra).
            match r {
                Some(r) => next.insert(p.clone(), Entry { r: r.clone(), src: Src::Remote }),
                None => next.remove(p),
            };
            continue;
        }
        let binario = |local: Option<FileRef>, remote: Option<FileRef>| FileConflict::Binary {
            path: p.clone(),
            local,
            remote,
            remote_device: h.device_name.clone(),
            remote_time: h.time,
        };
        let texto = |chunks: Vec<Chunk>| FileConflict::Text {
            path: p.clone(),
            chunks,
            remote_device: h.device_name.clone(),
            remote_time: h.time,
        };
        let (Some(l), Some(r)) = (l, r) else {
            // Borrado en un lado y cambiado en el otro.
            conflicts.push(binario(lr.cloned(), r.cloned()));
            continue;
        };
        let ld = bytes(l, remote).await?;
        let rd = remote.object(&r.sha256).await?;
        let (lt, rt) = (std::str::from_utf8(&ld).ok().filter(|_| merge::is_text(&ld)), std::str::from_utf8(&rd).ok().filter(|_| merge::is_text(&rd)));
        let (Some(lt), Some(rt)) = (lt, rt) else {
            conflicts.push(binario(Some(l.r.clone()), Some(r.clone())));
            continue;
        };
        let Some(b) = b else {
            // Nuevo en los dos lados con distinto contenido.
            conflicts.push(texto(vec![Chunk::Conflict { local: lineas(lt), remote: lineas(rt), base: Vec::new() }]));
            continue;
        };
        let bd = base_bytes(dir, b, remote).await?;
        let Some(bt) = std::str::from_utf8(&bd).ok().filter(|_| merge::is_text(&bd)) else {
            conflicts.push(binario(Some(l.r.clone()), Some(r.clone())));
            continue;
        };
        match merge::merge3(bt, lt, rt) {
            Merged::Clean(s) => {
                next.insert(p.clone(), mem(s.into_bytes()));
            }
            Merged::Conflicts(chunks) => conflicts.push(texto(chunks)),
        }
    }
    Ok((next, conflicts))
}

fn mem(d: Vec<u8>) -> Entry {
    Entry { r: FileRef { sha256: sha256_hex(&d), size: d.len() as u64 }, src: Src::Mem(Arc::new(d)) }
}

/// Aplica las decisiones del usuario. Cada conflicto necesita una y no se admiten de más.
fn apply(next: &mut Work, conflicts: &[FileConflict], res: &[Resolution]) -> Result<()> {
    for r in res {
        if !conflicts.iter().any(|c| c.path() == r.path) {
            bail!("El proyecto cambió mientras tanto: «{}» ya no está en conflicto", r.path);
        }
    }
    for c in conflicts {
        let Some(r) = res.iter().find(|r| r.path == c.path()) else {
            bail!("Falta decidir qué hacer con «{}»", c.path());
        };
        match c {
            FileConflict::Text { path, chunks, .. } => {
                let s = merge::resolve(chunks, &r.picks)?;
                next.insert(path.clone(), mem(s.into_bytes()));
            }
            FileConflict::Binary { path, local, remote, .. } => {
                let Some(pick) = r.binary else { bail!("Falta decidir qué versión de «{path}» se conserva") };
                let de_nube = |r: &FileRef| Entry { r: r.clone(), src: Src::Remote };
                match (pick, local, remote) {
                    (Pick::Local, _, _) | (Pick::Both, Some(_), None) => {}
                    (Pick::Remote, _, None) => {
                        next.remove(path);
                    }
                    (Pick::Remote, _, Some(rr)) | (Pick::Both, None, Some(rr)) => {
                        next.insert(path.clone(), de_nube(rr));
                    }
                    (Pick::Both, Some(_), Some(rr)) => {
                        let copia = copy_name(path, next);
                        next.insert(copia, de_nube(rr));
                    }
                    (Pick::Both, None, None) => {}
                }
            }
        }
    }
    Ok(())
}

/// `cap/fig.png` -> `cap/fig (otro equipo).png` (o `… (otro equipo 2).png` si ya existe).
pub(crate) fn copy_name(path: &str, work: &Work) -> String {
    let (carpeta, nombre) = match path.rfind('/') {
        Some(i) => (&path[..=i], &path[i + 1..]),
        None => ("", path),
    };
    let (raiz, ext) = match nombre.rfind('.') {
        Some(i) if i > 0 => (&nombre[..i], &nombre[i..]),
        _ => (nombre, ""),
    };
    let ocupado = |c: &str| work.keys().any(|k| k.eq_ignore_ascii_case(c) || k.starts_with(&format!("{c}/")));
    let mut n = 1;
    loop {
        let sufijo = if n == 1 { " (otro equipo)".to_string() } else { format!(" (otro equipo {n})") };
        let c = format!("{carpeta}{raiz}{sufijo}{ext}");
        if !ocupado(&c) {
            return c;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombre_de_la_copia() {
        let mut w = Work::new();
        assert_eq!(copy_name("cap/fig.png", &w), "cap/fig (otro equipo).png");
        assert_eq!(copy_name("Makefile", &w), "Makefile (otro equipo)");
        w.insert("fig (otro equipo).png".into(), mem(vec![1]));
        assert_eq!(copy_name("fig.png", &w), "fig (otro equipo 2).png");
    }

    #[test]
    fn claves_de_commits() {
        let p = "tinta/proyectos/x/";
        assert_eq!(commit_id_of_key(p, "tinta/proyectos/x/123-a-b.json"), Some("123-a-b"));
        assert_eq!(commit_id_of_key(p, "tinta/proyectos/x/borrado.json"), None);
        assert_eq!(commit_id_of_key(p, "tinta/proyectos/x/otra.txt"), None);
        assert_eq!(commit_id_of_key(p, "tinta/proyectos/x/sub/1.json"), None);
    }
}
