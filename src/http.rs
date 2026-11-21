//! Cliente HTTP común. En escritorio usa el TLS del sistema operativo; en Android, rustls con
//! ring y los certificados raíz que trae el propio Android (`/system/etc/security/cacerts`).

/// Punto de partida para todo cliente HTTP de Tinta: crea siempre los clientes desde aquí.
pub fn builder() -> reqwest::ClientBuilder {
    platform(reqwest::Client::builder())
}

/// Cliente con la configuración por defecto.
pub fn client() -> reqwest::Client {
    builder().build().expect("cliente HTTP")
}

#[cfg(not(target_os = "android"))]
fn platform(b: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    b
}

#[cfg(target_os = "android")]
fn platform(b: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    use std::sync::OnceLock;
    static ROOTS: OnceLock<Vec<reqwest::Certificate>> = OnceLock::new();
    // Solo la primera vez: si ya hay un proveedor instalado, `install_default` falla y da igual.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let roots = ROOTS.get_or_init(|| {
        let mut out = Vec::new();
        for dir in ["/system/etc/security/cacerts", "/apex/com.android.conscrypt/cacerts"] {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            for e in entries.flatten() {
                if let Ok(pem) = std::fs::read(e.path())
                    && let Ok(c) = reqwest::Certificate::from_pem(&pem)
                {
                    out.push(c);
                }
            }
        }
        out
    });
    b.tls_certs_only(roots.iter().cloned())
}
