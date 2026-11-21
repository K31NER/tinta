//! Motor en modo visor (teléfono): solo baja la cabeza más reciente del destino principal,
//! escribe su PDF y nunca escribe nada en la nube.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use tinta::cloud::engine::{sync_project, view_download, view_sync, Ctx, Outcome, Target};
use tinta::cloud::format::{self, Commit, FileRef, PdfRef};
use tinta::cloud::util::sha256_hex;
use tinta::cloud::{Backend, BoxFut, MemBackend};

/// Backend que solo deja leer: cualquier escritura o borrado es un fallo de la prueba.
struct SoloLectura(Arc<MemBackend>);

impl Backend for SoloLectura {
    fn put<'a>(&'a self, key: &'a str, _data: Vec<u8>) -> BoxFut<'a, ()> {
        panic!("el visor intentó escribir «{key}» en la nube")
    }
    fn get<'a>(&'a self, key: &'a str) -> BoxFut<'a, Option<Vec<u8>>> {
        self.0.get(key)
    }
    fn exists<'a>(&'a self, key: &'a str) -> BoxFut<'a, bool> {
        self.0.exists(key)
    }
    fn list<'a>(&'a self, prefix: &'a str) -> BoxFut<'a, Vec<String>> {
        self.0.list(prefix)
    }
    fn delete<'a>(&'a self, key: &'a str) -> BoxFut<'a, ()> {
        panic!("el visor intentó borrar «{key}» de la nube")
    }
}

const PID: &str = "00112233aabbccdd";

fn pdf(v: &str) -> Vec<u8> {
    format!("%PDF-1.5\n{v}\n%%EOF\n").into_bytes()
}

/// Sube a `b` los objetos y el commit `id` (hora `time`) con esos archivos y PDF.
async fn commit(b: &MemBackend, id: &str, time: u64, parents: &[&str], files: &[(&str, &[u8])], pdf: Option<&[u8]>) -> Commit {
    let mut refs = BTreeMap::new();
    for (p, d) in files {
        let sha = sha256_hex(d);
        b.put(&format::object_key(&sha), d.to_vec()).await.unwrap();
        refs.insert(p.to_string(), FileRef { sha256: sha, size: d.len() as u64 });
    }
    let pdf = match pdf {
        Some(d) => {
            let sha = sha256_hex(d);
            b.put(&format::object_key(&sha), d.to_vec()).await.unwrap();
            Some(PdfRef { path: "main.pdf".into(), sha256: sha, size: d.len() as u64 })
        }
        None => None,
    };
    let c = Commit {
        id: id.into(),
        parents: parents.iter().map(|p| p.to_string()).collect(),
        name: "tesis".into(),
        device: "pc".into(),
        device_name: "PC".into(),
        time,
        files: refs,
        pdf,
    };
    b.put(&format::commit_key(PID, id), serde_json::to_vec(&c).unwrap()).await.unwrap();
    c
}

/// El teléfono: su carpeta de proyectos y el proyecto «tesis» ya enlazado con `PID`.
struct Telefono {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl Telefono {
    fn new() -> Self {
        let t = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(t.path()).unwrap();
        let dir = root.join("tesis");
        std::fs::create_dir(&dir).unwrap();
        let st = format::LocalState { project_id: PID.into(), ..Default::default() };
        format::save_state(&dir, &st).unwrap();
        Self { _tmp: t, root }
    }
    fn dir(&self) -> PathBuf {
        self.root.join("tesis")
    }
    fn leer(&self, rel: &str) -> Option<Vec<u8>> {
        std::fs::read(self.dir().join(rel)).ok()
    }
    fn pdf(&self) -> Option<Vec<u8>> {
        std::fs::read(tinta::compile::build_dir(&self.dir()).join("main.pdf")).ok()
    }
    /// Archivos del proyecto (sin `.tinta/`).
    fn archivos(&self) -> Vec<String> {
        format::scan(&self.dir()).unwrap().files.into_keys().collect()
    }
}

fn destino(b: &Arc<MemBackend>) -> Vec<Target> {
    vec![Target { id: "principal".into(), backend: Arc::new(SoloLectura(b.clone())) }]
}

fn ctx(t: &[Target]) -> Ctx<'_> {
    Ctx { targets: t, sync: true, device: "cel", device_name: "Celular" }
}

