//! Planificador de la nube: disparadores («al guardar», manual, arranque), un trabajo por
//! proyecto, exclusiones, descarga de proyectos nuevos, reintentos y estado.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tinta::cloud::config::{CloudStore, Creds, Destination, Mode};
use tinta::cloud::s3::S3Config;
use tinta::cloud::scheduler::Cloud;
use tinta::cloud::{Backend, BoxFut, MemBackend};
use tokio_util::sync::CancellationToken;

/// Un equipo: su carpeta de proyectos, su `nube.json` y su planificador.
struct Equipo {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    cloud: Arc<Cloud>,
}

fn destino() -> Destination {
    Destination {
        id: "mem".into(),
        provider: "s3-otro".into(),
        label: "Pruebas".into(),
        primary: true,
        creds: Creds::S3(S3Config {
            endpoint: "https://s3.example.com".into(),
            region: "us-east-1".into(),
            bucket: "falso".into(),
            access_key: "AKIA".into(),
            secret_key: "falso1234".into(),
        }),
    }
}

impl Equipo {
    fn new(b: Arc<dyn Backend>, mode: Mode, sync: bool) -> Self {
        let t = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(t.path()).unwrap();
        let root = base.join("proyectos");
        std::fs::create_dir(&root).unwrap();
        let store = CloudStore::new(base.join("nube.json"));
        store.add(destino()).unwrap();
        store.set_schedule(mode, 5, sync).unwrap();
        let cloud = Cloud::with_backends(store, root.clone(), HashMap::from([("mem".to_string(), b)]));
        Self { _tmp: t, root, cloud }
    }
    fn crear(&self, nombre: &str) -> PathBuf {
        tinta::projects::create(&self.root, nombre).unwrap()
    }
    fn arrancar(&self) -> CancellationToken {
        let t = CancellationToken::new();
        tokio::spawn(self.cloud.clone().run(t.clone()));
        t
    }
}

/// Commits en la nube (de todos los proyectos).
fn commits(b: &MemBackend) -> usize {
    b.keys().iter().filter(|k| k.starts_with("tinta/proyectos/") && k.ends_with(".json") && !k.ends_with("borrado.json")).count()
}

/// Proyectos distintos en la nube.
fn proyectos(b: &MemBackend) -> usize {
    let mut ids: Vec<String> =
        b.keys().iter().filter_map(|k| k.strip_prefix("tinta/proyectos/").and_then(|r| r.split_once('/')).map(|(p, _)| p.to_string())).collect();
    ids.dedup();
    ids.len()
}

/// Backend en memoria que tarda en subir (para que dos peticiones coincidan).
struct Lento(Arc<MemBackend>);

impl Backend for Lento {
    fn put<'a>(&'a self, key: &'a str, data: Vec<u8>) -> BoxFut<'a, ()> {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(60)).await;
            self.0.put(key, data).await
        })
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
        self.0.delete(key)
    }
}

