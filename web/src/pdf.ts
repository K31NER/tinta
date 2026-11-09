// Vista previa del PDF con PDF.js (sin CDN: el worker va incrustado).
import * as pdfjs from "pdfjs-dist";
import type { PdfRect } from "./api";

pdfjs.GlobalWorkerOptions.workerSrc = "/assets/pdf.worker.js";

export class PdfView {
  readonly el: HTMLDivElement;
  private generation = 0;
  private data: ArrayBuffer | null = null;
  private zoom = 1;
  /** Ancho de cada página en puntos PDF (para convertir píxeles ↔ bp). */
  private pageWidths: number[] = [];
  onPages: (n: number) => void = () => {};
  /** Número de palabras del PDF (se cuenta una vez por PDF nuevo, no al hacer zoom). */
  onWords: (n: number) => void = () => {};
  private countedFor: ArrayBuffer | null = null;
  /** Doble clic sobre una página: número de página (desde 1) y punto en bp desde arriba a la izquierda. */
  onSyncClick: (page: number, x: number, y: number) => void = () => {};

  constructor() {
    this.el = document.createElement("div");
    this.el.className = "pdf-scroll";
    this.showMessage("Compilando…");
    let t: number | undefined;
    new ResizeObserver(() => {
      window.clearTimeout(t);
      t = window.setTimeout(() => void this.rerender(), 150);
    }).observe(this.el);
    this.el.addEventListener("dblclick", (e) => {
      const page = (e.target as HTMLElement).closest<HTMLElement>(".pdf-page");
      if (!page) return;
      const n = Number(page.dataset.page);
      const r = page.getBoundingClientRect();
      const k = this.pageWidths[n - 1] / r.width;
      e.preventDefault();
      window.getSelection()?.removeAllRanges();
      this.onSyncClick(n, (e.clientX - r.left) * k, (e.clientY - r.top) * k);
    });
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

  /** Resalta un rectángulo (en bp) y lo centra en la vista. */
  /**
   * Marca en azul la zona del PDF. `live`: marca fija (modo «seguir el cursor»),
   * que solo desplaza la vista si la zona no está ya a la vista.
   */
  highlight(rect: PdfRect, live = false): void {
    const page = this.el.querySelector<HTMLElement>(`.pdf-page[data-page="${rect.page}"]`);
    const width = this.pageWidths[rect.page - 1];
    if (!page || !width) return;
    const k = page.clientWidth / width;
    this.clearMark();
    const mark = document.createElement("div");
    mark.className = live ? "sync-mark live" : "sync-mark";
    const pad = 3;
    Object.assign(mark.style, {
      left: `${rect.x * k - pad}px`, top: `${rect.y * k - pad}px`,
      width: `${rect.w * k + 2 * pad}px`, height: `${rect.h * k + 2 * pad}px`,
    });
    page.append(mark);
    const y0 = page.offsetTop + rect.y * k;
    const y1 = y0 + rect.h * k;
    const view0 = this.el.scrollTop, view1 = view0 + this.el.clientHeight;
    const visible = y0 >= view0 + 24 && y1 <= view1 - 24;
    if (!live || !visible) {
      this.el.scrollTo({ top: Math.max(0, y0 - this.el.clientHeight / 2), behavior: "smooth" });
    }
    if (!live) window.setTimeout(() => mark.remove(), 2200);
  }

  clearMark(): void {
    this.el.querySelectorAll(".sync-mark").forEach((m) => m.remove());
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
      const pages: HTMLElement[] = [];
      const widths: number[] = [];
      for (let i = 1; i <= doc.numPages; i++) {
        const page = await doc.getPage(i);
        const base = page.getViewport({ scale: 1 });
        const vp = page.getViewport({ scale: (width / base.width) * dpr });
        const canvas = document.createElement("canvas");
        canvas.width = Math.floor(vp.width);
        canvas.height = Math.floor(vp.height);
        const wrap = document.createElement("div");
        wrap.className = "pdf-page";
        wrap.dataset.page = String(i);
        wrap.title = "Doble clic: ir al código";
        wrap.style.width = `${Math.floor(vp.width / dpr)}px`;
        wrap.style.height = `${Math.floor(vp.height / dpr)}px`;
        wrap.append(canvas);
        await page.render({ canvas, viewport: vp }).promise;
        if (gen !== this.generation) return;
        pages.push(wrap);
        widths.push(base.width);
      }
      const top = this.el.scrollTop;
      this.el.replaceChildren(...pages);
      this.pageWidths = widths;
      this.el.scrollTop = top;
      this.onPages(doc.numPages);
      if (this.countedFor !== this.data) {
        this.countedFor = this.data;
        let words = 0;
        for (let i = 1; i <= doc.numPages; i++) {
          const content = await (await doc.getPage(i)).getTextContent();
          let text = "";
          for (const item of content.items) {
            if ("str" in item) text += item.str + (item.hasEOL ? " " : "");
          }
          // Palabras = secuencias con al menos una letra (no cuenta números de página sueltos).
          words += text.split(/\s+/).filter((w) => /\p{L}/u.test(w)).length;
          if (gen !== this.generation) { this.countedFor = null; return; }
        }
        this.onWords(words);
      }
    } finally {
      await task.destroy();
    }
  }
}
