//! Invitaciones y sesiones de usuarios remotos (que entran por el túnel).
//!
//! - El token de invitación tiene 256 bits del generador del sistema operativo
//!   (CSPRNG). En memoria solo se guarda su hash SHA-256.
//! - Al abrir `/join/<token>` se canjea por una cookie de sesión (`HttpOnly`,
//!   `Secure`, prefijo `__Host-`) con otro valor aleatorio de 256 bits.
//! - Cada invitación da acceso a un único proyecto.
//! - Revocar una invitación invalida sus sesiones y cierra sus WebSocket.
//! - Nada se guarda en disco: al cerrar Tinta todo desaparece.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

pub const SESSION_COOKIE: &str = "__Host-tinta_session";

/// 256 bits aleatorios del sistema operativo, en base64url (43 caracteres).
pub fn random_token() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("el generador aleatorio del sistema no está disponible");
    URL_SAFE_NO_PAD.encode(b)
}

fn hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
pub struct InviteInfo {
    pub id: String,
    pub project: String,
    pub created: u64,
    pub sessions: usize,
    /// Nombres que se pusieron los invitados que entraron con este enlace
    /// (vacío si alguno aún no ha elegido nombre).
    pub people: Vec<String>,
}

struct Invite {
    id: String,
    project: String,
    dir: PathBuf,
    created: u64,
    cancel: CancellationToken,
}

/// Lo que sabe el servidor de una petición remota autenticada.
#[derive(Clone, Debug)]
pub struct RemoteSession {
    pub project: String,
    pub dir: PathBuf,
    pub invite_id: String,
    /// Identifica la sesión (hash de su cookie) para guardar su nombre.
    pub key: [u8; 32],
    /// Se cancela al revocar la invitación o cerrar el túnel.
    pub cancel: CancellationToken,
}

#[derive(Default)]
pub struct Invites {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    invites: HashMap<[u8; 32], Invite>,
    sessions: HashMap<[u8; 32], RemoteSession>,
    /// Nombre que se puso cada sesión (solo en memoria).
    names: HashMap<[u8; 32], String>,
}

impl Invites {
    /// Crea una invitación para un proyecto. Devuelve (id, token en claro).
    pub fn create(&self, project: &str, dir: PathBuf) -> (String, String) {
        let token = random_token();
        let id = random_token()[..12].to_string();
        let inv = Invite { id: id.clone(), project: project.to_string(), dir, created: now(), cancel: CancellationToken::new() };
        self.inner.lock().unwrap().invites.insert(hash(&token), inv);
        (id, token)
    }

    /// Canjea un token de invitación por un token de sesión nuevo.
    pub fn redeem(&self, token: &str) -> Option<(String, RemoteSession)> {
        if token.len() != 43 {
            return None;
        }
        let mut inner = self.inner.lock().unwrap();
        let inv = inner.invites.get(&hash(token))?;
        if inv.cancel.is_cancelled() {
            return None;
        }
        let st = random_token();
        let session = RemoteSession {
            project: inv.project.clone(),
            dir: inv.dir.clone(),
            invite_id: inv.id.clone(),
            key: hash(&st),
            cancel: inv.cancel.child_token(),
        };
        inner.sessions.insert(session.key, session.clone());
        Some((st, session))
    }

    /// Valida una cookie de sesión.
    pub fn session(&self, token: &str) -> Option<RemoteSession> {
        if token.len() != 43 {
            return None;
        }
        let inner = self.inner.lock().unwrap();
        inner.sessions.get(&hash(token)).filter(|s| !s.cancel.is_cancelled()).cloned()
    }

    pub fn list(&self, project: Option<&str>) -> Vec<InviteInfo> {
        let inner = self.inner.lock().unwrap();
        let mut v: Vec<InviteInfo> = inner
            .invites
            .values()
            .filter(|i| !i.cancel.is_cancelled() && project.is_none_or(|p| p == i.project))
            .map(|i| InviteInfo {
                id: i.id.clone(),
                project: i.project.clone(),
                created: i.created,
                sessions: inner.sessions.values().filter(|s| s.invite_id == i.id).count(),
                people: {
                    let mut p: Vec<String> = inner
                        .sessions
                        .values()
                        .filter(|s| s.invite_id == i.id)
                        .map(|s| inner.names.get(&s.key).cloned().unwrap_or_default())
                        .collect();
                    p.sort();
                    p
                },
            })
            .collect();
        v.sort_by_key(|i| i.created);
        v
    }

    /// Revoca una invitación: sus sesiones dejan de valer y sus WebSocket se cierran.
    pub fn revoke(&self, id: &str) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let Some(key) = inner.invites.iter().find(|(_, i)| i.id == id).map(|(k, _)| *k) else { return false };
        if let Some(inv) = inner.invites.remove(&key) {
            inv.cancel.cancel();
        }
        inner.sessions.retain(|_, s| s.invite_id != id);
        let Inner { sessions, names, .. } = &mut *inner;
        names.retain(|k, _| sessions.contains_key(k));
        true
    }

    /// Guarda el nombre que se puso un invitado (se muestra a quien lo invitó).
    /// Se limpia: sin caracteres de control y como mucho 40 caracteres.
    pub fn set_name(&self, key: &[u8; 32], name: &str) -> bool {
        let clean: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
        let clean = clean.trim().to_string();
        let mut inner = self.inner.lock().unwrap();
        if !inner.sessions.contains_key(key) {
            return false;
        }
        if clean.is_empty() { inner.names.remove(key); } else { inner.names.insert(*key, clean); }
        true
    }


    /// Revoca todas las invitaciones de un proyecto (al renombrarlo o borrarlo).
    pub fn revoke_project(&self, project: &str) {
        let ids: Vec<String> = self.list(Some(project)).into_iter().map(|i| i.id).collect();
        for id in ids {
            self.revoke(&id);
        }
    }
    /// Revoca todo (al cerrar el túnel).
    pub fn revoke_all(&self) {
        let mut inner = self.inner.lock().unwrap();
        for inv in inner.invites.values() {
            inv.cancel.cancel();
        }
        inner.invites.clear();
        inner.sessions.clear();
        inner.names.clear();
    }
}
