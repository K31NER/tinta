// Cliente de la API del servidor.
import type { FileConflict, Resolution } from "./cloud/picks.ts";

export interface ProjectInfo { name: string; modified: number }
export interface FileEntry { path: string; size: number }
export interface Diagnostic {
  severity: "error" | "warning";
  file: string | null;
  line: number | null;
  message: string;
}
export interface CompileResult {
  ok: boolean;
  diagnostics: Diagnostic[];
  log: string;
  duration_ms: number;
  pdf: string | null;
}

async function check(res: Response): Promise<Response> {
  if (!res.ok) {
    let msg = `${res.status} ${res.statusText}`;
    try { msg = (await res.json()).error ?? msg; } catch { /* sin cuerpo JSON */ }
    throw new Error(msg);
  }
  return res;
}

const p = (name: string) => `/api/projects/${encodeURIComponent(name)}`;

export async function listProjects(): Promise<{ projects: ProjectInfo[]; root: string }> {
  return (await check(await fetch("/api/projects"))).json();
}

export async function createProject(name: string, template?: string): Promise<void> {
  await check(await fetch("/api/projects", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ name, template }),
  }));
}

export async function listFiles(name: string): Promise<{ files: FileEntry[]; dirs: string[]; main: string | null }> {
  return (await check(await fetch(`${p(name)}/files`))).json();
}

export async function readFile(name: string, path: string): Promise<string> {
  return (await check(await fetch(`${p(name)}/file?path=${encodeURIComponent(path)}`))).text();
}

export async function writeFile(name: string, path: string, text: string): Promise<void> {
  await check(await fetch(`${p(name)}/file?path=${encodeURIComponent(path)}`, { method: "PUT", body: text }));
}

export async function compile(name: string): Promise<CompileResult> {
  return (await check(await fetch(`${p(name)}/compile`, { method: "POST" }))).json();
}

/** Marca una clase o estilo (.cls, .sty, .bst…) como de confianza mientras no cambie (solo local). */
export async function trustFile(name: string, path: string): Promise<void> {
  await check(await fetch(`${p(name)}/trust`, {
    method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ path }),
  }));
}

export async function fetchPdf(name: string): Promise<ArrayBuffer | null> {
  const res = await fetch(`${p(name)}/pdf`);
  if (res.status === 404) return null;
  return (await check(res)).arrayBuffer();
}

/** Rol de un invitado: solo ver; editor; completo (ver, editar y clonar). */
export type Access = "view" | "edit" | "full";
export interface Me { role: "local" | "remote"; project?: string; name?: string; access?: Access }
export interface InviteInfo { id: string; project: string; created: number; sessions: number; people: string[]; role: Access }

/** Descarga del proyecto en .zip (exportar, o «Clonar» para invitados con rol completo). */
export const exportUrl = (name: string) => `${p(name)}/export`;

export async function setInviteRole(id: string, role: Access): Promise<void> {
  await check(await fetch(`/api/invites/${encodeURIComponent(id)}`, {
    method: "PATCH", headers: { "content-type": "application/json" }, body: JSON.stringify({ role }),
  }));
}

/** El invitado le dice al servidor cómo se llama (lo ve quien lo invitó). */
export async function setMyName(name: string): Promise<void> {
  await fetch("/api/me/name", { method: "PUT", headers: { "content-type": "application/json" }, body: JSON.stringify({ name }) }).catch(() => {});
}

export async function me(): Promise<Me> {
  return (await check(await fetch("/api/me"))).json();
}

export async function listInvites(name: string): Promise<{ invites: InviteInfo[]; tunnel: string | null }> {
  return (await check(await fetch(`${p(name)}/invites`))).json();
}

export async function createInvite(name: string, role: Access = "edit"): Promise<{ id: string; url: string }> {
  return (await check(await fetch(`${p(name)}/invites`, {
    method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ role }),
  }))).json();
}

export async function revokeInvite(id: string): Promise<void> {
  await check(await fetch(`/api/invites/${encodeURIComponent(id)}`, { method: "DELETE" }));
}

export async function stopTunnel(): Promise<void> {
  await check(await fetch("/api/tunnel/stop", { method: "POST" }));
}

