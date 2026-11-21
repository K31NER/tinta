//! Motor de respaldo y sincronización: dos (o tres) equipos con carpetas temporales y un
//! almacenamiento en memoria compartido.

use std::path::PathBuf;
use std::sync::Arc;

use tinta::cloud::engine::{
    conflicts, download, list_remote, mark_deleted, resolve, sync_project, Ctx, FileConflict, Outcome, Resolution, Target,
};
use tinta::cloud::format::{self, Commit, FileRef};
use tinta::cloud::merge::Pick;
use tinta::cloud::util::sha256_hex;
use tinta::cloud::{Backend, MemBackend};

const DIEZ: &str = "uno\ndos\ntres\ncuatro\ncinco\nseis\nsiete\nocho\nnueve\ndiez\n";

/// Un equipo: su carpeta de proyectos y su identificador.
struct Equipo {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    device: &'static str,
    nombre: &'static str,
}

impl Equipo {
    fn new(device: &'static str, nombre: &'static str) -> Self {
        let t = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(t.path()).unwrap();
        Self { _tmp: t, root, device, nombre }
    }
    fn dir(&self) -> PathBuf {
        self.root.join("tesis")
    }
    fn ctx<'a>(&'a self, t: &'a [Target]) -> Ctx<'a> {
        Ctx { targets: t, sync: true, device: self.device, device_name: self.nombre }
    }
    fn sin_sync<'a>(&'a self, t: &'a [Target]) -> Ctx<'a> {
        Ctx { targets: t, sync: false, device: self.device, device_name: self.nombre }
    }
    fn escribir(&self, rel: &str, data: impl AsRef<[u8]>) {
        let f = self.dir().join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, data).unwrap();
    }
    fn leer(&self, rel: &str) -> String {
        std::fs::read_to_string(self.dir().join(rel)).unwrap()
    }
    async fn sync(&self, t: &[Target]) -> Outcome {
        sync_project(&self.dir(), "tesis", &self.ctx(t)).await.outcome
    }
    fn pid(&self) -> String {
        format::load_state(&self.dir()).unwrap().project_id
    }
    /// Descarga el proyecto de `otro` en este equipo (carpeta «tesis»).
    async fn bajar(&self, t: &[Target], otro: &Equipo) {
        let nombre = download(&self.root, &otro.pid(), &self.ctx(t)).await.unwrap();
        assert_eq!(nombre, "tesis");
    }
}

fn destino(b: &Arc<MemBackend>) -> Vec<Target> {
    vec![Target { id: "principal".into(), backend: b.clone() }]
}

fn cambiar_linea(texto: &str, n: usize, nueva: &str) -> String {
    texto.lines().enumerate().map(|(i, l)| format!("{}\n", if i + 1 == n { nueva } else { l })).collect()
}

async fn commits(b: &MemBackend, pid: &str) -> Vec<Commit> {
    let mut out = Vec::new();
    for k in b.keys() {
        if k.starts_with(&format!("tinta/proyectos/{pid}/")) && !k.ends_with("borrado.json") {
            out.push(serde_json::from_slice(&b.get(&k).await.unwrap().unwrap()).unwrap());
        }
    }
    out
}

fn objetos(b: &MemBackend) -> usize {
    b.keys().iter().filter(|k| k.starts_with("tinta/objetos/")).count()
}

/// pc con `main.tex` (diez líneas) respaldado, y cel con una copia descargada.
async fn pc_y_cel(b: &Arc<MemBackend>) -> (Equipo, Equipo) {
    let t = destino(b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    assert!(matches!(pc.sync(&t).await, Outcome::Uploaded { .. }));
    let cel = Equipo::new("cel", "Celular");
    cel.bajar(&t, &pc).await;
    assert_eq!(cel.leer("main.tex"), DIEZ);
    (pc, cel)
}

#[tokio::test]
async fn primer_respaldo_sube_objetos_y_un_commit() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir("fig.png", [0u8, 1, 2, 3, 255]);
    pc.escribir(".tinta/build/main.pdf", pdf("v1"));
    assert_eq!(pc.sync(&t).await, Outcome::Uploaded { files: 2 });
    let keys = b.keys();
    // Dos archivos y el PDF compilado (que va aparte, en `pdf`).
    assert_eq!(objetos(&b), 3);
    assert_eq!(commits(&b, &pc.pid()).await.len(), 1);
    assert_eq!(keys.len(), 5, "{keys:?}");
    assert!(keys.contains(&"tinta/formato.json".to_string()));
    assert!(keys.iter().all(|k| !k.contains(".tinta")));
    assert!(format::load_state(&pc.dir()).unwrap().bases.contains_key("principal"));
}

#[tokio::test]
async fn segundo_respaldo_sin_cambios_no_sube_nada() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.sync(&t).await;
    let n = b.keys().len();
    assert_eq!(pc.sync(&t).await, Outcome::UpToDate);
    assert_eq!(b.keys().len(), n);
}

#[tokio::test]
async fn cambio_de_una_coma_sube_solo_ese_archivo() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", "Hola mundo.\n");
    let figura: Vec<u8> = (0..1_000_000u32).map(|i| (i % 251) as u8).collect();
    pc.escribir("fig.png", &figura);
    pc.sync(&t).await;
    let n = b.keys().len();
    pc.escribir("main.tex", "Hola, mundo.\n");
    assert_eq!(pc.sync(&t).await, Outcome::Uploaded { files: 1 });
    assert_eq!(b.keys().len(), n + 2);
}

#[tokio::test]
async fn el_otro_equipo_recibe_los_cambios() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    let nuevo = cambiar_linea(DIEZ, 3, "TRES");
    pc.escribir("main.tex", &nuevo);
    pc.sync(&t).await;
    assert_eq!(cel.sync(&t).await, Outcome::Pulled { files: 1 });
    assert_eq!(cel.leer("main.tex"), nuevo);
    assert_eq!(cel.sync(&t).await, Outcome::UpToDate);
}

#[tokio::test]
async fn cambios_en_partes_distintas_se_unen_solos() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    pc.escribir("main.tex", cambiar_linea(DIEZ, 2, "DOS"));
    pc.sync(&t).await;
    cel.escribir("main.tex", cambiar_linea(DIEZ, 9, "NUEVE"));
    assert!(matches!(cel.sync(&t).await, Outcome::Uploaded { .. }));
    assert_eq!(pc.sync(&t).await, Outcome::Pulled { files: 1 });
    let ambos = cambiar_linea(&cambiar_linea(DIEZ, 2, "DOS"), 9, "NUEVE");
    assert_eq!(pc.leer("main.tex"), ambos);
    assert_eq!(cel.leer("main.tex"), ambos);
}

