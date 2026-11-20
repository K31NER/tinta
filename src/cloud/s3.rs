//! Backend S3 compatible con firma SigV4 escrita a mano (sin SDK de AWS).
//!
//! Siempre en estilo «path»: `<endpoint>/<bucket>/<clave>`, que aceptan AWS, B2, R2 y MinIO.
//! Los errores nunca incluyen la URL ni las claves.

use std::fmt;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use regex::Regex;

use super::backend::{Backend, BoxFut};
use super::util::{amz_date, check_url, hex, hmac_sha256, sha256_hex};

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct S3Config {
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
}

impl fmt::Debug for S3Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("S3Config")
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("bucket", &self.bucket)
            .field("access_key", &self.access_key)
            .field("secret_key", &"***")
            .finish()
    }
}

/// Codificación de URI de AWS: solo `A-Z a-z 0-9 - _ . ~` quedan sin codificar
/// (y `/` si `barra` es verdadero).
fn aws_encode(s: &str, barra: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b'/' if barra => out.push('/'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Valor de la cabecera `Authorization`. Firma la URL tal cual la recibe. `headers` son las
/// cabeceras extra a firmar; `host`, `x-amz-content-sha256` y `x-amz-date` los añade esta función
/// (quien envía debe mandar las dos últimas con los mismos valores).
pub fn sign(
    method: &str,
    url: &reqwest::Url,
    headers: &[(String, String)],
    payload_sha: &str,
    cfg: &S3Config,
    now: SystemTime,
) -> String {
    let (dia, fecha) = amz_date(now);
    let mut host = url.host_str().unwrap_or("").to_string();
    if let Some(p) = url.port() {
        host = format!("{host}:{p}");
    }
    let mut cabs: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect();
    cabs.push(("host".into(), host));
    cabs.push(("x-amz-content-sha256".into(), payload_sha.to_string()));
    cabs.push(("x-amz-date".into(), fecha.clone()));
    cabs.sort();
    let canon_cabs: String = cabs.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let firmadas = cabs.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(";");

    let ruta = if url.path().is_empty() { "/" } else { url.path() };
    let consulta = consulta_canonica(url);

    let canonica = format!("{method}\n{ruta}\n{consulta}\n{canon_cabs}\n{firmadas}\n{payload_sha}");
    let alcance = format!("{dia}/{}/s3/aws4_request", cfg.region);
    let a_firmar = format!("AWS4-HMAC-SHA256\n{fecha}\n{alcance}\n{}", sha256_hex(canonica.as_bytes()));

    let k_fecha = hmac_sha256(format!("AWS4{}", cfg.secret_key).as_bytes(), dia.as_bytes());
    let k_region = hmac_sha256(&k_fecha, cfg.region.as_bytes());
    let k_servicio = hmac_sha256(&k_region, b"s3");
    let k_firma = hmac_sha256(&k_servicio, b"aws4_request");
    let firma = hex(&hmac_sha256(&k_firma, a_firmar.as_bytes()));
    format!(
        "AWS4-HMAC-SHA256 Credential={}/{alcance},SignedHeaders={firmadas},Signature={firma}",
        cfg.access_key
    )
}

/// La consulta ya viene codificada: se ordena por nombre y valor.
fn consulta_canonica(url: &reqwest::Url) -> String {
    let mut pares: Vec<(&str, &str)> = url
        .query()
        .unwrap_or("")
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| p.split_once('=').unwrap_or((p, "")))
        .collect();
    pares.sort();
    pares.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&")
}

/// URL en estilo path con la clave y la consulta codificadas como pide SigV4.
fn url_de(endpoint: &str, bucket: &str, key: &str, query: &[(&str, &str)]) -> String {
    let mut url = format!("{endpoint}/{}/{}", aws_encode(bucket, false), aws_encode(key, true));
    if !query.is_empty() {
        let q: Vec<String> =
            query.iter().map(|(k, v)| format!("{}={}", aws_encode(k, false), aws_encode(v, false))).collect();
        url = format!("{url}?{}", q.join("&"));
    }
    url
}

pub struct S3Backend {
    cfg: S3Config,
    http: reqwest::Client,
}

impl S3Backend {
    pub fn new(mut cfg: S3Config) -> anyhow::Result<Self> {
        check_url(&cfg.endpoint)?;
        cfg.endpoint = cfg.endpoint.trim_end_matches('/').to_string();
        anyhow::ensure!(!cfg.bucket.trim().is_empty(), "Falta el nombre del bucket");
        anyhow::ensure!(!cfg.region.trim().is_empty(), "Falta la región");
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(300))
            .connect_timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| anyhow::anyhow!("No se pudo preparar el cliente HTTP"))?;
        Ok(Self { cfg, http })
    }

    async fn request(
        &self,
        method: reqwest::Method,
        key: &str,
        query: &[(&str, &str)],
        body: Vec<u8>,
    ) -> anyhow::Result<reqwest::Response> {
        let url = url_de(&self.cfg.endpoint, &self.cfg.bucket, key, query);
        let url = reqwest::Url::parse(&url)
            .map_err(|_| anyhow::anyhow!("La dirección del almacenamiento no es válida"))?;
        let ahora = SystemTime::now();
        let payload = sha256_hex(&body);
        let auth = sign(method.as_str(), &url, &[], &payload, &self.cfg, ahora);
        self.http
            .request(method, url)
            .header("x-amz-content-sha256", payload)
            .header("x-amz-date", amz_date(ahora).1)
            .header("authorization", auth)
            .body(body)
            .send()
            .await
            .map_err(|e| anyhow::anyhow!("No se pudo conectar con S3: {}", e.without_url()))
    }
}

