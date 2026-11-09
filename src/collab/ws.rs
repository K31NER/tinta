//! Conexiones WebSocket: protocolo y-websocket (sync + awareness) y eventos.

use std::collections::HashSet;
use std::sync::Arc;

use axum::extract::ws::{Message as WsMessage, WebSocket};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::broadcast::error::RecvError;
use tokio_util::sync::CancellationToken;
use yrs::encoding::read::Cursor;
use yrs::sync::{Message, MessageReader, SyncMessage};
use yrs::updates::decoder::{Decode, DecoderV1};
use yrs::updates::encoder::Encode;
use yrs::block::ClientID;
use yrs::{ReadTxn, Transact, Update};

use super::{Collab, ProjectHub, Room};

/// Atiende a un cliente de una sala hasta que se desconecta.
/// `stop` se cancela al revocar la invitación (remotos) o al cerrar Tinta.
/// `role`: para invitados, su rol (se consulta en cada mensaje: si es «solo ver»,
/// sus cambios al documento se ignoran). `None` para el usuario local.
pub async fn serve_doc(
    collab: Arc<Collab>,
    room: Arc<Room>,
    socket: WebSocket,
    stop: CancellationToken,
    role: Option<crate::remote::SharedRole>,
) {
    let (mut sink, mut stream) = socket.split();
    // Suscribirse ANTES de enviar el estado inicial para no perder cambios.
    let mut rx = room.tx.subscribe();
    let mut my_clients: HashSet<ClientID> = HashSet::new();

    let initial = {
        let aw = room.awareness.lock().unwrap();
        let sv = aw.doc().transact().state_vector();
        let mut msgs = vec![Message::Sync(SyncMessage::SyncStep1(sv)).encode_v1()];
        if let Ok(u) = aw.update() {
            if !u.clients.is_empty() {
                msgs.push(Message::Awareness(u).encode_v1());
            }
        }
        msgs
    };
    let mut ok = true;
    for m in initial {
        if sink.send(WsMessage::Binary(m.into())).await.is_err() {
            ok = false;
            break;
        }
    }

    while ok {
        tokio::select! {
            _ = stop.cancelled() => { let _ = sink.send(WsMessage::Close(None)).await; break; }
            incoming = stream.next() => match incoming {
                Some(Ok(WsMessage::Binary(data))) => match handle(&room, &data, &mut my_clients, role.as_ref().is_none_or(|r| r.get().can_edit())) {
                    Ok(replies) => {
                        for r in replies {
                            if sink.send(WsMessage::Binary(r.into())).await.is_err() { ok = false; break; }
                        }
                    }
                    Err(e) => {
                        tracing::warn!("mensaje inválido en {}: {e}", room.rel);
                        break;
                    }
                },
                Some(Ok(WsMessage::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
            out = rx.recv() => match out {
                Ok(msg) => {
                    if sink.send(WsMessage::Binary(msg.to_vec().into())).await.is_err() { break; }
                }
                // El cliente va demasiado lento: se cierra y el cliente se resincroniza al reconectar.
                Err(RecvError::Lagged(_)) => break,
                Err(RecvError::Closed) => break,
            },
        }
    }

    // Quitar los cursores de este cliente para los demás.
    if !my_clients.is_empty() {
        let mut aw = room.awareness.lock().unwrap();
        for id in &my_clients {
            aw.remove_state(*id);
        }
        if let Ok(u) = aw.update_with_clients(my_clients.iter().copied()) {
            let _ = room.tx.send(Arc::new(Message::Awareness(u).encode_v1()));
        }
    }
    collab.leave(&room);
}

/// Procesa un frame del cliente. Devuelve las respuestas para ese cliente.
fn handle(room: &Room, data: &[u8], my_clients: &mut HashSet<ClientID>, writable: bool) -> Result<Vec<Vec<u8>>, String> {
    let mut decoder = DecoderV1::new(Cursor::new(data));
    let reader = MessageReader::new(&mut decoder);
    let mut replies = Vec::new();
    for msg in reader {
        let msg = msg.map_err(|e| e.to_string())?;
        match msg {
            Message::Sync(SyncMessage::SyncStep1(sv)) => {
                let doc = room.doc();
                let update = doc.transact().encode_state_as_update_v1(&sv);
                replies.push(Message::Sync(SyncMessage::SyncStep2(update)).encode_v1());
            }
            Message::Sync(SyncMessage::SyncStep2(_)) | Message::Sync(SyncMessage::Update(_)) if !writable => {
                // Invitado de «solo ver»: sus cambios no se aplican.
            }
            Message::Sync(SyncMessage::SyncStep2(u)) | Message::Sync(SyncMessage::Update(u)) => {
                let update = Update::decode_v1(&u).map_err(|e| e.to_string())?;
                let doc = room.doc();
                let mut txn = doc.transact_mut();
                txn.apply_update(update).map_err(|e| e.to_string())?;
                // El observador del documento difunde el cambio y programa el guardado.
            }
            Message::Awareness(u) => {
                my_clients.extend(u.clients.keys().copied());
                let encoded = Message::Awareness(u.clone()).encode_v1();
                room.awareness.lock().unwrap().apply_update(u).map_err(|e| e.to_string())?;
                let _ = room.tx.send(Arc::new(encoded));
            }
            Message::AwarenessQuery => {
                if let Ok(u) = room.awareness.lock().unwrap().update() {
                    replies.push(Message::Awareness(u).encode_v1());
                }
            }
            Message::Auth(_) | Message::Custom(..) => {}
        }
    }
    Ok(replies)
}

/// Canal de eventos del proyecto (compilación, guardados). Solo servidor → cliente.
pub async fn serve_events(hub: Arc<ProjectHub>, socket: WebSocket, stop: CancellationToken) {
    let (mut sink, mut stream) = socket.split();
    let mut rx = hub.events.subscribe();
    let last = hub.last_result.lock().unwrap().clone();
    if let Some(r) = last {
        let msg = serde_json::json!({ "type": "compiled", "result": r }).to_string();
        if sink.send(WsMessage::Text(msg.into())).await.is_err() {
            return;
        }
    }
    loop {
        tokio::select! {
            _ = stop.cancelled() => { let _ = sink.send(WsMessage::Close(None)).await; break; }
            incoming = stream.next() => match incoming {
                Some(Ok(WsMessage::Close(_))) | None | Some(Err(_)) => break,
                _ => {}
            },
            ev = rx.recv() => match ev {
                Ok(text) => { if sink.send(WsMessage::Text(text.into())).await.is_err() { break; } }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            },
        }
    }
}