#[tokio::test]
async fn al_guardar_espera_la_calma_y_sube_una_vez() {
    let mem = MemBackend::new();
    let e = Equipo::new(mem.clone(), Mode::Save, false);
    let dir = e.crear("tesis");
    e.cloud.set_quiet(Duration::from_millis(200));
    let stop = e.arrancar();
    for _ in 0..3 {
        e.cloud.saved(&dir);
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
    assert_eq!(commits(&mem), 0, "aún no hubo 200 ms de calma");
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(commits(&mem), 1);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(commits(&mem), 1, "una sola subida");
    stop.cancel();
}

#[tokio::test]
async fn modo_manual_no_sube_solo() {
    let mem = MemBackend::new();
    let e = Equipo::new(mem.clone(), Mode::Manual, false);
    let dir = e.crear("tesis");
    e.cloud.set_quiet(Duration::from_millis(50));
    let stop = e.arrancar();
    e.cloud.saved(&dir);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(commits(&mem), 0);
    e.cloud.sync_now(None).await.unwrap();
    assert_eq!(commits(&mem), 1);
    stop.cancel();
}

#[tokio::test]
async fn proyecto_excluido_no_se_sube() {
    let mem = MemBackend::new();
    let e = Equipo::new(mem.clone(), Mode::Save, false);
    let tesis = e.crear("tesis");
    e.crear("otro");
    e.cloud.store.set_excluded("tesis", true).unwrap();
    e.cloud.set_quiet(Duration::from_millis(50));
    let stop = e.arrancar();
    e.cloud.saved(&tesis);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(commits(&mem), 0);
    e.cloud.sync_now(None).await.unwrap();
    assert_eq!((proyectos(&mem), commits(&mem)), (1, 1));
    assert!(!tesis.join(".tinta").join("nube.json").exists());
    assert!(e.cloud.sync_now(Some("tesis".into())).await.is_err());
    stop.cancel();
}

#[tokio::test]
async fn un_trabajo_por_proyecto() {
    let mem = MemBackend::new();
    let e = Equipo::new(Arc::new(Lento(mem.clone())), Mode::Manual, false);
    e.crear("tesis");
    let (a, b) = tokio::join!(e.cloud.sync_now(Some("tesis".into())), e.cloud.sync_now(Some("tesis".into())));
    a.unwrap();
    b.unwrap();
    assert_eq!((proyectos(&mem), commits(&mem)), (1, 1));
}

#[tokio::test]
async fn una_peticion_durante_un_trabajo_no_se_pierde() {
    let mem = MemBackend::new();
    let e = Equipo::new(Arc::new(Lento(mem.clone())), Mode::Manual, false);
    let dir = e.crear("tesis");
    let c = e.cloud.clone();
    let primero = tokio::spawn(async move { c.sync_now(Some("tesis".into())).await });
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(e.cloud.status()["projects"]["tesis"]["state"], "running");
    std::fs::write(dir.join("nuevo.tex"), "hola\n").unwrap();
    e.cloud.sync_now(Some("tesis".into())).await.unwrap();
    primero.await.unwrap().unwrap();
    assert_eq!(commits(&mem), 2, "la segunda petición sube el cambio hecho durante la primera");
    assert_eq!(e.cloud.status()["projects"]["tesis"]["state"], "uploaded");
}

#[tokio::test]
async fn con_sync_baja_los_proyectos_nuevos() {
    let mem = MemBackend::new();
    let a = Equipo::new(mem.clone(), Mode::Manual, true);
    let b = Equipo::new(mem.clone(), Mode::Manual, true);
    let tesis = a.crear("tesis");
    std::fs::write(tesis.join("cap1.tex"), "capítulo\n").unwrap();
    let ignorado = a.crear("ignorado");
    let borrado = a.crear("borrado");
    a.cloud.sync_now(None).await.unwrap();
    let pid = |d: &PathBuf| tinta::cloud::format::load_state(d).unwrap().project_id;
    b.cloud.store.set_ignored(&pid(&ignorado), true).unwrap();
    mem.put(&format!("tinta/proyectos/{}/borrado.json", pid(&borrado)), br#"{"time":1,"device":"a","device_name":"A","last_commit":null}"#.to_vec())
        .await
        .unwrap();

    b.cloud.sync_now(None).await.unwrap();
    assert_eq!(std::fs::read_to_string(b.root.join("tesis").join("cap1.tex")).unwrap(), "capítulo\n");
    assert!(!b.root.join("ignorado").exists());
    assert!(!b.root.join("borrado").exists());

    b.cloud.sync_now(None).await.unwrap();
    assert!(!b.root.join("tesis (2)").exists(), "no se vuelve a bajar");
}

#[tokio::test]
async fn al_arrancar_con_sync_respalda_y_baja() {
    let mem = MemBackend::new();
    let a = Equipo::new(mem.clone(), Mode::Manual, true);
    a.crear("tesis");
    let stop = a.arrancar();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(commits(&mem), 1);
    let b = Equipo::new(mem.clone(), Mode::Manual, true);
    let stop_b = b.arrancar();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(b.root.join("tesis").join("main.tex").exists());
    stop.cancel();
    stop_b.cancel();
}

#[tokio::test]
async fn reintenta_tras_un_fallo_y_el_estado_lo_refleja() {
    let mem = MemBackend::new();
    let e = Equipo::new(mem.clone(), Mode::Save, false);
    let dir = e.crear("tesis");
    e.cloud.set_quiet(Duration::from_millis(50));
    e.cloud.set_backoff(vec![Duration::from_millis(300)]);
    mem.fail_reads(true);
    let stop = e.arrancar();
    e.cloud.saved(&dir);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let st = e.cloud.status();
    assert_eq!(st["health"], serde_json::Value::Null);
    assert_eq!(st["destinations"][0]["id"], "mem");
    assert_eq!(st["destinations"][0]["ok"], false);
    assert!(st["destinations"][0]["error"].is_string());
    assert_eq!(st["projects"]["tesis"]["state"], "error");
    mem.fail_reads(false);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(commits(&mem), 1, "se reintentó solo");
    let st = e.cloud.status();
    assert_eq!(st["destinations"][0]["ok"], true);
    assert_eq!(st["destinations"][0]["error"], serde_json::Value::Null);
    assert!(st["destinations"][0]["last_ok"].is_u64());
    assert_eq!(st["projects"]["tesis"]["state"], "uploaded");
    assert!(st["projects"]["tesis"]["skipped"].is_array());
    stop.cancel();
}

#[tokio::test]
async fn nube_json_danado_se_ve_en_el_estado() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("nube.json");
    std::fs::write(&path, b"{ truncado").unwrap();
    let cloud = Cloud::new(CloudStore::new(path), t.path().to_path_buf());
    let st = cloud.status();
    assert!(st["health"].as_str().unwrap().contains("nube.json"));
    assert_eq!(st["destinations"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn el_bucle_termina_al_cerrar() {
    let mem = MemBackend::new();
    let e = Equipo::new(mem, Mode::Save, false);
    let t = CancellationToken::new();
    let h = tokio::spawn(e.cloud.clone().run(t.clone()));
    tokio::time::sleep(Duration::from_millis(50)).await;
    t.cancel();
    tokio::time::timeout(Duration::from_secs(2), h).await.expect("el bucle no terminó").unwrap();
}

#[tokio::test]
async fn la_espera_es_por_destino_y_no_por_proyecto() {
    let mem = MemBackend::new();
    let e = Equipo::new(mem.clone(), Mode::Save, false);
    let dirs: Vec<PathBuf> = ["a", "b", "c"].iter().map(|n| e.crear(n)).collect();
    e.cloud.set_quiet(Duration::from_millis(50));
    // Con tres fallos contados por proyecto, la espera saltaría a 10 s.
    e.cloud.set_backoff(vec![Duration::from_millis(300), Duration::from_secs(10)]);
    mem.fail_reads(true);
    let stop = e.arrancar();
    for d in &dirs {
        e.cloud.saved(d);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(e.cloud.status()["destinations"][0]["ok"], false);
    mem.fail_reads(false);
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!((proyectos(&mem), commits(&mem)), (3, 3), "los tres se reintentan tras la primera espera");
    stop.cancel();
}

/// Backend en memoria que tarda en leer (para observar una descarga en curso).
struct LentoAlLeer(Arc<MemBackend>);

impl Backend for LentoAlLeer {
    fn put<'a>(&'a self, key: &'a str, data: Vec<u8>) -> BoxFut<'a, ()> {
        self.0.put(key, data)
    }
    fn get<'a>(&'a self, key: &'a str) -> BoxFut<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(60)).await;
            self.0.get(key).await
        })
    }
    fn exists<'a>(&'a self, key: &'a str) -> BoxFut<'a, bool> {
        self.0.exists(key)
    }
    fn list<'a>(&'a self, prefix: &'a str) -> BoxFut<'a, Vec<String>> {
        self.0.list(prefix)
    }
    fn delete<'a>(&'a self, key: &'a str) -> BoxFut<'a, ()> {
        self.0.delete(key)
    }
}

#[tokio::test]
async fn la_descarga_tiene_el_cerrojo_del_proyecto() {
    let mem = MemBackend::new();
    let a = Equipo::new(mem.clone(), Mode::Manual, true);
    a.crear("tesis");
    a.cloud.sync_now(None).await.unwrap();
    let b = Equipo::new(Arc::new(LentoAlLeer(mem.clone())), Mode::Manual, true);
    let c = b.cloud.clone();
    let todo = tokio::spawn(async move { c.sync_now(None).await });
    let dir = b.root.join("tesis");
    let t0 = std::time::Instant::now();
    while !dir.exists() {
        assert!(t0.elapsed() < Duration::from_secs(5), "la descarga no empezó");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(20), b.cloud.lock_project("tesis")).await.is_err(),
        "mientras se baja, nadie más puede sincronizar ese proyecto"
    );
    b.cloud.sync_now(Some("tesis".into())).await.unwrap();
    assert!(dir.join("main.tex").exists(), "el respaldo esperó a la descarga");
    todo.await.unwrap().unwrap();
    assert_eq!(commits(&mem), 1);
}

#[tokio::test]
async fn al_abrir_un_proyecto_con_sync_se_sincroniza() {
    let mem = MemBackend::new();
    let e = Equipo::new(mem.clone(), Mode::Manual, true);
    let dir = e.crear("tesis");
    let stop = e.arrancar();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(commits(&mem), 1, "arranque");
    std::fs::write(dir.join("cap.tex"), "x\n").unwrap();
    e.cloud.opened(&dir);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(commits(&mem), 2, "al abrir");
    stop.cancel();

    // Sin sincronizar, abrir no sube nada.
    let mem2 = MemBackend::new();
    let f = Equipo::new(mem2.clone(), Mode::Manual, false);
    let dir2 = f.crear("tesis");
    let stop = f.arrancar();
    f.cloud.opened(&dir2);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(commits(&mem2), 0);
    stop.cancel();
}

#[tokio::test]
async fn crear_el_hub_avisa_de_proyecto_abierto() {
    let t = tempfile::tempdir().unwrap();
    let collab = tinta::collab::Collab::new(Arc::new(tinta::compile::Compiler::new(Duration::from_secs(5), false)));
    let avisos = Arc::new(std::sync::Mutex::new(Vec::<PathBuf>::new()));
    let a = avisos.clone();
    let _ = collab.on_opened.set(Arc::new(move |d: &std::path::Path| a.lock().unwrap().push(d.to_path_buf())));
    collab.hub(t.path());
    collab.hub(t.path());
    assert_eq!(*avisos.lock().unwrap(), vec![t.path().to_path_buf()], "una vez, al crearlo");
}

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

/// Espera (hasta 5 s) a que se cumpla `f`.
async fn esperar(mut f: impl FnMut() -> bool) -> bool {
    for _ in 0..100 {
        if f() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[tokio::test]
async fn el_visor_baja_al_arrancar_y_trae_los_cambios_sin_escribir_en_la_nube() {
    let mem = MemBackend::new();
    let pc = Equipo::new(mem.clone(), Mode::Manual, false);
    let tesis = pc.crear("tesis");
    std::fs::write(tesis.join("cap1.tex"), "uno\n").unwrap();
    std::fs::create_dir_all(tesis.join(".tinta/build")).unwrap();
    std::fs::write(tesis.join(".tinta/build/main.pdf"), "%PDF-1.5\nuno\n%%EOF\n").unwrap();
    pc.cloud.sync_now(None).await.unwrap();

    // El teléfono: horario manual y sin sincronizar guardados; el visor baja igualmente.
    let tel = Equipo::new(Arc::new(SoloLectura(mem.clone())), Mode::Manual, false);
    tel.cloud.set_viewer(true);
    let antes = mem.keys();
    let stop = tel.arrancar();
    let cap1 = tel.root.join("tesis").join("cap1.tex");
    assert!(esperar(|| cap1.is_file()).await, "el proyecto de la nube se baja solo al arrancar");
    let pdf = tel.root.join("tesis/.tinta/build/main.pdf");
    assert!(esperar(|| pdf.is_file()).await, "con su PDF");
    let st = tel.cloud.status();
    assert_eq!(st["viewer"], true);

    // Cambios en el escritorio: «Sincronizar» los trae.
    std::fs::write(tesis.join("cap1.tex"), "dos\n").unwrap();
    pc.cloud.sync_now(None).await.unwrap();
    let antes_2 = mem.keys();
    tel.cloud.sync_now(None).await.unwrap();
    assert_eq!(std::fs::read_to_string(&cap1).unwrap(), "dos\n");
    assert_eq!(tel.cloud.status()["projects"]["tesis"]["state"], "pulled");

    // Guardar no programa nada y una vuelta más deja todo igual.
    tel.cloud.saved(&tel.root.join("tesis"));
    assert_eq!(tel.cloud.status()["pending"], serde_json::json!([]));
    tel.cloud.sync_now(Some("tesis".into())).await.unwrap();
    assert_eq!(tel.cloud.status()["projects"]["tesis"]["state"], "up_to_date");
    assert_eq!(mem.keys(), antes_2);
    assert!(antes.iter().all(|k| antes_2.contains(k)));
    stop.cancel();
}

#[tokio::test]
async fn el_visor_avisa_de_varias_cabezas() {
    let mem = MemBackend::new();
    let a = Equipo::new(mem.clone(), Mode::Manual, true);
    let tesis = a.crear("tesis");
    a.cloud.sync_now(None).await.unwrap();
    let b = Equipo::new(mem.clone(), Mode::Manual, true);
    b.cloud.sync_now(None).await.unwrap();
    // Sin sincronizar, cada uno sube su cambio sobre la misma base: dos cabezas.
    a.cloud.store.set_schedule(Mode::Manual, 5, false).unwrap();
    b.cloud.store.set_schedule(Mode::Manual, 5, false).unwrap();
    std::fs::write(tesis.join("a.tex"), "a\n").unwrap();
    std::fs::write(b.root.join("tesis").join("b.tex"), "b\n").unwrap();
    a.cloud.sync_now(None).await.unwrap();
    b.cloud.sync_now(None).await.unwrap();

    let tel = Equipo::new(Arc::new(SoloLectura(mem.clone())), Mode::Manual, false);
    tel.cloud.set_viewer(true);
    tel.cloud.sync_now(None).await.unwrap();
    let p = &tel.cloud.status()["projects"]["tesis"];
    assert_eq!(p["several_heads"], true, "{p}");
}
