//! API local de la nube: destinos, programa, conflictos y borrado, con un destino en memoria.
//! Nada de esto debe verse por el túnel ni sin `Origin` local, ni devolver secretos.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;

use tinta::cloud::config::{CloudStore, Creds, Destination};
use tinta::cloud::engine::{Ctx, Outcome, Target, download, sync_project};
use tinta::cloud::format;
use tinta::cloud::s3::S3Config;
use tinta::cloud::scheduler::Cloud;
use tinta::cloud::{Backend, MemBackend};
use tinta::config::Config;
use tinta::server::{self, Shared};

const H: &str = "127.0.0.1:4646";
const O: &str = "http://127.0.0.1:4646";
const SECRETO: &str = "SUPERSECRETO987654";

fn s3(secret: &str, endpoint: &str) -> S3Config {
    S3Config {
        endpoint: endpoint.into(),
        region: "us-east-1".into(),
        bucket: "falso".into(),
        access_key: "AKIAFALSA".into(),
        secret_key: secret.into(),
    }
}

fn destino(id: &str) -> Destination {
    Destination { id: id.into(), provider: "s3-otro".into(), label: "Pruebas".into(), primary: false, creds: Creds::S3(s3(SECRETO, "https://s3.example.com")) }
}

/// Servidor con un destino «d1» (en memoria) ya configurado; `extra` son más backends por id.
fn state(extra: Vec<(&str, Arc<dyn Backend>)>) -> (tempfile::TempDir, Shared, Arc<MemBackend>) {
    let t = tempfile::tempdir().unwrap();
    let mem = MemBackend::new();
    let mut m: HashMap<String, Arc<dyn Backend>> = HashMap::from([("d1".to_string(), mem.clone() as Arc<dyn Backend>)]);
    m.extend(extra.into_iter().map(|(k, v)| (k.to_string(), v)));
    let nube = t.path().join("ajustes").join("nube.json");
    let cfg = Config { dir: t.path().join("proyectos"), port: 4646, compile_timeout_secs: 60, max_upload_bytes: 1 << 20, tex_check: true, mobile: false };
    let st = server::build_state_with(cfg, |root, _| {
        let store = CloudStore::new(nube);
        store.add(destino("d1")).unwrap();
        Cloud::with_backends(store, root, m)
    })
    .unwrap();
    (t, st, mem)
}

