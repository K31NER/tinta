// Cliente de la API del servidor.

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

export async function createProject(name: string): Promise<void> {
  await check(await fetch("/api/projects", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ name }),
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

export async function deleteProject(name: string): Promise<void> {
  await check(await fetch(p(name), { method: "DELETE" }));
}

export interface ImportReport { name: string; files: number; skipped: string[]; main: string | null }

export async function importProject(name: string, files: File[]): Promise<ImportReport> {
  const form = new FormData();
  form.append("name", name);
  for (const f of files) form.append("files", f, f.name);
  return (await check(await fetch("/api/projects/import", { method: "POST", body: form }))).json();
}

export interface AppInfo { desktop: boolean; uninstall: "windows" | "macos" | null; root: string }

export async function appInfo(): Promise<AppInfo> {
  return (await check(await fetch("/api/app"))).json();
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
