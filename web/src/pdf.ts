// Vista previa del PDF con PDF.js (sin CDN: el worker va incrustado).
import * as pdfjs from "pdfjs-dist";
import type { PdfRect } from "./api";
import { h } from "./dom";
import { icons } from "./icons";

pdfjs.GlobalWorkerOptions.workerSrc = "/assets/pdf.worker.js";

/** Cómo se ajusta el tamaño: al ancho, la página entera, o una escala (1 = tamaño real). */
export type Fit = "width" | "page" | number;

/** Margen alrededor de las páginas (igual que el padding de .pdf-scroll). */
const PAD = 28;
/** Puntos PDF → píxeles CSS a tamaño real. */
const PT = 96 / 72;

export class PdfView {
  readonly el: HTMLDivElement;
  private generation = 0;
  private data: ArrayBuffer | null = null;
  private fit: Fit = "width";
  /** Escala real tras el último renderizado (para el % y para acercar/alejar). */
  private scale = 1;
  private page = 0;
  /** Cambió el zoom: etiqueta para mostrar («Ajustar al ancho», «125 %»…). */
  onZoom: (fit: Fit, label: string) => void = () => {};
  /** Cambió la página visible (desde 1). */
  onPage: (n: number) => void = () => {};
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
    this.el.addEventListener("scroll", () => this.trackPage(), { passive: true });
    // Ctrl + rueda (o pellizco en el touchpad): zoom.
    this.el.addEventListener("wheel", (e) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      this.setZoom(e.deltaY < 0 ? 0.1 : -0.1);
    }, { passive: false });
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

  /** Acerca o aleja desde la escala actual (sale del modo «ajustar»). */
  setZoom(delta: number): void {
    this.setFit(Math.min(4, Math.max(0.25, Math.round((this.scale + delta) * 10) / 10)));
  }

  setFit(fit: Fit): void {
    this.fit = fit;
    this.onZoom(fit, this.label());
    void this.rerender();
  }

  label(): string {
    return this.fit === "width" ? "Ajustar al ancho" : this.fit === "page" ? "Página completa" : `${Math.round(this.scale * 100)} %`;
  }

  get currentPage(): number { return this.page; }

  /** Lleva la vista al principio de la página `n` (desde 1). */
  goToPage(n: number): void {
    const page = this.el.querySelector<HTMLElement>(`.pdf-page[data-page="${n}"]`);
    if (page) this.el.scrollTo({ top: page.offsetTop - PAD / 2, behavior: "smooth" });
  }

  /** Página visible: la última cuyo borde superior está por encima de un tercio de la vista. */
  private trackPage(): void {
    const pages = this.el.querySelectorAll<HTMLElement>(".pdf-page");
    if (!pages.length) return;
    const line = this.el.scrollTop + this.el.clientHeight / 3;
    let n = 1;
    for (const p of pages) { if (p.offsetTop <= line) n = Number(p.dataset.page); else break; }
    if (n !== this.page) { this.page = n; this.onPage(n); }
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
      const first = (await doc.getPage(1)).getViewport({ scale: 1 });
      const availW = Math.max(160, this.el.clientWidth - 2 * PAD);
      const availH = Math.max(160, this.el.clientHeight - 2 * PAD);
      const width = this.fit === "width" ? availW
        : this.fit === "page" ? Math.min(availW, availH * first.width / first.height)
        : first.width * PT * this.fit;
      this.scale = width / (first.width * PT);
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
      // Se conserva la posición relativa (al hacer zoom se queda en el mismo sitio del documento).
      const ratio = this.el.scrollHeight > 0 ? this.el.scrollTop / this.el.scrollHeight : 0;
      const left = this.el.scrollLeft;
      this.el.replaceChildren(...pages);
      this.pageWidths = widths;
      this.el.scrollTop = ratio * this.el.scrollHeight;
      this.el.scrollLeft = left;
      this.onZoom(this.fit, this.label());
      this.page = 0;
      this.trackPage();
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

/** − [Ajustar al ancho ▾] +  para la barra del visor. */
export function pdfZoomControl(view: PdfView): HTMLElement {
  const PRESETS: [string, string][] = [
    ["width", "Ajustar al ancho"], ["page", "Página completa"],
    ["0.5", "50 %"], ["0.75", "75 %"], ["1", "100 %"], ["1.25", "125 %"], ["1.5", "150 %"], ["2", "200 %"],
  ];
  // Opción extra para escalas que no están en la lista (p. ej. 130 % con Ctrl+rueda).
  const custom = h("option", { value: "custom", hidden: true }, "");
  const sel = h("select", { class: "zoom-select", title: "Zoom (Ctrl + rueda también sirve)", "aria-label": "Zoom" },
    ...PRESETS.map(([v, t]) => h("option", { value: v }, t)), custom) as HTMLSelectElement;
  sel.addEventListener("change", () => {
    const v = sel.value;
    if (v === "custom") return;
    view.setFit(v === "width" || v === "page" ? v : Number(v));
  });
  view.onZoom = (fit, label) => {
    const key = typeof fit === "number" ? String(fit) : fit;
    if (PRESETS.some(([v]) => v === key)) sel.value = key;
    else { custom.textContent = label; sel.value = "custom"; }
  };
  return h("div", { class: "zoom-ctl" },
    h("button", { class: "icon-btn", title: "Alejar", "aria-label": "Alejar", onclick: () => view.setZoom(-0.1) }, icons.zoomOut()),
    sel,
    h("button", { class: "icon-btn", title: "Acercar", "aria-label": "Acercar", onclick: () => view.setZoom(0.1) }, icons.zoomIn()));
}