#[tokio::test]
async fn misma_linea_da_conflicto_y_no_toca_el_disco() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    pc.escribir("main.tex", cambiar_linea(DIEZ, 2, "DOS en pc"));
    pc.sync(&t).await;
    let antes = commits(&b, &pc.pid()).await.len();
    let mio = cambiar_linea(DIEZ, 2, "DOS en cel");
    cel.escribir("main.tex", &mio);
    assert_eq!(cel.sync(&t).await, Outcome::Conflict { files: vec!["main.tex".into()] });
    assert_eq!(cel.leer("main.tex"), mio);
    assert!(format::load_state(&cel.dir()).unwrap().conflict);
    assert_eq!(commits(&b, &pc.pid()).await.len(), antes);
    // Sigue en conflicto mientras no se resuelva, y sigue sin subir nada.
    assert!(matches!(cel.sync(&t).await, Outcome::Conflict { .. }));
    assert_eq!(commits(&b, &pc.pid()).await.len(), antes);
    // Ni aunque se desactive sincronizar.
    let r = sync_project(&cel.dir(), "tesis", &cel.sin_sync(&t)).await;
    assert!(matches!(r.outcome, Outcome::Conflict { .. }), "{:?}", r.outcome);
    assert_eq!(commits(&b, &pc.pid()).await.len(), antes);
}

#[tokio::test]
async fn resolver_aplica_y_sube() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    let de_pc = cambiar_linea(DIEZ, 2, "DOS en pc");
    pc.escribir("main.tex", &de_pc);
    pc.sync(&t).await;
    // cel respalda sin sincronizar: dos cabezas en la nube.
    cel.escribir("main.tex", cambiar_linea(DIEZ, 2, "DOS en cel"));
    let r = sync_project(&cel.dir(), "tesis", &cel.sin_sync(&t)).await;
    assert!(matches!(r.outcome, Outcome::Uploaded { .. }));
    assert_eq!(format::heads(&commits(&b, &pc.pid()).await).len(), 2);

    let ctx = cel.ctx(&t);
    let (vistos, _) = conflicts(&cel.dir(), &ctx).await.unwrap();
    assert_eq!(vistos.len(), 1);
    assert!(matches!(&vistos[0], FileConflict::Text { path, remote_device, .. } if path == "main.tex" && remote_device == "PC"));
    let res = [Resolution { path: "main.tex".into(), picks: vec![Pick::Remote], binary: None }];
    let out = resolve(&cel.dir(), "tesis", &ctx, &res, &vistos).await.unwrap();
    assert!(matches!(out, Outcome::Uploaded { .. }), "{out:?}");
    assert_eq!(cel.leer("main.tex"), de_pc);
    assert!(!format::load_state(&cel.dir()).unwrap().conflict);
    let cs = commits(&b, &pc.pid()).await;
    let hs = format::heads(&cs);
    assert_eq!(hs.len(), 1);
    assert_eq!(hs[0].parents.len(), 2);
    assert_eq!(pc.sync(&t).await, Outcome::UpToDate);
}

#[tokio::test]
async fn resolver_tras_un_cambio_en_disco_pide_confirmar() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    pc.escribir("main.tex", cambiar_linea(DIEZ, 2, "DOS en pc"));
    pc.sync(&t).await;
    let mio = cambiar_linea(DIEZ, 2, "DOS en cel");
    cel.escribir("main.tex", &mio);
    let ctx = cel.ctx(&t);
    let (vistos, _) = conflicts(&cel.dir(), &ctx).await.unwrap();
    assert_eq!(vistos.len(), 1);
    let editado = cambiar_linea(&mio, 7, "siete editado mientras tanto");
    cel.escribir("main.tex", &editado);
    let res = [Resolution { path: "main.tex".into(), picks: vec![Pick::Remote], binary: None }];
    let e = resolve(&cel.dir(), "tesis", &ctx, &res, &vistos).await.expect_err("debe fallar").to_string();
    assert!(e.contains("cambió"), "{e}");
    assert_eq!(cel.leer("main.tex"), editado);
}

#[tokio::test]
async fn dos_cabezas_se_unen() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir("otro.tex", DIEZ);
    pc.sync(&t).await;
    let cel = Equipo::new("cel", "Celular");
    cel.bajar(&t, &pc).await;
    // Suben a la vez desde la misma base: ninguno ve el cambio del otro.
    pc.escribir("main.tex", cambiar_linea(DIEZ, 1, "UNO"));
    cel.escribir("otro.tex", cambiar_linea(DIEZ, 10, "DIEZ"));
    assert!(matches!(sync_project(&pc.dir(), "tesis", &pc.sin_sync(&t)).await.outcome, Outcome::Uploaded { .. }));
    assert!(matches!(sync_project(&cel.dir(), "tesis", &cel.sin_sync(&t)).await.outcome, Outcome::Uploaded { .. }));
    assert_eq!(format::heads(&commits(&b, &pc.pid()).await).len(), 2);

    let port = Equipo::new("portatil", "Portátil");
    port.bajar(&t, &pc).await;
    assert_eq!(port.leer("main.tex"), cambiar_linea(DIEZ, 1, "UNO"));
    assert_eq!(port.leer("otro.tex"), cambiar_linea(DIEZ, 10, "DIEZ"));
    let cs = commits(&b, &pc.pid()).await;
    let hs = format::heads(&cs);
    assert_eq!(hs.len(), 1);
    assert_eq!(hs[0].parents.len(), 2);
    assert_eq!(port.sync(&t).await, Outcome::UpToDate);
    // Los otros dos reciben la unión sin conflicto.
    assert!(matches!(pc.sync(&t).await, Outcome::Pulled { .. }));
    assert_eq!(pc.leer("otro.tex"), cambiar_linea(DIEZ, 10, "DIEZ"));
}

#[tokio::test]
async fn manifiesto_con_ruta_peligrosa_no_escribe_nada() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.sync(&t).await;
    let pid = pc.pid();
    let base = commits(&b, &pid).await.remove(0);
    let sha = sha256_hex(b"malo");
    b.put(&format::object_key(&sha), b"malo".to_vec()).await.unwrap();
    let mut malo = base.clone();
    malo.id = "9999999999-malo-abcdef01".into();
    malo.parents = vec![base.id.clone()];
    malo.time = 9_999_999_999;
    malo.files.insert("../fuera.txt".into(), FileRef { sha256: sha, size: 4 });
    b.put(&format::commit_key(&pid, &malo.id), serde_json::to_vec(&malo).unwrap()).await.unwrap();
    pc.escribir("main.tex", cambiar_linea(DIEZ, 1, "UNO"));
    let n = b.keys().len();
    assert!(matches!(pc.sync(&t).await, Outcome::Error { .. }));
    assert!(!pc.root.join("fuera.txt").exists());
    assert!(!pc.dir().join("fuera.txt").exists());
    assert_eq!(b.keys().len(), n, "no debe subir nada");
}

