// Firma de lo que muestran las listas de la sección «Nube» (destinos y proyectos). El
// refresco periódico solo las reconstruye si la firma cambia: así no se pierde el foco ni
// se cambian los botones bajo el ratón cuando nada ha cambiado.
import type { CloudOverview, RemoteProject } from "../api.ts";

export interface ListsInput {
  data: CloudOverview;
  remotes: RemoteProject[];
  remotesError: string;
  /** Proyectos de este equipo, en el orden en que se pintan. */
  names: string[];
  /** Resultados vigentes de «Probar» (id del destino, resultado y cuándo llegó: repetir la
   *  prueba con el mismo resultado también debe repintar, para quitar «Probando…»). */
  tested: [string, { ok: boolean; text: string; at: number }][];
  /** Ahora, en milisegundos: los textos «hace N min» cambian con el minuto. */
  now: number;
}

export function listsSignature(i: ListsInput): string {
  const s = i.data.settings;
  return JSON.stringify([
    s.destinations, s.excluded,
    i.data.status.destinations, i.data.status.projects, i.data.backed_up,
    i.remotes, i.remotesError, i.names, i.tested,
    Math.floor(i.now / 60_000),
  ]);
}
