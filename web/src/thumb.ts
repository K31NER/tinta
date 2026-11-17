// Miniaturas de la portada: la primera página del último PDF compilado de cada proyecto.
// Se guardan en el propio proyecto (.tinta/thumb.jpg): el servidor la sirve si es al
// menos tan reciente como el PDF; si no, aquí se dibuja a partir del PDF y se sube.
const WIDTH = 240;
let queue: Promise<unknown> = Promise.resolve();

// Limpieza: antes se guardaban en localStorage (ocupaban casi todo su espacio).
try {
  for (let i = localStorage.length - 1; i >= 0; i--) {
    const k = localStorage.key(i);
    if (k?.startsWith("tinta.thumb:")) localStorage.removeItem(k);
  }
} catch { /* sin almacenamiento */ }

/** De una en una: con muchos proyectos no se lanzan decenas de peticiones a la vez. */
function enqueue<T>(job: () => Promise<T | null>): Promise<T | null> {
  const p = queue.then(job);
  queue = p.catch(() => null);
  return p.catch(() => null);
}

/** Dibuja la primera página del PDF como JPEG. */
async function firstPage(data: ArrayBuffer): Promise<Blob | null> {
  // PDF.js solo se carga si hay que dibujar alguna.
  const pdfjs = await import("pdfjs-dist");
  pdfjs.GlobalWorkerOptions.workerSrc = "/assets/pdf.worker.js";
  const task = pdfjs.getDocument({ data: new Uint8Array(data) });
  try {
    const page = await (await task.promise).getPage(1);
    const size = page.getViewport({ scale: 1 });
    const vp = page.getViewport({ scale: (WIDTH * 2) / size.width });
    const canvas = document.createElement("canvas");
    canvas.width = Math.floor(vp.width);
    canvas.height = Math.floor(vp.height);
    await page.render({ canvas, viewport: vp }).promise;
    return await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/jpeg", 0.82));
  } finally {
    await task.destroy();
  }
}

/** URL de la imagen de la primera página, o `null` si el proyecto aún no tiene PDF. */
export function pdfThumb(name: string): Promise<string | null> {
  const base = `/api/projects/${encodeURIComponent(name)}`;
  return enqueue(async () => {
    const saved = await fetch(`${base}/thumb`);
    if (saved.ok) return URL.createObjectURL(await saved.blob());
    const r = await fetch(`${base}/pdf`);
    if (!r.ok) return null;
    const blob = await firstPage(await r.arrayBuffer());
    if (!blob) return null;
    void fetch(`${base}/thumb`, { method: "PUT", body: blob }).catch(() => { /* la próxima vez se vuelve a dibujar */ });
    return URL.createObjectURL(blob);
  });
}

/** Miniatura de un paper de la biblioteca (se guarda solo mientras la página está abierta). */
const paperCache = new Map<string, Promise<string | null>>();
export function paperThumb(id: string): Promise<string | null> {
  let p = paperCache.get(id);
  if (!p) {
    p = enqueue(async () => {
      const r = await fetch(`/api/library/${encodeURIComponent(id)}/original.pdf`);
      if (!r.ok) return null;
      const blob = await firstPage(await r.arrayBuffer());
      return blob ? URL.createObjectURL(blob) : null;
    });
    paperCache.set(id, p);
  }
  return p;
}
