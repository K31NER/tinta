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

export async function listFiles(name: string): Promise<{ files: FileEntry[]; main: string | null }> {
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

export interface Me { role: "local" | "remote"; project?: string; name?: string }
export interface InviteInfo { id: string; project: string; created: number; sessions: number }

export async function me(): Promise<Me> {
  return (await check(await fetch("/api/me"))).json();
}

export async function listInvites(name: string): Promise<{ invites: InviteInfo[]; tunnel: string | null }> {
  return (await check(await fetch(`${p(name)}/invites`))).json();
}

export async function createInvite(name: string): Promise<{ id: string; url: string }> {
  return (await check(await fetch(`${p(name)}/invites`, { method: "POST" }))).json();
}

export async function revokeInvite(id: string): Promise<void> {
  await check(await fetch(`/api/invites/${encodeURIComponent(id)}`, { method: "DELETE" }));
}

export async function stopTunnel(): Promise<void> {
  await check(await fetch("/api/tunnel/stop", { method: "POST" }));
}
