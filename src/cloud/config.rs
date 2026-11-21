//! Configuración de la nube (`nube.json`): destinos con credenciales, horario y exclusiones.
//! Se guarda junto a `ajustes.json`, con permisos privados.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::backend::Backend;
use super::s3::{S3Backend, S3Config};
use super::webdav::{WebDavBackend, WebDavConfig};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Creds {
    S3(S3Config),
    Webdav(WebDavConfig),
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Destination {
    pub id: String,
    /// "b2", "r2", "s3", "wasabi", "s3-otro", "koofr", "nextcloud", "webdav-otro".
    pub provider: String,
    pub label: String,
    pub primary: bool,
    pub creds: Creds,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Save,
    Interval,
    #[default]
    Manual,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct CloudSettings {
    pub destinations: Vec<Destination>,
    pub mode: Mode,
    pub interval_min: u32,
    pub sync: bool,
    pub device_id: String,
    pub device_name: String,
    /// Ids de proyecto que no se bajan solos.
    pub ignored: Vec<String>,
    /// Nombres de proyecto marcados «No respaldar» en este equipo.
    pub excluded: Vec<String>,
}

impl Default for CloudSettings {
    fn default() -> Self {
        Self {
            destinations: Vec::new(),
            mode: Mode::Manual,
            interval_min: 30,
            sync: false,
            device_id: String::new(),
            device_name: String::new(),
            ignored: Vec::new(),
            excluded: Vec::new(),
        }
    }
}

/// Últimos 4 caracteres (vacío si tiene 4 o menos).
fn hint(secret: &str) -> String {
    let c: Vec<char> = secret.chars().collect();
    if c.len() <= 4 {
        return String::new();
    }
    c[c.len() - 4..].iter().collect()
}

fn random_hex(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::fill(&mut b).expect("el generador aleatorio del sistema no está disponible");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn device_name() -> String {
    ["COMPUTERNAME", "HOSTNAME", "hostname"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .map(|v| v.trim().to_string())
        .find(|v| !v.is_empty())
        .unwrap_or_else(|| "Este equipo".to_string())
}

impl CloudSettings {
    /// Vista sin secretos para la interfaz.
    pub fn public(&self) -> Value {
        let dests: Vec<Value> = self
            .destinations
            .iter()
            .map(|d| {
                let (kind, summary, h) = match &d.creds {
                    Creds::S3(c) => ("s3", c.bucket.clone(), hint(&c.secret_key)),
                    Creds::Webdav(c) => ("webdav", c.user.clone(), hint(&c.password)),
                };
                json!({
                    "id": d.id, "provider": d.provider, "label": d.label, "primary": d.primary,
                    "kind": kind, "summary": summary, "hint": h,
                })
            })
            .collect();
        json!({
            "destinations": dests,
            "mode": self.mode,
            "interval_min": self.interval_min,
            "sync": self.sync,
            "device_id": self.device_id,
            "device_name": self.device_name,
            "ignored": self.ignored,
            "excluded": self.excluded,
        })
    }

    /// Construye el backend del destino (valida URL y credenciales).
    pub fn backend(d: &Destination) -> Result<Arc<dyn Backend>> {
        Ok(match &d.creds {
            Creds::S3(c) => Arc::new(S3Backend::new(c.clone())?),
            Creds::Webdav(c) => Arc::new(WebDavBackend::new(c.clone())?),
        })
    }
}

pub struct CloudStore {
    path: PathBuf,
    lock: Mutex<()>,
    /// Último error de lectura avisado en el registro (se avisa una vez por error distinto).
    warned: Mutex<Option<String>>,
}

impl CloudStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path, lock: Mutex::new(()), warned: Mutex::new(None) }
    }

    /// `Ok(None)` si el archivo no existe; error si existe pero no se puede leer o interpretar
    /// (nunca se debe sobrescribir en ese caso).
    fn read(&self) -> Result<Option<CloudSettings>> {
        match std::fs::read_to_string(&self.path) {
            Ok(t) => Ok(Some(serde_json::from_str(&t).map_err(|e| anyhow::anyhow!("nube.json no es válido: {e}"))?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(anyhow::anyhow!("no se pudo leer nube.json: {e}")),
        }
    }

    fn write(&self, s: &CloudSettings) -> Result<()> {
        crate::ai::save_private(&self.path, &serde_json::to_vec_pretty(s)?)
    }

    fn guard(&self) -> std::sync::MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Completa id y nombre del equipo si faltan. Devuelve si hubo cambios.
    fn fill_device(s: &mut CloudSettings) -> bool {
        let mut changed = false;
        if s.device_id.is_empty() {
            s.device_id = random_hex(8);
            changed = true;
        }
        if s.device_name.is_empty() {
            s.device_name = device_name();
            changed = true;
        }
        changed
    }

    /// Apunta el estado de lectura (`None` = bien). Devuelve si es un error nuevo que avisar
    /// (el planificador carga la configuración a menudo: no se repite el mismo aviso).
    fn note_error(&self, err: Option<String>) -> bool {
        let mut w = self.warned.lock().unwrap_or_else(|e| e.into_inner());
        let nuevo = err.is_some() && *w != err;
        *w = err;
        nuevo
    }

    /// Carga la configuración; la primera vez crea el id y el nombre del equipo y los guarda.
    /// Si `nube.json` existe pero está dañado, devuelve valores por defecto SIN guardar nada
    /// (el archivo original se conserva intacto).
    pub fn load(&self) -> CloudSettings {
        let _g = self.guard();
        match self.read() {
            Ok(found) => {
                self.note_error(None);
                let mut s = found.unwrap_or_default();
                if Self::fill_device(&mut s) && let Err(e) = self.write(&s) {
                    tracing::warn!("no se pudo guardar nube.json: {e}");
                }
                s
            }
            Err(e) => {
                if self.note_error(Some(e.to_string())) {
                    tracing::warn!("{e}; se usan valores por defecto sin guardar");
                }
                let mut s = CloudSettings::default();
                Self::fill_device(&mut s);
                s
            }
        }
    }

    /// `None` si `nube.json` se puede leer (o aún no existe); si está dañado, el aviso para la
    /// interfaz. Mientras tanto no se respalda nada (sin destinos) ni se guarda ningún cambio.
    pub fn health(&self) -> Option<String> {
        let _g = self.guard();
        self.read().err().map(|e| {
            format!("nube.json está dañado o no se puede leer ({e}); revísalo o bórralo para configurar la nube de nuevo")
        })
    }

    fn modify(&self, f: impl FnOnce(&mut CloudSettings) -> Result<()>) -> Result<CloudSettings> {
        let _g = self.guard();
        let mut s = self.read()?.unwrap_or_default();
        Self::fill_device(&mut s);
        f(&mut s)?;
        self.write(&s)?;
        Ok(s)
    }

    pub fn add(&self, mut d: Destination) -> Result<CloudSettings> {
        if d.id.trim().is_empty() {
            d.id = random_hex(6);
        }
        CloudSettings::backend(&d)?;
        self.modify(|s| {
            if s.destinations.iter().any(|x| x.id == d.id) {
                bail!("ya existe un destino con ese id");
            }
            d.primary = s.destinations.is_empty();
            s.destinations.push(d);
            Ok(())
        })
    }

    pub fn remove(&self, id: &str) -> Result<CloudSettings> {
        self.modify(|s| {
            let Some(i) = s.destinations.iter().position(|d| d.id == id) else {
                bail!("destino desconocido");
            };
            let era = s.destinations.remove(i).primary;
            if era && let Some(d) = s.destinations.first_mut() {
                d.primary = true;
            }
            Ok(())
        })
    }

    pub fn set_primary(&self, id: &str) -> Result<CloudSettings> {
        self.modify(|s| {
            if !s.destinations.iter().any(|d| d.id == id) {
                bail!("destino desconocido");
            }
            for d in &mut s.destinations {
                d.primary = d.id == id;
            }
            Ok(())
        })
    }

    pub fn set_schedule(&self, mode: Mode, interval_min: u32, sync: bool) -> Result<CloudSettings> {
        if ![5, 15, 30, 60].contains(&interval_min) {
            bail!("el intervalo debe ser de 5, 15, 30 o 60 minutos");
        }
        self.modify(|s| {
            s.mode = mode;
            s.interval_min = interval_min;
            s.sync = sync;
            Ok(())
        })
    }

    pub fn set_excluded(&self, project: &str, excluded: bool) -> Result<CloudSettings> {
        self.modify(|s| {
            s.excluded.retain(|p| p != project);
            if excluded {
                s.excluded.push(project.to_string());
            }
            Ok(())
        })
    }

    /// Un proyecto se renombró: «No respaldar» sigue al proyecto con su nombre nuevo.
    pub fn rename_excluded(&self, old: &str, new: &str) -> Result<CloudSettings> {
        self.modify(|s| {
            if s.excluded.iter().any(|p| p == old) {
                s.excluded.retain(|p| p != old && p != new);
                s.excluded.push(new.to_string());
            }
            Ok(())
        })
    }

    pub fn set_ignored(&self, project_id: &str, ignored: bool) -> Result<CloudSettings> {
        self.modify(|s| {
            s.ignored.retain(|p| p != project_id);
            if ignored {
                s.ignored.push(project_id.to_string());
            }
            Ok(())
        })
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::s3::S3Config;
    use crate::cloud::webdav::WebDavConfig;

    fn s3(id: &str, secret: &str) -> Destination {
        Destination {
            id: id.into(),
            provider: "b2".into(),
            label: "B2".into(),
            primary: false,
            creds: Creds::S3(S3Config {
                endpoint: "https://s3.example.com".into(),
                region: "us-east-1".into(),
                bucket: "mi-bucket".into(),
                access_key: "AKIA".into(),
                secret_key: secret.into(),
            }),
        }
    }

    fn dav(id: &str, pass: &str) -> Destination {
        Destination {
            id: id.into(),
            provider: "koofr".into(),
            label: "Koofr".into(),
            primary: false,
            creds: Creds::Webdav(WebDavConfig {
                url: "https://dav.example.com/".into(),
                user: "ana".into(),
                password: pass.into(),
            }),
        }
    }

    fn store() -> (tempfile::TempDir, CloudStore) {
        let d = tempfile::tempdir().unwrap();
        let s = CloudStore::new(d.path().join("nube.json"));
        (d, s)
    }

    #[test]
    fn el_primero_es_principal_y_al_quitarlo_pasa_al_siguiente() {
        let (_d, s) = store();
        s.add(s3("a", "SECRETO1234")).unwrap();
        let c = s.add(dav("b", "clave5678")).unwrap();
        assert!(c.destinations[0].primary && !c.destinations[1].primary);
        let c = s.remove("a").unwrap();
        assert_eq!(c.destinations.len(), 1);
        assert!(c.destinations[0].primary);
        s.add(s3("c", "x")).unwrap();
        let c2 = s.set_primary("c").unwrap();
        assert!(c2.destinations.iter().find(|d| d.id == "c").unwrap().primary);
        assert_eq!(c2.destinations.iter().filter(|d| d.primary).count(), 1);
    }

    #[test]
    fn public_no_contiene_secretos() {
        let (_d, s) = store();
        s.add(s3("a", "SECRETO1234")).unwrap();
        let c = s.add(dav("b", "clave5678")).unwrap();
        let txt = serde_json::to_string(&c.public()).unwrap();
        assert!(!txt.contains("secret_key") && !txt.contains("password"));
        assert!(!txt.contains("SECRETO1234") && !txt.contains("clave5678"));
        assert!(txt.contains("\"1234\"") && txt.contains("\"5678\""));
        assert!(txt.contains("mi-bucket") && txt.contains("ana"));
    }

    #[test]
    fn intervalo_fuera_de_la_lista_es_error() {
        let (_d, s) = store();
        assert!(s.set_schedule(Mode::Interval, 7, false).is_err());
        let c = s.set_schedule(Mode::Interval, 15, true).unwrap();
        assert_eq!((c.interval_min, c.sync), (15, true));
    }

    #[test]
    fn device_id_es_estable() {
        let (_d, s) = store();
        let a = s.load();
        let b = s.load();
        assert_eq!(a.device_id.len(), 16);
        assert_eq!(a.device_id, b.device_id);
        assert!(!a.device_name.is_empty());
    }

    #[test]
    fn excluidos_e_ignorados_y_credenciales_invalidas() {
        let (_d, s) = store();
        s.set_excluded("tesis", true).unwrap();
        s.set_excluded("tesis", true).unwrap();
        let c = s.set_ignored("p1", true).unwrap();
        assert_eq!((c.excluded.len(), c.ignored.len()), (1, 1));
        let c = s.set_excluded("tesis", false).unwrap();
        assert!(c.excluded.is_empty());
        let mut mala = dav("x", "p");
        if let Creds::Webdav(w) = &mut mala.creds {
            w.url = "http://example.com/".into();
        }
        assert!(s.add(mala).is_err());
        assert!(s.load().destinations.is_empty());
        assert!(s.add(s3("b", "k")).is_ok());
        assert!(s.add(s3("b", "k2")).is_err(), "id duplicado");
        let c = s.add(s3("", "k")).unwrap();
        assert_eq!(c.destinations[1].id.len(), 12);
    }

    #[test]
    fn archivo_danado_no_se_sobrescribe_y_el_id_sobrevive() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("nube.json");
        let s = CloudStore::new(path.clone());
        s.add(s3("a", "SECRETO1234")).unwrap();
        let id = s.load().device_id;
        assert_eq!(CloudStore::new(path.clone()).load().device_id, id);

        std::fs::write(&path, b"{ truncado").unwrap();
        assert!(s.add(s3("b", "k")).is_err());
        assert!(s.set_excluded("x", true).is_err());
        let _ = s.load();
        assert_eq!(std::fs::read(&path).unwrap(), b"{ truncado");
    }

    #[test]
    fn el_aviso_de_archivo_danado_sale_una_vez() {
        let (d, s) = store();
        let path = d.path().join("nube.json");
        std::fs::write(&path, b"{ truncado").unwrap();
        let _ = s.load();
        assert!(s.warned.lock().unwrap().is_some());
        let mismo = s.warned.lock().unwrap().clone();
        assert!(!s.note_error(mismo), "el mismo error no se repite");
        let _ = s.load();
        std::fs::write(&path, b"{}").unwrap();
        let _ = s.load();
        assert!(s.warned.lock().unwrap().is_none(), "al arreglarse se olvida");
        assert!(s.note_error(Some("otro".into())));
    }

    #[test]
    fn hint_vacio_si_el_secreto_es_corto() {
        assert_eq!(hint("abcd"), "");
        assert_eq!(hint("abcde"), "bcde");
    }
}
