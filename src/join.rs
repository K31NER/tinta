//! Unirse desde la app de escritorio a un proyecto de otra persona.
//!
//! El invitado pega en su Tinta el enlace de invitación y la app lo abre en una
//! ventana propia, no en el navegador. Si la invitación permite clonar, «Clonar»
//! copia el proyecto directamente en sus proyectos.
//!
//! Solo se aceptan enlaces de invitación de Tinta, que siempre van por un túnel
//! de Cloudflare: `https://<algo>.trycloudflare.com/join/<token>`. Así esa ventana
//! no puede usarse para abrir cualquier página.

use std::path::Path;

use anyhow::{Context, Result, bail};
use percent_encoding::percent_decode_str;
use reqwest::Url;

use crate::import::{MAX_TOTAL_BYTES, Upload};
use crate::paths;

/// Dominio de los túneles de Tinta.
const TUNNEL_SUFFIX: &str = ".trycloudflare.com";

/// Valida un enlace de invitación y lo devuelve normalizado
/// (`https://<host>/join/<token>`, sin consulta ni fragmento).
pub fn invite_url(raw: &str) -> Result<Url> {
    let bad = || anyhow::anyhow!("Eso no parece un enlace de invitación de Tinta (https://….trycloudflare.com/join/…).");
    let url = Url::parse(raw.trim()).map_err(|_| bad())?;
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let sub = host.strip_suffix(TUNNEL_SUFFIX).unwrap_or("");
    let host_ok = !sub.is_empty() && !sub.contains('.') && sub.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if url.scheme() != "https" || !host_ok || url.port().is_some() || !url.username().is_empty() || url.password().is_some() {
        return Err(bad());
    }
    let token = url.path().strip_prefix("/join/").ok_or_else(bad)?;
    let token_ok = token.len() == 43 && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !token_ok {
        return Err(bad());
    }
    Url::parse(&format!("https://{host}/join/{token}")).map_err(|_| bad())
}

/// ¿Es `url` la descarga del proyecto en .zip («Clonar») de la misma web que `origin`?
/// Devuelve el nombre del proyecto.
pub fn clone_target(url: &Url, origin: &Url) -> Option<String> {
    if url.origin() != origin.origin() {
        return None;
    }
    let segs: Vec<&str> = url.path_segments()?.collect();
    match segs.as_slice() {
        ["api", "projects", name, "export"] => {
            let name = percent_decode_str(name).decode_utf8().ok()?.into_owned();
            paths::validate_project_name(&name).ok()?;
            Some(name)
        }
        _ => None,
    }
}

/// Primer nombre de proyecto libre: «nombre», «nombre (2)», «nombre (3)»…
pub fn free_project_name(root: &Path, name: &str) -> String {
    let fits = |n: &str| paths::validate_project_name(n).is_ok() && root.join(n).symlink_metadata().is_err();
    if fits(name) {
        return name.to_string();
    }
    // Se recorta para que el sufijo quepa en el máximo de 64 bytes.
    let mut stem = name.to_string();
    while stem.len() > 56 {
        stem.pop();
    }
    (2..1000).map(|i| format!("{} ({i})", stem.trim_end())).find(|n| fits(n)).unwrap_or_else(|| format!("{stem} ({})", &crate::remote::random_token()[..6]))
}

/// Descarga el .zip del proyecto (con la sesión del invitado, en `cookies`) y lo
/// importa en `root` con un nombre libre. Devuelve el nombre del proyecto nuevo.
pub async fn clone_into(export: &Url, cookies: &str, root: &Path) -> Result<String> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut res = client
        .get(export.clone())
        .header(reqwest::header::COOKIE, cookies)
        .send()
        .await
        .context("no se pudo conectar con quien te invitó")?;
    if !res.status().is_success() {
        bail!(match res.status().as_u16() {
            401 | 403 => "Tu invitación no permite clonar este proyecto (o ya no es válida).".to_string(),
            s => format!("No se pudo descargar el proyecto (error {s})."),
        });
    }
    let mut data = Vec::new();
    while let Some(chunk) = res.chunk().await? {
        data.extend_from_slice(&chunk);
        if data.len() as u64 > MAX_TOTAL_BYTES {
            bail!("El proyecto es demasiado grande para copiarlo.");
        }
    }
    let wanted = clone_target(export, export).unwrap_or_else(|| "Proyecto clonado".into());
    let root = root.to_path_buf();
    tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&root)?;
        let name = free_project_name(&root, &wanted);
        crate::import::import(&root, &name, vec![Upload { filename: format!("{name}.zip"), data }])?;
        Ok(name)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "abcdefghijABCDEFGHIJ0123456789-_abcdefghij";

    #[test]
    fn acepta_solo_enlaces_de_invitacion_del_tunel() {
        assert_eq!(TOKEN.len(), 42);
        let t = format!("{TOKEN}k");
        let ok = invite_url(&format!("  https://rojo-azul-1.trycloudflare.com/join/{t}?x=1#y  ")).unwrap();
        assert_eq!(ok.as_str(), format!("https://rojo-azul-1.trycloudflare.com/join/{t}"));
        for bad in [
            format!("http://a.trycloudflare.com/join/{t}"),
            format!("https://trycloudflare.com/join/{t}"),
            format!("https://a.b.trycloudflare.com/join/{t}"),
            format!("https://a.trycloudflare.com.evil.com/join/{t}"),
            format!("https://evil.com/join/{t}"),
            format!("https://a.trycloudflare.com:8443/join/{t}"),
            format!("https://u:p@a.trycloudflare.com/join/{t}"),
            format!("https://a.trycloudflare.com/p/{t}"),
            format!("https://a.trycloudflare.com/join/{TOKEN}"),
            format!("https://a.trycloudflare.com/join/{t}/x"),
            "no es un enlace".into(),
        ] {
            assert!(invite_url(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn reconoce_la_descarga_de_clonar() {
        let origin = Url::parse("https://a.trycloudflare.com/p/Tesis").unwrap();
        let u = |s: &str| Url::parse(s).unwrap();
        assert_eq!(clone_target(&u("https://a.trycloudflare.com/api/projects/Mi%20tesis/export"), &origin).as_deref(), Some("Mi tesis"));
        assert_eq!(clone_target(&u("https://a.trycloudflare.com/api/projects/X/export?tinta-app=1"), &origin).as_deref(), Some("X"));
        assert_eq!(clone_target(&u("https://b.trycloudflare.com/api/projects/X/export"), &origin), None);
        assert_eq!(clone_target(&u("https://a.trycloudflare.com/api/projects/X/pdf"), &origin), None);
        assert_eq!(clone_target(&u("https://a.trycloudflare.com/api/projects/..%2F..%2Fx/export"), &origin), None);
    }

    #[test]
    fn el_nombre_del_clon_no_pisa_proyectos() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(free_project_name(dir.path(), "Tesis"), "Tesis");
        std::fs::create_dir(dir.path().join("Tesis")).unwrap();
        assert_eq!(free_project_name(dir.path(), "Tesis"), "Tesis (2)");
        std::fs::create_dir(dir.path().join("Tesis (2)")).unwrap();
        assert_eq!(free_project_name(dir.path(), "Tesis"), "Tesis (3)");
        let long = "x".repeat(64);
        std::fs::create_dir(dir.path().join(&long)).unwrap();
        let n = free_project_name(dir.path(), &long);
        assert!(n.len() <= 64 && n.ends_with(" (2)"), "{n}");
    }
}
