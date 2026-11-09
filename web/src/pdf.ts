// Vista previa del PDF con PDF.js (sin CDN: el worker va incrustado).
import * as pdfjs from "pdfjs-dist";

pdfjs.GlobalWorkerOptions.workerSrc = "/assets/pdf.worker.js";

export class PdfView {
  readonly el: HTMLDivElement;
  private generation = 0;
  private data: ArrayBuffer | null = null;
  private zoom = 1;
  onPages: (n: number) => void = () => {};

  constructor() {
    this.el = document.createElement("div");
    this.el.className = "pdf-scroll";
    this.showMessage("Compilando…");
    let t: number | undefined;
    new ResizeObserver(() => {
      window.clearTimeout(t);
      t = window.setTimeout(() => void this.rerender(), 150);
    }).observe(this.el);
  }

  get hasPdf(): boolean { return this.data !== null; }

  showMessage(msg: string): void {
    if (this.data) return; // si ya hay un PDF, se mantiene el último bueno
    const p = document.createElement("p");
    p.className = "pdf-empty";
    p.textContent = msg;
    this.el.replaceChildren(p);
  }

  setZoom(delta: number): void {
    this.zoom = Math.min(3, Math.max(0.5, Math.round((this.zoom + delta) * 10) / 10));
    void this.rerender();
  }

  async show(data: ArrayBuffer): Promise<void> {
    this.data = data;
    await this.rerender();
  }

  /** Renderiza conservando la posición de scroll (sin parpadeo). */
  private async rerender(): Promise<void> {
    if (!this.data) return;
    const gen = ++this.generation;
    const task = pdfjs.getDocument({ data: new Uint8Array(this.data.slice(0)) });
    try {
      const doc = await task.promise;
      const width = Math.max(200, this.el.clientWidth - 48) * this.zoom;
      const dpr = window.devicePixelRatio || 1;
      const canvases: HTMLCanvasElement[] = [];
      for (let i = 1; i <= doc.numPages; i++) {
        const page = await doc.getPage(i);
        const base = page.getViewport({ scale: 1 });
        const vp = page.getViewport({ scale: (width / base.width) * dpr });
        const canvas = document.createElement("canvas");
        canvas.width = Math.floor(vp.width);
        canvas.height = Math.floor(vp.height);
        canvas.style.width = `${Math.floor(vp.width / dpr)}px`;
        canvas.style.height = `${Math.floor(vp.height / dpr)}px`;
        await page.render({ canvas, viewport: vp }).promise;
        if (gen !== this.generation) return;
        canvases.push(canvas);
      }
      const top = this.el.scrollTop;
      this.el.replaceChildren(...canvases);
      this.el.scrollTop = top;
      this.onPages(doc.numPages);
    } finally {
      await task.destroy();
    }
  }
}
