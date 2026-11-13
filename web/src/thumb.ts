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

/** URL de la imagen de la primera página, o `null` si el proyecto aún no tiene PDF. */
export function pdfThumb(name: string): Promise<string | null> {
  const base = `/api/projects/${encodeURIComponent(name)}`;
  // De una en una: con muchos proyectos no se lanzan decenas de peticiones a la vez.
  const job = queue.then(async () => {
    const saved = await fetch(`${base}/thumb`);
    if (saved.ok) return URL.createObjectURL(await saved.blob());
    const r = await fetch(`${base}/pdf`);
    if (!r.ok) return null;
    // PDF.js solo se carga si hay que dibujar alguna.
    const pdfjs = await import("pdfjs-dist");
    pdfjs.GlobalWorkerOptions.workerSrc = "/assets/pdf.worker.js";
    const task = pdfjs.getDocument({ data: new Uint8Array(await r.arrayBuffer()) });
    try {
      const page = await (await task.promise).getPage(1);
      const size = page.getViewport({ scale: 1 });
      const vp = page.getViewport({ scale: (WIDTH * 2) / size.width });
      const canvas = document.createElement("canvas");
      canvas.width = Math.floor(vp.width);
      canvas.height = Math.floor(vp.height);
      await page.render({ canvas, viewport: vp }).promise;
      const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/jpeg", 0.82));
      if (!blob) return null;
      void fetch(`${base}/thumb`, { method: "PUT", body: blob }).catch(() => { /* la próxima vez se vuelve a dibujar */ });
      return URL.createObjectURL(blob);
    } finally {
      await task.destroy();
    }
  });
  queue = job.catch(() => null);
  return job.catch(() => null);
}
