//! Backend WebDAV (Nextcloud, ownCloud, etc.) con autenticación Basic.
//!
//! Los errores nunca incluyen la URL ni las credenciales.

use std::fmt;
use std::time::Duration;

use base64::Engine;
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use regex::Regex;

use super::backend::{Backend, BoxFut};
use super::util::{check_url, unescape_xml};

/// Profundidad máxima de carpetas al listar (corta bucles de enlaces).
const PROFUNDIDAD_MAX: usize = 32;

/// Sin codificar: `A-Z a-z 0-9 - _ . ~`.
const SEGMENTO: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~');

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct WebDavConfig {
    /// Termina en `/`.
    pub url: String,
    pub user: String,
    pub password: String,
}

impl fmt::Debug for WebDavConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebDavConfig")
            .field("url", &self.url)
            .field("user", &self.user)
            .field("password", &"***")
            .finish()
    }
}

pub struct WebDavBackend {
    base: String,
    auth: String,
    http: reqwest::Client,
}

/// Codifica cada segmento de la clave y conserva las barras.
fn codificar_clave(key: &str) -> String {
    key.split('/').map(|s| utf8_percent_encode(s, SEGMENTO).to_string()).collect::<Vec<_>>().join("/")
}

impl WebDavBackend {
    pub fn new(mut cfg: WebDavConfig) -> anyhow::Result<Self> {
        check_url(&cfg.url)?;
        if !cfg.url.ends_with('/') {
            cfg.url.push('/');
        }
        let cred = base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", cfg.user, cfg.password));
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(300))
            .connect_timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| anyhow::anyhow!("No se pudo preparar el cliente HTTP"))?;
        Ok(Self { base: cfg.url, auth: format!("Basic {cred}"), http })
    }

    async fn request(
        &self,
        method: &str,
        key: &str,
        cabeceras: &[(&str, &str)],
        body: Vec<u8>,
    ) -> anyhow::Result<reqwest::Response> {
        let metodo = reqwest::Method::from_bytes(method.as_bytes()).expect("método HTTP válido");
        let url = format!("{}{}", self.base, codificar_clave(key));
        let mut req = self.http.request(metodo, url).header("authorization", &self.auth);
        for (k, v) in cabeceras {
            req = req.header(*k, *v);
        }
        req.body(body)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("No se pudo conectar con WebDAV: {}", e.without_url()))
    }

    /// `PROPFIND` con `Depth: 1` sobre una carpeta (`""` = la raíz). `None` si no existe.
    /// Devuelve `(clave relativa a la base, es_colección)` de cada entrada, sin la carpeta misma.
    async fn propfind(&self, carpeta: &str) -> anyhow::Result<Option<Vec<(String, bool)>>> {
        let clave = if carpeta.is_empty() { String::new() } else { format!("{carpeta}/") };
        let cuerpo = r#"<?xml version="1.0" encoding="utf-8"?><propfind xmlns="DAV:"><prop><resourcetype/></prop></propfind>"#;
        let r = self
            .request(
                "PROPFIND",
                &clave,
                &[("depth", "1"), ("content-type", "application/xml; charset=utf-8")],
                cuerpo.as_bytes().to_vec(),
            )
            .await?;
        let estado = r.status().as_u16();
        if estado == 404 {
            return Ok(None);
        }
        if !r.status().is_success() {
            return Err(error_de(estado));
        }
        let xml = r
            .text()
            .await
            .map_err(|e| anyhow::anyhow!("Respuesta de WebDAV ilegible: {}", e.without_url()))?;
        let ruta_base = reqwest::Url::parse(&self.base)
            .map(|u| percent_decode_str(u.path()).decode_utf8_lossy().into_owned())
            .map_err(|_| anyhow::anyhow!("La dirección del almacenamiento no es válida"))?;

        let re_resp = Regex::new(r"(?s)<(?:\w+:)?response\b[^>]*>(.*?)</(?:\w+:)?response>").unwrap();
        let re_href = Regex::new(r"(?s)<(?:\w+:)?href>(.*?)</(?:\w+:)?href>").unwrap();
        let re_col = Regex::new(r"<(?:\w+:)?collection\s*/>|<(?:\w+:)?collection\s*>").unwrap();
        let mut entradas = Vec::new();
        for c in re_resp.captures_iter(&xml) {
            let bloque = &c[1];
            let Some(h) = re_href.captures(bloque) else {
                anyhow::bail!("Respuesta de WebDAV incompleta: una entrada no trae ruta");
            };
            let href = unescape_xml(h[1].trim());
            // El href puede ser una URL completa o solo la ruta.
            let ruta = match reqwest::Url::parse(&href) {
                Ok(u) => u.path().to_string(),
                Err(_) => href.split(['?', '#']).next().unwrap_or("").to_string(),
            };
            let ruta = percent_decode_str(&ruta).decode_utf8_lossy().into_owned();
            // La propia base puede venir sin la barra final.
            let rel = if format!("{ruta}/") == ruta_base { Some("") } else { ruta.strip_prefix(&ruta_base) };
            let Some(rel) = rel else {
                anyhow::bail!("Respuesta de WebDAV inesperada: una ruta queda fuera de la carpeta del respaldo");
            };
            let es_col = re_col.is_match(bloque);
            let rel = rel.trim_end_matches('/');
            if rel == carpeta {
                continue; // la propia carpeta
            }
            entradas.push((rel.to_string(), es_col));
        }
        Ok(Some(entradas))
    }
}