export function fileUrl(name: string, path: string): string {
  return `${p(name)}/file?path=${encodeURIComponent(path)}`;
}

/** Crea o sube un archivo. Sin `overwrite`, falla (409) si ya existe. */
export async function putFile(name: string, path: string, body: BodyInit, overwrite = false): Promise<void> {
  await check(await fetch(`${fileUrl(name, path)}${overwrite ? "&overwrite=true" : ""}`, { method: "PUT", body }));
}

export async function createFolder(name: string, path: string): Promise<void> {
  await check(await fetch(`${p(name)}/folder?path=${encodeURIComponent(path)}`, { method: "POST" }));
}

export interface PdfRect { page: number; x: number; y: number; w: number; h: number }
export interface SourcePos { file: string; line: number }

export async function synctexView(name: string, file: string, line: number): Promise<PdfRect> {
  return (await check(await fetch(`${p(name)}/synctex/view?file=${encodeURIComponent(file)}&line=${line}`))).json();
}

export async function synctexEdit(name: string, page: number, x: number, y: number): Promise<SourcePos> {
  return (await check(await fetch(`${p(name)}/synctex/edit?page=${page}&x=${x.toFixed(2)}&y=${y.toFixed(2)}`))).json();
}

export async function renameProject(name: string, newName: string): Promise<string> {
  const res = await check(await fetch(p(name), {
    method: "PATCH", headers: { "content-type": "application/json" }, body: JSON.stringify({ name: newName }),
  }));
  return (await res.json()).name;
}

/** `nube`: también se marca como borrado en la nube (los otros equipos lo verán). */
export async function deleteProject(name: string, nube = false): Promise<void> {
  await check(await fetch(`${p(name)}${nube ? "?nube=1" : ""}`, { method: "DELETE" }));
}

export interface ImportReport { name: string; files: number; skipped: string[]; main: string | null }

export async function importProject(name: string, files: File[]): Promise<ImportReport> {
  const form = new FormData();
  form.append("name", name);
  for (const f of files) form.append("files", f, f.name);
  return (await check(await fetch("/api/projects/import", { method: "POST", body: form }))).json();
}

/** `mobile`: la app de Android (modo visor: solo se ve lo que hay en la nube). */
export interface AppInfo { desktop: boolean; uninstall: "windows" | "macos" | null; root: string; mobile: boolean }

export async function appInfo(): Promise<AppInfo> {
  return (await check(await fetch("/api/app"))).json();
}

/** Renombra o mueve un archivo o carpeta del proyecto (no pisa nada). */
export async function moveEntry(name: string, from: string, to: string): Promise<string> {
  const r = await check(await fetch(`${p(name)}/move`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ from, to }) }));
  return (await r.json()).path;
}

export interface SearchHit { file: string; line: number; col: number; text: string; at: number; len: number }

/** Busca un texto en todos los archivos de texto del proyecto. */
export async function searchProject(name: string, q: string): Promise<{ hits: SearchHit[]; more: boolean }> {
  return (await check(await fetch(`${p(name)}/search?q=${encodeURIComponent(q)}`))).json();
}

export interface HistoryVersion { id: number; size: number }
export interface DiffLine { tag: "eq" | "del" | "ins"; text: string }

export async function historyList(name: string, path: string): Promise<{ versions: HistoryVersion[] }> {
  return (await check(await fetch(`${p(name)}/history?path=${encodeURIComponent(path)}`))).json();
}

export async function historyVersion(name: string, path: string, id: number): Promise<{ text: string; diff: DiffLine[] }> {
  return (await check(await fetch(`${p(name)}/history/version?path=${encodeURIComponent(path)}&id=${id}`))).json();
}

/** App de escritorio: guarda el PDF o el .zip del proyecto en la carpeta Descargas y lo muestra. */
export async function saveToDownloads(name: string, what: "pdf" | "zip"): Promise<{ name: string; path: string }> {
  return (await check(await fetch(`/api/projects/${encodeURIComponent(name)}/save?what=${what}`, { method: "POST" }))).json();
}

export async function uninstallApp(): Promise<void> {
  await check(await fetch("/api/app/uninstall", { method: "POST" }));
}