async fn call(st: &Shared, method: &str, uri: &str, body: Value, origin: bool) -> (StatusCode, Value) {
    let mut b = Request::builder().method(method).uri(uri).header("host", H);
    if origin {
        b = b.header("origin", O);
    }
    let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
    let r = server::local_router(st.clone()).oneshot(b.header("content-type", "application/json").body(body).unwrap()).await.unwrap();
    let code = r.status();
    let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
    (code, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn api(st: &Shared, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
    call(st, method, uri, body, true).await
}

fn lineas(n: usize) -> String {
    (1..=n).map(|i| format!("linea {i}\n")).collect()
}

fn cambiar(texto: &str, linea: usize, nuevo: &str) -> String {
    texto.lines().enumerate().map(|(i, l)| if i + 1 == linea { format!("{nuevo}\n") } else { format!("{l}\n") }).collect()
}

fn proyecto(st: &Shared, nombre: &str) -> PathBuf {
    let dir = tinta::projects::create(&st.root, nombre).unwrap();
    std::fs::write(dir.join("main.tex"), lineas(10)).unwrap();
    dir
}

async fn respaldar(st: &Shared, nombre: &str) {
    st.cloud.sync_now(Some(nombre.to_string())).await.unwrap();
}

fn ctx_de<'a>(targets: &'a [Target], device: &'a str) -> Ctx<'a> {
    Ctx { targets, sync: true, device, device_name: device }
}

#[tokio::test]
async fn no_se_ve_por_el_tunel() {
    let (_t, st, _) = state(vec![]);
    st.set_public_host(Some("prueba.trycloudflare.com".into()));
    for uri in ["/api/nube", "/api/nube/remotos", "/nube", "/nube/ajustes"] {
        let r = server::remote_router(st.clone())
            .oneshot(Request::builder().uri(uri).header("host", "prueba.trycloudflare.com").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_ne!(r.status(), StatusCode::OK, "{uri}");
    }
    // En local sí.
    let r = server::local_router(st.clone()).oneshot(Request::builder().uri("/nube").header("host", H).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
}

#[tokio::test]
async fn post_sin_origin_es_rechazado() {
    let (_t, st, _) = state(vec![]);
    for (m, u) in [
        ("POST", "/api/nube/respaldar"),
        ("PATCH", "/api/nube/programa"),
        ("DELETE", "/api/nube/destinos/d1"),
        ("POST", "/api/nube/destinos/d1/principal"),
    ] {
        let (c, _) = call(&st, m, u, json!({}), false).await;
        assert_eq!(c, StatusCode::FORBIDDEN, "{m} {u}");
    }
    assert_eq!(st.cloud.store.load().destinations.len(), 1);
}

#[tokio::test]
async fn get_no_devuelve_secretos() {
    let (_t, st, _) = state(vec![]);
    let (c, v) = api(&st, "GET", "/api/nube", Value::Null).await;
    assert_eq!(c, StatusCode::OK);
    let txt = v.to_string();
    assert!(!txt.contains(SECRETO), "{txt}");
    assert!(!txt.contains("AKIAFALSA"), "{txt}");
    assert_eq!(v["settings"]["destinations"][0]["hint"], "7654");
    assert!(v["status"]["destinations"].is_array());
    assert!(v["error"].is_null());
}

#[tokio::test]
async fn nube_json_danado_se_avisa() {
    let (t, st, _) = state(vec![]);
    std::fs::write(t.path().join("ajustes").join("nube.json"), "{ esto no es json").unwrap();
    let (c, v) = api(&st, "GET", "/api/nube", Value::Null).await;
    assert_eq!(c, StatusCode::OK);
    assert!(v["error"].as_str().unwrap().contains("dañado"), "{v}");
}

#[tokio::test]
async fn destinos_se_prueban_antes_de_guardar() {
    let roto = MemBackend::new();
    roto.fail_next_puts(1);
    let bueno = MemBackend::new();
    let (_t, st, _) = state(vec![("roto", roto as Arc<dyn Backend>), ("bueno", bueno.clone() as Arc<dyn Backend>)]);
    let cuerpo = |id: &str, secret: &str| {
        json!({ "id": id, "provider": "s3-otro", "label": "Otro", "creds": { "kind": "s3", "endpoint": "https://s3.example.com",
            "region": "us-east-1", "bucket": "b", "access_key": "AKIAX", "secret_key": secret } })
    };
    // Falla la prueba: 400, no se guarda y el mensaje no trae el secreto.
    let (c, v) = api(&st, "POST", "/api/nube/destinos", cuerpo("roto", "OTROSECRETO12345")).await;
    assert_eq!(c, StatusCode::BAD_REQUEST, "{v}");
    assert!(!v.to_string().contains("OTROSECRETO12345"));
    assert_eq!(st.cloud.store.load().destinations.len(), 1);
    // Pasa la prueba: se guarda y no hay secretos en la respuesta.
    let (c, v) = api(&st, "POST", "/api/nube/destinos", cuerpo("bueno", "OTROSECRETO12345")).await;
    assert_eq!(c, StatusCode::OK, "{v}");
    assert!(!v.to_string().contains("OTROSECRETO12345"));
    assert_eq!(st.cloud.store.load().destinations.len(), 2);
    assert!(bueno.keys().is_empty(), "el objeto de prueba se borra");
    // Destino real inalcanzable: 400 sin secretos.
    let (c, v) = api(
        &st,
        "POST",
        "/api/nube/destinos",
        json!({ "provider": "s3-otro", "label": "X", "creds": {
            "kind": "s3", "endpoint": "http://127.0.0.1:1", "region": "us-east-1", "bucket": "b", "access_key": "AK", "secret_key": "TERCERSECRETO999" } }),
    )
    .await;
    assert_eq!(c, StatusCode::BAD_REQUEST, "{v}");
    assert!(!v.to_string().contains("TERCERSECRETO999"));
    // Probar, principal y quitar.
    let (c, _) = api(&st, "POST", "/api/nube/destinos/bueno/probar", json!({})).await;
    assert_eq!(c, StatusCode::OK);
    let (c, _) = api(&st, "POST", "/api/nube/destinos/nada/probar", json!({})).await;
    assert_eq!(c, StatusCode::NOT_FOUND);
    let (c, _) = api(&st, "POST", "/api/nube/destinos/bueno/principal", json!({})).await;
    assert_eq!(c, StatusCode::OK);
    assert!(st.cloud.store.load().destinations.iter().any(|d| d.id == "bueno" && d.primary));
    let (c, _) = api(&st, "DELETE", "/api/nube/destinos/bueno", Value::Null).await;
    assert_eq!(c, StatusCode::OK);
    assert_eq!(st.cloud.store.load().destinations.len(), 1);
}

#[tokio::test]
async fn programa_respaldar_y_excluir() {
    let (_t, st, mem) = state(vec![]);
    let (c, v) = api(&st, "PATCH", "/api/nube/programa", json!({ "mode": "interval", "interval_min": 15, "sync": true })).await;
    assert_eq!(c, StatusCode::OK, "{v}");
    let s = st.cloud.store.load();
    assert_eq!((s.interval_min, s.sync), (15, true));
    let (c, _) = api(&st, "PATCH", "/api/nube/programa", json!({ "mode": "interval", "interval_min": 7, "sync": true })).await;
    assert_eq!(c, StatusCode::BAD_REQUEST);

    proyecto(&st, "tesis");
    let (c, _) = api(&st, "POST", "/api/nube/respaldar", json!({ "project": "tesis" })).await;
    assert_eq!(c, StatusCode::ACCEPTED);
    for _ in 0..200 {
        if !mem.keys().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(!mem.keys().is_empty(), "el respaldo debe subir algo");
    let (c, _) = api(&st, "POST", "/api/nube/respaldar", json!({ "project": "../fuera" })).await;
    assert_eq!(c, StatusCode::BAD_REQUEST);
    let (c, _) = api(&st, "POST", "/api/nube/respaldar", Value::Null).await;
    assert_eq!(c, StatusCode::ACCEPTED);

    let (c, _) = api(&st, "PATCH", "/api/nube/proyectos/tesis", json!({ "excluded": true })).await;
    assert_eq!(c, StatusCode::OK);
    assert_eq!(st.cloud.store.load().excluded, vec!["tesis".to_string()]);
    let (c, _) = api(&st, "POST", "/api/nube/respaldar", json!({ "project": "tesis" })).await;
    assert_eq!(c, StatusCode::BAD_REQUEST);
    let (c, _) = api(&st, "PATCH", "/api/nube/proyectos/..", json!({ "excluded": true })).await;
    assert_ne!(c, StatusCode::OK);
}

#[tokio::test]
async fn renombrar_espera_a_la_nube_y_mueve_sus_ajustes() {
    let (_t, st, _mem) = state(vec![]);
    proyecto(&st, "tesis");
    proyecto(&st, "otro");
    respaldar(&st, "tesis").await;
    st.cloud.store.set_excluded("tesis", true).unwrap();
    st.cloud.store.set_excluded("otro", true).unwrap();
    assert!(st.cloud.status()["projects"]["tesis"].is_object());
    // Mientras una sincronización de «tesis» tiene el cerrojo, el renombrado espera.
    let cerrojo = st.cloud.lock_project("tesis").await;
    let st2 = st.clone();
    let mut renombrar = tokio::spawn(async move { api(&st2, "PATCH", "/api/projects/tesis", json!({ "name": "nuevo" })).await });
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(300), &mut renombrar).await.is_err(),
        "renombrar no debe correr a la vez que la sincronización"
    );
    assert!(st.root.join("tesis").exists());
    drop(cerrojo);
    let (c, v) = renombrar.await.unwrap();
    assert_eq!(c, StatusCode::OK, "{v}");
    assert!(!st.root.join("tesis").exists() && st.root.join("nuevo").join("main.tex").exists());
    // «No respaldar» y el estado de la interfaz siguen al proyecto.
    let mut ex = st.cloud.store.load().excluded;
    ex.sort();
    assert_eq!(ex, vec!["nuevo".to_string(), "otro".to_string()]);
    let s = st.cloud.status();
    assert!(s["projects"]["tesis"].is_null(), "{s}");
    assert!(s["projects"]["nuevo"].is_object(), "{s}");
}

#[tokio::test]
async fn remotos_y_descarga() {
    let (t, st, mem) = state(vec![]);
    // Otro equipo sube «articulo».
    let otro = t.path().join("otro");
    std::fs::create_dir_all(otro.join("articulo")).unwrap();
    std::fs::write(otro.join("articulo").join("main.tex"), lineas(4)).unwrap();
    let targets = [Target { id: "d1".into(), backend: mem.clone() }];
    let rep = sync_project(&otro.join("articulo"), "articulo", &ctx_de(&targets, "otro")).await;
    assert!(matches!(rep.outcome, Outcome::Uploaded { .. }), "{rep:?}");
    let pid = format::load_state(&otro.join("articulo")).unwrap().project_id;

    let (c, v) = api(&st, "GET", "/api/nube/remotos", Value::Null).await;
    assert_eq!(c, StatusCode::OK, "{v}");
    assert_eq!(v[0]["id"], pid);
    assert_eq!(v[0]["name"], "articulo");

    let (c, v) = api(&st, "POST", &format!("/api/nube/remotos/{pid}/descargar"), json!({})).await;
    assert_eq!(c, StatusCode::OK, "{v}");
    assert_eq!(v["name"], "articulo");
    assert_eq!(std::fs::read_to_string(st.root.join("articulo").join("main.tex")).unwrap(), lineas(4));
    // Otra vez: el nombre está ocupado y baja con « (2)».
    let (_, v) = api(&st, "POST", &format!("/api/nube/remotos/{pid}/descargar"), json!({})).await;
    assert_eq!(v["name"], "articulo (2)");
    let (c, _) = api(&st, "POST", "/api/nube/remotos/noexiste/descargar", json!({})).await;
    assert_eq!(c, StatusCode::BAD_REQUEST);
}

/// Deja `tesis` con un conflicto en `main.tex` (este equipo contra «pc» en la nube).
async fn con_conflicto(t: &Path, st: &Shared, mem: &Arc<MemBackend>) -> (PathBuf, String) {
    let dir = proyecto(st, "tesis");
    respaldar(st, "tesis").await;
    let pid = format::load_state(&dir).unwrap().project_id;
    let targets = [Target { id: "d1".into(), backend: mem.clone() as Arc<dyn Backend> }];
    let pc = t.join("pc");
    std::fs::create_dir_all(&pc).unwrap();
    let nombre = download(&pc, &pid, &ctx_de(&targets, "pc")).await.unwrap();
    let pcdir = pc.join(nombre);
    std::fs::write(pcdir.join("main.tex"), cambiar(&lineas(10), 2, "DOS en pc")).unwrap();
    let rep = sync_project(&pcdir, "tesis", &ctx_de(&targets, "pc")).await;
    assert!(matches!(rep.outcome, Outcome::Uploaded { .. }), "{rep:?}");
    // El equipo local cambia la misma línea; sincronizar está apagado: sube sin unir.
    std::fs::write(dir.join("main.tex"), cambiar(&lineas(10), 2, "DOS en cel")).unwrap();
    respaldar(st, "tesis").await;
    (dir, pid)
}

#[tokio::test]
async fn conflictos_ida_y_vuelta() {
    let (t, st, mem) = state(vec![]);
    let (dir, _) = con_conflicto(t.path(), &st, &mem).await;
    // Con sincronizar activo, la vuelta siguiente lo marca en conflicto.
    api(&st, "PATCH", "/api/nube/programa", json!({ "mode": "manual", "interval_min": 15, "sync": true })).await;
    respaldar(&st, "tesis").await;
    let (_, v) = api(&st, "GET", "/api/nube", Value::Null).await;
    assert_eq!(v["status"]["projects"]["tesis"]["state"], "conflict", "{v}");
    let (c, v) = api(&st, "GET", "/api/nube/proyectos/tesis/conflictos", Value::Null).await;
    assert_eq!(c, StatusCode::OK, "{v}");
    assert_eq!(v["conflicts"].as_array().unwrap().len(), 1);
    assert_eq!(v["conflicts"][0]["path"], "main.tex");
    assert!(v["merged"].is_number());
    let visto = v["conflicts"].clone();

    // El archivo cambia mientras el usuario decide: 409 y no se toca.
    let editado = cambiar(&cambiar(&lineas(10), 2, "DOS en cel"), 7, "siete editado");
    std::fs::write(dir.join("main.tex"), &editado).unwrap();
    let resol = json!([{ "path": "main.tex", "picks": ["remote"] }]);
    let (c, v) = api(&st, "POST", "/api/nube/proyectos/tesis/conflictos", json!({ "seen": visto, "resolutions": resol })).await;
    assert_eq!(c, StatusCode::CONFLICT, "{v}");
    assert_eq!(std::fs::read_to_string(dir.join("main.tex")).unwrap(), editado);

    // Vuelve a verlos y resuelve.
    let (_, v) = api(&st, "GET", "/api/nube/proyectos/tesis/conflictos", Value::Null).await;
    let (c, out) = api(&st, "POST", "/api/nube/proyectos/tesis/conflictos", json!({ "seen": v["conflicts"], "resolutions": resol })).await;
    assert_eq!(c, StatusCode::OK, "{out}");
    assert!(std::fs::read_to_string(dir.join("main.tex")).unwrap().contains("DOS en pc"));
    assert!(!format::load_state(&dir).unwrap().conflict);
    let (_, v) = api(&st, "GET", "/api/nube/proyectos/tesis/conflictos", Value::Null).await;
    assert_eq!(v["conflicts"].as_array().unwrap().len(), 0);
    // El estado que ve la interfaz (icono del editor, sección Nube) deja de decir «conflicto».
    let (_, v) = api(&st, "GET", "/api/nube", Value::Null).await;
    assert_eq!(v["status"]["projects"]["tesis"]["state"], out["state"], "{v}");
    assert_ne!(v["status"]["projects"]["tesis"]["state"], "conflict");
}

#[tokio::test]
async fn borrar_proyecto_con_nube_deja_marca() {
    let (_t, st, mem) = state(vec![]);
    let dir = proyecto(&st, "tesis");
    respaldar(&st, "tesis").await;
    let pid = format::load_state(&dir).unwrap().project_id;
    let (c, v) = api(&st, "DELETE", "/api/projects/tesis?nube=1", Value::Null).await;
    assert_eq!(c, StatusCode::OK, "{v}");
    assert!(!dir.exists());
    assert!(mem.keys().contains(&format!("tinta/proyectos/{pid}/borrado.json")), "{:?}", mem.keys());
}

#[tokio::test]
async fn borrar_sin_nube_ignora_el_proyecto_y_si_falla_la_marca_no_se_borra() {
    let (_t, st, mem) = state(vec![]);
    let dir = proyecto(&st, "tesis");
    respaldar(&st, "tesis").await;
    let pid = format::load_state(&dir).unwrap().project_id;
    let (c, _) = api(&st, "DELETE", "/api/projects/tesis", Value::Null).await;
    assert_eq!(c, StatusCode::OK);
    assert!(!dir.exists());
    assert!(!mem.keys().iter().any(|k| k.ends_with("borrado.json")));
    assert!(st.cloud.store.load().ignored.contains(&pid));

    // Con la marca imposible de escribir, el proyecto se queda donde está.
    let dir = proyecto(&st, "otro");
    respaldar(&st, "otro").await;
    mem.fail_next_puts(5);
    let (c, v) = api(&st, "DELETE", "/api/projects/otro?nube=1", Value::Null).await;
    assert_ne!(c, StatusCode::OK, "{v}");
    assert!(dir.exists());
}

#[tokio::test]
async fn volver_a_respaldar_da_id_nuevo() {
    let (_t, st, _mem) = state(vec![]);
    let dir = proyecto(&st, "tesis");
    respaldar(&st, "tesis").await;
    let mut s = format::load_state(&dir).unwrap();
    let viejo = s.project_id.clone();
    s.unsynced_after_delete = true;
    format::save_state(&dir, &s).unwrap();
    let (c, v) = api(&st, "POST", "/api/nube/proyectos/tesis/volver-a-respaldar", json!({})).await;
    assert_eq!(c, StatusCode::OK, "{v}");
    let nuevo = v["project_id"].as_str().unwrap().to_string();
    assert_ne!(nuevo, viejo);
    for _ in 0..200 {
        let s = format::load_state(&dir).unwrap();
        if !s.bases.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let s = format::load_state(&dir).unwrap();
    assert_eq!(s.project_id, nuevo);
    assert!(!s.unsynced_after_delete);
    assert!(!s.bases.is_empty(), "debe respaldarse con el id nuevo");
}

#[tokio::test]
async fn volver_a_respaldar_sube_el_pdf() {
    let (_t, st, mem) = state(vec![]);
    let dir = proyecto(&st, "tesis");
    let pdf = b"%PDF-1.7\nuno\n%%EOF\n";
    std::fs::create_dir_all(tinta::compile::build_dir(&dir)).unwrap();
    std::fs::write(tinta::compile::build_dir(&dir).join("main.pdf"), pdf).unwrap();
    respaldar(&st, "tesis").await;
    assert!(format::load_state(&dir).unwrap().last_pdf.is_some());
    let (c, v) = api(&st, "POST", "/api/nube/proyectos/tesis/volver-a-respaldar", json!({})).await;
    assert_eq!(c, StatusCode::OK, "{v}");
    let nuevo = v["project_id"].as_str().unwrap().to_string();
    for _ in 0..200 {
        if !format::load_state(&dir).unwrap().bases.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let prefijo = format!("tinta/proyectos/{nuevo}/");
    let claves: Vec<String> = mem.keys().into_iter().filter(|k| k.starts_with(&prefijo)).collect();
    assert_eq!(claves.len(), 1, "{claves:?}");
    let commit: format::Commit = serde_json::from_slice(&mem.get(&claves[0]).await.unwrap().unwrap()).unwrap();
    let sha = tinta::cloud::util::sha256_hex(pdf);
    assert_eq!(commit.pdf.expect("el primer commit del id nuevo lleva el PDF").sha256, sha);
    assert_eq!(format::load_state(&dir).unwrap().last_pdf, Some(sha));
}

#[tokio::test]
async fn get_lista_los_proyectos_con_respaldo() {
    let (_t, st, _mem) = state(vec![]);
    let dir = proyecto(&st, "tesis");
    proyecto(&st, "suelto");
    respaldar(&st, "tesis").await;
    let pid = format::load_state(&dir).unwrap().project_id;
    let (c, v) = api(&st, "GET", "/api/nube", Value::Null).await;
    assert_eq!(c, StatusCode::OK);
    // Con estado de nube guardado (para ofrecer «Borrarlo también de la nube»).
    assert_eq!(v["backed_up"], json!([{ "name": "tesis", "id": pid }]), "{v}");
}

/// Respuesta sin interpretar (para mirar cabeceras y bytes).
async fn crudo(st: &Shared, uri: &str) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let req = Request::builder().method("GET").uri(uri).header("host", H).body(Body::empty()).unwrap();
    let r = server::local_router(st.clone()).oneshot(req).await.unwrap();
    let (code, headers) = (r.status(), r.headers().clone());
    let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
    (code, headers, bytes.to_vec())
}

const PNG_AQUI: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\raqui";
const PNG_PC: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rpc";

/// Deja `tesis` con conflictos binarios: `figura.png` (imagen) y `datos.bin` (no imagen),
/// distintos aquí y en «pc».
async fn con_conflicto_binario(t: &Path, st: &Shared, mem: &Arc<MemBackend>) -> PathBuf {
    let dir = proyecto(st, "tesis");
    std::fs::write(dir.join("figura.png"), b"\x89PNG\r\n\x1a\n\0base").unwrap();
    std::fs::write(dir.join("datos.bin"), b"\0base").unwrap();
    respaldar(st, "tesis").await;
    let pid = format::load_state(&dir).unwrap().project_id;
    let targets = [Target { id: "d1".into(), backend: mem.clone() as Arc<dyn Backend> }];
    let pc = t.join("pc");
    std::fs::create_dir_all(&pc).unwrap();
    let nombre = download(&pc, &pid, &ctx_de(&targets, "pc")).await.unwrap();
    let pcdir = pc.join(nombre);
    std::fs::write(pcdir.join("figura.png"), PNG_PC).unwrap();
    std::fs::write(pcdir.join("datos.bin"), b"\0<html><script>pc</script>").unwrap();
    let rep = sync_project(&pcdir, "tesis", &ctx_de(&targets, "pc")).await;
    assert!(matches!(rep.outcome, Outcome::Uploaded { .. }), "{rep:?}");
    std::fs::write(dir.join("figura.png"), PNG_AQUI).unwrap();
    std::fs::write(dir.join("datos.bin"), b"\0aqui").unwrap();
    respaldar(st, "tesis").await;
    dir
}

#[tokio::test]
async fn objeto_de_un_conflicto_se_sirve_con_tipo_seguro() {
    let (t, st, mem) = state(vec![]);
    con_conflicto_binario(t.path(), &st, &mem).await;
    let (c, v) = api(&st, "GET", "/api/nube/proyectos/tesis/conflictos", Value::Null).await;
    assert_eq!(c, StatusCode::OK, "{v}");
    let remota = |p: &str| {
        let c = v["conflicts"].as_array().unwrap().iter().find(|c| c["path"] == p).unwrap_or_else(|| panic!("{v}"));
        assert_eq!(c["kind"], "binary");
        c["remote"]["sha256"].as_str().unwrap().to_string()
    };
    let (png, bin) = (remota("figura.png"), remota("datos.bin"));

    // Imagen: tipo por los primeros bytes, en línea.
    let (c, hs, body) = crudo(&st, &format!("/api/nube/proyectos/tesis/objeto/{png}")).await;
    assert_eq!(c, StatusCode::OK);
    assert_eq!(hs["content-type"], "image/png");
    assert!(hs.get("content-disposition").is_none());
    assert_eq!(body, PNG_PC);

    // Lo demás nunca se sirve como algo que el navegador interprete.
    let (c, hs, body) = crudo(&st, &format!("/api/nube/proyectos/tesis/objeto/{bin}")).await;
    assert_eq!(c, StatusCode::OK);
    assert_eq!(hs["content-type"], "application/octet-stream");
    assert_eq!(hs["content-disposition"], "attachment");
    assert_eq!(body, b"\0<html><script>pc</script>");

    // Solo objetos de los conflictos actuales, y huellas bien formadas.
    let local = tinta::cloud::util::sha256_hex(PNG_AQUI);
    let (c, _, _) = crudo(&st, &format!("/api/nube/proyectos/tesis/objeto/{local}")).await;
    assert_eq!(c, StatusCode::NOT_FOUND);
    let (c, _, _) = crudo(&st, &format!("/api/nube/proyectos/tesis/objeto/{}", "0".repeat(64))).await;
    assert_eq!(c, StatusCode::NOT_FOUND);
    for malo in ["abc", &png.to_uppercase(), &format!("{png}0"), "..%2F..%2Fnube.json"] {
        let (c, _, _) = crudo(&st, &format!("/api/nube/proyectos/tesis/objeto/{malo}")).await;
        assert_eq!(c, StatusCode::BAD_REQUEST, "{malo}");
    }
    let (c, _, _) = crudo(&st, &format!("/api/nube/proyectos/noexiste/objeto/{png}")).await;
    assert!(c.is_client_error());

    // Ni por el túnel.
    st.set_public_host(Some("prueba.trycloudflare.com".into()));
    let r = server::remote_router(st.clone())
        .oneshot(Request::builder().uri(format!("/api/nube/proyectos/tesis/objeto/{png}")).header("host", "prueba.trycloudflare.com").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_ne!(r.status(), StatusCode::OK);
}

#[tokio::test]
async fn estado_dice_que_proyectos_esperan_para_subir() {
    let (_t, st, _mem) = state(vec![]);
    let dir = proyecto(&st, "tesis");
    let (_, v) = api(&st, "PATCH", "/api/nube/programa", json!({ "mode": "save", "interval_min": 15, "sync": false })).await;
    assert!(v["settings"].is_object(), "{v}");
    st.cloud.saved(&dir);
    let (_, v) = api(&st, "GET", "/api/nube", Value::Null).await;
    assert_eq!(v["status"]["pending"], json!(["tesis"]), "{v}");
}

/// Con sincronizar activo, `tesis` queda en conflicto en el estado; devuelve los conflictos vistos.
async fn en_conflicto(t: &Path, st: &Shared, mem: &Arc<MemBackend>) -> (PathBuf, Value) {
    let (dir, _) = con_conflicto(t, st, mem).await;
    api(st, "PATCH", "/api/nube/programa", json!({ "mode": "manual", "interval_min": 15, "sync": true })).await;
    respaldar(st, "tesis").await;
    let (_, v) = api(st, "GET", "/api/nube/proyectos/tesis/conflictos", Value::Null).await;
    (dir, v["conflicts"].clone())
}

#[tokio::test]
async fn si_falla_la_subida_al_resolver_sigue_viendose_el_conflicto() {
    let (t, st, mem) = state(vec![]);
    let (_dir, visto) = en_conflicto(t.path(), &st, &mem).await;
    mem.fail_next_puts(1000);
    let resol = json!([{ "path": "main.tex", "picks": ["both"] }]);
    let (c, out) = api(&st, "POST", "/api/nube/proyectos/tesis/conflictos", json!({ "seen": visto, "resolutions": resol })).await;
    mem.fail_next_puts(0);
    assert_eq!(c, StatusCode::OK, "{out}");
    assert_eq!(out["state"], "error", "{out}");
    let (_, v) = api(&st, "GET", "/api/nube", Value::Null).await;
    let p = &v["status"]["projects"]["tesis"];
    assert_eq!(p["state"], "conflict", "{v}");
    assert!(p["message"].as_str().is_some_and(|m| !m.is_empty()), "{v}");
}

/// Ediciones del editor aún sin guardar (dentro del debounce) en un archivo de `tesis`.
fn editar_sin_guardar(st: &Shared, dir: &Path, rel: &str, linea: usize, nuevo: &str) -> Arc<tinta::collab::Room> {
    use yrs::{GetString, Text, Transact};
    // Como la API del editor: con la carpeta canónica del proyecto.
    let pdir = tinta::paths::project_dir(&st.root, "tesis").unwrap();
    let room = st.collab.join(&pdir, rel, &dir.join(rel)).unwrap();
    let doc = room.doc();
    let mut txn = doc.transact_mut();
    let texto = room.text.get_string(&txn);
    let ini: u32 = texto.lines().take(linea - 1).map(|l| l.len() as u32 + 1).sum();
    let largo = texto.lines().nth(linea - 1).unwrap().len() as u32;
    room.text.remove_range(&mut txn, ini, largo);
    room.text.insert(&mut txn, ini, nuevo);
    drop(txn);
    room
}

#[tokio::test]
async fn resolver_no_pierde_lo_que_el_editor_no_ha_guardado() {
    let resol = json!([{ "path": "main.tex", "picks": ["remote"] }]);
    // Edición sin guardar en el archivo en conflicto (aunque sea fuera del bloque): se guarda
    // antes, los conflictos ya no son los vistos y no se aplica nada.
    let (t, st, mem) = state(vec![]);
    let (dir, visto) = en_conflicto(t.path(), &st, &mem).await;
    let _room = editar_sin_guardar(&st, &dir, "main.tex", 7, "siete en el editor");
    let (c, v) = api(&st, "POST", "/api/nube/proyectos/tesis/conflictos", json!({ "seen": visto, "resolutions": resol })).await;
    assert_eq!(c, StatusCode::CONFLICT, "{v}");
    let disco = std::fs::read_to_string(dir.join("main.tex")).unwrap();
    assert!(disco.contains("siete en el editor") && disco.contains("DOS en cel"), "{disco}");

    // Edición sin guardar en otro archivo: se resuelve y el resultado la conserva.
    let (t, st, mem) = state(vec![]);
    let (dir, visto) = en_conflicto(t.path(), &st, &mem).await;
    std::fs::write(dir.join("notas.tex"), "uno
dos
").unwrap();
    let _room = editar_sin_guardar(&st, &dir, "notas.tex", 2, "dos en el editor");
    let (c, out) = api(&st, "POST", "/api/nube/proyectos/tesis/conflictos", json!({ "seen": visto, "resolutions": resol })).await;
    assert_eq!(c, StatusCode::OK, "{out}");
    assert!(std::fs::read_to_string(dir.join("main.tex")).unwrap().contains("DOS en pc"));
    assert_eq!(std::fs::read_to_string(dir.join("notas.tex")).unwrap(), "uno
dos en el editor
");
}

/// «tesis» respaldado aquí y marcado como borrado desde otro equipo.
async fn borrado_desde_otro_equipo(t: &Path, st: &Shared, mem: &Arc<MemBackend>) -> PathBuf {
    let dir = proyecto(st, "tesis");
    respaldar(st, "tesis").await;
    let otro = t.join("otro");
    std::fs::create_dir_all(&otro).unwrap();
    let targets = [Target { id: "d1".into(), backend: mem.clone() }];
    let ctx = ctx_de(&targets, "otro");
    let pid = format::load_state(&dir).unwrap().project_id;
    let nombre = download(&otro, &pid, &ctx).await.unwrap();
    tinta::cloud::engine::mark_deleted(&otro.join(nombre), &ctx).await.unwrap();
    dir
}

#[tokio::test]
async fn borrado_en_otro_equipo_no_tira_un_proyecto_abierto_en_el_editor() {
    // Con una edición aún sin guardar: se guarda antes de mirar y cuenta como cambio.
    let (t, st, mem) = state(vec![]);
    let dir = borrado_desde_otro_equipo(t.path(), &st, &mem).await;
    let _room = editar_sin_guardar(&st, &dir, "main.tex", 3, "tres en el editor");
    respaldar(&st, "tesis").await;
    assert!(dir.join("main.tex").exists(), "{}", st.cloud.status());
    assert!(std::fs::read_to_string(dir.join("main.tex")).unwrap().contains("tres en el editor"));
    assert!(format::load_state(&dir).unwrap().unsynced_after_delete);
    let s = st.cloud.status();
    assert_eq!(s["projects"]["tesis"]["state"], "deleted_elsewhere", "{s}");
    assert_eq!(s["projects"]["tesis"]["moved_to_trash"], false, "{s}");

    // Abierto en el editor aunque sin cambios: tampoco va a la papelera.
    let (t, st, mem) = state(vec![]);
    let dir = borrado_desde_otro_equipo(t.path(), &st, &mem).await;
    let pdir = tinta::paths::project_dir(&st.root, "tesis").unwrap();
    let _room = st.collab.join(&pdir, "main.tex", &dir.join("main.tex")).unwrap();
    respaldar(&st, "tesis").await;
    assert!(dir.join("main.tex").exists(), "{}", st.cloud.status());
    assert!(format::load_state(&dir).unwrap().unsynced_after_delete);
    assert_eq!(st.cloud.status()["projects"]["tesis"]["moved_to_trash"], false);
}

/// Como `state`, pero en modo teléfono (`mobile: true`): la nube va en modo visor.
fn state_movil() -> (tempfile::TempDir, Shared, Arc<MemBackend>) {
    let mem = MemBackend::new();
    let (t, st) = state_movil_con(mem.clone());
    (t, st, mem)
}

/// Teléfono cuyo destino principal «d1» es `mem` (la nube de otro equipo).
fn state_movil_con(mem: Arc<MemBackend>) -> (tempfile::TempDir, Shared) {
    let t = tempfile::tempdir().unwrap();
    let m: HashMap<String, Arc<dyn Backend>> = HashMap::from([("d1".to_string(), mem.clone() as Arc<dyn Backend>)]);
    let nube = t.path().join("ajustes").join("nube.json");
    let cfg = Config {
        dir: t.path().join("proyectos"),
        port: 4646,
        compile_timeout_secs: 60,
        max_upload_bytes: 1 << 20,
        tex_check: true,
        mobile: true,
    };
    let st = server::build_state_with(cfg, |root, _| {
        let store = CloudStore::new(nube);
        let mut d = destino("d1");
        d.primary = true;
        store.add(d).unwrap();
        Cloud::with_backends(store, root, m)
    })
    .unwrap();
    (t, st)
}

#[tokio::test]
async fn api_app_dice_si_es_el_telefono() {
    let (_t, st, _) = state(vec![]);
    assert_eq!(api(&st, "GET", "/api/app", Value::Null).await.1["mobile"], false);
    assert!(!st.cloud.viewer());
    let (_t2, movil, _) = state_movil();
    assert_eq!(api(&movil, "GET", "/api/app", Value::Null).await.1["mobile"], true);
    assert!(movil.cloud.viewer());
    assert_eq!(api(&movil, "GET", "/api/nube", Value::Null).await.1["status"]["viewer"], true);
}

#[tokio::test]
async fn en_el_telefono_sincronizar_baja_sin_escribir_en_la_nube() {
    // Un escritorio respalda «tesis» en la misma nube.
    let (_t, pc, mem) = state(vec![]);
    let dir = proyecto(&pc, "tesis");
    std::fs::create_dir_all(dir.join(".tinta/build")).unwrap();
    std::fs::write(dir.join(".tinta/build/main.pdf"), "%PDF-1.5\nx\n%%EOF\n").unwrap();
    respaldar(&pc, "tesis").await;

    // El teléfono lee la misma nube.
    let (_t2, movil) = state_movil_con(mem.clone());
    let antes = mem.keys();
    movil.cloud.sync_now(None).await.unwrap();
    assert_eq!(std::fs::read_to_string(movil.root.join("tesis/main.tex")).unwrap(), lineas(10));
    let r = server::local_router(movil.clone())
        .oneshot(Request::builder().uri("/api/projects/tesis/pdf").header("host", H).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(mem.keys(), antes, "el teléfono no escribe en la nube");
}

#[tokio::test]
async fn en_el_telefono_lo_que_escribe_en_la_nube_se_rechaza() {
    let (_t, st, mem) = state_movil();
    let dir = proyecto(&st, "tesis");
    format::save_state(&dir, &format::LocalState { project_id: "00112233aabbccdd".into(), ..Default::default() }).unwrap();
    let antes = mem.keys();
    for (m, u, body) in [
        ("POST", "/api/nube/proyectos/tesis/volver-a-respaldar", Value::Null),
        ("POST", "/api/nube/proyectos/tesis/conflictos", json!({ "seen": [], "resolutions": [] })),
        ("DELETE", "/api/projects/tesis?nube=1", Value::Null),
    ] {
        let (c, v) = api(&st, m, u, body).await;
        assert_eq!(c, StatusCode::CONFLICT, "{m} {u}: {v}");
        assert_eq!(v["error"], "No disponible en el teléfono", "{m} {u}: {v}");
    }
    assert!(dir.is_dir(), "no se borró");
    assert_eq!(format::load_state(&dir).unwrap().project_id, "00112233aabbccdd");
    assert_eq!(mem.keys(), antes);
    // Compilar tampoco: el teléfono no tiene TeX.
    let (c, v) = api(&st, "POST", "/api/projects/tesis/compile", Value::Null).await;
    assert_eq!(c, StatusCode::CONFLICT, "{v}");
    assert_eq!(v["error"], "No se compila en el teléfono");
    assert!(!tinta::compile::build_dir(&dir).join("main.pdf").exists());
}

#[tokio::test]
async fn la_interfaz_del_telefono_se_sirve_en_movil() {
    let (_t, st, _) = state(vec![]);
    for uri in ["/movil", "/movil/p/tesis", "/movil/nube"] {
        let r = server::local_router(st.clone()).oneshot(Request::builder().uri(uri).header("host", H).body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK, "{uri}");
    }
}

#[tokio::test]
async fn borrar_un_proyecto_lo_quita_del_estado_de_la_nube() {
    let (_t, st, _) = state(vec![]);
    proyecto(&st, "tesis");
    respaldar(&st, "tesis").await;
    let (_, v) = api(&st, "GET", "/api/nube", Value::Null).await;
    assert!(v["status"]["projects"].get("tesis").is_some(), "{v}");
    let (c, _) = api(&st, "DELETE", "/api/projects/tesis", Value::Null).await;
    assert_eq!(c, StatusCode::OK);
    let (_, v) = api(&st, "GET", "/api/nube", Value::Null).await;
    assert!(v["status"]["projects"].get("tesis").is_none(), "{v}");
}
