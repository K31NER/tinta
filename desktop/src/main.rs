//! Tinta como app de escritorio: el mismo servidor, dentro de una ventana nativa
//! que usa el WebView del sistema (WebView2 en Windows, WKWebView en macOS).
//! No se empaqueta ningún navegador.
//!
//! Al cerrar la ventana se cierra todo: se guardan los documentos, se cierra el
//! túnel y dejan de funcionar los enlaces de invitación.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::webview::DownloadEvent;
use tauri::{Manager, RunEvent, Url, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tinta::config::Config;
use tinta::server::{self, Running};

type Server = Mutex<Option<Running>>;

/// Las apps de macOS abiertas desde el Finder reciben un PATH mínimo, sin
/// Homebrew; sin esto no encontrarían tectonic ni cloudflared.
fn fix_path() {
    #[cfg(target_os = "macos")]
    {
        let current = std::env::var("PATH").unwrap_or_default();
        let mut parts: Vec<String> = current.split(':').filter(|s| !s.is_empty()).map(String::from).collect();
        for extra in ["/opt/homebrew/bin", "/usr/local/bin"] {
            if !parts.iter().any(|p| p == extra) {
                parts.push(extra.into());
            }
        }
        // SAFETY: se ejecuta al principio de main, antes de crear ningún hilo.
        unsafe { std::env::set_var("PATH", parts.join(":")) };
    }
}

/// Arranca el servidor en el puerto configurado o, si está ocupado (por ejemplo,
/// por `tinta` en una terminal), en uno de los siguientes.
async fn start_server() -> anyhow::Result<Running> {
    let base = Config::load(None, None)?;
    std::fs::create_dir_all(&base.dir)?;
    let mut last = None;
    for port in base.port..base.port.saturating_add(10) {
        let mut cfg = base.clone();
        cfg.port = port;
        match server::start(cfg).await {
            Ok(r) => return Ok(r),
            Err(e) => last = Some(e),
        }
    }
    Err(last.expect("al menos un intento"))
}

/// Ventana de invitado: el proyecto de otra persona, abierto con su enlace de invitación.
struct Guest {
    /// Nombre con el que entra (lo ven los demás junto a su cursor).
    name: String,
    /// Carpeta de proyectos propia (adonde va «Clonar»).
    root: PathBuf,
    /// Página local de Tinta (para abrir el proyecto clonado en la ventana principal).
    local: Url,
    /// Evita dos clonados a la vez (el clic puede llegar como navegación y como descarga).
    busy: AtomicBool,
}

/// Script que corre en las páginas del invitado antes que las suyas: le pone el
/// nombre elegido y le dice a la página que está dentro de la app.
fn guest_script(name: &str) -> String {
    let name = serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into());
    format!("try {{ localStorage.setItem(\"tinta.name\", {name}); }} catch (e) {{}} window.__tintaApp = true;")
}

/// Abre la invitación de otra persona en una ventana propia (una por túnel).
fn open_guest(app: &tauri::AppHandle, invite: Url, name: String, root: PathBuf, local: Url) -> tauri::Result<()> {
    let label = format!("invitado-{:016x}", {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        invite.host_str().unwrap_or("").hash(&mut h);
        h.finish()
    });
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.eval(guest_script(&name));
        w.navigate(invite)?;
        let _ = w.unminimize();
        return w.set_focus();
    }
    let origin = invite.origin().ascii_serialization();
    let guest = Arc::new(Guest { name, root, local, busy: AtomicBool::new(false) });
    open_window(app, &label, invite, origin, (1360.0, 860.0), Some(guest))
}

/// «Clonar» desde una ventana de invitado: descarga el proyecto con la sesión de
/// esa ventana, lo importa en los proyectos propios y ofrece abrirlo.
fn clone_from(handle: &tauri::AppHandle, label: &str, export: Url, guest: &Arc<Guest>) {
    if guest.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    let (handle, label, guest) = (handle.clone(), label.to_string(), guest.clone());
    tauri::async_runtime::spawn(async move {
        let result = async {
            let w = handle.get_webview_window(&label).ok_or_else(|| anyhow::anyhow!("la ventana se cerró"))?;
            let cookies = w.cookies_for_url(export.clone())?;
            let cookie = cookies.iter().map(|c| format!("{}={}", c.name(), c.value())).collect::<Vec<_>>().join("; ");
            tinta::join::clone_into(&export, &cookie, &guest.root).await
        }
        .await;
        guest.busy.store(false, Ordering::SeqCst);
        let parent = handle.get_webview_window(&label);
        let mut dlg = handle.dialog().message(match &result {
            Ok(name) => format!("El proyecto se copió en tus proyectos como «{name}»."),
            Err(e) => format!("No se pudo clonar el proyecto:\n\n{e:#}"),
        });
        dlg = dlg.title("Tinta");
        if let Some(p) = &parent {
            dlg = dlg.parent(p);
        }
        match result {
            Ok(name) => {
                let local = guest.local.clone();
                dlg.kind(MessageDialogKind::Info)
                    .buttons(MessageDialogButtons::OkCancelCustom("Abrir".into(), "Cerrar".into()))
                    .show(move |open| {
                        if !open {
                            return;
                        }
                        let path = format!("/p/{}", percent_encoding::utf8_percent_encode(&name, percent_encoding::NON_ALPHANUMERIC));
                        if let (Some(main), Ok(url)) = (handle.get_webview_window("main"), local.join(&path)) {
                            let _ = main.navigate(url);
                            let _ = main.unminimize();
                            let _ = main.set_focus();
                        }
                    });
            }
            Err(_) => dlg.kind(MessageDialogKind::Error).show(|_| {}),
        }
    });
}

