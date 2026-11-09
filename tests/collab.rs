//! Colaboración real por WebSocket con dos clientes `yrs`.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as WsMsg;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use yrs::encoding::read::Cursor;
use yrs::sync::{Awareness, Message, MessageReader, SyncMessage};
use yrs::updates::decoder::{Decode, DecoderV1};
use yrs::updates::encoder::Encode;
use yrs::{Doc, GetString, ReadTxn, Text, Transact, Update};

use tinta::config::Config;
use tinta::{paths, projects, server};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn start() -> (tempfile::TempDir, u16, std::path::PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    let proj = projects::create(&root, "p").unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let cfg = Config { dir: root, port, compile_timeout_secs: 60, max_upload_bytes: 1 << 20, tex_check: true };
    let app = server::local_router(server::build_state(cfg).unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (t, port, proj)
}

struct Client {
    doc: Doc,
    awareness: Awareness,
    ws: Ws,
    saw_remote_awareness: bool,
}

impl Client {
    async fn connect(port: u16, origin: Option<&str>) -> Result<Self, String> {
        let mut req = format!("ws://127.0.0.1:{port}/ws/doc/p/main.tex").into_client_request().unwrap();
        if let Some(o) = origin {
            req.headers_mut().insert("origin", o.parse().unwrap());
        }
        let (ws, _) = tokio_tungstenite::connect_async(req).await.map_err(|e| e.to_string())?;
        let doc = Doc::new();
        doc.get_or_insert_text("content");
        let mut c = Self { awareness: Awareness::new(doc.clone()), doc, ws, saw_remote_awareness: false };
        let sv = c.doc.transact().state_vector();
        c.send(Message::Sync(SyncMessage::SyncStep1(sv))).await;
        Ok(c)
    }

    async fn send(&mut self, m: Message) {
        self.ws.send(WsMsg::Binary(m.encode_v1().into())).await.unwrap();
    }

    fn text(&self) -> String {
        let t = self.doc.get_or_insert_text("content");
        t.get_string(&self.doc.transact())
    }

    async fn insert(&mut self, idx: u32, s: &str) {
        let t = self.doc.get_or_insert_text("content");
        let u = {
            let mut txn = self.doc.transact_mut();
            t.insert(&mut txn, idx, s);
            txn.encode_update_v1()
        };
        self.send(Message::Sync(SyncMessage::Update(u))).await;
    }

    /// Procesa mensajes hasta que `cond` se cumpla o pase el tiempo.
    async fn pump_until(&mut self, cond: impl Fn(&Self) -> bool) -> bool {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while !cond(self) {
            let Ok(Some(Ok(msg))) = tokio::time::timeout_at(deadline, self.ws.next()).await else { return false };
            let WsMsg::Binary(data) = msg else { continue };
            let mut dec = DecoderV1::new(Cursor::new(&data));
            let msgs: Vec<_> = MessageReader::new(&mut dec).map(|m| m.unwrap()).collect();
            for m in msgs {
                match m {
                    Message::Sync(SyncMessage::SyncStep1(sv)) => {
                        let u = self.doc.transact().encode_state_as_update_v1(&sv);
                        self.send(Message::Sync(SyncMessage::SyncStep2(u))).await;
                    }
                    Message::Sync(SyncMessage::SyncStep2(u)) | Message::Sync(SyncMessage::Update(u)) => {
                        self.doc.transact_mut().apply_update(Update::decode_v1(&u).unwrap()).unwrap();
                    }
                    Message::Awareness(u) => {
                        if u.clients.keys().any(|id| *id != self.awareness.client_id()) {
                            self.saw_remote_awareness = true;
                        }
                        self.awareness.apply_update(u).unwrap();
                    }
                    _ => {}
                }
            }
        }
        true
    }
}

#[tokio::test]
async fn two_clients_sync_and_save_to_disk() {
    let (_t, port, proj) = start().await;
    let origin = format!("http://127.0.0.1:{port}");

    let mut a = Client::connect(port, Some(&origin)).await.unwrap();
    assert!(a.pump_until(|c| c.text().contains("\\documentclass")).await, "A no recibió el contenido inicial");

    let mut b = Client::connect(port, Some(&origin)).await.unwrap();
    assert!(b.pump_until(|c| c.text().contains("\\documentclass")).await);

    // A escribe al principio; B lo ve.
    a.insert(0, "% HOLA DESDE A\n").await;
    assert!(b.pump_until(|c| c.text().starts_with("% HOLA DESDE A\n")).await, "B no recibió el cambio de A");

    // B escribe al final; A lo ve. El contenido inicial no se duplica.
    let len = b.text().len() as u32;
    b.insert(len, "% FIN B\n").await;
    assert!(a.pump_until(|c| c.text().ends_with("% FIN B\n")).await);
    assert_eq!(a.text(), b.text());
    assert_eq!(a.text().matches("\\documentclass").count(), 1);

    // Awareness: A publica su cursor/nombre; B lo recibe.
    a.awareness.set_local_state(serde_json::json!({ "user": { "name": "Ana", "color": "#30bced" } })).unwrap();
    let u = a.awareness.update().unwrap();
    a.send(Message::Awareness(u)).await;
    assert!(b.pump_until(|c| c.saw_remote_awareness).await, "B no recibió la awareness de A");

    // Se guarda en disco con debounce.
    let path = proj.join("main.tex");
    let mut saved = false;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let disk = std::fs::read_to_string(&path).unwrap();
        if disk.starts_with("% HOLA DESDE A\n") && disk.ends_with("% FIN B\n") {
            saved = true;
            break;
        }
    }
    assert!(saved, "el documento no se guardó en disco");
}

#[tokio::test]
async fn websocket_requires_local_origin() {
    let (_t, port, _proj) = start().await;
    assert!(Client::connect(port, Some("https://evil.example")).await.is_err());
    assert!(Client::connect(port, None).await.is_err());
}