#[tokio::test]
async fn objeto_alterado_es_error() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    let nuevo = cambiar_linea(DIEZ, 3, "TRES");
    pc.escribir("main.tex", &nuevo);
    pc.sync(&t).await;
    b.put(&format::object_key(&sha256_hex(nuevo.as_bytes())), b"otra cosa".to_vec()).await.unwrap();
    match cel.sync(&t).await {
        Outcome::Error { message } => assert!(message.contains("SHA-256"), "{message}"),
        o => panic!("se esperaba un error: {o:?}"),
    }
    assert_eq!(cel.leer("main.tex"), DIEZ);
}

#[tokio::test]
async fn subida_cortada_no_avanza_la_base() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.sync(&t).await;
    pc.escribir("main.tex", "otro texto\n");
    pc.sync(&t).await;
    let pid = pc.pid();
    let base = format::load_state(&pc.dir()).unwrap().bases;
    // Vuelve al texto original: su objeto ya está, así que lo único que se sube es el commit.
    pc.escribir("main.tex", DIEZ);
    let n = commits(&b, &pid).await.len();
    let objs = objetos(&b);
    b.fail_next_puts(1);
    assert!(matches!(pc.sync(&t).await, Outcome::Error { .. }));
    assert_eq!(format::load_state(&pc.dir()).unwrap().bases, base);
    assert_eq!(commits(&b, &pid).await.len(), n);
    assert_eq!(objetos(&b), objs);
    assert_eq!(pc.sync(&t).await, Outcome::Uploaded { files: 1 });
    assert_eq!(commits(&b, &pid).await.len(), n + 1);
    assert_eq!(format::heads(&commits(&b, &pid).await).len(), 1);
}

#[tokio::test]
async fn binario_en_conflicto_y_las_dos() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir("fig.png", [0u8, 1, 1]);
    pc.sync(&t).await;
    let cel = Equipo::new("cel", "Celular");
    cel.bajar(&t, &pc).await;
    pc.escribir("fig.png", [0u8, 2, 2]);
    pc.sync(&t).await;
    cel.escribir("fig.png", [0u8, 3, 3]);
    assert_eq!(cel.sync(&t).await, Outcome::Conflict { files: vec!["fig.png".into()] });
    let ctx = cel.ctx(&t);
    let (vistos, _) = conflicts(&cel.dir(), &ctx).await.unwrap();
    assert!(matches!(&vistos[..], [FileConflict::Binary { path, local: Some(_), remote: Some(_), .. }] if path == "fig.png"));
    let res = [Resolution { path: "fig.png".into(), picks: vec![], binary: Some(Pick::Both) }];
    let out = resolve(&cel.dir(), "tesis", &ctx, &res, &vistos).await.unwrap();
    assert!(matches!(out, Outcome::Uploaded { .. }), "{out:?}");
    assert_eq!(std::fs::read(cel.dir().join("fig.png")).unwrap(), [0u8, 3, 3]);
    assert_eq!(std::fs::read(cel.dir().join("fig (otro equipo).png")).unwrap(), [0u8, 2, 2]);
    assert!(matches!(pc.sync(&t).await, Outcome::Pulled { .. }));
    assert_eq!(std::fs::read(pc.dir().join("fig.png")).unwrap(), [0u8, 3, 3]);
    assert_eq!(std::fs::read(pc.dir().join("fig (otro equipo).png")).unwrap(), [0u8, 2, 2]);
}

#[tokio::test]
async fn borrado_en_un_lado_sin_cambios_en_el_otro_se_borra() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir("viejo.tex", "borrame\n");
    pc.sync(&t).await;
    let cel = Equipo::new("cel", "Celular");
    cel.bajar(&t, &pc).await;
    std::fs::remove_file(pc.dir().join("viejo.tex")).unwrap();
    assert_eq!(pc.sync(&t).await, Outcome::Uploaded { files: 1 });
    assert_eq!(cel.sync(&t).await, Outcome::Pulled { files: 1 });
    assert!(!cel.dir().join("viejo.tex").exists());
    assert!(cel.dir().join("main.tex").exists());
}

#[tokio::test]
async fn borrado_contra_cambio_es_conflicto() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir("viejo.tex", "borrame\n");
    pc.sync(&t).await;
    let cel = Equipo::new("cel", "Celular");
    cel.bajar(&t, &pc).await;
    std::fs::remove_file(pc.dir().join("viejo.tex")).unwrap();
    pc.sync(&t).await;
    cel.escribir("viejo.tex", "no me borres\n");
    assert_eq!(cel.sync(&t).await, Outcome::Conflict { files: vec!["viejo.tex".into()] });
    assert_eq!(cel.leer("viejo.tex"), "no me borres\n");
    // Y al revés: cambiado en la nube, borrado aquí.
    let (vistos, _) = conflicts(&cel.dir(), &cel.ctx(&t)).await.unwrap();
    assert!(matches!(&vistos[..], [FileConflict::Binary { local: Some(_), remote: None, .. }]));
}

#[tokio::test]
async fn dos_destinos_y_uno_caido() {
    let b1 = MemBackend::new();
    let b2 = MemBackend::new();
    let t = vec![
        Target { id: "principal".into(), backend: b1.clone() },
        Target { id: "copia".into(), backend: b2.clone() },
    ];
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir("fig.png", [0u8, 9]);
    b2.fail_next_puts(100);
    let r = sync_project(&pc.dir(), "tesis", &pc.ctx(&t)).await;
    assert_eq!(r.outcome, Outcome::Uploaded { files: 2 });
    assert_eq!(r.target_errors.len(), 1);
    assert_eq!(r.target_errors[0].0, "copia");
    assert!(b2.keys().is_empty());
    let estado = format::load_state(&pc.dir()).unwrap();
    assert!(estado.bases.contains_key("principal") && !estado.bases.contains_key("copia"));
    // Dos objetos, el commit y `tinta/formato.json`.
    assert_eq!(b1.keys().len(), 4);

    b2.fail_next_puts(0);
    let r = sync_project(&pc.dir(), "tesis", &pc.ctx(&t)).await;
    assert!(r.target_errors.is_empty());
    assert!(matches!(r.outcome, Outcome::Uploaded { .. }), "{:?}", r.outcome);
    assert_eq!(b1.keys().len(), 4, "el principal ya estaba al día");
    assert_eq!(b2.keys().len(), 4);
    assert!(format::load_state(&pc.dir()).unwrap().bases.contains_key("copia"));
    assert_eq!(pc.sync(&t).await, Outcome::UpToDate);
}