/// Destino de una descarga (el PDF): carpeta Descargas, sin pisar archivos.
/// Abre una ventana de Tinta (la principal, el visor del PDF aparte o la de un
/// invitado). Todas tienen las mismas reglas: solo sus páginas dentro; enlaces
/// externos al navegador; descargas a la carpeta Descargas (y, en la de invitado,
/// «Clonar» va a los proyectos propios).
fn open_window(app: &tauri::AppHandle, label: &str, url: Url, origin: String, size: (f64, f64), guest: Option<Arc<Guest>>) -> tauri::Result<()> {
    let nav_origin = origin.clone();
    let handle = app.clone();
    let site: Url = url.clone();
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url));
    let builder = match &guest {
        Some(g) => builder.initialization_script(guest_script(&g.name)),
        None => builder,
    };
    let (nav_guest, nav_handle, nav_label, nav_site) = (guest.clone(), app.clone(), label.to_string(), site.clone());
    let (dl_guest, dl_handle, dl_label) = (guest.clone(), app.clone(), label.to_string());
    // Sin el «rebote» del touchpad (dejaba ver una franja negra al pasarse del final
    // del código o del PDF). Las tres primeras son las que Tauri pone por defecto.
    #[cfg(windows)]
    let builder = builder.additional_browser_args(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,ElasticOverscroll",
    );
    builder
        .title(if guest.is_some() { "Tinta · invitado" } else { "Tinta" })
        .inner_size(size.0, size.1)
        .min_inner_size(480.0, 360.0)
        .center()
        // La principal siempre se abre maximizada; las demás (visor del PDF), a su tamaño.
        .maximized(label == "main" || label.starts_with("invitado-"))
        .on_navigation(move |u| {
            if u.origin().ascii_serialization() == nav_origin {
                // «Clonar» dentro de la app: en vez de descargar, a los proyectos propios.
                if let Some(g) = &nav_guest {
                    if tinta::join::clone_target(u, &nav_site).is_some() {
                        clone_from(&nav_handle, &nav_label, u.clone(), g);
                        return false;
                    }
                }
                return true;
            }
            if matches!(u.scheme(), "http" | "https" | "mailto") {
                let _ = open::that(u.as_str());
            }
            false
        })
        // window.open: nuestras páginas (el visor del PDF) en una ventana propia de
        // Tinta; cualquier otra cosa, en el navegador del sistema.
        .on_new_window(move |u, _features| {
            if u.origin().ascii_serialization() == origin {
                let label = format!("vista-{:016x}", {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    // Con el origen: el visor de un proyecto propio y el de uno de invitado
                    // con el mismo nombre son ventanas distintas.
                    (u.origin().ascii_serialization(), u.path()).hash(&mut h);
                    h.finish()
                });
                if let Some(w) = handle.get_webview_window(&label) {
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                } else {
                    let (handle, origin, guest) = (handle.clone(), origin.clone(), guest.clone());
                    // Fuera del callback del WebView: crear ventanas dentro puede bloquearse.
                    tauri::async_runtime::spawn(async move {
                        let _ = open_window(&handle, &label, u, origin, (1100.0, 850.0), guest);
                    });
                }
            } else if matches!(u.scheme(), "http" | "https" | "mailto") {
                let _ = open::that(u.as_str());
            }
            tauri::webview::NewWindowResponse::Deny
        })
        .on_download(move |_, event| {
            match event {
                DownloadEvent::Requested { url, destination } => {
                    // «Clonar» de una página de Tinta antigua (sin el aviso de la app):
                    // se cancela la descarga y se clona igual.
                    if let Some(g) = &dl_guest {
                        if tinta::join::clone_target(&url, &site).is_some() {
                            clone_from(&dl_handle, &dl_label, url, g);
                            return false;
                        }
                    }
                    *destination = download_path(&url, destination);
                }
                DownloadEvent::Finished { path: Some(path), success: true, .. } => {
                    let _ = open::that(path);
                }
                _ => {}
            }
            true
        })
        .build()?;
    Ok(())
}

