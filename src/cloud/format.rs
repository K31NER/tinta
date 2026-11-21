//! Formato de los datos en la nube, estado local por proyecto e instantánea del proyecto.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use super::util::sha256_hex;
use crate::paths::validate_rel_path;
use crate::projects::INTERNAL_DIR;

pub const PREFIX: &str = "tinta/";

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct FileRef {
    pub sha256: String,
    pub size: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    pub name: String,
    pub device: String,
    pub device_name: String,
    /// Segundos UNIX.
    pub time: u64,
    pub files: BTreeMap<String, FileRef>,
    /// Último PDF compilado (para verlo sin compilar). No es un archivo del proyecto: no se
    /// escribe al traer cambios ni cuenta para conflictos. Los commits antiguos no lo llevan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf: Option<PdfRef>,
}

/// PDF compilado que lleva un commit: `path` es solo el nombre (`<principal>.pdf`) y el
/// contenido es el objeto `tinta/objetos/<sha256>`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct PdfRef {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Deleted {
    pub time: u64,
    pub device: String,
    pub device_name: String,
    pub last_commit: Option<String>,
}

/// `tinta/formato.json`: `{"version": N}`. Esta versión de Tinta escribe y entiende la 1.
pub const FORMAT_KEY: &str = "tinta/formato.json";
pub const FORMAT_VERSION: u64 = 1;

pub fn object_key(sha: &str) -> String {
    format!("{PREFIX}objetos/{sha}")
}

pub fn commit_key(project: &str, id: &str) -> String {
    format!("{PREFIX}proyectos/{project}/{id}.json")
}

pub fn deleted_key(project: &str) -> String {
    format!("{PREFIX}proyectos/{project}/borrado.json")
}

/// `<time en 10 dígitos>-<dispositivo>-<8 hex del hash de los archivos>`.
pub fn new_commit_id(time: u64, device: &str, files: &BTreeMap<String, FileRef>) -> String {
    let json = serde_json::to_vec(files).unwrap_or_default();
    format!("{time:010}-{device}-{}", &sha256_hex(&json)[..8])
}

fn is_sha(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Rechaza rutas peligrosas o huellas mal formadas (los commits vienen de la nube).
pub fn validate_commit(c: &Commit) -> Result<()> {
    let id_ok = |s: &str| !s.is_empty() && s.len() <= 80 && s.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-');
    if !id_ok(&c.id) || !c.parents.iter().all(|p| id_ok(p)) {
        bail!("El commit tiene un identificador no válido");
    }
    let mut minusculas = HashSet::new();
    for ruta in c.files.keys() {
        if !minusculas.insert(ruta.to_lowercase()) {
            bail!("El commit tiene rutas que solo se distinguen por mayúsculas: «{ruta}»");
        }
        for (i, _) in ruta.match_indices('/') {
            if c.files.contains_key(&ruta[..i]) {
                bail!("El commit tiene «{}» como archivo y como carpeta", &ruta[..i]);
            }
        }
    }
    for (ruta, f) in &c.files {
        if validate_rel_path(ruta).is_err() || ruta.split('/').any(|p| p.starts_with('.')) {
            bail!("El commit contiene una ruta no válida: «{ruta}»");
        }
        if !is_sha(&f.sha256) {
            bail!("El commit contiene una huella no válida para «{ruta}»");
        }
    }
    if let Some(p) = &c.pdf {
        if !pdf_name_ok(&p.path) {
            bail!("El commit lleva un PDF con un nombre no válido: «{}»", p.path);
        }
        if !is_sha(&p.sha256) {
            bail!("El commit lleva un PDF con una huella no válida");
        }
    }
    Ok(())
}

/// Nombre admitido para el PDF de un commit: un solo componente, no oculto, que acaba en `.pdf`.
pub fn pdf_name_ok(name: &str) -> bool {
    name.ends_with(".pdf") && !name.starts_with('.') && !name.contains('/') && validate_rel_path(name).is_ok()
}

/// Commits que ningún otro commit del conjunto tiene como padre, ordenados por `time` (y `id`).
pub fn heads(commits: &[Commit]) -> Vec<&Commit> {
    let padres: HashSet<&str> = commits.iter().flat_map(|c| c.parents.iter().map(String::as_str)).collect();
    let mut v: Vec<&Commit> = commits.iter().filter(|c| !padres.contains(c.id.as_str())).collect();
    v.sort_by(|a, b| a.time.cmp(&b.time).then_with(|| a.id.cmp(&b.id)));
    v
}

fn by_id(commits: &[Commit]) -> HashMap<&str, &Commit> {
    commits.iter().map(|c| (c.id.as_str(), c)).collect()
}

/// Ids que son `id` o ancestros suyos dentro de `por_id`.
fn ancestors(por_id: &HashMap<&str, &Commit>, id: &str) -> HashSet<String> {
    let mut vistos = HashSet::new();
    let mut pila = vec![id.to_string()];
    while let Some(x) = pila.pop() {
        if !vistos.insert(x.clone()) {
            continue;
        }
        if let Some(c) = por_id.get(x.as_str()) {
            pila.extend(c.parents.iter().cloned());
        }
    }
    vistos
}

fn common_ancestor_in<'a>(por_id: &HashMap<&str, &'a Commit>, a: &str, b: &str) -> Option<&'a Commit> {
    let (sa, sb) = (ancestors(por_id, a), ancestors(por_id, b));
    sa.intersection(&sb)
        .filter_map(|id| por_id.get(id.as_str()).copied())
        .max_by(|x, y| x.time.cmp(&y.time).then_with(|| x.id.cmp(&y.id)))
}

