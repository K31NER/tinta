// Miniaturas de la portada: la primera página del último PDF compilado de cada proyecto.
// Se guardan en este navegador (por proyecto y fecha de modificación) para no
// volver a dibujarlas cada vez que se abre la portada.
import * as pdfjs from "pdfjs-dist";

pdfjs.GlobalWorkerOptions.workerSrc = "/assets/pdf.worker.js";

const KEY = (name: string) => `tinta.thumb:${name}`;
const WIDTH = 240;
let queue: Promise<unknown> = Promise.resolve();

function cached(name: string, modified: number): string | null | undefined {
  try {
    const raw = localStorage.getItem(KEY(name));
    if (!raw) return undefined;
    const v = JSON.parse(raw) as { m: number; url: string | null };
    return v.m === modified ? v.url : undefined;
  } catch { return undefined; }
}

function store(name: string, modified: number, url: string | null): void {
  try { localStorage.setItem(KEY(name), JSON.stringify({ m: modified, url })); } catch { /* lleno o bloqueado: da igual */ }
}

/** Imagen (data URL) de la primera página, o `null` si el proyecto aún no tiene PDF. */
export function pdfThumb(name: string, modified: number): Promise<string | null> {
  const hit = cached(name, modified);
  if (hit !== undefined) return Promise.resolve(hit);
  // De una en una: con muchos proyectos no se lanzan decenas de PDF a la vez.
  const job = queue.then(async () => {
    const r = await fetch(`/api/projects/${encodeURIComponent(name)}/pdf`);
    if (!r.ok) { store(name, modified, null); return null; }
    const task = pdfjs.getDocument({ data: new Uint8Array(await r.arrayBuffer()) });
    try {
      const page = await (await task.promise).getPage(1);
      const base = page.getViewport({ scale: 1 });
      const vp = page.getViewport({ scale: (WIDTH * 2) / base.width });
      const canvas = document.createElement("canvas");
      canvas.width = Math.floor(vp.width);
      canvas.height = Math.floor(vp.height);
      await page.render({ canvas, viewport: vp }).promise;
      const url = canvas.toDataURL("image/jpeg", 0.82);
      store(name, modified, url);
      return url;
    } finally {
      await task.destroy();
    }
  });
  queue = job.catch(() => null);
  return job.catch(() => null);
}

/** Olvida la miniatura de un proyecto (al renombrarlo o borrarlo). */
export function forgetThumb(name: string): void {
  try { localStorage.removeItem(KEY(name)); } catch { /* nada */ }
}