fn download_path(url: &Url, proposed: &std::path::Path) -> PathBuf {
    let dir = directories::UserDirs::new()
        .and_then(|d| d.download_dir().map(|p| p.to_path_buf()))
        .or_else(|| proposed.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(std::env::temp_dir);
    // /api/projects/<nombre>/pdf → <nombre>.pdf
    let segs: Vec<String> = url.path_segments().map(|s| s.map(String::from).collect()).unwrap_or_default();
    let stem = match segs.as_slice() {
        [a, b, name, last] if a == "api" && b == "projects" && last == "pdf" => {
            percent_encoding::percent_decode_str(name)
                .decode_utf8()
                .ok()
                .and_then(|s| std::path::Path::new(s.as_ref()).file_name().map(|f| f.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "documento".into())
        }
        _ => proposed.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "descarga".into()),
    };
    let ext = if segs.last().is_some_and(|s| s == "pdf") { "pdf".to_string() } else {
        proposed.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default()
    };
    let name = |n: u32| {
        let base = if n == 0 { stem.clone() } else { format!("{stem} ({n})") };
        if ext.is_empty() { base } else { format!("{base}.{ext}") }
    };
    (0..1000).map(|n| dir.join(name(n))).find(|p| !p.exists()).unwrap_or_else(|| dir.join(name(0)))
}

/// Cierra la app un momento después (para que la respuesta HTTP llegue antes).
fn exit_soon(handle: tauri::AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        handle.exit(0);
    });
}

/// Cómo desinstalar la app instalada (no existe en una copia suelta o de desarrollo).
fn uninstaller(handle: tauri::AppHandle) -> Option<(&'static str, tinta::app::Action)> {
    let exe = std::env::current_exe().ok()?;
    #[cfg(windows)]
    {
        // El instalador NSIS deja uninstall.exe junto al programa.
        let un = exe.parent()?.join("uninstall.exe");
        if !un.is_file() {
            return None;
        }
        Some(("windows", Box::new(move || {
            std::process::Command::new(&un).spawn()?;
            exit_soon(handle.clone());
            Ok(())
        })))
    }
    #[cfg(target_os = "macos")]
    {
        // …/Tinta.app/Contents/MacOS/tinta-app → Tinta.app (no si se ejecuta desde el .dmg).
        let bundle = exe.ancestors().nth(3)?.to_path_buf();
        if bundle.extension().is_none_or(|e| e != "app") || bundle.starts_with("/Volumes") {
            return None;
        }
        Some(("macos", Box::new(move || {
            trash::delete(&bundle)?;
            exit_soon(handle.clone());
            Ok(())
        })))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (exe, handle);
        None
    }
}

fn main() {
    // Proceso de dictado por voz (Whistle): no abre ventana.
    if let Some(code) = tinta::voice::run_worker_if_requested() {
        std::process::exit(code);
    }
    // Proceso de traducción de la biblioteca: no abre ventana.
    if let Some(code) = tinta::translate::run_worker_if_requested() {
        std::process::exit(code);
    }
    fix_path();
    let started = tauri::async_runtime::block_on(start_server());

    let app = tauri::Builder::default()
        // Una sola instancia: abrir Tinta otra vez enfoca la ventana existente.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let srv = match started {
                Ok(s) => s,
                Err(e) => {
                    let handle = app.handle().clone();
                    app.dialog()
                        .message(format!("No se pudo arrancar Tinta:\n\n{e:#}"))
                        .title("Tinta")
                        .kind(MessageDialogKind::Error)
                        .show(move |_| handle.exit(1));
                    return Ok(());
                }
            };
            let url: Url = srv.url.parse()?;
            let origin = url.origin().ascii_serialization();
            let root = srv.root.clone();
            app.manage::<Server>(Mutex::new(Some(srv)));

            // «Unirse» de la portada: la invitación se abre en una ventana de Tinta.
            let (handle, local) = (app.handle().clone(), url.clone());
            let join: tinta::app::JoinAction = Box::new(move |invite, name| {
                let (handle, root, local) = (handle.clone(), root.clone(), local.clone());
                // Fuera del hilo de la petición HTTP.
                tauri::async_runtime::spawn(async move {
                    let _ = open_guest(&handle, invite, name, root, local);
                });
                Ok(())
            });
            // Antes de abrir la ventana, para que la página ya lo vea.
            tinta::app::register_desktop(uninstaller(app.handle().clone()), Some(join));
            open_window(app.handle(), "main", url, origin, (1360.0, 860.0), None)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("no se pudo iniciar la ventana de Tinta");

    app.run(|app, event| {
        // Cerrar la ventana principal cierra también los visores del PDF y la app.
        if let RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } = &event {
            if label == "main" {
                app.exit(0);
            }
        }
        if let RunEvent::Exit = event {
            // Apagado ordenado: guardar, cerrar túnel y conexiones.
            let srv = app.try_state::<Server>().and_then(|s| s.lock().ok()?.take());
            if let Some(srv) = srv {
                tauri::async_runtime::block_on(async {
                    let _ = tokio::time::timeout(Duration::from_secs(15), srv.stop()).await;
                });
            }
        }
    });
}