/// El ancestro común (o uno de los dos si es ancestro del otro) más reciente por `time`.
pub fn common_ancestor<'a>(commits: &'a [Commit], a: &str, b: &str) -> Option<&'a Commit> {
    common_ancestor_in(&by_id(commits), a, b)
}

/// Ids que se conservan: los `keep` más recientes, las cabezas, los ancestros comunes de
/// cada par de cabezas y los `protected` (bases de los destinos).
pub fn to_keep(commits: &[Commit], keep: usize, protected: &[String]) -> HashSet<String> {
    let mut out: HashSet<String> = protected.iter().cloned().collect();
    let mut orden: Vec<&Commit> = commits.iter().collect();
    orden.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.id.cmp(&a.id)));
    out.extend(orden.iter().take(keep).map(|c| c.id.clone()));
    let hs = heads(commits);
    out.extend(hs.iter().map(|c| c.id.clone()));
    let por_id = by_id(commits);
    for (i, a) in hs.iter().enumerate() {
        for b in &hs[i + 1..] {
            if let Some(c) = common_ancestor_in(&por_id, &a.id, &b.id) {
                out.insert(c.id.clone());
            }
        }
    }
    // Cierre: también las cadenas que unen cada elemento con las cabezas, para que el grafo
    // retenido siga conectado (mismas cabezas y mismos ancestros comunes tras limpiar).
    let mut hijos: HashMap<&str, Vec<&str>> = HashMap::new();
    for c in commits {
        for p in &c.parents {
            hijos.entry(p.as_str()).or_default().push(c.id.as_str());
        }
    }
    let mut desde_semillas: HashSet<String> = HashSet::new();
    let mut pila: Vec<&str> = out.iter().map(String::as_str).collect();
    while let Some(x) = pila.pop() {
        if desde_semillas.insert(x.to_string()) {
            pila.extend(hijos.get(x).into_iter().flatten().copied());
        }
    }
    let hacia_cabezas: HashSet<String> = hs.iter().flat_map(|h| ancestors(&por_id, &h.id)).collect();
    out.extend(desde_semillas.intersection(&hacia_cabezas).filter(|id| por_id.contains_key(id.as_str())).cloned());
    out
}

/// Estado local: `<proyecto>/.tinta/nube.json`.
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct LocalState {
    #[serde(default)]
    pub project_id: String,
    /// Destino -> commit base.
    #[serde(default)]
    pub bases: BTreeMap<String, String>,
    /// Archivos de la base del destino principal.
    #[serde(default)]
    pub base_files: BTreeMap<String, FileRef>,
    #[serde(default)]
    pub conflict: bool,
    #[serde(default)]
    pub unsynced_after_delete: bool,
    /// Huella del PDF compilado local en la última sincronización con el principal. Solo un
    /// PDF local distinto de este (recién compilado) sustituye al que ya lleva la nube; así dos
    /// equipos con PDF distintos no se los pisan en cada sincronización.
    #[serde(default)]
    pub last_pdf: Option<String>,
}

