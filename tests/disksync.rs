//! Sincronización con el disco: cambios externos mientras los usuarios escriben.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{Client, start};
use tinta::collab::Room;
use tinta::collab::room::TEXT_NAME;
use yrs::updates::decoder::Decode;
use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

/// Simula a un usuario remoto: una réplica del documento de la sala que edita y
/// envía su actualización (sin guardar en disco).
struct User {
    doc: Doc,
}

impl User {
    fn join(room: &Room) -> Self {
        let doc = Doc::new();
        doc.get_or_insert_text(TEXT_NAME);
        let state = room.doc().transact().encode_state_as_update_v1(&StateVector::default());
        doc.transact_mut().apply_update(Update::decode_v1(&state).unwrap()).unwrap();
        Self { doc }
    }

    /// Inserta `s` justo después de la primera aparición de `anchor`.
    fn type_after(&self, room: &Room, anchor: &str, s: &str) {
        let t = self.doc.get_or_insert_text(TEXT_NAME);
        // Recibir antes lo último de la sala (como haría un navegador conectado).
        let sv = self.doc.transact().state_vector();
        let missing = room.doc().transact().encode_state_as_update_v1(&sv);
        self.doc.transact_mut().apply_update(Update::decode_v1(&missing).unwrap()).unwrap();
        let cur = t.get_string(&self.doc.transact());
        let at = cur.find(anchor).unwrap_or_else(|| panic!("no está «{anchor}» en:\n{cur}")) + anchor.len();
        let u = {
            let mut txn = self.doc.transact_mut();
            t.insert(&mut txn, at as u32, s);
            txn.encode_update_v1()
        };
        room.doc().transact_mut().apply_update(Update::decode_v1(&u).unwrap()).unwrap();
    }
}

fn setup(content: &str) -> (tempfile::TempDir, Arc<Room>) {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("main.tex");
    std::fs::write(&path, content).unwrap();
    let room = Room::open(t.path(), "main.tex", &path).unwrap();
    (t, room)
}

fn disk(room: &Room) -> String {
    std::fs::read_to_string(&room.path).unwrap()
}

/// Otra herramienta lee el archivo, lo modifica y lo escribe.
fn external_edit(path: &Path, f: impl FnOnce(&str) -> String) {
    let cur = std::fs::read_to_string(path).unwrap();
    std::fs::write(path, f(&cur)).unwrap();
}

#[test]
fn external_change_keeps_unsaved_user_text() {
    let (_t, room) = setup("uno\ndos\ntres\n");
    let user = User::join(&room);
    user.type_after(&room, "uno\n", "USUARIO ");
    // El usuario aún no ha guardado; Claude Code añade una línea al final.
    external_edit(&room.path, |s| format!("{s}cuatro (disco)\n"));
    assert!(room.apply_external(&disk(&room)));
    assert_eq!(room.content(), "uno\nUSUARIO dos\ntres\ncuatro (disco)\n");
}

#[test]
fn concurrent_edits_on_the_same_line() {
    let (_t, room) = setup("El resultado es claro.\n");
    let user = User::join(&room);
    user.type_after(&room, "claro", " y robusto");
    external_edit(&room.path, |s| s.replace("El resultado", "El resultado principal"));
    room.apply_external(&disk(&room));
    assert_eq!(room.content(), "El resultado principal es claro y robusto.\n");
}

#[test]
fn external_deletion_does_not_remove_new_user_text() {
    let (_t, room) = setup("a\nBORRAR ESTA LINEA\nb\n");
    let user = User::join(&room);
    user.type_after(&room, "b\n", "nuevo del usuario\n");
    external_edit(&room.path, |s| s.replace("BORRAR ESTA LINEA\n", ""));
    room.apply_external(&disk(&room));
    assert_eq!(room.content(), "a\nb\nnuevo del usuario\n");
}

