// Estado de la nube tal como se ve en el teléfono (modo visor: solo baja).
// Sin DOM: se prueba con node:test.
import type { CloudOverview, CloudProjectStatus } from "../api.ts";

export type Tone = "ok" | "warn" | "error" | "muted" | "busy";

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** «hace un momento», «hace 5 min», «hace 2 h», «ayer», «hace 3 días». Segundos Unix. */
export function agoLabel(secs: number, nowSecs: number): string {
  const mins = Math.floor((nowSecs - secs) / 60);
  if (mins < 1) return "hace un momento";
  if (mins < 60) return `hace ${mins} min`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `hace ${hours} h`;
  const days = Math.floor(hours / 24);
  return days === 1 ? "ayer" : `hace ${days} días`;
}

/** Última vez que algún destino respondió bien (segundos Unix), o `null`. */
export function lastSync(o: CloudOverview): number | null {
  let best: number | null = null;
  for (const d of o.status.destinations) if (d.last_ok != null && (best === null || d.last_ok > best)) best = d.last_ok;
  return best;
}

export function lastSyncLabel(o: CloudOverview | null, nowSecs: number): string {
  if (!o) return "";
  const t = lastSync(o);
  return t === null ? "Aún no se ha sincronizado" : `Última sincronización ${agoLabel(t, nowSecs)}`;
}

/** ¿Hay una sincronización en marcha? */
export function isSyncing(o: CloudOverview | null): boolean {
  if (!o) return false;
  if (o.status.running) return true;
  return Object.values(o.status.projects).some((p) => p.state === "running");
}

/** Línea de estado de un proyecto y avisos aparte (varias versiones en la nube, mensajes). */
export function projectLine(st: CloudProjectStatus | undefined): { text: string; tone: Tone; notices: string[] } {
  const notices: string[] = [];
  if (st?.several_heads) notices.push("En la nube hay versiones distintas de este proyecto: se muestra la más reciente. Resuélvelo en el PC.");
  if (st?.message && st.state !== "error") notices.push(st.message);
  const line = (text: string, tone: Tone) => ({ text, tone, notices });
  if (!st) return line("En este teléfono", "muted");
  switch (st.state) {
    case "running": return line("Sincronizando…", "busy");
    case "up_to_date":
    case "uploaded": return line("Al día", "ok");
    case "pulled": return line(typeof st.files === "number" && st.files > 0 ? `Al día · ${plural(st.files, "archivo traído", "archivos traídos")} de la nube` : "Al día", "ok");
    case "conflict": return line("Hay cambios en conflicto: resuélvelos en el PC", "warn");
    case "deleted_elsewhere": return line(`Borrado desde ${st.by || "otro equipo"}`, "muted");
    case "error": return line(`Error: ${st.message ?? "no se pudo sincronizar"}`, "error");
  }
  return line("Pendiente", "muted");
}

/** Proyectos que se listan: los de aquí y los que la nube está bajando, en orden alfabético. */
export function projectNames(local: string[], o: CloudOverview | null): string[] {
  const names = new Set(local);
  for (const [name, st] of Object.entries(o?.status.projects ?? {})) {
    if (st.state !== "deleted_elsewhere") names.add(name);
  }
  return [...names].sort((a, b) => a.localeCompare(b, "es", { sensitivity: "base", numeric: true }));
}

/** Quita tildes y pasa a minúsculas, para buscar «calculo» y encontrar «Cálculo». */
const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** Proyectos cuyo nombre contiene lo buscado (sin tildes ni mayúsculas). Vacío: todos. */
export function filterNames(names: string[], query: string): string[] {
  const q = fold(query.trim());
  return q ? names.filter((n) => fold(n).includes(q)) : names;
}

/** El proyecto sigue en el teléfono pero ya no está en la nube (se borró a mano del bucket, o el
 *  destino cambió): no se va a actualizar nunca, así que se ofrece quitarlo. Mensaje del modo visor
 *  (`src/cloud/viewer.rs`). */
export function isOrphan(st: CloudProjectStatus | undefined): boolean {
  return st?.state === "error" && /no está en la nube/.test(st.message ?? "");
}
