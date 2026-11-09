// Colaboración: Yjs + y-websocket contra el servidor de Tinta.
import * as Y from "yjs";
import { WebsocketProvider } from "y-websocket";

const COLORS = ["#2f6feb", "#d1242f", "#1a7f37", "#8250df", "#bf3989", "#9a6700", "#0a7ea4", "#cf222e"];

export interface LocalUser { name: string; color: string; colorLight: string }

/** Identidad local, recordada en este navegador. */
export function localUser(defaultName?: string): LocalUser {
  let name = "";
  let color = "";
  try {
    name = localStorage.getItem("tinta.name") ?? "";
    color = localStorage.getItem("tinta.color") ?? "";
  } catch { /* almacenamiento no disponible */ }
  if (!name) name = defaultName?.trim() || `Invitado ${Math.floor(100 + Math.random() * 900)}`;
  if (!color) color = COLORS[Math.floor(Math.random() * COLORS.length)];
  try {
    localStorage.setItem("tinta.name", name);
    localStorage.setItem("tinta.color", color);
  } catch { /* nada */ }
  return { name, color, colorLight: `${color}33` };
}

export function saveUserName(name: string): void {
  try { localStorage.setItem("tinta.name", name); } catch { /* nada */ }
}

const wsBase = () => `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}`;

export interface DocSession {
  doc: Y.Doc;
  text: Y.Text;
  provider: WebsocketProvider;
  /** Se resuelve cuando el documento ya está sincronizado con el servidor. */
  synced: Promise<void>;
  destroy(): void;
}

export function openDoc(project: string, path: string, user: LocalUser): DocSession {
  const doc = new Y.Doc();
  const room = path.split("/").map(encodeURIComponent).join("/");
  const provider = new WebsocketProvider(`${wsBase()}/ws/doc/${encodeURIComponent(project)}`, room, doc, {
    disableBc: true, // que todo pase por el servidor (fuente de verdad)
  });
  provider.awareness.setLocalStateField("user", user);
  const synced = new Promise<void>((resolve) => {
    if (provider.synced) resolve();
    provider.on("sync", (s: boolean) => { if (s) resolve(); });
  });
  return {
    doc,
    text: doc.getText("content"),
    provider,
    synced,
    destroy() {
      provider.awareness.setLocalState(null);
      provider.destroy();
      doc.destroy();
    },
  };
}

/** Canal de eventos del proyecto con reconexión automática. */
export function projectEvents(project: string, onEvent: (ev: any) => void, onConn: (up: boolean) => void): () => void {
  let ws: WebSocket | null = null;
  let closed = false;
  let delay = 500;
  const connect = () => {
    ws = new WebSocket(`${wsBase()}/ws/events/${encodeURIComponent(project)}`);
    ws.onopen = () => { delay = 500; onConn(true); };
    ws.onmessage = (m) => { try { onEvent(JSON.parse(m.data)); } catch { /* ignorar */ } };
    ws.onclose = () => {
      onConn(false);
      if (!closed) setTimeout(connect, (delay = Math.min(delay * 2, 8000)));
    };
  };
  connect();
  return () => { closed = true; ws?.close(); };
}

export function hasSavedName(): boolean {
  try { return !!localStorage.getItem("tinta.name"); } catch { return false; }
}