export interface Label { key: string; file: string; line: number; context: string }
export interface BibEntry { key: string; kind: string; title: string; author: string; year: string; file: string }
export interface Heading { level: number; title: string; file: string; line: number }
export interface Symbols { labels: Label[]; bib: BibEntry[]; outline: Heading[] }

export async function symbols(name: string): Promise<Symbols> {
  return (await check(await fetch(`${p(name)}/symbols`, { cache: "no-store" }))).json();
}

/** Mueve un archivo o carpeta del proyecto a la papelera del sistema. */
export async function deleteEntry(name: string, path: string): Promise<void> {
  await check(await fetch(fileUrl(name, path), { method: "DELETE" }));
}

export interface Organize { favorites: string[]; groups: { name: string; projects: string[] }[] }

/** Favoritos y grupos de la portada (se guardan junto a los proyectos). */
export async function getOrganize(): Promise<Organize> {
  return (await check(await fetch("/api/organize"))).json();
}

export async function saveOrganize(o: Organize): Promise<Organize> {
  return (await check(await fetch("/api/organize", {
    method: "PUT", headers: { "content-type": "application/json" }, body: JSON.stringify(o),
  }))).json();
}

// ── Ajustes y asistente de IA (solo el usuario local) ──

export interface Settings { name: string; has_key: boolean; key_hint: string; models: string[] }
export interface FreeModel { id: string; name: string; context: number; vision: boolean }

export async function getSettings(): Promise<Settings> {
  return (await check(await fetch("/api/settings", { cache: "no-store" }))).json();
}

export async function saveSettings(patch: { name?: string; api_key?: string; models?: string[] }): Promise<Settings> {
  return (await check(await fetch("/api/settings", {
    method: "PUT", headers: { "content-type": "application/json" }, body: JSON.stringify(patch),
  }))).json();
}

export async function freeModels(): Promise<{ models: FreeModel[]; router: string }> {
  return (await check(await fetch("/api/ai/models"))).json();
}

export interface ChatMsg { role: "system" | "user" | "assistant"; content: string }
export type ChatEvent =
  | { type: "model"; id: string }
  | { type: "text"; text: string }
  | { type: "skip"; id: string; reason: string }
  | { type: "done" }
  | { type: "error"; message: string };

/** Pide una respuesta al asistente; `onEvent` recibe el texto a medida que llega. */
export async function aiChat(messages: ChatMsg[], onEvent: (e: ChatEvent) => void, signal?: AbortSignal, maxTokens?: number): Promise<void> {
  const res = await check(await fetch("/api/ai/chat", {
    method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ messages, max_tokens: maxTokens }), signal,
  }));
  const reader = res.body!.getReader();
  const dec = new TextDecoder();
  let buf = "";
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    buf += dec.decode(value, { stream: true });
    let nl: number;
    while ((nl = buf.indexOf("\n")) >= 0) {
      const line = buf.slice(0, nl).trim();
      buf = buf.slice(nl + 1);
      if (line) onEvent(JSON.parse(line) as ChatEvent);
    }
  }
}

/** Respuesta completa (sin streaming), para las herramientas. Lanza un error si ningún modelo responde. */
export async function aiAsk(messages: ChatMsg[], signal?: AbortSignal): Promise<{ text: string; model: string }> {
  let text = "", model = "", error = "";
  await aiChat(messages, (e) => {
    if (e.type === "text") text += e.text;
    else if (e.type === "model") model = e.id;
    else if (e.type === "error") error = e.message;
  }, signal);
  if (!text && error) throw new Error(error);
  return { text, model };
}

/** App de escritorio: abre la invitación de otra persona en una ventana de Tinta. */
export async function joinInvite(url: string, name: string): Promise<void> {
  await check(await fetch("/api/app/join", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ url, name }) }));
}

// ── Biblioteca de papers ──

export interface TranslationState { state: "none" | "running" | "translated" | "error"; done: number; total: number; error: string | null }
export interface Paper { id: string; title: string; topic: string; url: string | null; cite: string | null; added: number; translation: TranslationState }
export interface PaperFields { title: string; topic: string; url: string; cite: string }
export interface TranslatorStatus { installed: boolean; bytes: number; downloading: boolean; done: number; total: number; error: string | null }

