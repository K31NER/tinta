//! Utilidades compartidas por las pruebas de integración (servidor + cliente yrs).
#![allow(dead_code)]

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

pub type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub struct TestServer {
    pub _dir: tempfile::TempDir,
    pub port: u16,
    pub proj: std::path::PathBuf,
    _watcher: notify::RecommendedWatcher,
}

pub async fn start() -> TestServer {
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    let proj = projects::create(&root, "p").unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let cfg = Config { dir: root, port, compile_timeout_secs: 60, max_upload_bytes: 1 << 20, tex_check: true, mobile: false };
    let state = server::build_state(cfg).unwrap();
    let watcher = tinta::collab::watch::spawn(state.root.clone(), state.collab.clone()).unwrap();
    let app = server::local_router(state);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    TestServer { _dir: t, port, proj, _watcher: watcher }
}

pub struct Client {
    pub doc: Doc,
    pub awareness: Awareness,
    pub ws: Ws,
    pub saw_remote_awareness: bool,
}

impl Client {
    pub async fn connect(port: u16, origin: Option<&str>) -> Result<Self, String> {
        Self::connect_to(port, origin, "main.tex").await
    }

    pub async fn connect_to(port: u16, origin: Option<&str>, file: &str) -> Result<Self, String> {
        let mut req = format!("ws://127.0.0.1:{port}/ws/doc/p/{file}").into_client_request().unwrap();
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

    pub async fn send(&mut self, m: Message) {
        self.ws.send(WsMsg::Binary(m.encode_v1().into())).await.unwrap();
    }

    pub fn text(&self) -> String {
        let t = self.doc.get_or_insert_text("content");
        t.get_string(&self.doc.transact())
    }

    pub async fn insert(&mut self, idx: u32, s: &str) {
        let t = self.doc.get_or_insert_text("content");
        let u = {
            let mut txn = self.doc.transact_mut();
            t.insert(&mut txn, idx, s);
            txn.encode_update_v1()
        };
        self.send(Message::Sync(SyncMessage::Update(u))).await;
    }

    /// Procesa mensajes hasta que `cond` se cumpla o pase el tiempo.
    pub async fn pump_until(&mut self, cond: impl Fn(&Self) -> bool) -> bool {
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