/// Convierte una respuesta no exitosa en un error con el `<Code>` y `<Message>` del XML.
async fn error_de(resp: reqwest::Response) -> anyhow::Error {
    let estado = resp.status().as_u16();
    let cuerpo = resp.text().await.unwrap_or_default();
    match (xml_tag(&cuerpo, "Code"), xml_tag(&cuerpo, "Message")) {
        (Some(c), Some(m)) => anyhow::anyhow!("S3 respondió {estado}: {c} — {m}"),
        (Some(c), None) => anyhow::anyhow!("S3 respondió {estado}: {c}"),
        _ => anyhow::anyhow!("S3 respondió {estado}"),
    }
}

fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let re = Regex::new(&format!(r"(?s)<{tag}>(.*?)</{tag}>")).ok()?;
    let t = unescape_xml(re.captures(xml)?.get(1)?.as_str());
    Some(t.chars().take(300).collect())
}

/// Deshace las entidades XML (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` y numéricas).
fn unescape_xml(s: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"&(#x[0-9a-fA-F]+|#[0-9]+|amp|lt|gt|quot|apos);").unwrap());
    re.replace_all(s, |c: &regex::Captures| {
        let e = &c[1];
        let r = match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => {
                let n = match e.strip_prefix("#x") {
                    Some(h) => u32::from_str_radix(h, 16).ok(),
                    None => e[1..].parse().ok(),
                };
                n.and_then(char::from_u32)
            }
        };
        r.map(String::from).unwrap_or_else(|| c[0].to_string())
    })
    .into_owned()
}

impl Backend for S3Backend {
    fn put<'a>(&'a self, key: &'a str, data: Vec<u8>) -> BoxFut<'a, ()> {
        Box::pin(async move {
            let r = self.request(reqwest::Method::PUT, key, &[], data).await?;
            if !r.status().is_success() {
                return Err(error_de(r).await);
            }
            Ok(())
        })
    }

