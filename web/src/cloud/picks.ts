// Conflictos de la nube (lo que devuelve GET /api/nube/proyectos/{name}/conflictos) y las
// elecciones del usuario. Sin DOM: se prueba con node:test.
//
// Las líneas de cada bloque llevan su terminador (el del archivo de este equipo). La vista los
// quita para mostrarlas y al servidor solo se mandan elecciones, nunca texto editado.

export type Pick = "local" | "remote" | "both";
export interface FileRef { sha256: string; size: number }
export type Chunk =
  | { Same: string[] }
  | { Conflict: { local: string[]; remote: string[]; base: string[] } };
export type FileConflict =
  | { kind: "text"; path: string; chunks: Chunk[]; remote_device: string; remote_time: number }
  /** Binario distinto en los dos lados, o borrado en un lado (`null`) y cambiado en el otro. */
  | { kind: "binary"; path: string; local: FileRef | null; remote: FileRef | null; remote_device: string; remote_time: number };
export interface Resolution { path: string; picks?: Pick[]; binary?: Pick }

/** Bloques en conflicto de un archivo de texto, en orden. */
export function conflictBlocks(chunks: Chunk[]): { local: string[]; remote: string[]; base: string[] }[] {
  const out: { local: string[]; remote: string[]; base: string[] }[] = [];
  for (const c of chunks) if ("Conflict" in c) out.push(c.Conflict);
  return out;
}

/** Cuántas elecciones hacen falta para un archivo. */
export function blocksOf(c: FileConflict): number {
  return c.kind === "text" ? conflictBlocks(c.chunks).length : 1;
}

/** ¿Está decidido este archivo? */
export function fileDone(c: FileConflict, picks: Map<string, (Pick | null)[]>, binaries: Map<string, Pick | null>): boolean {
  if (c.kind === "binary") return binaries.get(c.path) != null;
  const p = picks.get(c.path) ?? [];
  const n = blocksOf(c);
  return p.length >= n && p.slice(0, n).every((x) => x !== null);
}

/** «Aplicar» solo se puede pulsar cuando cada bloque y cada binario tiene una elección. */
export function readyToApply(conflicts: FileConflict[], picks: Map<string, (Pick | null)[]>, binaries: Map<string, Pick | null>): boolean {
  return conflicts.every((c) => fileDone(c, picks, binaries));
}

/** Lo que se manda al servidor: solo las elecciones. */
export function resolutionsOf(conflicts: FileConflict[], picks: Map<string, (Pick | null)[]>, binaries: Map<string, Pick | null>): Resolution[] {
  return conflicts.map((c) => c.kind === "binary"
    ? { path: c.path, binary: binaries.get(c.path) ?? undefined }
    : { path: c.path, picks: (picks.get(c.path) ?? []).slice(0, blocksOf(c)).filter((x): x is Pick => x !== null) });
}

/** Líneas (desde 1) de cada bloque en el archivo de este equipo. Si aquí el bloque está
 *  vacío, `end = start - 1` (el bloque iría justo antes de la línea `start`). */
export function blockLines(chunks: Chunk[]): { start: number; end: number }[] {
  const out: { start: number; end: number }[] = [];
  let line = 1;
  for (const c of chunks) {
    if ("Same" in c) { line += c.Same.length; continue; }
    out.push({ start: line, end: line + c.Conflict.local.length - 1 });
    line += c.Conflict.local.length;
  }
  return out;
}

/** Una línea tal como se muestra: sin su terminador. */
export function shownLine(l: string): string {
  return l.replace(/\r?\n$/, "");
}

/** Cabecera de un bloque: «Líneas 42–44», «Línea 7», «Entre las líneas 6 y 7»… */
export function linesLabel(r: { start: number; end: number }): string {
  if (r.end === r.start) return `Línea ${r.start}`;
  if (r.end > r.start) return `Líneas ${r.start}–${r.end}`;
  return r.start <= 1 ? "Al principio del archivo" : `Entre las líneas ${r.start - 1} y ${r.start}`;
}

/** «hace 2 min», «hace 3 h»… */
export const ago = (secs: number) => {
  const mins = Math.round((Date.now() / 1000 - secs) / 60);
  const rtf = new Intl.RelativeTimeFormat("es", { numeric: "auto" });
  if (mins < 1) return "hace un momento";
  if (mins < 60) return rtf.format(-mins, "minute");
  if (mins < 60 * 24) return rtf.format(-Math.round(mins / 60), "hour");
  return rtf.format(-Math.round(mins / 1440), "day");
};
