//! Backend WebDAV contra un servidor WebDAV falso (axum en 127.0.0.1).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Router;
use tinta::cloud::webdav::{WebDavBackend, WebDavConfig};
use tinta::cloud::Backend;

#[derive(Default)]
struct Estado {
    archivos: BTreeMap<String, Vec<u8>>,
    carpetas: BTreeSet<String>, // sin barra inicial ni final; "" = raíz
    respuestas: usize,
}

type Db = Arc<Mutex<Estado>>;

fn decodificar(s: &str) -> String {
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

fn codificar(s: &str) -> String {
    s.split('/').map(|t| t.replace(' ', "%20").replace('&', "%26")).collect::<Vec<_>>().join("/")
}

fn padre(ruta: &str) -> &str {
    ruta.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

async fn manejar(State(db): State<Db>, method: Method, uri: Uri, headers: HeaderMap, body: Bytes) -> Response {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
    // usuario:clave = u:p
    if auth != "Basic dTpw" {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    // Todo cuelga de /dav/
    let ruta = decodificar(uri.path().strip_prefix("/dav/").unwrap_or(""));
    let ruta = ruta.trim_end_matches('/').to_string();
    let mut st = db.lock().unwrap();
    match method.as_str() {
        "MKCOL" => {
            if st.carpetas.contains(&ruta) {
                StatusCode::METHOD_NOT_ALLOWED
            } else if !st.carpetas.contains(padre(&ruta)) {
                StatusCode::CONFLICT
            } else {
                st.carpetas.insert(ruta);
                StatusCode::CREATED
            }
            .into_response()
        }
        "PUT" => {
            if !st.carpetas.contains(padre(&ruta)) {
                return StatusCode::CONFLICT.into_response();
            }
            st.archivos.insert(ruta, body.to_vec());
            StatusCode::CREATED.into_response()
        }
        "GET" => match st.archivos.get(&ruta) {
            Some(d) => d.clone().into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        },
        "HEAD" => {
            if st.archivos.contains_key(&ruta) { StatusCode::OK } else { StatusCode::NOT_FOUND }.into_response()
        }
        "DELETE" => {
            st.archivos.remove(&ruta);
            StatusCode::NO_CONTENT.into_response()
        }
        "PROPFIND" => {
            assert_eq!(headers.get("depth").and_then(|v| v.to_str().ok()), Some("1"));
            if !st.carpetas.contains(&ruta) {
                return StatusCode::NOT_FOUND.into_response();
            }
            let hijo = |k: &str| padre(k) == ruta && !k.is_empty();
            let mut filas: Vec<(String, bool)> = vec![(ruta.clone(), true)];
            filas.extend(st.carpetas.iter().filter(|k| hijo(k)).map(|k| (k.clone(), true)));
            filas.extend(st.archivos.keys().filter(|k| hijo(k)).map(|k| (k.clone(), false)));
            // Alterna el prefijo de espacio de nombres entre respuestas (D: / d:).
            st.respuestas += 1;
            let p = if st.respuestas % 2 == 0 { "D" } else { "d" };
            let mut xml = format!("<?xml version=\"1.0\"?><{p}:multistatus xmlns:{p}=\"DAV:\">");
            for (k, es_dir) in filas {
                let href = format!("/dav/{}{}", codificar(&k), if es_dir { "/" } else { "" });
                let tipo = if es_dir { format!("<{p}:collection/>") } else { String::new() };
                xml += &format!(
                    "<{p}:response><{p}:href>{href}</{p}:href><{p}:propstat><{p}:prop><{p}:resourcetype>{tipo}</{p}:resourcetype></{p}:prop></{p}:propstat></{p}:response>"
                );
            }
            xml += &format!("</{p}:multistatus>");
            (StatusCode::MULTI_STATUS, xml).into_response()
        }
        _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
}

async fn servidor() -> (String, Db) {
    let db: Db = Arc::default();
    db.lock().unwrap().carpetas.insert("".into());
    let app = Router::new().fallback(manejar).with_state(db.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (format!("http://{addr}/dav/"), db)
}

fn cfg(url: String, password: &str) -> WebDavConfig {
    WebDavConfig { url, user: "u".into(), password: password.into() }
}

#[tokio::test]
async fn webdav_falso_crea_carpetas_y_lista() {
    let (url, db) = servidor().await;
    let b = WebDavBackend::new(cfg(url, "p")).unwrap();
    b.put("tinta/proyectos/p1/c1.json", b"uno".to_vec()).await.unwrap();
    b.put("tinta/proyectos/mi tesis/c2.json", b"dos".to_vec()).await.unwrap();
    b.put("tinta/objetos/abc", vec![1, 2, 3]).await.unwrap();
    // Repetir sobre carpetas ya existentes (405 en MKCOL) no falla.
    b.put("tinta/proyectos/p1/c3.json", b"tres".to_vec()).await.unwrap();
    assert!(db.lock().unwrap().carpetas.contains("tinta/proyectos/mi tesis"));
    let mut claves = b.list("tinta/").await.unwrap();
    claves.sort();
    assert_eq!(
        claves,
        vec![
            "tinta/objetos/abc",
            "tinta/proyectos/mi tesis/c2.json",
            "tinta/proyectos/p1/c1.json",
            "tinta/proyectos/p1/c3.json"
        ]
    );
    assert_eq!(b.get("tinta/proyectos/mi tesis/c2.json").await.unwrap(), Some(b"dos".to_vec()));
    assert!(b.exists("tinta/objetos/abc").await.unwrap());
    assert!(!b.exists("tinta/objetos/no").await.unwrap());
    b.delete("tinta/objetos/abc").await.unwrap();
    b.delete("tinta/objetos/abc").await.unwrap();
    assert!(!b.exists("tinta/objetos/abc").await.unwrap());
    // Una carpeta que no existe se lista vacía.
    assert!(b.list("nada/").await.unwrap().is_empty());
}

#[tokio::test]
async fn webdav_envia_basic_auth() {
    let (url, _db) = servidor().await;
    let b = WebDavBackend::new(cfg(url, "mala")).unwrap();
    let e = b.put("tinta/a", vec![1]).await.unwrap_err().to_string();
    assert!(e.contains("WebDAV respondió 401"), "{e}");
    assert!(!e.contains("mala") && !e.contains("127.0.0.1"), "{e}");
    let e = b.get("tinta/a").await.unwrap_err().to_string();
    assert!(e.contains("WebDAV respondió 401"), "{e}");
}

#[tokio::test]
async fn webdav_get_ausente_es_none() {
    let (url, _db) = servidor().await;
    let b = WebDavBackend::new(cfg(url, "p")).unwrap();
    assert_eq!(b.get("tinta/no-existe").await.unwrap(), None);
}

#[tokio::test]
async fn webdav_list_falla_si_una_subcarpeta_falla() {
    // La carpeta raíz lista una subcarpeta cuyo PROPFIND da 500.
    async fn h(uri: Uri) -> Response {
        if uri.path() == "/dav/tinta/" {
            let xml = "<d:multistatus xmlns:d=\"DAV:\"><d:response><d:href>/dav/tinta/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response><d:response><d:href>/dav/tinta/rota/</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response></d:multistatus>";
            return (StatusCode::MULTI_STATUS, xml).into_response();
        }
        StatusCode::INTERNAL_SERVER_ERROR.into_response()
    }
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, Router::new().fallback(h)).await.unwrap() });
    let b = WebDavBackend::new(cfg(format!("http://{addr}/dav/"), "p")).unwrap();
    let e = b.list("tinta/").await.unwrap_err().to_string();
    assert!(e.contains("WebDAV respondió 500"), "{e}");
}

async fn servidor_fijo(xml: &'static str) -> String {
    let app = Router::new().fallback(move || async move { (StatusCode::MULTI_STATUS, xml).into_response() });
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    format!("http://{addr}/dav/")
}

#[tokio::test]
async fn webdav_list_acepta_colecciones_sin_barra_final() {
    // La base (`/dav`) y la carpeta (`/dav/tinta`) llegan sin barra final.
    let url = servidor_fijo(
        "<d:multistatus xmlns:d=\"DAV:\"><d:response><d:href>/dav/tinta</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response><d:response><d:href>/dav/tinta/a.json</d:href><d:propstat><d:prop><d:resourcetype/></d:prop></d:propstat></d:response></d:multistatus>",
    )
    .await;
    let b = WebDavBackend::new(cfg(url.clone(), "p")).unwrap();
    assert_eq!(b.list("tinta/").await.unwrap(), vec!["tinta/a.json"]);
    let url = servidor_fijo(
        "<d:multistatus xmlns:d=\"DAV:\"><d:response><d:href>/dav</d:href><d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype></d:prop></d:propstat></d:response><d:response><d:href>/dav/x.json</d:href><d:propstat><d:prop><d:resourcetype/></d:prop></d:propstat></d:response></d:multistatus>",
    )
    .await;
    let b = WebDavBackend::new(cfg(url, "p")).unwrap();
    assert_eq!(b.list("").await.unwrap(), vec!["x.json"]);
}

#[tokio::test]
async fn webdav_list_falla_si_una_entrada_no_trae_href() {
    let url = servidor_fijo(
        "<d:multistatus xmlns:d=\"DAV:\"><d:response><d:propstat><d:prop/></d:propstat></d:response></d:multistatus>",
    )
    .await;
    let b = WebDavBackend::new(cfg(url, "p")).unwrap();
    assert!(b.list("tinta/").await.unwrap_err().to_string().contains("incompleta"));
}