fn state_path(project: &Path) -> PathBuf {
    project.join(INTERNAL_DIR).join("nube.json")
}

/// Lee el estado. Si no existe devuelve uno nuevo (con `project_id` de 16 hex, sin guardarlo);
/// si está dañado o no se puede leer, falla para no bifurcar el proyecto en la nube.
pub fn load_state(project: &Path) -> Result<LocalState> {
    let mut s = match std::fs::read(state_path(project)) {
        Ok(b) => serde_json::from_slice::<LocalState>(&b)
            .map_err(|_| anyhow::anyhow!("El archivo nube.json del proyecto está dañado; revísalo o bórralo para empezar de nuevo"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => LocalState::default(),
        Err(e) => bail!("No se pudo leer el archivo nube.json del proyecto (dañado o inaccesible): {e}"),
    };
    if s.project_id.is_empty() {
        let mut b = [0u8; 8];
        getrandom::fill(&mut b).expect("el generador aleatorio del sistema no está disponible");
        s.project_id = super::util::hex(&b);
    }
    Ok(s)
}

/// Escribe `project/<dirs…>/<file>` de forma atómica (archivo temporal + renombrar). Crea las
/// carpetas internas que falten, pero nunca la del proyecto: si se renombró o se borró
/// mientras tanto, falla en vez de dejar una carpeta fantasma con solo `.tinta/` dentro.
fn write_internal(project: &Path, dirs: &[&str], file: &str, data: &[u8]) -> Result<()> {
    if !project.is_dir() {
        bail!("La carpeta del proyecto ya no existe (¿se renombró o se borró?)");
    }
    let mut dir = project.to_path_buf();
    for d in dirs {
        dir.push(d);
        // `create_dir` (no `create_dir_all`): si falta el padre (el proyecto), falla.
        match std::fs::create_dir(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    write_atomic(&dir.join(file), data)
}

/// Escribe de forma atómica (archivo temporal + renombrar). La carpeta ya existe.
fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let mut nombre = path.file_name().unwrap_or_default().to_os_string();
    nombre.push(".tmp");
    let tmp = path.with_file_name(nombre);
    std::fs::write(&tmp, data)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

pub fn save_state(project: &Path, s: &LocalState) -> Result<()> {
    write_internal(project, &[INTERNAL_DIR], "nube.json", &serde_json::to_vec_pretty(s)?)
}

fn base_dir(project: &Path) -> PathBuf {
    project.join(INTERNAL_DIR).join("nube").join("base")
}

pub fn save_base_text(project: &Path, sha: &str, data: &[u8]) -> Result<()> {
    if !is_sha(sha) {
        bail!("Huella no válida");
    }
    write_internal(project, &[INTERNAL_DIR, "nube", "base"], sha, data)
}

pub fn read_base_text(project: &Path, sha: &str) -> Option<Vec<u8>> {
    if !is_sha(sha) {
        return None;
    }
    std::fs::read(base_dir(project).join(sha)).ok()
}

/// Borra los textos base cuya huella no está en `keep`.
pub fn prune_base_texts(project: &Path, keep: &HashSet<String>) {
    let Ok(rd) = std::fs::read_dir(base_dir(project)) else { return };
    for e in rd.flatten() {
        if !keep.contains(e.file_name().to_string_lossy().as_ref()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Resultado de `scan`: archivos incluidos y rutas omitidas por tener un nombre no admitido.
pub struct Scan {
    pub files: BTreeMap<String, (FileRef, PathBuf)>,
    pub skipped: Vec<String>,
}

/// Instantánea del proyecto: ruta relativa (con `/`) -> (huella, ruta en disco). Excluye
/// ocultos y no sigue enlaces simbólicos. Los archivos o carpetas cuyo nombre no supera
/// `validate_rel_path` no se respaldan y se listan en `skipped`.
pub fn scan(project: &Path) -> Result<Scan> {
    let mut out = Scan { files: BTreeMap::new(), skipped: Vec::new() };
    scan_dir(project, "", &mut out)?;
    Ok(out)
}

fn scan_dir(dir: &Path, rel: &str, out: &mut Scan) -> Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let ruta = if rel.is_empty() { name } else { format!("{rel}/{name}") };
        let path = e.path();
        let meta = std::fs::symlink_metadata(&path)?;
        if !meta.is_dir() && !meta.is_file() {
            continue;
        }
        if validate_rel_path(&ruta).is_err() {
            tracing::warn!("Respaldo en la nube: se omite «{ruta}» por tener un nombre no admitido");
            out.skipped.push(ruta);
        } else if meta.is_dir() {
            scan_dir(&path, &ruta, out)?;
        } else {
            let data = std::fs::read(&path)?;
            out.files.insert(ruta, (FileRef { sha256: sha256_hex(&data), size: data.len() as u64 }, path));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(id: &str, parents: &[&str], time: u64) -> Commit {
        Commit {
            id: id.into(),
            parents: parents.iter().map(|s| s.to_string()).collect(),
            name: "p".into(),
            device: "d".into(),
            device_name: "D".into(),
            time,
            files: BTreeMap::new(),
            pdf: None,
        }
    }

    #[test]
    fn scan_excluye_ocultos_y_tinta() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        for (r, c) in [("main.tex", "hola"), ("fig/a.png", "xyz"), (".tinta/build/x.pdf", "pdf"), (".git/HEAD", "ref")] {
            let f = p.join(r);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, c).unwrap();
        }
        let s = scan(p).unwrap().files;
        assert_eq!(s.keys().collect::<Vec<_>>(), ["fig/a.png", "main.tex"]);
        let (r, ruta) = &s["main.tex"];
        assert_eq!(r.sha256, sha256_hex(b"hola"));
        assert_eq!(r.size, 4);
        assert_eq!(ruta, &p.join("main.tex"));
    }

    #[test]
    fn scan_informa_de_los_archivos_omitidos() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        for r in ["main.tex", "Q&A.tex", "notas#1/x.tex"] {
            let f = p.join(r);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "x").unwrap();
        }
        let s = scan(p).unwrap();
        assert_eq!(s.files.keys().collect::<Vec<_>>(), ["main.tex"]);
        let mut o = s.skipped.clone();
        o.sort();
        assert_eq!(o, ["Q&A.tex", "notas#1"]);
    }

    #[test]
    fn load_state_distingue_ausente_de_danado() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        assert!(load_state(p).is_ok());
        std::fs::create_dir_all(p.join(INTERNAL_DIR)).unwrap();
        std::fs::write(state_path(p), b"{no es json").unwrap();
        let e = load_state(p).err().expect("debe fallar").to_string();
        assert!(e.contains("dañado"), "{e}");
        assert_eq!(std::fs::read(state_path(p)).unwrap(), b"{no es json");
        // Otro error de E/S (nube.json es una carpeta) tampoco se toma por ausente.
        std::fs::remove_file(state_path(p)).unwrap();
        std::fs::create_dir(state_path(p)).unwrap();
        assert!(load_state(p).is_err());
    }

    #[test]
    fn guardar_estado_no_crea_la_carpeta_del_proyecto() {
        // Un proyecto renombrado o borrado durante la sincronización: escribir su estado no
        // debe dejar una carpeta fantasma con `.tinta/` dentro.
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("ya no está");
        assert!(save_state(&p, &LocalState::default()).is_err());
        assert!(save_base_text(&p, &sha256_hex(b"t"), b"t").is_err());
        assert!(!p.exists());
        // Si la carpeta existe, se crean las carpetas internas que falten.
        std::fs::create_dir(&p).unwrap();
        save_base_text(&p, &sha256_hex(b"t"), b"t").unwrap();
        save_state(&p, &LocalState::default()).unwrap();
        assert!(state_path(&p).exists());
    }

    #[test]
    fn validate_commit_rechaza_rutas_peligrosas() {
        let sha = "a".repeat(64);
        let con = |ruta: &str, sha: &str| {
            let mut c = commit("x", &[], 1);
            c.files.insert(ruta.into(), FileRef { sha256: sha.into(), size: 1 });
            validate_commit(&c)
        };
        for r in ["../x", "C:/x", "/x", ".tinta/x", "a/../../b", "a\\b"] {
            assert!(con(r, &sha).is_err(), "{r}");
        }
        assert!(con("cap/intro.tex", &sha).is_ok());
        assert!(con("cap/intro.tex", "abc").is_err());
        assert!(con("cap/intro.tex", &"G".repeat(64)).is_err());
    }

    #[test]
    fn commit_sin_pdf_sigue_siendo_valido() {
        let sha = "a".repeat(64);
        let viejo = format!(
            r#"{{"id":"0000000001-pc-abcdef01","parents":[],"name":"tesis","device":"pc","device_name":"PC","time":1,"files":{{"main.tex":{{"sha256":"{sha}","size":3}}}}}}"#
        );
        let c: Commit = serde_json::from_str(&viejo).unwrap();
        assert!(c.pdf.is_none());
        assert!(validate_commit(&c).is_ok());
        // Sin PDF no se escribe el campo: los clientes antiguos leen igual el commit.
        assert!(!serde_json::to_string(&c).unwrap().contains("pdf"));
        let mut con = c.clone();
        con.pdf = Some(PdfRef { path: "main.pdf".into(), sha256: sha.clone(), size: 9 });
        let ida_y_vuelta: Commit = serde_json::from_str(&serde_json::to_string(&con).unwrap()).unwrap();
        assert_eq!(ida_y_vuelta.pdf, con.pdf);
        assert!(validate_commit(&ida_y_vuelta).is_ok());
    }

    #[test]
    fn validate_commit_rechaza_pdf_con_ruta() {
        let sha = "a".repeat(64);
        let con = |path: &str, sha: &str| {
            let mut c = commit("x", &[], 1);
            c.pdf = Some(PdfRef { path: path.into(), sha256: sha.into(), size: 1 });
            validate_commit(&c)
        };
        for p in ["../x.pdf", "a/b.pdf", "x.txt", ".x.pdf", "a\\b.pdf", "C:x.pdf", "", ".pdf"] {
            assert!(con(p, &sha).is_err(), "{p:?}");
        }
        assert!(con("main.pdf", &sha).is_ok());
        assert!(con("Tesis final.pdf", &sha).is_ok());
        assert!(con("main.pdf", "abc").is_err());
    }

    #[test]
    fn heads_y_ancestro_comun() {
        let cs = vec![
            commit("A", &[], 1),
            commit("B", &["A"], 2),
            commit("C", &["A"], 3),
            commit("D", &["B", "C"], 4),
            commit("E", &["A"], 5),
        ];
        let ids: Vec<&str> = heads(&cs).iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["D", "E"]);
        assert_eq!(common_ancestor(&cs, "D", "E").unwrap().id, "A");
        assert_eq!(common_ancestor(&cs, "B", "C").unwrap().id, "A");
        assert_eq!(common_ancestor(&cs, "B", "D").unwrap().id, "B");
        assert!(common_ancestor(&cs, "B", "Z").is_none());
    }

    #[test]
    fn to_keep_protege_ancestros_de_cabezas() {
        let mut cs = vec![commit("c01", &[], 1)];
        for i in 2..=25u64 {
            let padre = format!("c{:02}", i - 1);
            cs.push(commit(&format!("c{i:02}"), &[padre.as_str()], i));
        }
        cs.push(commit("rama", &["c02"], 3));
        let k = to_keep(&cs, 20, &[]);
        assert!(k.contains("c02"));
        assert!(k.contains("rama") && k.contains("c25"));
        // Conserva la cadena entre el punto de bifurcación y las cabezas; solo cae lo anterior.
        assert!(!k.contains("c01") && k.contains("c03"));
        assert!(to_keep(&cs, 20, &["c01".to_string()]).contains("c01"));
    }

    fn lineal(n: u64) -> Vec<Commit> {
        let mut cs = vec![commit("c01", &[], 1)];
        for i in 2..=n {
            let padre = format!("c{:02}", i - 1);
            cs.push(commit(&format!("c{i:02}"), &[padre.as_str()], i));
        }
        cs
    }

    fn retenidos(cs: &[Commit], k: &HashSet<String>) -> Vec<Commit> {
        cs.iter().filter(|c| k.contains(&c.id)).cloned().collect()
    }

    fn ids_heads(cs: &[Commit]) -> Vec<String> {
        heads(cs).iter().map(|c| c.id.clone()).collect()
    }

    #[test]
    fn to_keep_mantiene_el_grafo_conectado() {
        let cs = lineal(25);
        let k = to_keep(&cs, 20, &["c03".to_string()]);
        let r = retenidos(&cs, &k);
        assert_eq!(ids_heads(&r), ids_heads(&cs));
        assert_eq!(common_ancestor(&r, "c25", "c03").unwrap().id, "c03");
        assert!(k.contains("c04"));
    }

    #[test]
    fn to_keep_es_idempotente_en_grafo_con_rama() {
        let mut cs = lineal(25);
        cs.push(commit("rama", &["c02"], 3));
        let k = to_keep(&cs, 20, &[]);
        let r = retenidos(&cs, &k);
        assert_eq!(ids_heads(&r), ids_heads(&cs));
        let k2 = to_keep(&r, 20, &[]);
        assert!(r.iter().all(|c| k2.contains(&c.id)));
        assert!(k2.contains("c02"));
        assert_eq!(common_ancestor(&r, "c25", "rama").unwrap().id, "c02");
    }

    #[test]
    fn validate_commit_valida_ids_mayusculas_y_conflictos_de_ruta() {
        let sha = "a".repeat(64);
        let mut base = commit("0000000001-dev-abcdef01", &["0000000000-dev-abcdef01"], 1);
        base.files.insert("a.tex".into(), FileRef { sha256: sha.clone(), size: 1 });
        assert!(validate_commit(&base).is_ok());
        for id in ["", "../x", "A/B", "a b", &"a".repeat(81)] {
            let mut c = base.clone();
            c.id = id.into();
            assert!(validate_commit(&c).is_err(), "id {id:?}");
            let mut c = base.clone();
            c.parents = vec![id.into()];
            assert!(validate_commit(&c).is_err(), "padre {id:?}");
        }
        let mut c = base.clone();
        c.files.insert("A.tex".into(), FileRef { sha256: sha.clone(), size: 1 });
        assert!(validate_commit(&c).is_err(), "mayúsculas");
        let mut c = base.clone();
        c.files.insert("a.tex/b".into(), FileRef { sha256: sha, size: 1 });
        assert!(validate_commit(&c).is_err(), "archivo y carpeta");
    }

    #[test]
    fn new_commit_id_es_ordenable() {
        let f = BTreeMap::new();
        let a = new_commit_id(999_999_999, "dev", &f);
        let b = new_commit_id(1_000_000_000, "dev", &f);
        assert!(a < b);
        assert_eq!(a.len(), 10 + 1 + 3 + 1 + 8);
    }

    #[test]
    fn estado_y_textos_base_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        let s = load_state(p).unwrap();
        assert_eq!(s.project_id.len(), 16);
        assert!(!state_path(p).exists());
        let mut s2 = s.clone();
        s2.bases.insert("d1".into(), "c1".into());
        save_state(p, &s2).unwrap();
        let l = load_state(p).unwrap();
        assert_eq!(l.project_id, s.project_id);
        assert_eq!(l.bases["d1"], "c1");
        let sha = sha256_hex(b"t");
        let otro = sha256_hex(b"u");
        save_base_text(p, &sha, b"t").unwrap();
        save_base_text(p, &otro, b"u").unwrap();
        assert_eq!(read_base_text(p, &sha).unwrap(), b"t");
        prune_base_texts(p, &HashSet::from([sha.clone()]));
        assert!(read_base_text(p, &otro).is_none());
        assert!(read_base_text(p, &sha).is_some());
        assert!(read_base_text(p, "../x").is_none());
    }
}
