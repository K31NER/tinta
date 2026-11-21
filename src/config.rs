//! Configuración: archivo TOML opcional + opciones de la CLI (que tienen prioridad).
//!
//! Ubicación del archivo:
//! - Windows: `%APPDATA%\Tinta\config\config.toml`
//! - macOS:   `~/Library/Application Support/Tinta/config.toml`

use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::Deserialize;

pub const DEFAULT_PORT: u16 = 4646;

#[derive(Debug, Clone)]
pub struct Config {
    /// Carpeta raíz de los proyectos (canonicalizada si existe).
    pub dir: PathBuf,
    pub port: u16,
    /// Tiempo máximo de una compilación, en segundos.
    pub compile_timeout_secs: u64,
    /// Tamaño máximo de un archivo subido o guardado, en bytes.
    pub max_upload_bytes: usize,
    /// Si es `true` (por defecto), se valida el código TeX antes de compilar
    /// para impedir lecturas fuera del proyecto. Ver README.
    pub tex_check: bool,
    /// App del teléfono: no se compila (no hay TeX; el PDF viene de la nube) y la nube va en
    /// modo visor (solo baja). En escritorio y en la terminal, siempre `false`.
    pub mobile: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    dir: Option<PathBuf>,
    port: Option<u16>,
    compile_timeout_secs: Option<u64>,
    max_upload_mb: Option<usize>,
    tex_check: Option<bool>,
}

pub fn config_file_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "Tinta").map(|d| d.config_dir().join("config.toml"))
}

fn default_dir() -> PathBuf {
    directories::UserDirs::new()
        .map(|u| u.home_dir().join("Tinta"))
        .unwrap_or_else(|| PathBuf::from("Tinta"))
}

impl Config {
    pub fn load(cli_dir: Option<PathBuf>, cli_port: Option<u16>) -> Result<Self> {
        let file = match config_file_path() {
            Some(p) if p.exists() => {
                let text = std::fs::read_to_string(&p)
                    .with_context(|| format!("no se pudo leer {}", p.display()))?;
                toml::from_str::<FileConfig>(&text)
                    .with_context(|| format!("configuración inválida en {}", p.display()))?
            }
            _ => FileConfig::default(),
        };
        // Prioridad: línea de comandos > variables de entorno > archivo > valor por defecto.
        let env_dir = std::env::var_os("TINTA_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
        let env_port = std::env::var("TINTA_PORT").ok().and_then(|v| v.parse().ok());
        let dir = cli_dir.or(env_dir).or(file.dir).unwrap_or_else(default_dir);
        let dir = if dir.is_relative() { std::env::current_dir()?.join(dir) } else { dir };
        Ok(Self {
            dir,
            port: cli_port.or(env_port).or(file.port).unwrap_or(DEFAULT_PORT),
            compile_timeout_secs: file.compile_timeout_secs.unwrap_or(60),
            max_upload_bytes: file.max_upload_mb.unwrap_or(20) * 1024 * 1024,
            tex_check: file.tex_check.unwrap_or(true),
            mobile: false,
        })
    }
}
