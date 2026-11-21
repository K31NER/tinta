//! Biblioteca de papers por HTTP: subir, editar, traducir (con un traductor falso),
//! reanudar, no duplicar trabajos y que nada de esto se vea por el túnel.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;

use tinta::config::Config;
use tinta::server::{self, Shared};

const H: &str = "127.0.0.1:4646";
const O: &str = "http://127.0.0.1:4646";
const PDF: &[u8] = b"%PDF-1.4\n% paper de prueba\n";

fn state() -> (tempfile::TempDir, Shared) {
    let t = tempfile::tempdir().unwrap();
    let cfg = Config { dir: t.path().to_path_buf(), port: 4646, compile_timeout_secs: 60, max_upload_bytes: 1 << 20, tex_check: true, mobile: false };
    (t, server::build_state(cfg).unwrap())
}

/// Traductor falso: «ES: <frase>»; quita «[27]» (para probar la regla de símbolos)
/// y anota cada frase que recibe.
fn fake(st: &Shared, seen: Arc<Mutex<Vec<String>>>, fail_after: Option<usize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    st.set_translate_fn(Arc::new(move |s: &[String]| {
        let n = calls.fetch_add(1, Ordering::SeqCst);
        if fail_after.is_some_and(|f| n >= f) {
            anyhow::bail!("el traductor falló");
        }
        std::thread::sleep(Duration::from_millis(30));
        seen.lock().unwrap().extend(s.iter().cloned());
        Ok(s.iter().map(|x| format!("ES: {}", x.replace(" [27]", ""))).collect())
    }));
}

async fn call(st: &Shared, method: &str, uri: &str, body: Body, ctype: Option<&str>) -> (StatusCode, Vec<u8>) {
    let mut b = Request::builder().method(method).uri(uri).header("host", H).header("origin", O);
    if let Some(c) = ctype {
        b = b.header("content-type", c);
    }
    let r = server::local_router(st.clone()).oneshot(b.body(body).unwrap()).await.unwrap();
    let code = r.status();
    (code, axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec())
}