#[tokio::test]
async fn borrado_en_otro_equipo_va_a_la_papelera() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    mark_deleted(&pc.dir(), &pc.ctx(&t)).await.unwrap();
    let n = b.keys().len();
    assert_eq!(
        cel.sync(&t).await,
        Outcome::DeletedElsewhere { moved_to_trash: true, by: "PC".into() }
    );
    assert!(!cel.dir().exists());
    assert_eq!(b.keys().len(), n);
}

#[tokio::test]
async fn proyecto_vacio_no_se_sube() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    let pid = pc.pid();
    let n = b.keys().len();
    // Carpeta fantasma: solo queda `.tinta/` (p. ej. recreada tras renombrar el proyecto).
    std::fs::remove_file(pc.dir().join("main.tex")).unwrap();
    let r = pc.sync(&t).await;
    assert!(matches!(&r, Outcome::Error { message } if message.contains("quedó vacío")), "{r:?}");
    assert_eq!(b.keys().len(), n, "no se sube un commit vacío");
    assert_eq!(commits(&b, &pid).await.len(), 1);
    // El otro equipo conserva sus archivos.
    assert_eq!(cel.sync(&t).await, Outcome::UpToDate);
    assert_eq!(cel.leer("main.tex"), DIEZ);
    // Tampoco sin sincronizar.
    let r = sync_project(&pc.dir(), "tesis", &pc.sin_sync(&t)).await.outcome;
    assert!(matches!(&r, Outcome::Error { message } if message.contains("quedó vacío")), "{r:?}");
    assert_eq!(b.keys().len(), n);
}

#[tokio::test]
async fn borrado_con_cambios_sin_subir_se_conserva() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    mark_deleted(&pc.dir(), &pc.ctx(&t)).await.unwrap();
    cel.escribir("main.tex", "cambio\n");
    let n = b.keys().len();
    let esperado = Outcome::DeletedElsewhere { moved_to_trash: false, by: "PC".into() };
    assert_eq!(cel.sync(&t).await, esperado);
    assert_eq!(cel.leer("main.tex"), "cambio\n");
    assert!(format::load_state(&cel.dir()).unwrap().unsynced_after_delete);
    assert_eq!(cel.sync(&t).await, esperado);
    assert_eq!(b.keys().len(), n, "no se sube nada a ese id");
    // Tampoco a un secundario, aunque el principal ya no tenga la marca.
    let b2 = MemBackend::new();
    let dos = vec![
        Target { id: "principal".into(), backend: b.clone() },
        Target { id: "copia".into(), backend: b2.clone() },
    ];
    assert_eq!(cel.sync(&dos).await, esperado);
    assert!(b2.keys().is_empty());
}

#[tokio::test]
async fn borrado_con_principal_caido_no_sube_al_secundario() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    mark_deleted(&pc.dir(), &pc.ctx(&t)).await.unwrap();
    cel.escribir("main.tex", "cambio\n");
    cel.sync(&t).await;
    assert!(format::load_state(&cel.dir()).unwrap().unsynced_after_delete);
    let b2 = MemBackend::new();
    let dos = vec![
        Target { id: "principal".into(), backend: b.clone() },
        Target { id: "copia".into(), backend: b2.clone() },
    ];
    b.fail_reads(true);
    let r = sync_project(&cel.dir(), "tesis", &cel.ctx(&dos)).await;
    assert!(matches!(r.outcome, Outcome::DeletedElsewhere { moved_to_trash: false, .. }), "{:?}", r.outcome);
    assert!(b2.keys().is_empty());
}

#[tokio::test]
async fn resolver_con_borrado_pendiente_no_sube() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    mark_deleted(&pc.dir(), &pc.ctx(&t)).await.unwrap();
    cel.escribir("main.tex", "cambio\n");
    cel.sync(&t).await;
    let n = b.keys().len();
    let o = resolve(&cel.dir(), "tesis", &cel.ctx(&t), &[], &[]).await.unwrap();
    assert!(matches!(o, Outcome::DeletedElsewhere { moved_to_trash: false, .. }), "{o:?}");
    assert_eq!(b.keys().len(), n);
}

#[tokio::test]
async fn borrado_con_archivo_omitido_se_conserva() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    mark_deleted(&pc.dir(), &pc.ctx(&t)).await.unwrap();
    cel.escribir("Q&A.tex", "x");
    let r = sync_project(&cel.dir(), "tesis", &cel.ctx(&t)).await;
    assert_eq!(r.outcome, Outcome::DeletedElsewhere { moved_to_trash: false, by: "PC".into() });
    assert!(cel.dir().join("Q&A.tex").exists());
    assert!(format::load_state(&cel.dir()).unwrap().unsynced_after_delete);
}

#[tokio::test]
async fn borrado_con_local_igual_al_ultimo_commit_va_a_la_papelera() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    // El PC sube un cambio y borra; el celular sigue en la versión vieja (su base), pero
    // su estado local es justo el `last_commit` de la marca.
    pc.escribir("main.tex", "nuevo\n");
    pc.sync(&t).await;
    mark_deleted(&pc.dir(), &pc.ctx(&t)).await.unwrap();
    cel.escribir("main.tex", "nuevo\n");
    assert_eq!(
        cel.sync(&t).await,
        Outcome::DeletedElsewhere { moved_to_trash: true, by: "PC".into() }
    );
    assert!(!cel.dir().exists());
}

#[tokio::test]
async fn list_remote_marca_los_borrados() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, _cel) = pc_y_cel(&b).await;
    let antes = list_remote(&pc.ctx(&t)).await.unwrap();
    assert_eq!(antes.len(), 1);
    assert!(!antes[0].deleted);
    mark_deleted(&pc.dir(), &pc.ctx(&t)).await.unwrap();
    let despues = list_remote(&pc.ctx(&t)).await.unwrap();
    assert_eq!(despues.len(), 1);
    assert!(despues[0].deleted);
    assert_eq!(despues[0].name, "tesis");
}

