//! Colaboración real por WebSocket con dos clientes `yrs`.

mod common;

use std::time::Duration;

use common::{Client, start};
use yrs::sync::Message;

#[tokio::test]
async fn two_clients_sync_and_save_to_disk() {
    let srv = start().await;
    let (port, proj) = (srv.port, srv.proj.clone());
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
    let srv = start().await;
    assert!(Client::connect(srv.port, Some("https://evil.example")).await.is_err());
    assert!(Client::connect(srv.port, None).await.is_err());
}
