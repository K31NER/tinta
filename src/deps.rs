//! Comprobación de dependencias externas (tectonic, cloudflared).

use std::path::PathBuf;

use anyhow::{Result, bail};

/// Busca un ejecutable en el PATH (respetando PATHEXT en Windows).
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT".into())
            .split(';')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .collect()
    } else {
        vec![String::new()]
    };
    for dir in std::env::split_paths(&path) {
        for ext in &exts {
            let cand = dir.join(format!("{name}{ext}"));
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn install_hint(tool: &str) -> String {
    match tool {
        "tectonic" => "  Windows: scoop install tectonic   (o: winget install TectonicTypesetting.Tectonic)\n  macOS:   brew install tectonic".into(),
        "cloudflared" => "  Windows: winget install Cloudflare.cloudflared   (o: scoop install cloudflared)\n  macOS:   brew install cloudflared".into(),
        _ => String::new(),
    }
}

/// Verifica que las herramientas estén instaladas. `tectonic` es obligatorio;
/// `cloudflared` solo hace falta para invitar, así que solo se avisa.
pub fn check_or_explain(require_tectonic: bool) -> Result<()> {
    if which("tectonic").is_none() {
        let msg = format!("No se encontró `tectonic` en el PATH. Instálalo con:\n{}", install_hint("tectonic"));
        if require_tectonic {
            bail!(msg);
        }
        eprintln!("{msg}");
    }
    if which("cloudflared").is_none() {
        eprintln!(
            "Aviso: no se encontró `cloudflared` en el PATH; no podrás invitar a otras personas.\nInstálalo con:\n{}",
            install_hint("cloudflared")
        );
    }
    Ok(())
}