    fn get<'a>(&'a self, key: &'a str) -> BoxFut<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            let r = self.request(reqwest::Method::GET, key, &[], Vec::new()).await?;
            if r.status().as_u16() == 404 {
                return Ok(None);
            }
            if !r.status().is_success() {
                return Err(error_de(r).await);
            }
            let b = r
                .bytes()
                .await
                .map_err(|e| anyhow::anyhow!("Se cortó la descarga de S3: {}", e.without_url()))?;
            Ok(Some(b.to_vec()))
        })
    }

    fn exists<'a>(&'a self, key: &'a str) -> BoxFut<'a, bool> {
        Box::pin(async move {
            let r = self.request(reqwest::Method::HEAD, key, &[], Vec::new()).await?;
            match r.status().as_u16() {
                200..=299 => Ok(true),
                404 => Ok(false),
                _ => Err(error_de(r).await),
            }
        })
    }

    fn list<'a>(&'a self, prefix: &'a str) -> BoxFut<'a, Vec<String>> {
        Box::pin(async move {
            let re = Regex::new(r"(?s)<Key>(.*?)</Key>").unwrap();
            let mut claves = Vec::new();
            let mut token: Option<String> = None;
            loop {
                let mut q = vec![("list-type", "2"), ("prefix", prefix)];
                if let Some(t) = &token {
                    q.push(("continuation-token", t.as_str()));
                }
                let r = self.request(reqwest::Method::GET, "", &q, Vec::new()).await?;
                if !r.status().is_success() {
                    return Err(error_de(r).await);
                }
                let xml = r
                    .text()
                    .await
                    .map_err(|e| anyhow::anyhow!("Respuesta de S3 ilegible: {}", e.without_url()))?;
                claves.extend(re.captures_iter(&xml).map(|c| unescape_xml(&c[1])));
                let truncada = xml_tag(&xml, "IsTruncated").is_some_and(|t| t.trim() == "true");
                token = xml_tag(&xml, "NextContinuationToken");
                if !truncada {
                    break;
                }
                // Una lista parcial dada por completa podría llevar a borrar datos vivos.
                anyhow::ensure!(
                    token.is_some(),
                    "Respuesta de S3 incompleta: la lista sigue pero no trae continuación"
                );
            }
            Ok(claves)
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFut<'a, ()> {
        Box::pin(async move {
            let r = self.request(reqwest::Method::DELETE, key, &[], Vec::new()).await?;
            if r.status().is_success() || r.status().as_u16() == 404 {
                return Ok(());
            }
            Err(error_de(r).await)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn cfg_aws() -> S3Config {
        S3Config {
            endpoint: "https://examplebucket.s3.amazonaws.com".into(),
            region: "us-east-1".into(),
            bucket: "examplebucket".into(),
            access_key: "AKIAIOSFODNN7EXAMPLE".into(),
            secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
        }
    }

    #[test]
    fn firma_el_ejemplo_de_aws() {
        let url = reqwest::Url::parse("https://examplebucket.s3.amazonaws.com/test.txt").unwrap();
        let vacio = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        let auth = sign(
            "GET",
            &url,
            &[("range".to_string(), "bytes=0-9".to_string())],
            vacio,
            &cfg_aws(),
            UNIX_EPOCH + Duration::from_secs(1369353600),
        );
        assert_eq!(
            auth,
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request,SignedHeaders=host;range;x-amz-content-sha256;x-amz-date,Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        );
    }

    #[test]
    fn firma_el_ejemplo_de_lista_de_aws() {
        // Ejemplo «GET Bucket (List Objects)» de la documentación de SigV4.
        let url = reqwest::Url::parse("https://examplebucket.s3.amazonaws.com/?max-keys=2&prefix=J").unwrap();
        let vacio = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        let auth = sign("GET", &url, &[], vacio, &cfg_aws(), UNIX_EPOCH + Duration::from_secs(1369353600));
        assert!(auth.ends_with("Signature=34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7"), "{auth}");
    }

    #[test]
    fn la_url_y_la_consulta_codifican_claves_raras() {
        let u = url_de(
            "http://h:9",
            "bkt",
            "tinta/a&b ñ",
            &[("list-type", "2"), ("continuation-token", "a+b/c=="), ("prefix", "tinta/")],
        );
        assert_eq!(
            u,
            "http://h:9/bkt/tinta/a%26b%20%C3%B1?list-type=2&continuation-token=a%2Bb%2Fc%3D%3D&prefix=tinta%2F"
        );
        let url = reqwest::Url::parse(&u).unwrap();
        assert_eq!(url.path(), "/bkt/tinta/a%26b%20%C3%B1");
        assert_eq!(consulta_canonica(&url), "continuation-token=a%2Bb%2Fc%3D%3D&list-type=2&prefix=tinta%2F");
    }

    #[test]
    fn la_firma_depende_de_la_clave_y_del_token() {
        let t = UNIX_EPOCH + Duration::from_secs(1369353600);
        let f = |u: &str| sign("GET", &reqwest::Url::parse(u).unwrap(), &[], "x", &cfg_aws(), t);
        let base = f("http://h/bkt/tinta/a%26b%20%C3%B1?continuation-token=a%2Bb%2Fc%3D");
        assert_eq!(base, f("http://h/bkt/tinta/a%26b%20%C3%B1?continuation-token=a%2Bb%2Fc%3D"));
        assert_ne!(base, f("http://h/bkt/tinta/a%26b%20%C3%B2?continuation-token=a%2Bb%2Fc%3D"));
        assert_ne!(base, f("http://h/bkt/tinta/a%26b%20%C3%B1?continuation-token=a%2Bb%2Fc%3F"));
    }

    #[test]
    fn debug_no_muestra_el_secreto() {
        let d = format!("{:?}", cfg_aws());
        assert!(!d.contains("wJalr") && d.contains("***"));
    }

    #[test]
    fn unescape_xml_cubre_las_entidades() {
        assert_eq!(unescape_xml("a&amp;b &lt;x&gt; &quot;&apos; &#65;&#x42; &amp;amp;"), "a&b <x> \"' AB &amp;");
    }

    #[test]
    fn aws_encode_reserva_lo_justo() {
        assert_eq!(aws_encode("tinta/a b&ñ~", true), "tinta/a%20b%26%C3%B1~");
        assert_eq!(aws_encode("a/b", false), "a%2Fb");
    }
}