#[tokio::test]
async fn baja_los_archivos_y_el_pdf_de_la_cabeza() {
    let b = MemBackend::new();
    commit(&b, "0000000100-pc-aaaaaaaa", 100, &[], &[("main.tex", b"hola"), ("cap/uno.tex", b"uno")], Some(&pdf("v1"))).await;
    let tel = Telefono::new();
    let t = destino(&b);
    let rep = view_sync(&tel.dir(), "tesis", &ctx(&t)).await;
    assert_eq!(rep.outcome, Outcome::Pulled { files: 2 });
    assert!(!rep.several_heads);
    assert_eq!(tel.leer("main.tex").unwrap(), b"hola");
    assert_eq!(tel.leer("cap/uno.tex").unwrap(), b"uno");
    assert_eq!(tel.pdf().unwrap(), pdf("v1"));
    let st = format::load_state(&tel.dir()).unwrap();
    assert_eq!(st.project_id, PID);
    assert_eq!(st.bases.get("principal").map(String::as_str), Some("0000000100-pc-aaaaaaaa"));
    assert_eq!(st.base_files.len(), 2);
}

#[tokio::test]
async fn la_segunda_vez_esta_al_dia_y_no_cambia_nada() {
    let b = MemBackend::new();
    commit(&b, "0000000100-pc-aaaaaaaa", 100, &[], &[("main.tex", b"hola")], Some(&pdf("v1"))).await;
    let tel = Telefono::new();
    let t = destino(&b);
    view_sync(&tel.dir(), "tesis", &ctx(&t)).await;
    let antes = b.keys();
    assert_eq!(view_sync(&tel.dir(), "tesis", &ctx(&t)).await.outcome, Outcome::UpToDate);
    assert_eq!(tel.archivos(), vec!["main.tex".to_string()]);
    // Si el PDF desaparece, se vuelve a poner aunque esté al día.
    std::fs::remove_file(tinta::compile::build_dir(&tel.dir()).join("main.pdf")).unwrap();
    assert_eq!(view_sync(&tel.dir(), "tesis", &ctx(&t)).await.outcome, Outcome::UpToDate);
    assert_eq!(tel.pdf().unwrap(), pdf("v1"));
    assert_eq!(b.keys(), antes);
}

#[tokio::test]
async fn lo_borrado_en_la_cabeza_nueva_se_borra_aqui() {
    let b = MemBackend::new();
    commit(&b, "0000000100-pc-aaaaaaaa", 100, &[], &[("main.tex", b"hola"), ("cap/viejo.tex", b"x")], Some(&pdf("v1"))).await;
    let tel = Telefono::new();
    let t = destino(&b);
    view_sync(&tel.dir(), "tesis", &ctx(&t)).await;
    commit(&b, "0000000200-pc-bbbbbbbb", 200, &["0000000100-pc-aaaaaaaa"], &[("main.tex", b"adios")], None).await;
    assert_eq!(view_sync(&tel.dir(), "tesis", &ctx(&t)).await.outcome, Outcome::Pulled { files: 2 });
    assert_eq!(tel.archivos(), vec!["main.tex".to_string()]);
    assert_eq!(tel.leer("main.tex").unwrap(), b"adios");
    assert!(!tel.dir().join("cap").exists(), "la carpeta vacía también se quita");
    // La cabeza nueva no lleva PDF: el viejo no se queda.
    assert!(tel.pdf().is_none());
    // `.tinta/` sigue ahí.
    assert!(tel.dir().join(".tinta/nube.json").is_file());
}

#[tokio::test]
async fn con_varias_cabezas_muestra_la_mas_reciente_y_avisa() {
    let b = MemBackend::new();
    commit(&b, "0000000100-pc-aaaaaaaa", 100, &[], &[("main.tex", b"base")], None).await;
    commit(&b, "0000000300-pc-cccccccc", 300, &["0000000100-pc-aaaaaaaa"], &[("main.tex", b"nueva")], Some(&pdf("nueva"))).await;
    commit(&b, "0000000200-portatil-bbbbbbbb", 200, &["0000000100-pc-aaaaaaaa"], &[("main.tex", b"vieja")], None).await;
    let tel = Telefono::new();
    let t = destino(&b);
    let rep = view_sync(&tel.dir(), "tesis", &ctx(&t)).await;
    assert_eq!(rep.outcome, Outcome::Pulled { files: 1 });
    assert!(rep.several_heads);
    assert_eq!(tel.leer("main.tex").unwrap(), b"nueva");
    assert_eq!(tel.pdf().unwrap(), pdf("nueva"));
    let rep = view_sync(&tel.dir(), "tesis", &ctx(&t)).await;
    assert_eq!(rep.outcome, Outcome::UpToDate);
    assert!(rep.several_heads);
}