const lib = (id: string) => `/api/library/${encodeURIComponent(id)}`;

export async function listPapers(): Promise<Paper[]> {
  return (await check(await fetch("/api/library"))).json();
}

export async function getPaper(id: string): Promise<Paper> {
  return (await check(await fetch(lib(id)))).json();
}

export async function addPaper(f: PaperFields, pdf: File): Promise<Paper> {
  const body = new FormData();
  body.append("title", f.title);
  body.append("topic", f.topic);
  body.append("url", f.url);
  body.append("cite", f.cite);
  body.append("pdf", pdf);
  return (await check(await fetch("/api/library", { method: "POST", body }))).json();
}

export async function editPaper(id: string, f: PaperFields): Promise<Paper> {
  return (await check(await fetch(lib(id), { method: "PATCH", headers: { "content-type": "application/json" }, body: JSON.stringify(f) }))).json();
}

export async function deletePaper(id: string): Promise<void> {
  await check(await fetch(lib(id), { method: "DELETE" }));
}

export const paperPdfUrl = (id: string, which: "original" | "traducido") => `${lib(id)}/${which}.pdf`;

/** El PDF original o el traducido; `null` si no existe. */
export async function fetchPaperPdf(id: string, which: "original" | "traducido"): Promise<ArrayBuffer | null> {
  const r = await fetch(paperPdfUrl(id, which));
  if (r.status === 404) return null;
  return (await check(r)).arrayBuffer();
}

export async function putTranslatedPdf(id: string, pdf: Uint8Array): Promise<void> {
  await check(await fetch(paperPdfUrl(id, "traducido"), { method: "PUT", headers: { "content-type": "application/pdf" }, body: pdf as BodyInit }));
}

export async function startTranslation(id: string, blocks: { id: string; text: string }[], restart: boolean): Promise<TranslationState> {
  return (await check(await fetch(`${lib(id)}/translate`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ blocks, restart }) }))).json();
}

export async function getTranslation(id: string): Promise<{ state: TranslationState; blocks: Record<string, string | null> }> {
  return (await check(await fetch(`${lib(id)}/translation`))).json();
}

export async function savePaper(id: string, what: "original" | "traducido"): Promise<{ name: string; path: string }> {
  return (await check(await fetch(`${lib(id)}/save?what=${what}`, { method: "POST" }))).json();
}

export async function translatorStatus(): Promise<TranslatorStatus> {
  return (await check(await fetch("/api/translator"))).json();
}

export async function downloadTranslator(): Promise<TranslatorStatus> {
  return (await check(await fetch("/api/translator/download", { method: "POST" }))).json();
}

// ── Nube (respaldo y sincronización; solo en el equipo local) ──

export type CloudMode = "save" | "interval" | "manual";
export interface CloudDestination { id: string; provider: string; label: string; primary: boolean; kind: "s3" | "webdav"; summary: string; hint: string }
export interface CloudSettings {
  destinations: CloudDestination[];
  mode: CloudMode;
  interval_min: number;
  sync: boolean;
  device_id: string;
  device_name: string;
  ignored: string[];
  excluded: string[];
}
export interface CloudDestStatus { id: string; ok: boolean; last_ok: number | null; error: string | null }
export interface CloudProjectStatus {
  state: "running" | "up_to_date" | "uploaded" | "pulled" | "conflict" | "deleted_elsewhere" | "error";
  /** Archivos subidos o bajados (número) o en conflicto (rutas). */
  files?: number | string[];
  moved_to_trash?: boolean;
  by?: string;
  message?: string;
  /** Archivos que no se respaldan por su nombre. */
  skipped?: string[];
  /** Modo visor: en la nube hay varias versiones (cabezas) del proyecto; se muestra la más reciente. */
  several_heads?: boolean;
}
export interface CloudOverview {
  settings: CloudSettings;
  /** nube.json dañado (o null). */
  error: string | null;
  /** `pending`: proyectos guardados que esperan la pausa del modo «al guardar» para subir. */
  status: {
    health: string | null; destinations: CloudDestStatus[]; projects: Record<string, CloudProjectStatus>; pending?: string[];
    /** App del teléfono: solo baja de la nube. */
    viewer?: boolean;
    /** Hay una sincronización en marcha (si el servidor lo dice). */
    running?: boolean;
  };
  /** Proyectos de aquí con respaldo, con su id en la nube. */
  backed_up: { name: string; id: string }[];
}
export interface RemoteProject { id: string; name: string; time: number; device_name: string; deleted: boolean }
export type CloudCreds =
  | { kind: "s3"; endpoint: string; region: string; bucket: string; access_key: string; secret_key: string }
  | { kind: "webdav"; url: string; user: string; password: string };