#[tokio::test]
async fn estado_danado_no_sincroniza() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir(".tinta/nube.json", "{roto");
    assert!(matches!(pc.sync(&t).await, Outcome::Error { .. }));
    assert!(b.keys().is_empty());
    assert_eq!(std::fs::read_to_string(pc.dir().join(".tinta/nube.json")).unwrap(), "{roto");
}

#[tokio::test]
async fn limpieza_conserva_lo_que_usan_otros_proyectos() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", "v0\n");
    pc.escribir("compartido.png", [0u8, 7]);
    pc.sync(&t).await;
    for i in 1..=24 {
        pc.escribir("main.tex", format!("v{i}\n"));
        pc.sync(&t).await;
    }
    let otro = Equipo::new("cel", "Celular");
    otro.escribir("main.tex", "v0\n");
    otro.sync(&t).await;
    let pid = pc.pid();
    assert_eq!(commits(&b, &pid).await.len(), 25);
    tinta::cloud::engine::gc(&pid, &t[0], &[]).await.unwrap();
    let cs = commits(&b, &pid).await;
    assert_eq!(cs.len(), 20);
    assert_eq!(format::heads(&cs).len(), 1);
    // v0 lo usa el otro proyecto; v1..v4 ya no los usa nadie.
    let hay = |s: &str| b.keys().contains(&format::object_key(&sha256_hex(s.as_bytes())));
    assert!(hay("v0\n") && hay("v24\n") && hay("v5\n"));
    assert!(!hay("v1\n") && !hay("v4\n"));
    assert!(b.keys().contains(&format::object_key(&sha256_hex(&[0u8, 7]))));
    assert_eq!(pc.sync(&t).await, Outcome::UpToDate);
    let lista = tinta::cloud::engine::list_remote(&pc.ctx(&t)).await.unwrap();
    assert_eq!(lista.len(), 2);
    assert!(lista.iter().all(|p| p.name == "tesis" && !p.deleted));
}

#[tokio::test]
async fn principal_caido_no_impide_respaldar_en_el_secundario() {
    let b1 = MemBackend::new();
    let b2 = MemBackend::new();
    let t = vec![
        Target { id: "principal".into(), backend: b1.clone() },
        Target { id: "copia".into(), backend: b2.clone() },
    ];
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    b1.fail_reads(true);
    let r = sync_project(&pc.dir(), "tesis", &pc.ctx(&t)).await;
    assert!(matches!(r.outcome, Outcome::Error { .. }), "{:?}", r.outcome);
    assert_eq!(r.target_errors.len(), 1);
    assert_eq!(r.target_errors[0].0, "principal");
    assert!(b1.keys().is_empty());
    assert_eq!(b2.keys().len(), 3, "objeto + commit + formato.json en la copia");
    let estado = format::load_state(&pc.dir()).unwrap();
    assert!(estado.bases.contains_key("copia") && !estado.bases.contains_key("principal"));
    assert_eq!(pc.leer("main.tex"), DIEZ);

    // Con marca de borrado en la copia, a la copia no se sube.
    let marca = format::Deleted { time: 1, device: "cel".into(), device_name: "Celular".into(), last_commit: None };
    b2.put(&format::deleted_key(&pc.pid()), serde_json::to_vec(&marca).unwrap()).await.unwrap();
    pc.escribir("main.tex", "cambio\n");
    let n = b2.keys().len();
    let r = sync_project(&pc.dir(), "tesis", &pc.ctx(&t)).await;
    assert!(matches!(r.outcome, Outcome::Error { .. }));
    assert_eq!(b2.keys().len(), n);
    assert!(r.target_errors.iter().any(|(id, _)| id == "copia"));

    // Al volver el principal, recibe todo.
    b1.fail_reads(false);
    let r = sync_project(&pc.dir(), "tesis", &pc.ctx(&t)).await;
    assert!(matches!(r.outcome, Outcome::Uploaded { .. }), "{:?}", r.outcome);
    assert_eq!(b1.keys().len(), 3, "objeto + commit + formato.json");
}

#[tokio::test]
async fn principal_caido_con_conflicto_pendiente_no_sube_nada() {
    let b = MemBackend::new();
    let b2 = MemBackend::new();
    let (pc, cel) = pc_y_cel(&b).await;
    let t1 = destino(&b);
    pc.escribir("main.tex", cambiar_linea(DIEZ, 2, "DOS en pc"));
    pc.sync(&t1).await;
    cel.escribir("main.tex", cambiar_linea(DIEZ, 2, "DOS en cel"));
    assert!(matches!(cel.sync(&t1).await, Outcome::Conflict { .. }));
    let t = vec![
        Target { id: "principal".into(), backend: b.clone() },
        Target { id: "copia".into(), backend: b2.clone() },
    ];
    b.fail_reads(true);
    let r = sync_project(&cel.dir(), "tesis", &cel.ctx(&t)).await;
    assert!(matches!(r.outcome, Outcome::Error { .. }), "{:?}", r.outcome);
    assert!(b2.keys().is_empty());
}

#[tokio::test]
async fn objeto_borrado_por_detras_se_vuelve_a_subir() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir("fig.png", [0u8, 5, 5]);
    pc.sync(&t).await;
    let fig = format::object_key(&sha256_hex(&[0u8, 5, 5]));
    b.delete(&fig).await.unwrap();
    pc.escribir("main.tex", "cambio\n");
    assert!(matches!(pc.sync(&t).await, Outcome::Uploaded { .. }));
    assert!(b.keys().contains(&fig), "el objeto que faltaba se vuelve a subir");
}

#[tokio::test]
async fn limpieza_respeta_subidas_en_curso_y_bases_protegidas() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", "v0\n");
    pc.sync(&t).await;
    let pid = pc.pid();
    let primera = commits(&b, &pid).await.remove(0).id;
    for i in 1..=24 {
        pc.escribir("main.tex", format!("v{i}\n"));
        pc.sync(&t).await;
    }
    // Objeto de una subida en curso de otro equipo: aún no lo referencia ningún commit.
    let en_vuelo = format::object_key(&sha256_hex(b"en vuelo"));
    b.put(&en_vuelo, b"en vuelo".to_vec()).await.unwrap();
    tinta::cloud::engine::gc(&pid, &t[0], std::slice::from_ref(&primera)).await.unwrap();
    let cs = commits(&b, &pid).await;
    assert!(cs.iter().any(|c| c.id == primera), "la base protegida se conserva");
    let hay = |s: &str| b.keys().contains(&format::object_key(&sha256_hex(s.as_bytes())));
    assert!(hay("v0\n") && hay("v24\n"));
    assert!(b.keys().contains(&en_vuelo));
    assert_eq!(pc.sync(&t).await, Outcome::UpToDate);
}

