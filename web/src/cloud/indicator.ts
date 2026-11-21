// Estado de la nube de un proyecto para el icono del editor (sin DOM: se prueba con node:test).
import type { CloudOverview } from "../api.ts";

export type IndicatorState = "ok" | "busy" | "pending" | "error" | "conflict";
export interface Indicator { state: IndicatorState; label: string }

/** `null` = no se muestra (sin destinos, o el proyecto no se respalda en este equipo). */
export function indicatorFor(o: CloudOverview, project: string): Indicator | null {
  if (o.settings.destinations.length === 0 || o.settings.excluded.includes(project)) return null;
  const st = o.status.projects[project];
  const pending = (o.status.pending ?? []).includes(project);
  switch (st?.state) {
    case "conflict":
      // Con `message`: se eligió, pero no se pudo subir; el conflicto sigue abierto.
      return { state: "conflict", label: st.message ? `Nube: hay conflictos con otro equipo (no se pudo aplicar: ${st.message})` : "Nube: hay conflictos con otro equipo" };
    case "running":
      return { state: "busy", label: "Nube: subiendo…" };
    case "error":
      return { state: "error", label: `Nube: error — ${st.message ?? "no se pudo respaldar"}` };
    case "deleted_elsewhere":
      return st.moved_to_trash
        ? { state: "error", label: `Nube: proyecto borrado desde ${st.by || "otro equipo"}` }
        : { state: "error", label: `Nube: borrado desde ${st.by || "otro equipo"}; este proyecto ya no se sincroniza` };
  }
  if (pending) return { state: "pending", label: "Nube: pendiente (se sube tras un minuto sin guardar)" };
  if (!st) return { state: "pending", label: "Nube: pendiente de respaldar" };
  // Fuera del modo «al guardar» el servidor no sabe si hay cambios nuevos desde la última vuelta.
  return { state: "ok", label: o.settings.mode === "save" ? "Nube: al día" : "Nube: al día en el último respaldo" };
}