#[tokio::test]
async fn borrado_en_la_nube_quita_la_carpeta() {
    let b = MemBackend::new();
    commit(&b, "0000000100-pc-aaaaaaaa", 100, &[], &[("main.tex", b"hola")], None).await;
    let tel = Telefono::new();
    let t = destino(&b);
    view_sync(&tel.dir(), "tesis", &ctx(&t)).await;
    let marca = format::Deleted { time: 300, device: "pc".into(), device_name: "PC".into(), last_commit: None };
    b.put(&format::deleted_key(PID), serde_json::to_vec(&marca).unwrap()).await.unwrap();
    let rep = view_sync(&tel.dir(), "tesis", &ctx(&t)).await;
    assert_eq!(rep.outcome, Outcome::DeletedElsewhere { moved_to_trash: true, by: "PC".into() });
    assert!(!tel.dir().exists());
}

#[tokio::test]
async fn un_commit_no_valido_no_escribe_nada() {
    let b = MemBackend::new();
    commit(&b, "0000000100-pc-aaaaaaaa", 100, &[], &[("../x", b"malo"), ("main.tex", b"hola")], None).await;
    let tel = Telefono::new();
    let t = destino(&b);
    let rep = view_sync(&tel.dir(), "tesis", &ctx(&t)).await;
    assert!(matches!(rep.outcome, Outcome::Error { .. }), "{:?}", rep.outcome);
    assert!(tel.archivos().is_empty());
    assert!(!tel.root.join("x").exists());
    assert!(format::load_state(&tel.dir()).unwrap().bases.is_empty());
}

#[tokio::test]
async fn sin_el_objeto_del_pdf_no_hay_pdf_pero_no_falla() {
    let b = MemBackend::new();
    let c = commit(&b, "0000000100-pc-aaaaaaaa", 100, &[], &[("main.tex", b"hola")], Some(&pdf("v1"))).await;
    b.delete(&format::object_key(&c.pdf.unwrap().sha256)).await.unwrap();
    let tel = Telefono::new();
    let t = destino(&b);
    assert_eq!(view_sync(&tel.dir(), "tesis", &ctx(&t)).await.outcome, Outcome::Pulled { files: 1 });
    assert_eq!(tel.leer("main.tex").unwrap(), b"hola");
    assert!(tel.pdf().is_none());
}

#[tokio::test]
async fn un_formato_mas_nuevo_no_escribe_nada() {
    let b = MemBackend::new();
    commit(&b, "0000000100-pc-aaaaaaaa", 100, &[], &[("main.tex", b"hola")], None).await;
    b.put(format::FORMAT_KEY, br#"{"version":2}"#.to_vec()).await.unwrap();
    let tel = Telefono::new();
    let t = destino(&b);
    let rep = view_sync(&tel.dir(), "tesis", &ctx(&t)).await;
    match rep.outcome {
        Outcome::Error { message } => assert!(message.contains("formato más nuevo"), "{message}"),
        o => panic!("{o:?}"),
    }
    assert!(tel.archivos().is_empty());
}

#[tokio::test]
async fn bajar_en_modo_visor_crea_la_carpeta_desde_un_respaldo_real() {
    let b = MemBackend::new();
    // Un equipo de escritorio respalda de verdad (con su PDF compilado).
    let pc = tempfile::tempdir().unwrap();
    let pc_root = dunce::canonicalize(pc.path()).unwrap();
    let pc_dir = pc_root.join("tesis");
    std::fs::create_dir_all(pc_dir.join(".tinta/build")).unwrap();
    std::fs::write(pc_dir.join("main.tex"), "\\documentclass{article}\n").unwrap();
    std::fs::write(pc_dir.join(".tinta/build/main.pdf"), pdf("pc")).unwrap();
    let escritorio = vec![Target { id: "principal".into(), backend: b.clone() }];
    let pc_ctx = Ctx { targets: &escritorio, sync: true, device: "pc", device_name: "PC" };
    assert!(matches!(sync_project(&pc_dir, "tesis", &pc_ctx).await.outcome, Outcome::Uploaded { .. }));
    let pid = format::load_state(&pc_dir).unwrap().project_id;

    let tel = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(tel.path()).unwrap();
    std::fs::create_dir(root.join("tesis")).unwrap();
    let t = destino(&b);
    let antes = b.keys();
    // «tesis» ya existe: se baja como «tesis (2)».
    let nombre = view_download(&root, &pid, &ctx(&t)).await.unwrap();
    assert_eq!(nombre, "tesis (2)");
    let dir = root.join(&nombre);
    assert_eq!(std::fs::read_to_string(dir.join("main.tex")).unwrap(), "\\documentclass{article}\n");
    assert_eq!(std::fs::read(tinta::compile::build_dir(&dir).join("main.pdf")).unwrap(), pdf("pc"));
    assert_eq!(format::load_state(&dir).unwrap().project_id, pid);
    assert_eq!(b.keys(), antes);
    // Un proyecto que no está en la nube no deja carpeta.
    assert!(view_download(&root, "ffffffffffffffff", &ctx(&t)).await.is_err());
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 2);
}
