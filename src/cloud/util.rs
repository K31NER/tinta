//! Utilidades del respaldo: HMAC-SHA256, hex, fecha UTC y validación de URL.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;
use sha2::{Digest, Sha256};

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    const BLOQUE: usize = 64;
    let mut k = [0u8; BLOQUE];
    if key.len() > BLOQUE {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut interno = Sha256::new();
    interno.update(k.map(|b| b ^ 0x36));
    interno.update(data);
    let mut externo = Sha256::new();
    externo.update(k.map(|b| b ^ 0x5c));
    externo.update(interno.finalize());
    externo.finalize().into()
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// (`YYYYMMDD`, `YYYYMMDDTHHMMSSZ`) en UTC.
pub fn amz_date(t: SystemTime) -> (String, String) {
    let segs = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let dias = (segs / 86400) as i64;
    let resto = segs % 86400;
    // Fecha civil desde días (algoritmo de Howard Hinnant).
    let z = dias + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let dia = format!("{y:04}{m:02}{d:02}");
    let completa = format!("{dia}T{:02}{:02}{:02}Z", resto / 3600, resto % 3600 / 60, resto % 60);
    (dia, completa)
}

/// Solo HTTPS, salvo `http://localhost` y `http://127.0.0.1`.
pub fn check_url(url: &str) -> anyhow::Result<()> {
    let u = reqwest::Url::parse(url).map_err(|_| anyhow::anyhow!("La dirección no es válida"))?;
    match u.scheme() {
        "https" => Ok(()),
        "http" if matches!(u.host_str(), Some("localhost" | "127.0.0.1")) => Ok(()),
        _ => anyhow::bail!("La dirección debe empezar por https://"),
    }
}

/// Deshace las entidades XML (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` y numéricas).
pub fn unescape_xml(s: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn hmac_rfc4231_caso_2() {
        let h = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[test]
    fn hmac_con_clave_larga() {
        // RFC 4231 caso 6: clave de 131 bytes 0xaa.
        let h = hmac_sha256(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First");
        let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54");
    }

    #[test]
    fn sha256_hex_de_vacio() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn amz_date_formatea_utc() {
        let t = UNIX_EPOCH + Duration::from_secs(1369353600);
        assert_eq!(amz_date(t), ("20130524".to_string(), "20130524T000000Z".to_string()));
        let t = UNIX_EPOCH + Duration::from_secs(1709164799); // 2024-02-28 23:59:59 (bisiesto)
        assert_eq!(amz_date(t).1, "20240228T235959Z");
        let t = UNIX_EPOCH + Duration::from_secs(1709164801 + 86400); // 2024-03-01 00:00:01
        assert_eq!(amz_date(t).1, "20240301T000001Z");
    }

    #[test]
    fn check_url_solo_https_o_local() {
        assert!(check_url("https://s3.example.com").is_ok());
        assert!(check_url("http://localhost:9000").is_ok());
        assert!(check_url("http://127.0.0.1:9000/x").is_ok());
        assert!(check_url("http://ejemplo.com").is_err());
        assert!(check_url("http://localhost.evil.com").is_err());
        assert!(check_url("http://127.0.0.1.evil.com").is_err());
        assert!(check_url("ftp://x").is_err());
        assert!(check_url("no es url").is_err());
    }

    #[test]
    fn unescape_xml_cubre_las_entidades() {
        assert_eq!(unescape_xml("a&amp;b &lt;x&gt; &quot;&apos; &#65;&#x42; &amp;amp;"), "a&b <x> \"' AB &amp;");
    }
}
