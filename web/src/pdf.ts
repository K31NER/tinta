// Vista previa del PDF con PDF.js (sin CDN: el worker va incrustado).
import * as pdfjs from "pdfjs-dist";

pdfjs.GlobalWorkerOptions.workerSrc = "/assets/pdf.worker.js";

export class PdfView {
  readonly el: HTMLDivElement;
  private generation = 0;

  constructor() {
    this.el = document.createElement("div");
    this.el.className = "pdf-scroll";
    this.showMessage("Compilando…");
  }

  showMessage(msg: string): void {
    const p = document.createElement("p");
    p.className = "pdf-empty";
    p.textContent = msg;
    this.el.replaceChildren(p);
  }

  /** Renderiza el PDF conservando la posición de scroll (sin parpadeo). */
  async show(data: ArrayBuffer): Promise<void> {
    const gen = ++this.generation;
    const task = pdfjs.getDocument({ data: new Uint8Array(data) });
    const doc = await task.promise;
    const width = Math.max(200, this.el.clientWidth - 32);
    const dpr = window.devicePixelRatio || 1;
    const canvases: HTMLCanvasElement[] = [];
    for (let i = 1; i <= doc.numPages; i++) {
      const page = await doc.getPage(i);
      const base = page.getViewport({ scale: 1 });
      const scale = width / base.width;
      const vp = page.getViewport({ scale: scale * dpr });
      const canvas = document.createElement("canvas");
      canvas.width = Math.floor(vp.width);
      canvas.height = Math.floor(vp.height);
      canvas.style.width = `${Math.floor(vp.width / dpr)}px`;
      canvas.style.height = `${Math.floor(vp.height / dpr)}px`;
      await page.render({ canvas, viewport: vp }).promise;
      if (gen !== this.generation) { await task.destroy(); return; }
      canvases.push(canvas);
    }
    const top = this.el.scrollTop;
    this.el.replaceChildren(...canvases);
    this.el.scrollTop = top;
    await task.destroy();
  }
}
