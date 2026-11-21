//! Tinta para Android: arranca el servidor de Tinta dentro de la app, en modo visor (solo baja
//! de la nube; no compila ni edita), y abre el WebView en `/movil`.

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tinta::config::Config;
use tinta::server::{self, Running};

/// Puertos que se prueban, por si alguno está ocupado.
const PORTS: std::ops::Range<u16> = 47_110..47_130;

async fn start_server(data: &std::path::Path) -> anyhow::Result<Running> {
    let mut last = None;
    for port in PORTS {
        let cfg = Config {
            dir: data.join("proyectos"),
            port,
            compile_timeout_secs: 60,
            max_upload_bytes: 50 * 1024 * 1024,
            tex_check: true,
            mobile: true,
        };
        match server::start(cfg).await {
            Ok(r) => return Ok(r),
            Err(e) => last = Some(e),
        }
    }
    Err(last.expect("al menos un intento"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data)?;
            // Ajustes (y `nube.json`, a su lado) en la carpeta privada de la app. Se fija antes de
            // arrancar el servidor, que es quien lo lee.
            // SAFETY: todavía no hay otros hilos que lean el entorno.
            unsafe { std::env::set_var("TINTA_SETTINGS", data.join("ajustes.toml")) };
            let running = tauri::async_runtime::block_on(start_server(&data))?;
            let url: tauri::Url = format!("http://127.0.0.1:{}/movil", running.port).parse()?;
            let local = format!("http://127.0.0.1:{}/", running.port);
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                // El WebView solo muestra Tinta; los enlaces externos los abre la página con el
                // navegador del sistema (puente `TintaAndroid` en MainActivity.kt).
                .on_navigation(move |u| u.as_str().starts_with(&local))
                .build()?;
            app.manage(running);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar Tinta");
}