async fn json_call(st: &Shared, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
    let (c, b) = call(st, method, uri, Body::from(body.to_string()), Some("application/json")).await;
    (c, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

/// Sube un paper (multipart) y devuelve su id.
async fn upload(st: &Shared, title: &str, topic: &str, pdf: &[u8]) -> (StatusCode, Value) {
    let bnd = "XbndX";
    let mut body = Vec::new();
    for (k, v) in [("title", title), ("topic", topic), ("url", "https://arxiv.org/abs/1706.03762")] {
        body.extend(format!("--{bnd}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes());
    }
    body.extend(format!("--{bnd}\r\nContent-Disposition: form-data; name=\"pdf\"; filename=\"p.pdf\"\r\nContent-Type: application/pdf\r\n\r\n").as_bytes());
    body.extend(pdf);
    body.extend(format!("\r\n--{bnd}--\r\n").as_bytes());
    let (c, b) = call(st, "POST", "/api/library", Body::from(body), Some(&format!("multipart/form-data; boundary={bnd}"))).await;
    (c, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

async fn wait_done(st: &Shared, id: &str) -> Value {
    for _ in 0..200 {
        let (_, v) = json_call(st, "GET", &format!("/api/library/{id}/translation"), Value::Null).await;
        if v["state"]["state"] != "running" {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("la traducción no terminó");
}

fn blocks() -> Value {
    json!({ "blocks": [
        { "id": "b1", "text": "Attention is all you need. It works well." },
        { "id": "b2", "text": "See the work in [27] for details." },
        { "id": "b3", "text": "Attention(Q, K, V ) = softmax(QKT √dk )V (1)" },
    ]})
}

#[tokio::test]
async fn subir_listar_editar_y_borrar() {
    let (_t, st) = state();
    let (c, p) = upload(&st, "Attention is all you need", "IA", PDF).await;
    assert_eq!(c, StatusCode::OK, "{p}");
    let id = p["id"].as_str().unwrap().to_string();
    let (_, list) = json_call(&st, "GET", "/api/library", Value::Null).await;
    assert_eq!(list[0]["title"], "Attention is all you need");
    let (c, pdf) = call(&st, "GET", &format!("/api/library/{id}/original.pdf"), Body::empty(), None).await;
    assert_eq!((c, pdf.as_slice()), (StatusCode::OK, PDF));
    let (c, e) = json_call(&st, "PATCH", &format!("/api/library/{id}"), json!({ "title": "Attention", "topic": "Redes", "url": null, "cite": "@article{x}" })).await;
    assert_eq!(c, StatusCode::OK);
    assert_eq!((e["topic"].as_str(), e["cite"].as_str()), (Some("Redes"), Some("@article{x}")));
    let (c, _) = json_call(&st, "DELETE", &format!("/api/library/{id}"), Value::Null).await;
    assert_eq!(c, StatusCode::OK);
    let (c, _) = json_call(&st, "GET", &format!("/api/library/{id}"), Value::Null).await;
    assert_eq!(c, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rechaza_lo_que_no_es_pdf_o_falta_algo() {
    let (t, st) = state();
    let (c, e) = upload(&st, "X", "IA", b"<html>").await;
    assert_eq!(c, StatusCode::BAD_REQUEST);
    assert_eq!(e["error"], "El archivo no es un PDF.");
    let (c, e) = upload(&st, "X", "", PDF).await;
    assert_eq!((c, e["error"].as_str()), (StatusCode::BAD_REQUEST, Some("El tema es obligatorio.")));
    assert!(std::fs::read_dir(t.path().join(".biblioteca")).map(|d| d.count()).unwrap_or(0) == 0);
    let (_, p) = upload(&st, "X", "IA", PDF).await;
    let (c, _) = call(&st, "PUT", &format!("/api/library/{}/traducido.pdf", p["id"].as_str().unwrap()), Body::from("no soy pdf"), Some("application/pdf")).await;
    assert_eq!(c, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn traduce_respetando_simbolos() {
    let (_t, st) = state();
    let seen = Arc::new(Mutex::new(Vec::new()));
    fake(&st, seen.clone(), None);
    let (_, p) = upload(&st, "A", "IA", PDF).await;
    let id = p["id"].as_str().unwrap();
    let (c, s) = json_call(&st, "POST", &format!("/api/library/{id}/translate"), blocks()).await;
    assert_eq!(c, StatusCode::OK, "{s}");
    let v = wait_done(&st, id).await;
    assert_eq!(v["state"]["state"], "translated");
    assert_eq!(v["state"]["done"], v["state"]["total"]);
    assert_eq!(v["blocks"]["b1"], "ES: Attention is all you need. ES: It works well.");
    // La traducción perdió «[27]»: la frase (y el bloque entero) queda en inglés.
    assert_eq!(v["blocks"]["b2"], Value::Null);
    // La fórmula no se manda a traducir.
    assert_eq!(v["blocks"]["b3"], Value::Null);
    assert!(!seen.lock().unwrap().iter().any(|s| s.contains("softmax")));
    let (_, paper) = json_call(&st, "GET", &format!("/api/library/{id}"), Value::Null).await;
    assert_eq!(paper["translation"]["state"], "translated");
}

#[tokio::test]
async fn reanuda_sin_repetir_lo_ya_traducido() {
    let (_t, st) = state();
    let (_, p) = upload(&st, "A", "IA", PDF).await;
    let id = p["id"].as_str().unwrap();
    let many: Vec<Value> = (0..40).map(|i| json!({ "id": format!("b{i}"), "text": format!("Sentence number {i} is here.") })).collect();
    // Falla tras el primer lote.
    fake(&st, Arc::new(Mutex::new(Vec::new())), Some(1));
    json_call(&st, "POST", &format!("/api/library/{id}/translate"), json!({ "blocks": many })).await;
    let v = wait_done(&st, id).await;
    assert_eq!(v["state"]["state"], "error");
    let done_before = v["state"]["done"].as_u64().unwrap() as usize;
    assert!(done_before > 0 && done_before < 40, "{v}");
    // Segundo intento: solo recibe lo que faltaba.
    let seen = Arc::new(Mutex::new(Vec::new()));
    fake(&st, seen.clone(), None);
    json_call(&st, "POST", &format!("/api/library/{id}/translate"), json!({ "blocks": many })).await;
    let v = wait_done(&st, id).await;
    assert_eq!(v["state"]["state"], "translated");
    assert_eq!(seen.lock().unwrap().len(), 40 - done_before);
}

#[tokio::test]
async fn dos_peticiones_a_la_vez_son_un_solo_trabajo() {
    let (_t, st) = state();
    let seen = Arc::new(Mutex::new(Vec::new()));
    fake(&st, seen.clone(), None);
    let (_, p) = upload(&st, "A", "IA", PDF).await;
    let id = p["id"].as_str().unwrap();
    let uri = format!("/api/library/{id}/translate");
    let (a, b) = tokio::join!(json_call(&st, "POST", &uri, blocks()), json_call(&st, "POST", &uri, blocks()));
    assert_eq!((a.0, b.0), (StatusCode::OK, StatusCode::OK));
    wait_done(&st, id).await;
    let s = seen.lock().unwrap();
    let mut uniq = s.clone();
    uniq.sort();
    uniq.dedup();
    assert_eq!(s.len(), uniq.len(), "alguna frase se tradujo dos veces: {s:?}");
}

#[tokio::test]
async fn volver_a_traducir_empieza_de_cero() {
    let (_t, st) = state();
    let seen = Arc::new(Mutex::new(Vec::new()));
    fake(&st, seen.clone(), None);
    let (_, p) = upload(&st, "A", "IA", PDF).await;
    let id = p["id"].as_str().unwrap();
    json_call(&st, "POST", &format!("/api/library/{id}/translate"), blocks()).await;
    wait_done(&st, id).await;
    let (c, _) = call(&st, "PUT", &format!("/api/library/{id}/traducido.pdf"), Body::from(PDF), Some("application/pdf")).await;
    assert_eq!(c, StatusCode::OK);
    let first = seen.lock().unwrap().len();
    let mut again = blocks();
    again["restart"] = json!(true);
    json_call(&st, "POST", &format!("/api/library/{id}/translate"), again).await;
    wait_done(&st, id).await;
    assert_eq!(seen.lock().unwrap().len(), first * 2);
    let (c, _) = call(&st, "GET", &format!("/api/library/{id}/traducido.pdf"), Body::empty(), None).await;
    assert_eq!(c, StatusCode::NOT_FOUND, "el PDF traducido anterior debe borrarse");
}

#[tokio::test]
async fn la_biblioteca_no_se_ve_por_el_tunel() {
    let (_t, st) = state();
    st.set_public_host(Some("prueba.trycloudflare.com".into()));
    let r = server::remote_router(st.clone())
        .oneshot(Request::builder().uri("/api/library").header("host", "prueba.trycloudflare.com").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_ne!(r.status(), StatusCode::OK);
    let (c, v) = json_call(&st, "GET", "/api/translator", Value::Null).await;
    assert_eq!(c, StatusCode::OK);
    assert!(v["bytes"].as_u64().unwrap() > 300_000_000);
}

#[tokio::test]
async fn la_vista_de_la_biblioteca_sirve_la_pagina_solo_en_local() {
    let (_t, st) = state();
    let (c, _) = call(&st, "GET", "/biblioteca/abc123", Body::empty(), None).await;
    assert_eq!(c, StatusCode::OK);
    let (c, _) = call(&st, "GET", "/biblioteca/abc123/traduccion", Body::empty(), None).await;
    assert_eq!(c, StatusCode::OK);
    st.set_public_host(Some("prueba.trycloudflare.com".into()));
    let r = server::remote_router(st.clone())
        .oneshot(Request::builder().uri("/biblioteca/abc123").header("host", "prueba.trycloudflare.com").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_ne!(r.status(), StatusCode::OK);
}

#[tokio::test]
async fn una_traduccion_cortada_al_cerrar_tinta_no_queda_en_curso() {
    let (t, st) = state();
    let (_, p) = upload(&st, "A", "IA", PDF).await;
    let id = p["id"].as_str().unwrap().to_string();
    // Como si Tinta se hubiera cerrado a mitad: el estado guardado dice «running»
    // pero no hay ningún trabajo vivo.
    let s = tinta::library::TranslationState { state: "running".into(), done: 5, total: 40, error: None };
    tinta::library::set_translation(t.path(), &id, &s).unwrap();
    let (_, one) = json_call(&st, "GET", &format!("/api/library/{id}"), Value::Null).await;
    assert_eq!(one["translation"]["state"], "error", "{one}");
    assert_eq!(one["translation"]["done"], 5);
    let (_, list) = json_call(&st, "GET", "/api/library", Value::Null).await;
    assert_eq!(list[0]["translation"]["state"], "error");
    let (_, tr) = json_call(&st, "GET", &format!("/api/library/{id}/translation"), Value::Null).await;
    assert_eq!(tr["state"]["state"], "error");
}
