//! Traductor de la biblioteca: descarga del modelo (SHA-256) y proceso aparte.

use std::path::PathBuf;

use axum::Router;
use axum::routing::get;
use sha2::{Digest, Sha256};
use tinta::translate::{ModelFile, Translator};

/// Servidor local que sirve `/a.bin` y `/runtime/plataforma/b.bin`.
async fn files_server(a: &'static [u8], b: &'static [u8]) -> String {
    let app = Router::new().route("/a.bin", get(move || async move { a })).route("/runtime/plataforma/b.bin", get(move || async move { b }));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    format!("http://{addr}/")
}

fn sha(d: &[u8]) -> &'static str {
    Box::leak(Sha256::digest(d).iter().map(|b| format!("{b:02x}")).collect::<String>().into_boxed_str())
}

#[tokio::test]
async fn descarga_y_comprueba_el_sha() {
    const A: &[u8] = b"modelo A";
    const B: &[u8] = b"modelo B, mas largo";
    let url = files_server(A, B).await;
    let dir = tempfile::tempdir().unwrap();
    let files = vec![
        ModelFile { name: "a.bin", remote: "a.bin", size: A.len() as u64, sha256: sha(A) },
        ModelFile { name: "b.bin", remote: "runtime/plataforma/b.bin", size: B.len() as u64, sha256: sha(B) },
    ];
    let t = Translator::with(dir.path().join("m"), PathBuf::from("x"), url, files);
    assert!(!t.installed());
    t.download().await.unwrap();
    assert!(t.installed());
    assert_eq!(std::fs::read(dir.path().join("m/b.bin")).unwrap(), B);
    let p = t.progress();
    assert!(!p.downloading);
    assert_eq!(p.done, p.total);
}

#[tokio::test]
async fn un_archivo_alterado_no_se_queda() {
    const A: &[u8] = b"modelo A";
    const B: &[u8] = b"modelo B ALTERADO!!";
    let url = files_server(A, B).await;
    let dir = tempfile::tempdir().unwrap();
    let files = vec![
        ModelFile { name: "a.bin", remote: "a.bin", size: A.len() as u64, sha256: sha(A) },
        ModelFile { name: "b.bin", remote: "runtime/plataforma/b.bin", size: B.len() as u64, sha256: sha(b"modelo B, distinto") },
    ];
    let t = Translator::with(dir.path().join("m"), PathBuf::from("x"), url, files);
    let err = t.download().await.unwrap_err().to_string();
    assert!(err.contains("SHA-256"), "{err}");
    assert!(!t.installed());
    assert!(!dir.path().join("m/b.bin").exists() && !dir.path().join("m/b.part").exists());
    assert!(t.progress().error.is_some());
    // Lo que sí estaba bien se conserva (no se vuelve a bajar).
    assert_eq!(std::fs::read(dir.path().join("m/a.bin")).unwrap(), A);
}

/// Con el modelo real: `TINTA_TRANSLATOR_DIR=<carpeta> cargo test --release --test translator`.
#[test]
fn el_proceso_aparte_traduce_y_se_cierra() {
    let Some(dir) = std::env::var_os("TINTA_TRANSLATOR_DIR") else { return };
    let t = Translator::with(PathBuf::from(dir), PathBuf::from(env!("CARGO_BIN_EXE_tinta")), String::new(), tinta::translate::files());
    assert!(t.installed());
    let out = t.translate_blocking(&["Attention mechanisms are an integral part of sequence models.".into(), "It works.".into()]).unwrap();
    assert_eq!(out.len(), 2);
    assert!(out[0].to_lowercase().contains("atención"), "{out:?}");
    let pid = t.pid().expect("proceso abierto");
    assert!(t.unload());
    assert!(t.pid().is_none());
    let _ = pid;
}

#[test]
fn la_lista_incluye_onnx_runtime_de_esta_plataforma() {
    let f = tinta::translate::files();
    let rt = f.iter().find(|x| x.name == tinta::translate::model::RUNTIME).expect("falta ONNX Runtime");
    assert!(rt.remote.starts_with("runtime/") && rt.size > 10_000_000, "{rt:?}");
    assert!(f.iter().any(|x| x.name == "LICENSE-onnxruntime.txt"));
    assert_eq!(tinta::translate::model_bytes(), f.iter().map(|x| x.size).sum::<u64>());
}