#[tokio::test]
async fn descargar_con_nombre_ocupado_usa_otro_y_no_toca_el_existente() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.sync(&t).await;
    let cel = Equipo::new("cel", "Celular");
    cel.escribir("notas.txt", "mío\n");
    let nombre = download(&cel.root, &pc.pid(), &cel.ctx(&t)).await.unwrap();
    assert_eq!(nombre, "tesis (2)");
    assert_eq!(std::fs::read_to_string(cel.root.join("tesis (2)/main.tex")).unwrap(), DIEZ);
    assert_eq!(cel.leer("notas.txt"), "mío\n");
    assert!(!cel.dir().join("main.tex").exists());
    // Un error al bajar no borra una carpeta que no creó esta llamada.
    b.fail_reads(true);
    assert!(download(&cel.root, &pc.pid(), &cel.ctx(&t)).await.is_err());
    assert!(cel.root.join("tesis (2)/main.tex").exists() && cel.dir().join("notas.txt").exists());
}

/// Huella del commit más reciente (la única cabeza) del proyecto.
async fn cabeza(b: &MemBackend, pid: &str) -> Commit {
    let cs = commits(b, pid).await;
    let hs = format::heads(&cs);
    assert_eq!(hs.len(), 1, "una sola cabeza");
    hs[0].clone()
}

const PDF: &str = ".tinta/build/main.pdf";

/// Un PDF completo (cabecera `%PDF-` y `%%EOF` al final) con `s` dentro.
fn pdf(s: &str) -> String {
    format!("%PDF-1.7\n{s}\n%%EOF\n")
}

#[tokio::test]
async fn un_destino_secundario_nuevo_recibe_el_pdf() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir(PDF, pdf("uno"));
    pc.sync(&t).await;
    // Se añade una copia después: su primer commit (sin padre) lleva el PDF aunque ya se subió.
    let b2 = MemBackend::new();
    let dos = vec![
        Target { id: "principal".into(), backend: b.clone() },
        Target { id: "copia".into(), backend: b2.clone() },
    ];
    assert!(matches!(pc.sync(&dos).await, Outcome::Uploaded { .. }));
    let c = cabeza(&b2, &pc.pid()).await;
    assert_eq!(c.pdf.expect("la copia lleva el PDF").sha256, sha256_hex(pdf("uno").as_bytes()));
    assert!(b2.keys().contains(&format::object_key(&sha256_hex(pdf("uno").as_bytes()))));
}

#[tokio::test]
async fn un_pdf_a_medio_escribir_no_se_sube() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    // Tectonic escribe el PDF en su sitio: a mitad de compilación falta el final.
    pc.escribir(PDF, "%PDF-1.7\nmitad");
    pc.sync(&t).await;
    let pid = pc.pid();
    assert!(cabeza(&b, &pid).await.pdf.is_none());
    assert!(format::load_state(&pc.dir()).unwrap().last_pdf.is_none());
    pc.escribir(PDF, pdf("uno"));
    assert_eq!(pc.sync(&t).await, Outcome::Uploaded { files: 0 });
    // Otra compilación a medias: no se sube ni se da por sincronizada.
    pc.escribir(PDF, "%PDF-1.7\ndos a medias");
    assert_eq!(pc.sync(&t).await, Outcome::UpToDate);
    assert_eq!(cabeza(&b, &pid).await.pdf.unwrap().sha256, sha256_hex(pdf("uno").as_bytes()));
    assert_eq!(format::load_state(&pc.dir()).unwrap().last_pdf, Some(sha256_hex(pdf("uno").as_bytes())));
    // Algo que no es un PDF tampoco.
    pc.escribir(PDF, "no es un pdf\n%%EOF\n");
    assert_eq!(pc.sync(&t).await, Outcome::UpToDate);
    pc.escribir(PDF, pdf("dos"));
    assert_eq!(pc.sync(&t).await, Outcome::Uploaded { files: 0 });
    assert_eq!(cabeza(&b, &pid).await.pdf.unwrap().sha256, sha256_hex(pdf("dos").as_bytes()));
}

#[tokio::test]
async fn el_pdf_compilado_se_sube_con_el_commit() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir(PDF, pdf("%PDF uno"));
    assert_eq!(pc.sync(&t).await, Outcome::Uploaded { files: 1 });
    let c = cabeza(&b, &pc.pid()).await;
    let p = c.pdf.expect("el commit lleva el PDF");
    assert_eq!(p.path, "main.pdf");
    assert_eq!(p.sha256, sha256_hex(pdf("%PDF uno").as_bytes()));
    assert_eq!(p.size, pdf("%PDF uno").len() as u64);
    assert!(b.keys().contains(&format::object_key(&p.sha256)));
    assert!(!c.files.contains_key("main.pdf") && c.files.len() == 1, "el PDF no es un archivo del proyecto");
    assert!(!format::load_state(&pc.dir()).unwrap().base_files.keys().any(|k| k.ends_with(".pdf")));
}

#[tokio::test]
async fn un_pdf_nuevo_sin_cambios_en_fuentes_crea_commit() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir(PDF, pdf("%PDF uno"));
    pc.sync(&t).await;
    pc.escribir(PDF, pdf("%PDF dos"));
    assert_eq!(pc.sync(&t).await, Outcome::Uploaded { files: 0 });
    let pid = pc.pid();
    assert_eq!(commits(&b, &pid).await.len(), 2);
    assert_eq!(cabeza(&b, &pid).await.pdf.unwrap().sha256, sha256_hex(pdf("%PDF dos").as_bytes()));
    // Sin más cambios no se crean más commits.
    assert_eq!(pc.sync(&t).await, Outcome::UpToDate);
    assert_eq!(commits(&b, &pid).await.len(), 2);
    // Sin sincronizar (padre = la base del destino), igual.
    pc.escribir(PDF, pdf("%PDF tres"));
    let r = sync_project(&pc.dir(), "tesis", &pc.sin_sync(&t)).await;
    assert_eq!(r.outcome, Outcome::Uploaded { files: 0 });
    assert_eq!(cabeza(&b, &pid).await.pdf.unwrap().sha256, sha256_hex(pdf("%PDF tres").as_bytes()));
    let r = sync_project(&pc.dir(), "tesis", &pc.sin_sync(&t)).await;
    assert_eq!(r.outcome, Outcome::UpToDate);
    assert_eq!(commits(&b, &pid).await.len(), 3);
}

