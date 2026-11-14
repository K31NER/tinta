//! Integración con la app de escritorio. La app registra aquí lo que solo ella
//! sabe hacer (por ahora, desinstalarse); en modo terminal no hay nada registrado.

use std::sync::OnceLock;

pub type Action = Box<dyn Fn() -> anyhow::Result<()> + Send + Sync>;
/// Abre una invitación (enlace ya validado, nombre del invitado) en una ventana de la app.
pub type JoinAction = Box<dyn Fn(reqwest::Url, String) -> anyhow::Result<()> + Send + Sync>;

struct Desktop {
    /// Cómo se desinstala: "windows" (abre el desinstalador) o "macos" (a la Papelera).
    uninstall: Option<(&'static str, Action)>,
    join: Option<JoinAction>,
}

static DESKTOP: OnceLock<Desktop> = OnceLock::new();

/// Lo llama la app de escritorio al arrancar.
pub fn register_desktop(uninstall: Option<(&'static str, Action)>, join: Option<JoinAction>) {
    let _ = DESKTOP.set(Desktop { uninstall, join });
}

/// Abre en la app el enlace de invitación de otra persona (con el nombre con el que entra).
pub fn join(link: &str, name: &str) -> anyhow::Result<()> {
    let url = crate::join::invite_url(link)?;
    let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    let name = name.trim();
    if name.is_empty() {
        anyhow::bail!("Escribe el nombre con el que vas a entrar.");
    }
    match DESKTOP.get().and_then(|d| d.join.as_ref()) {
        Some(run) => run(url, name.to_string()),
        None => anyhow::bail!("Solo se puede entrar a un proyecto desde la app de escritorio."),
    }
}

pub fn is_desktop() -> bool {
    DESKTOP.get().is_some()
}

pub fn uninstall_kind() -> Option<&'static str> {
    DESKTOP.get()?.uninstall.as_ref().map(|(k, _)| *k)
}

pub fn uninstall() -> anyhow::Result<()> {
    match DESKTOP.get().and_then(|d| d.uninstall.as_ref()) {
        Some((_, run)) => run(),
        None => anyhow::bail!("solo se puede desinstalar desde la app instalada"),
    }
}

/// Primer nombre libre en `dir`: «nombre.ext», «nombre (1).ext», «nombre (2).ext»…
pub fn free_name(dir: &std::path::Path, stem: &str, ext: &str) -> std::path::PathBuf {
    let name = |n: u32| if n == 0 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") };
    (0..1000).map(|n| dir.join(name(n))).find(|p| !p.exists()).unwrap_or_else(|| dir.join(name(0)))
}

/// Muestra un archivo en el Explorador (Windows) o el Finder (macOS), seleccionado.
pub fn reveal(path: &std::path::Path) {
    #[cfg(windows)]
    {
        const QUOTE: char = 0x22 as char;
        use std::os::windows::process::CommandExt;
        // explorer necesita el argumento tal cual, con la ruta entre comillas.
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,{q}{}{q}", path.display(), q = QUOTE)).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        if let Some(dir) = path.parent() {
            let _ = open::that_detached(dir);
        }
    }
}