const nube = "/api/nube";
const json = (method: string, body?: unknown): RequestInit =>
  body === undefined ? { method } : { method, headers: { "content-type": "application/json" }, body: JSON.stringify(body) };

export async function getCloud(): Promise<CloudOverview> {
  return (await check(await fetch(nube))).json();
}

/** Prueba las credenciales (escribe, lee y borra un objeto) y, si funcionan, guarda el destino. */
export async function addDestination(provider: string, label: string, creds: CloudCreds): Promise<void> {
  await check(await fetch(`${nube}/destinos`, json("POST", { provider, label, creds })));
}

export async function removeDestination(id: string): Promise<void> {
  await check(await fetch(`${nube}/destinos/${encodeURIComponent(id)}`, json("DELETE")));
}

export async function setPrimaryDestination(id: string): Promise<void> {
  await check(await fetch(`${nube}/destinos/${encodeURIComponent(id)}/principal`, json("POST")));
}

export async function testDestination(id: string): Promise<void> {
  await check(await fetch(`${nube}/destinos/${encodeURIComponent(id)}/probar`, json("POST")));
}

export async function setCloudSchedule(mode: CloudMode, interval_min: number, sync: boolean): Promise<void> {
  await check(await fetch(`${nube}/programa`, json("PATCH", { mode, interval_min, sync })));
}

/** Respalda ya (en segundo plano): un proyecto o todos. */
export async function backupNow(project?: string): Promise<void> {
  await check(await fetch(`${nube}/respaldar`, json("POST", project ? { project } : {})));
}

export async function setCloudExcluded(name: string, excluded: boolean): Promise<void> {
  await check(await fetch(`${nube}/proyectos/${encodeURIComponent(name)}`, json("PATCH", { excluded })));
}

export async function listRemoteProjects(): Promise<RemoteProject[]> {
  return (await check(await fetch(`${nube}/remotos`))).json();
}

/** Baja un proyecto de la nube; devuelve el nombre con el que quedó. */
export async function downloadRemoteProject(id: string): Promise<string> {
  return (await (await check(await fetch(`${nube}/remotos/${encodeURIComponent(id)}/descargar`, json("POST")))).json()).name;
}

/** Tras un borrado en otro equipo: vuelve a respaldar el proyecto con un id nuevo. */
export async function backUpAgain(name: string): Promise<void> {
  await check(await fetch(`${nube}/proyectos/${encodeURIComponent(name)}/volver-a-respaldar`, json("POST")));
}

/** Conflictos actuales de un proyecto y cuántos archivos se unen solos. */
export async function getConflicts(name: string): Promise<{ conflicts: FileConflict[]; merged: number }> {
  return (await check(await fetch(`${nube}/proyectos/${encodeURIComponent(name)}/conflictos`, { cache: "no-store" }))).json();
}

/** Aplica las elecciones. `stale`: los conflictos ya no son los que se vieron (409). */
export async function resolveConflicts(name: string, seen: FileConflict[], resolutions: Resolution[]): Promise<{ stale: true } | { stale: false; outcome: CloudProjectStatus }> {
  const r = await fetch(`${nube}/proyectos/${encodeURIComponent(name)}/conflictos`, json("POST", { seen, resolutions }));
  if (r.status === 409) return { stale: true };
  return { stale: false, outcome: await (await check(r)).json() };
}

/** Versión de la nube de un binario en conflicto (solo imágenes se sirven en línea). */
export function conflictObjectUrl(name: string, sha: string): string {
  return `${nube}/proyectos/${encodeURIComponent(name)}/objeto/${encodeURIComponent(sha)}`;
}
