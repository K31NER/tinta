//! Backend S3 contra un servidor S3 falso (axum en 127.0.0.1).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Router;
use tinta::cloud::s3::{S3Backend, S3Config};
use tinta::cloud::util::sha256_hex;
use tinta::cloud::Backend;

type Almacen = Arc<Mutex<BTreeMap<String, Vec<u8>>>>;

async fn manejar(State(db): State<Almacen>, method: Method, uri: Uri, headers: HeaderMap, body: Bytes) -> Response {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
    if !auth.starts_with("AWS4-HMAC-SHA256 Credential=AK/") {
        return (StatusCode::FORBIDDEN, "<Error><Code>AccessDenied</Code><Message>sin firma</Message></Error>").into_response();
    }
    let sha = headers.get("x-amz-content-sha256").and_then(|v| v.to_str().ok()).unwrap_or("");
    if sha != sha256_hex(&body) {
        return (StatusCode::BAD_REQUEST, "<Error><Code>XAmzContentSHA256Mismatch</Code><Message>hash</Message></Error>").into_response();
    }
    // Ruta: /<bucket>/<clave>
    let ruta = uri.path().strip_prefix("/bkt/").unwrap_or("");
    let ruta = urlencoding_decode(ruta);
    let mut db = db.lock().unwrap();
    if ruta.is_empty() && method == Method::GET {
        let q = uri.query().unwrap_or("");
        assert!(q.contains("list-type=2"), "{q}");
        let token = q.split('&').find_map(|p| p.strip_prefix("continuation-token="));
        // Dos páginas: la primera con 2 claves, la segunda con 1.
        let (claves, siguiente) = match token {
            None => (vec!["tinta/a&b", "tinta/c"], Some("TOK2")),
            Some("TOK2") => (vec!["tinta/d"], None),
            Some(t) => panic!("token inesperado {t}"),
        };
        let mut xml = String::from("<ListBucketResult>");
        for k in claves {
            xml += &format!("<Contents><Key>{}</Key></Contents>", k.replace('&', "&amp;"));
        }
        match siguiente {
            Some(t) => xml += &format!("<IsTruncated>true</IsTruncated><NextContinuationToken>{t}</NextContinuationToken>"),
            None => xml += "<IsTruncated>false</IsTruncated>",
        }
        xml += "</ListBucketResult>";
        return xml.into_response();
    }
    match method {
        Method::PUT => {
            db.insert(ruta, body.to_vec());
            StatusCode::OK.into_response()
        }
        Method::GET => match db.get(&ruta) {
            Some(d) => d.clone().into_response(),
            None => (StatusCode::NOT_FOUND, "<Error><Code>NoSuchKey</Code><Message>no existe</Message></Error>").into_response(),
        },
        Method::HEAD => {
            if db.contains_key(&ruta) { StatusCode::OK } else { StatusCode::NOT_FOUND }.into_response()
        }
        Method::DELETE => {
            db.remove(&ruta);
            StatusCode::NO_CONTENT.into_response()
        }
        _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
}

fn urlencoding_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

async fn servidor() -> (String, Almacen) {
    let db: Almacen = Arc::default();
    let app = Router::new().fallback(manejar).with_state(db.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (format!("http://{addr}"), db)
}

fn cfg(endpoint: String) -> S3Config {
    S3Config {
        endpoint,
        region: "us-east-1".into(),
        bucket: "bkt".into(),
        access_key: "AK".into(),
        secret_key: "SECRETO-DE-PRUEBA".into(),
    }
}

#[tokio::test]
async fn s3_falso_put_get_list_delete() {
    let (url, db) = servidor().await;
    let b = S3Backend::new(cfg(url)).unwrap();
    b.put("tinta/a&b", b"hola".to_vec()).await.unwrap();
    b.put("tinta/objetos/ñ x", vec![0, 1, 2]).await.unwrap();
    assert_eq!(db.lock().unwrap().get("tinta/a&b").unwrap(), b"hola");
    assert_eq!(b.get("tinta/a&b").await.unwrap(), Some(b"hola".to_vec()));
    assert_eq!(b.get("tinta/objetos/ñ x").await.unwrap(), Some(vec![0, 1, 2]));
    assert!(b.exists("tinta/a&b").await.unwrap());
    assert!(!b.exists("tinta/no").await.unwrap());
    assert_eq!(b.get("tinta/no").await.unwrap(), None);
    let mut claves = b.list("tinta/").await.unwrap();
    claves.sort();
    assert_eq!(claves, vec!["tinta/a&b", "tinta/c", "tinta/d"]);
    b.delete("tinta/a&b").await.unwrap();
    b.delete("tinta/a&b").await.unwrap();
    assert!(!b.exists("tinta/a&b").await.unwrap());
}

#[tokio::test]
async fn s3_errores_sin_url_ni_secretos() {
    let (url, _db) = servidor().await;
    let mut c = cfg(url.clone());
    c.access_key = "OTRA".into();
    let b = S3Backend::new(c).unwrap();
    let e = b.put("tinta/x", vec![1]).await.unwrap_err().to_string();
    assert!(e.contains("S3 respondió 403") && e.contains("AccessDenied"), "{e}");
    assert!(!e.contains("127.0.0.1") && !e.contains("SECRETO"), "{e}");
    // Servidor caído: el mensaje tampoco lleva la URL.
    let b = S3Backend::new(cfg("http://127.0.0.1:1".into())).unwrap();
    let e = b.get("tinta/x").await.unwrap_err().to_string();
    assert!(!e.contains("127.0.0.1") && !e.contains("tinta/x"), "{e}");
}

#[tokio::test]
async fn s3_rechaza_http_remoto() {
    assert!(S3Backend::new(cfg("http://ejemplo.com".into())).is_err());
}

#[tokio::test]
async fn s3_lista_truncada_sin_token_es_error() {
    let app = Router::new().fallback(|| async {
        "<ListBucketResult><Contents><Key>tinta/a</Key></Contents><IsTruncated>true</IsTruncated></ListBucketResult>"
    });
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    let b = S3Backend::new(cfg(format!("http://{addr}"))).unwrap();
    let e = b.list("tinta/").await.unwrap_err().to_string();
    assert!(e.contains("incompleta"), "{e}");
}