fn error_de(estado: u16) -> anyhow::Error {
    anyhow::anyhow!("WebDAV respondió {estado}")
}

impl Backend for WebDavBackend {
    fn put<'a>(&'a self, key: &'a str, data: Vec<u8>) -> BoxFut<'a, ()> {
        Box::pin(async move {
            // Crea cada carpeta padre que falte; 405 = ya existe.
            let partes: Vec<&str> = key.split('/').collect();
            for i in 1..partes.len() {
                let carpeta = format!("{}/", partes[..i].join("/"));
                let r = self.request("MKCOL", &carpeta, &[], Vec::new()).await?;
                let estado = r.status().as_u16();
                if !(r.status().is_success() || estado == 405) {
                    return Err(error_de(estado));
                }
            }
            let r = self.request("PUT", key, &[], data).await?;
            if !r.status().is_success() {
                return Err(error_de(r.status().as_u16()));
            }
            Ok(())
        })
    }

    fn get<'a>(&'a self, key: &'a str) -> BoxFut<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            let r = self.request("GET", key, &[], Vec::new()).await?;
            if r.status().as_u16() == 404 {
                return Ok(None);
            }
            if !r.status().is_success() {
                return Err(error_de(r.status().as_u16()));
            }
            let b = r
                .bytes()
                .await
                .map_err(|e| anyhow::anyhow!("Se cortó la descarga de WebDAV: {}", e.without_url()))?;
            Ok(Some(b.to_vec()))
        })
    }

    fn exists<'a>(&'a self, key: &'a str) -> BoxFut<'a, bool> {
        Box::pin(async move {
            let r = self.request("HEAD", key, &[], Vec::new()).await?;
            match r.status().as_u16() {
                200..=299 => Ok(true),
                404 => Ok(false),
                e => Err(error_de(e)),
            }
        })
    }

    fn list<'a>(&'a self, prefix: &'a str) -> BoxFut<'a, Vec<String>> {
        Box::pin(async move {
            // Carpeta de partida: el prefijo hasta su última barra.
            let inicio = prefix.rfind('/').map(|i| &prefix[..i]).unwrap_or("").to_string();
            let mut claves = Vec::new();
            let mut pendientes = vec![(inicio, 0usize)];
            while let Some((carpeta, nivel)) = pendientes.pop() {
                anyhow::ensure!(nivel <= PROFUNDIDAD_MAX, "Las carpetas de WebDAV están demasiado anidadas");
                let Some(entradas) = self.propfind(&carpeta).await? else {
                    // Solo la carpeta de partida puede faltar (aún no hay respaldo); una
                    // subcarpeta que desaparece a mitad es un error, no una lista corta.
                    anyhow::ensure!(nivel == 0, "WebDAV respondió 404 al listar una subcarpeta");
                    continue;
                };
                for (clave, es_col) in entradas {
                    if es_col {
                        pendientes.push((clave, nivel + 1));
                    } else if clave.starts_with(prefix) {
                        claves.push(clave);
                    }
                }
            }
            Ok(claves)
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFut<'a, ()> {
        Box::pin(async move {
            let r = self.request("DELETE", key, &[], Vec::new()).await?;
            if r.status().is_success() || r.status().as_u16() == 404 {
                return Ok(());
            }
            Err(error_de(r.status().as_u16()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codifica_cada_segmento() {
        assert_eq!(codificar_clave("tinta/mi tesis/a&b ñ~.json"), "tinta/mi%20tesis/a%26b%20%C3%B1~.json");
        assert_eq!(codificar_clave("tinta/"), "tinta/");
    }

    #[test]
    fn debug_no_muestra_la_contraseña() {
        let c = WebDavConfig { url: "https://x/".into(), user: "u".into(), password: "SECRETO".into() };
        let d = format!("{c:?}");
        assert!(!d.contains("SECRETO") && d.contains("***"));
    }

    #[test]
    fn exige_https_y_agrega_barra() {
        let c = |u: &str| WebDavConfig { url: u.into(), user: "u".into(), password: "p".into() };
        assert!(WebDavBackend::new(c("http://ejemplo.com/dav/")).is_err());
        assert_eq!(WebDavBackend::new(c("https://ejemplo.com/dav")).unwrap().base, "https://ejemplo.com/dav/");
    }
}