#[tokio::test]
async fn el_pdf_no_se_escribe_al_traer() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir(PDF, pdf("%PDF uno"));
    pc.sync(&t).await;
    let cel = Equipo::new("cel", "Celular");
    cel.bajar(&t, &pc).await;
    assert!(!cel.dir().join(PDF).exists());
    // Un commit solo de PDF no es nada que traer.
    pc.escribir(PDF, pdf("%PDF dos"));
    pc.sync(&t).await;
    assert_eq!(cel.sync(&t).await, Outcome::UpToDate);
    assert!(!cel.dir().join(PDF).exists());
    assert!(!cel.dir().join("main.pdf").exists());
}

#[tokio::test]
async fn el_pdf_no_cuenta_como_cambio_sin_subir() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    cel.escribir(PDF, pdf("%PDF del celular"));
    mark_deleted(&pc.dir(), &pc.ctx(&t)).await.unwrap();
    assert_eq!(
        cel.sync(&t).await,
        Outcome::DeletedElsewhere { moved_to_trash: true, by: "PC".into() }
    );
    assert!(!cel.dir().exists());
}

#[tokio::test]
async fn pdfs_distintos_en_dos_equipos_no_crean_commits_en_bucle() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir(PDF, pdf("%PDF del pc"));
    pc.sync(&t).await;
    let cel = Equipo::new("cel", "Celular");
    cel.bajar(&t, &pc).await;
    // El celular compila y obtiene otro PDF (p. ej. otra fecha dentro del archivo).
    cel.escribir(PDF, pdf("%PDF del celular"));
    assert_eq!(cel.sync(&t).await, Outcome::Uploaded { files: 0 });
    let pid = pc.pid();
    let n = commits(&b, &pid).await.len();
    for _ in 0..2 {
        assert_eq!(pc.sync(&t).await, Outcome::UpToDate);
        assert_eq!(cel.sync(&t).await, Outcome::UpToDate);
    }
    assert_eq!(commits(&b, &pid).await.len(), n);
    assert_eq!(cabeza(&b, &pid).await.pdf.unwrap().sha256, sha256_hex(pdf("%PDF del celular").as_bytes()));
    // Si el PC vuelve a compilar, su PDF nuevo sí sube.
    pc.escribir(PDF, pdf("%PDF del pc, otra vez"));
    assert_eq!(pc.sync(&t).await, Outcome::Uploaded { files: 0 });
    assert_eq!(cabeza(&b, &pid).await.pdf.unwrap().sha256, sha256_hex(pdf("%PDF del pc, otra vez").as_bytes()));
}

#[tokio::test]
async fn sin_pdf_local_se_conserva_el_de_la_nube() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    pc.escribir(PDF, pdf("%PDF uno"));
    pc.sync(&t).await;
    let cel = Equipo::new("cel", "Celular");
    cel.bajar(&t, &pc).await;
    cel.escribir("main.tex", cambiar_linea(DIEZ, 1, "UNO"));
    assert_eq!(cel.sync(&t).await, Outcome::Uploaded { files: 1 });
    let pid = pc.pid();
    assert_eq!(cabeza(&b, &pid).await.pdf.unwrap().sha256, sha256_hex(pdf("%PDF uno").as_bytes()));
    // Unión de dos cabezas sin PDF local: lleva el de la cabeza más reciente.
    pc.escribir(PDF, pdf("%PDF dos"));
    sync_project(&pc.dir(), "tesis", &pc.sin_sync(&t)).await;
    cel.escribir("main.tex", cambiar_linea(DIEZ, 1, "UNO otra vez"));
    sync_project(&cel.dir(), "tesis", &cel.sin_sync(&t)).await;
    let cs = commits(&b, &pid).await;
    let hs = format::heads(&cs);
    assert_eq!(hs.len(), 2);
    // `heads` ordena por hora: la última es la más reciente.
    let reciente = hs[1].pdf.clone().unwrap().sha256;
    let otro = Equipo::new("tab", "Tableta");
    otro.bajar(&t, &pc).await;
    let c = cabeza(&b, &pid).await;
    assert_eq!(c.parents.len(), 2);
    assert_eq!(c.pdf.unwrap().sha256, reciente);
    assert!(!otro.dir().join(PDF).exists());
}

#[tokio::test]
async fn limpieza_trata_el_pdf_como_un_objeto_mas() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    for i in 0..=24 {
        pc.escribir("main.tex", format!("v{i}\n"));
        pc.escribir(PDF, pdf(&format!("%PDF v{i}")));
        pc.sync(&t).await;
    }
    let pid = pc.pid();
    tinta::cloud::engine::gc(&pid, &t[0], &[]).await.unwrap();
    let hay = |s: &str| b.keys().contains(&format::object_key(&sha256_hex(pdf(s).as_bytes())));
    assert!(hay("%PDF v24") && hay("%PDF v5"), "los PDF de los commits conservados se quedan");
    assert!(!hay("%PDF v0") && !hay("%PDF v4"), "los de los commits borrados se van");
    assert_eq!(pc.sync(&t).await, Outcome::UpToDate);
}

const FORMATO: &str = "tinta/formato.json";

#[tokio::test]
async fn formato_ausente_se_escribe() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    assert!(matches!(pc.sync(&t).await, Outcome::Uploaded { .. }));
    let v: serde_json::Value = serde_json::from_slice(&b.get(FORMATO).await.unwrap().unwrap()).unwrap();
    assert_eq!(v, serde_json::json!({ "version": 1 }));
}