#[test]
fn own_writes_are_not_reapplied() {
    let (_t, room) = setup("hola\n");
    let user = User::join(&room);
    user.type_after(&room, "hola", " mundo");
    assert!(room.save().unwrap());
    // El vigilante vería nuestra propia escritura: no debe duplicar nada.
    assert!(!room.apply_external(&disk(&room)));
    assert_eq!(room.content(), "hola mundo\n");
    assert!(!room.save().unwrap(), "no hay nada nuevo que guardar");
}

#[test]
fn save_never_overwrites_a_pending_external_change() {
    let (_t, room) = setup("x\ny\n");
    let user = User::join(&room);
    user.type_after(&room, "x", " (usuario)");
    // Cambio externo que el vigilante todavía no ha procesado…
    external_edit(&room.path, |s| format!("{s}z (disco)\n"));
    // …y justo entonces toca guardar.
    room.save().unwrap();
    assert_eq!(room.content(), "x (usuario)\ny\nz (disco)\n");
    assert_eq!(disk(&room), "x (usuario)\ny\nz (disco)\n");
}

#[test]
fn unicode_and_crlf() {
    let (_t, room) = setup("café ☕ niño\r\nfin\r\n");
    let user = User::join(&room);
    user.type_after(&room, "fin", " 🎉");
    external_edit(&room.path, |s| s.replace("niño", "niña ñandú"));
    room.apply_external(&disk(&room));
    assert_eq!(room.content(), "café ☕ niña ñandú\r\nfin 🎉\r\n");
}

#[test]
fn user_keeps_typing_during_many_external_changes() {
    let (_t, room) = setup("inicio\n");
    let user = User::join(&room);
    for i in 0..30 {
        user.type_after(&room, "inicio", &format!(" u{i}"));
        external_edit(&room.path, |s| format!("{s}disco {i}\n"));
        if i % 3 == 0 {
            room.apply_external(&disk(&room));
        }
        if i % 4 == 0 {
            room.save().unwrap();
        }
    }
    room.save().unwrap();
    let c = room.content();
    for i in 0..30 {
        assert!(c.contains(&format!(" u{i}")), "se perdió u{i}:\n{c}");
        assert_eq!(c.matches(&format!("disco {i}\n")).count(), 1, "disco {i} perdido o duplicado:\n{c}");
    }
    assert_eq!(disk(&room), c);
}

/// Extremo a extremo: navegador conectado + vigilante de disco real.
#[tokio::test]
async fn watcher_propagates_external_changes_to_clients() {
    let srv = start().await;
    let origin = format!("http://127.0.0.1:{}", srv.port);
    let mut a = Client::connect(srv.port, Some(&origin)).await.unwrap();
    assert!(a.pump_until(|c| c.text().contains("\\end{document}")).await);

    // El usuario escribe (sin esperar a que se guarde)…
    let at = a.text().find("\\maketitle").unwrap() as u32;
    a.insert(at, "% nota del usuario\n").await;
    // …y a la vez otra herramienta edita el archivo en disco.
    let path = srv.proj.join("main.tex");
    tokio::time::sleep(Duration::from_millis(50)).await;
    external_edit(&path, |s| s.replace("\\end{document}", "Párrafo escrito por Claude Code.\n\n\\end{document}"));

    assert!(
        a.pump_until(|c| c.text().contains("Párrafo escrito por Claude Code.")).await,
        "el navegador no recibió el cambio externo"
    );
    assert!(a.text().contains("% nota del usuario\n"), "se perdió lo que escribía el usuario");

    // Al final el disco contiene ambos, una sola vez.
    let mut ok = false;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let d = std::fs::read_to_string(&path).unwrap();
        if d.contains("% nota del usuario") && d.contains("Claude Code") {
            assert_eq!(d.matches("Claude Code").count(), 1);
            assert_eq!(d.matches("% nota del usuario").count(), 1);
            ok = true;
            break;
        }
    }
    assert!(ok, "el disco no terminó con ambos cambios");
    assert_eq!(a.text().matches("Claude Code").count(), 1);
}
