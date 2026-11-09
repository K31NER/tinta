//! Integración con la app de escritorio. La app registra aquí lo que solo ella
//! sabe hacer (por ahora, desinstalarse); en modo terminal no hay nada registrado.

use std::sync::OnceLock;

pub type Action = Box<dyn Fn() -> anyhow::Result<()> + Send + Sync>;

struct Desktop {
    /// Cómo se desinstala: "windows" (abre el desinstalador) o "macos" (a la Papelera).
    uninstall: Option<(&'static str, Action)>,
}

static DESKTOP: OnceLock<Desktop> = OnceLock::new();

/// Lo llama la app de escritorio al arrancar.
pub fn register_desktop(uninstall: Option<(&'static str, Action)>) {
    let _ = DESKTOP.set(Desktop { uninstall });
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