#[tokio::test]
async fn formato_mas_nuevo_no_escribe_ni_limpia() {
    let b = MemBackend::new();
    let t = destino(&b);
    let pc = Equipo::new("pc", "PC");
    for i in 0..=24 {
        pc.escribir("main.tex", format!("v{i}\n"));
        pc.sync(&t).await;
    }
    let pid = pc.pid();
    b.put(FORMATO, br#"{"version":2}"#.to_vec()).await.unwrap();
    let antes = b.keys();
    pc.escribir("main.tex", "otra\n");
    let rep = sync_project(&pc.dir(), "tesis", &pc.ctx(&t)).await;
    assert!(matches!(&rep.outcome, Outcome::Error { message } if message.contains("formato más nuevo")), "{rep:?}");
    assert!(rep.target_errors.iter().any(|(id, m)| id == "principal" && m.contains("actualiza la aplicación")), "{rep:?}");
    assert_eq!(b.keys(), antes, "no se escribe nada");
    assert_eq!(pc.leer("main.tex"), "otra\n");
    let e = tinta::cloud::engine::gc(&pid, &t[0], &[]).await.unwrap_err();
    assert!(format!("{e:#}").contains("formato más nuevo"), "{e:#}");
    assert_eq!(b.keys(), antes, "no se borra nada");
    assert_eq!(b.get(FORMATO).await.unwrap().unwrap(), br#"{"version":2}"#);

    // Un secundario con formato nuevo falla solo él; el principal sigue respaldando.
    let b1 = MemBackend::new();
    let dos = vec![
        Target { id: "principal".into(), backend: b1.clone() },
        Target { id: "copia".into(), backend: b.clone() },
    ];
    let otro = Equipo::new("cel", "Celular");
    otro.escribir("main.tex", DIEZ);
    let rep = sync_project(&otro.dir(), "tesis", &otro.ctx(&dos)).await;
    assert!(matches!(rep.outcome, Outcome::Uploaded { .. }), "{rep:?}");
    assert!(rep.target_errors.iter().any(|(id, m)| id == "copia" && m.contains("formato más nuevo")), "{rep:?}");
    assert_eq!(b.keys(), antes);
}

#[tokio::test]
async fn formato_danado_no_se_sobrescribe() {
    let b = MemBackend::new();
    let t = destino(&b);
    b.put(FORMATO, b"{roto".to_vec()).await.unwrap();
    let pc = Equipo::new("pc", "PC");
    pc.escribir("main.tex", DIEZ);
    let rep = sync_project(&pc.dir(), "tesis", &pc.ctx(&t)).await;
    assert!(matches!(rep.outcome, Outcome::Error { .. }), "{rep:?}");
    assert_eq!(b.keys(), vec![FORMATO.to_string()]);
    assert_eq!(b.get(FORMATO).await.unwrap().unwrap(), b"{roto");
}

#[tokio::test]
async fn limpieza_solo_guarda_el_pdf_de_los_commits_recientes() {
    // Bifurcación permanente: se conservan todos los commits desde el punto de unión, pero el
    // PDF solo de los 20 más recientes, las cabezas y las bases protegidas.
    let b = MemBackend::new();
    let t = destino(&b);
    let pid = "0123456789abcdef";
    let sha = |s: &str| sha256_hex(s.as_bytes());
    let subir = |id: &str, padre: Option<&str>, time: u64, archivos: &[(&str, &str)], pdf: &str| {
        let c = Commit {
            id: id.into(),
            parents: padre.into_iter().map(str::to_string).collect(),
            name: "tesis".into(),
            device: "pc".into(),
            device_name: "PC".into(),
            time,
            files: archivos.iter().map(|(p, d)| (p.to_string(), FileRef { sha256: sha(d), size: d.len() as u64 })).collect(),
            pdf: Some(format::PdfRef { path: "main.pdf".into(), sha256: sha(pdf), size: pdf.len() as u64 }),
        };
        let mut objetos: Vec<String> = archivos.iter().map(|(_, d)| d.to_string()).collect();
        objetos.push(pdf.to_string());
        (format::commit_key(pid, id), serde_json::to_vec(&c).unwrap(), objetos)
    };
    let id = |i: u64| format!("{i:010}-pc-0000000{}", i % 10);
    let mut todo = Vec::new();
    for i in 1..=25u64 {
        let padre = (i > 1).then(|| id(i - 1));
        let main = format!("f{i}");
        let mut archivos = vec![("main.tex", main.as_str())];
        // c03 lleva como archivo el mismo contenido que el PDF de c04.
        if i == 3 {
            archivos.push(("salida.pdf", "p4"));
        }
        todo.push(subir(&id(i), padre.as_deref(), i, &archivos, &format!("p{i}")));
    }
    todo.push(subir("0000000003-cel-00000000", Some(&id(2)), 3, &[("main.tex", "frama")], "prama"));
    for (k, c, objs) in todo {
        b.put(&k, c).await.unwrap();
        for o in objs {
            b.put(&format::object_key(&sha(&o)), o.into_bytes()).await.unwrap();
        }
    }
    tinta::cloud::engine::gc(pid, &t[0], &[id(5)]).await.unwrap();
    let hay = |s: &str| b.keys().contains(&format::object_key(&sha(s)));
    let cs = commits(&b, pid).await;
    assert_eq!(cs.len(), 25, "c02..c25 y la rama");
    assert!((2..=25).all(|i| hay(&format!("f{i}"))) && hay("frama"), "los archivos de los commits conservados se quedan");
    assert!((6..=25).all(|i| hay(&format!("p{i}"))), "PDF de los 20 más recientes");
    assert!(hay("prama"), "PDF de una cabeza");
    assert!(hay("p5"), "PDF de una base protegida");
    assert!(hay("p4"), "también es un archivo de un commit conservado");
    assert!(!hay("p3") && !hay("p2") && !hay("p1"), "el resto de PDF se va");
    assert!(!hay("f1"));

    // Un equipo cuya base es un commit viejo (sin su PDF) sigue sincronizando: sin PDF.
    let pc = Equipo::new("pc", "PC");
    std::fs::create_dir_all(pc.dir().join(".tinta")).unwrap();
    let mut st = format::LocalState { project_id: pid.into(), ..Default::default() };
    st.bases.insert("principal".into(), id(3));
    format::save_state(&pc.dir(), &st).unwrap();
    pc.escribir("main.tex", "f3");
    let rep = sync_project(&pc.dir(), "tesis", &pc.sin_sync(&t)).await;
    assert!(matches!(rep.outcome, Outcome::Uploaded { .. }), "{rep:?}");
}

#[tokio::test]
async fn descargar_un_proyecto_en_conflicto_no_deja_carpeta() {
    let b = MemBackend::new();
    let t = destino(&b);
    let (pc, cel) = pc_y_cel(&b).await;
    pc.escribir("main.tex", cambiar_linea(DIEZ, 2, "DOS en pc"));
    assert!(matches!(pc.sync(&t).await, Outcome::Uploaded { .. }));
    // Sin sincronizar, cel sube sobre su base: dos cabezas que chocan en la misma línea.
    cel.escribir("main.tex", cambiar_linea(DIEZ, 2, "DOS en cel"));
    let r = sync_project(&cel.dir(), "tesis", &cel.sin_sync(&t)).await.outcome;
    assert!(matches!(r, Outcome::Uploaded { .. }), "{r:?}");
    let otro = Equipo::new("tab", "Tableta");
    let e = download(&otro.root, &pc.pid(), &otro.ctx(&t)).await.unwrap_err();
    assert!(format!("{e:#}").contains("conflicto"), "{e:#}");
    assert!(!otro.dir().exists(), "no queda una carpeta vacía");
    assert_eq!(std::fs::read_dir(&otro.root).unwrap().count(), 0);
}
