// Vista previa del PDF con PDF.js (sin CDN: el worker va incrustado).
//
// - Solo se dibujan las páginas que están a la vista (o cerca); el resto son huecos
//   con su tamaño, así que un documento de 200 páginas abre igual de rápido que uno de 2.
// - El zoom cambia el tamaño al momento (estirando lo ya dibujado) y luego redibuja nítido.
// - Encima de cada página hay una capa de texto invisible: permite seleccionar,
//   copiar y buscar palabras.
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
const MIN_ZOOM = 0.25;
const MAX_ZOOM = 5;
/** Tope de píxeles por página dibujada (con mucho zoom se dibuja algo menos nítido en vez de agotar la memoria). */
const MAX_CANVAS_PX = 16e6;
/** Tope de coincidencias de una búsqueda. */
const MAX_MATCHES = 2000;

type TextContent = Awaited<ReturnType<pdfjs.PDFPageProxy["getTextContent"]>>;

interface Slot {
  el: HTMLElement;
  /** Tamaño de la página en puntos PDF. */
  w: number;
  h: number;
  /** Borde inferior y superior de la página en el espacio del PDF (para situar el texto). */
  y0: number;
  y1: number;
  canvas: HTMLCanvasElement | null;
  /** Con qué documento y escala se dibujó el canvas. */
  drawnGen: number;
  drawnScale: number;
  text: HTMLElement | null;
  textDivs: HTMLElement[];
  textGen: number;
  marks: HTMLElement | null;
  task: pdfjs.RenderTask | null;
}

/** Texto de una página preparado para buscar (sin mayúsculas ni tildes). */
interface PageIndex {
  norm: string;
  /** Por cada carácter de `norm`: en qué trozo de texto está y en qué posición. */
  item: number[];
  off: number[];
  /** Altura (0 = arriba, 1 = abajo) de cada trozo de texto en la página. */
  y: number[];
}

interface Match { page: number; from: number; to: number }

const foldChar = (c: string): string => {
  const code = c.charCodeAt(0);
  if (code < 128) return code >= 65 && code <= 90 ? String.fromCharCode(code + 32) : c;
  // NFKD separa las tildes (á → a + ´) y deshace ligaduras (ﬁ → fi).
  return c.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();
};

function foldQuery(q: string): string {
  let out = "";
  for (let i = 0; i < q.length; i++) out += foldChar(q[i]);
  return out.replace(/\s+/g, " ").trim();
}

function indexPage(content: TextContent, y0: number, y1: number): { index: PageIndex; words: number } {
  const index: PageIndex = { norm: "", item: [], off: [], y: [] };
  const parts: string[] = [];
  let k = -1;
  let space = true;
  let plain = "";
  for (const it of content.items) {
    if (!("str" in it)) continue;
    k++;
    index.y.push(y1 > y0 ? 1 - (it.transform[5] - y0) / (y1 - y0) : 0);
    const s = it.str;
    plain += s + (it.hasEOL ? " " : "");
    for (let o = 0; o < s.length; o++) {
      for (const ch of foldChar(s[o])) {
        const sp = ch.trim() === "";
        if (sp && space) continue;
        parts.push(sp ? " " : ch);
        index.item.push(k);
        index.off.push(o);
        space = sp;
      }
    }
    if (it.hasEOL && !space) {
      parts.push(" ");
      index.item.push(k);
      index.off.push(s.length);
      space = true;
    }
  }
  index.norm = parts.join("");
  // Palabras = secuencias con al menos una letra (no cuenta números de página sueltos).
  const words = plain.split(/\s+/).filter((w) => /\p{L}/u.test(w)).length;
  return { index, words };
}

export class PdfView {
  readonly el: HTMLDivElement;
  private doc: pdfjs.PDFDocumentProxy | null = null;
  /** Cambia con cada PDF nuevo: lo que se estuviera dibujando del anterior se descarta. */
  private gen = 0;
  private loadGen = 0;
  private slots: Slot[] = [];
  private near = new Set<Slot>();
  private io: IntersectionObserver;
  private pumping = false;
  private fit: Fit = "width";
  /** Píxeles CSS por punto PDF. */
  private pxPerPt = PT;
  private page = 0;
  private texts = new Map<number, Promise<TextContent>>();
  private index: PageIndex[] = [];
  private indexReady: Promise<void> = Promise.resolve();
  private query = "";
  private matches: Match[] = [];
  private current = -1;
  /** Coincidencia a la que hay que llevar la vista en cuanto su página tenga texto. */
  private pendingReveal = -1;
  private findGen = 0;
  /** Cambió el zoom: etiqueta para mostrar («Ajustar al ancho», «125 %»…). */
  onZoom: (fit: Fit, label: string) => void = () => {};
  /** Cambió la página visible (desde 1). */
  onPage: (n: number) => void = () => {};
  onPages: (n: number) => void = () => {};
  /** Número de palabras del PDF (se cuenta una vez por PDF nuevo). */
  onWords: (n: number) => void = () => {};
  /** Doble clic sobre una página: número de página (desde 1) y punto en bp desde arriba a la izquierda. */
  onSyncClick: (page: number, x: number, y: number) => void = () => {};
  /** Resultado de la búsqueda: coincidencia actual (desde 1; 0 si no hay) y total. */
  onFind: (current: number, total: number) => void = () => {};

  constructor() {
    this.el = document.createElement("div");
    this.el.className = "pdf-scroll";
    this.showMessage("Compilando…");

    this.io = new IntersectionObserver((entries) => {
      for (const e of entries) {
        const slot = this.slots.find((s) => s.el === e.target);
        if (!slot) continue;
        if (e.isIntersecting) this.near.add(slot);
        else { this.near.delete(slot); this.release(slot); }
      }
      void this.pump();
    }, { root: this.el, rootMargin: "100% 0px" });

    let t: number | undefined;
    new ResizeObserver(() => {
      window.clearTimeout(t);
      t = window.setTimeout(() => { if (typeof this.fit !== "number") this.applyScale(); }, 100);
    }).observe(this.el);
    this.el.addEventListener("scroll", () => this.trackPage(), { passive: true });

    // Ctrl + rueda (o pellizco en el touchpad): zoom hacia donde está el puntero.
    this.el.addEventListener("wheel", (e) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      const r = this.el.getBoundingClientRect();
      const factor = Math.exp(-Math.max(-120, Math.min(120, e.deltaY)) / 500);
      this.zoomTo(this.scale * factor, { x: e.clientX - r.left, y: e.clientY - r.top });
    }, { passive: false });
    // Safari / WKWebView (macOS): el pellizco llega como «gesture».
    let pinchBase = 1;
    this.el.addEventListener("gesturestart", (e) => { e.preventDefault(); pinchBase = this.scale; });
    this.el.addEventListener("gesturechange", (e) => {
      e.preventDefault();
      const g = e as Event & { scale?: number; clientX?: number; clientY?: number };
      const r = this.el.getBoundingClientRect();
      this.zoomTo(pinchBase * (g.scale ?? 1), { x: (g.clientX ?? r.left + r.width / 2) - r.left, y: (g.clientY ?? r.top + r.height / 2) - r.top });
    });
    // Ctrl/Cmd con + − 0 mientras el puntero está sobre el PDF.
    let hover = false;
    this.el.addEventListener("pointerenter", () => { hover = true; });
    this.el.addEventListener("pointerleave", () => { hover = false; });
    window.addEventListener("keydown", (e) => {
      if (!hover || !(e.ctrlKey || e.metaKey) || e.altKey || !this.el.isConnected) return;
      if (e.key === "+" || e.key === "=") { e.preventDefault(); this.setZoom(0.1); }
      else if (e.key === "-") { e.preventDefault(); this.setZoom(-0.1); }
      else if (e.key === "0") { e.preventDefault(); this.setFit("width"); }
    });

    this.el.addEventListener("dblclick", (e) => {
      const page = (e.target as HTMLElement).closest<HTMLElement>(".pdf-page");
      if (!page) return;
      const n = Number(page.dataset.page);
      const r = page.getBoundingClientRect();
      const k = this.slots[n - 1].w / r.width;
      e.preventDefault();
      window.getSelection()?.removeAllRanges();
      this.onSyncClick(n, (e.clientX - r.left) * k, (e.clientY - r.top) * k);
    });
  }

  get hasPdf(): boolean { return this.doc !== null; }

  /** Escala actual (1 = tamaño real). */
  private get scale(): number { return this.pxPerPt / PT; }

  showMessage(msg: string): void {
    if (this.doc) return; // si ya hay un PDF, se mantiene el último bueno
    const p = document.createElement("p");
    p.className = "pdf-empty";
    p.textContent = msg;
    this.el.replaceChildren(p);
  }

  /** Acerca o aleja desde la escala actual (sale del modo «ajustar»). */
  setZoom(delta: number): void {
    this.zoomTo(Math.round((this.scale + delta) * 10) / 10);
  }

  /** Pone una escala concreta, dejando quieto el punto `anchor` de la vista (por defecto, el centro). */
  private zoomTo(scale: number, anchor?: { x: number; y: number }): void {
    this.fit = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round(scale * 100) / 100));
    this.applyScale(anchor);
  }

  setFit(fit: Fit): void {
    this.fit = fit;
    this.applyScale();
  }

  /** Pantallas táctiles (teléfono): el pellizco con dos dedos hace zoom en el PDF, no en la página entera. */
  enableTouchPinch(): void {
    this.el.style.touchAction = "pan-x pan-y";
    let d0 = 0;
    let s0 = 1;
    let frame = 0;
    let next: { scale: number; x: number; y: number } | null = null;
    const dist = (t: TouchList) => Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
    this.el.addEventListener("touchstart", (e) => {
      if (e.touches.length === 2) { d0 = dist(e.touches); s0 = this.scale; }
    }, { passive: true });
    this.el.addEventListener("touchmove", (e) => {
      if (e.touches.length !== 2 || !d0) return;
      e.preventDefault();
      const r = this.el.getBoundingClientRect();
      next = {
        scale: s0 * dist(e.touches) / d0,
        x: (e.touches[0].clientX + e.touches[1].clientX) / 2 - r.left,
        y: (e.touches[0].clientY + e.touches[1].clientY) / 2 - r.top,
      };
      if (!frame) frame = requestAnimationFrame(() => {
        frame = 0;
        if (next) this.zoomTo(next.scale, { x: next.x, y: next.y });
      });
    }, { passive: false });
    const end = (e: TouchEvent) => { if (e.touches.length < 2) d0 = 0; };
    this.el.addEventListener("touchend", end);
    this.el.addEventListener("touchcancel", end);
  }

  label(): string {
    return this.fit === "width" ? "Ajustar al ancho" : this.fit === "page" ? "Página completa" : `${Math.round(this.scale * 100)} %`;
  }

  get currentPage(): number { return this.page; }

  /** Lleva la vista al principio de la página `n` (desde 1). */
  goToPage(n: number): void {
    const slot = this.slots[n - 1];
    if (slot) this.el.scrollTo({ top: slot.el.offsetTop - PAD / 2, behavior: "smooth" });
  }

  /** Página visible: la última cuyo borde superior está por encima de un tercio de la vista. */
  private trackPage(): void {
    if (!this.slots.length) return;
    const line = this.el.scrollTop + this.el.clientHeight / 3;
    let n = 1;
    for (let i = 0; i < this.slots.length; i++) { if (this.slots[i].el.offsetTop <= line) n = i + 1; else break; }
    if (n !== this.page) { this.page = n; this.onPage(n); }
  }

  /** Muestra un PDF nuevo conservando la posición y lo ya dibujado hasta que llega lo nuevo (sin parpadeo). */
  async show(data: ArrayBuffer): Promise<void> {
    const load = ++this.loadGen;
    const task = pdfjs.getDocument({ data: new Uint8Array(data.slice(0)) });
    const doc = await task.promise;
    const dims: { w: number; h: number; y0: number; y1: number }[] = [];
    for (let i = 1; i <= doc.numPages; i++) {
      const page = await doc.getPage(i);
      const vp = page.getViewport({ scale: 1 });
      dims.push({ w: vp.width, h: vp.height, y0: page.view[1], y1: page.view[3] });
    }
    if (load !== this.loadGen) { void task.destroy(); return; }

    const old = this.doc;
    const first = !old;
    this.doc = doc;
    const gen = ++this.gen;
    this.texts.clear();
    for (const s of this.slots) s.task?.cancel();

    // Reutilizar los huecos de las páginas (y lo que tengan dibujado) del PDF anterior.
    while (this.slots.length > dims.length) {
      const s = this.slots.pop()!;
      this.io.unobserve(s.el);
      this.near.delete(s);
      this.release(s);
      s.el.remove();
    }
    if (first) this.el.replaceChildren();
    dims.forEach((d, i) => {
      let s = this.slots[i];
      if (!s) {
        const el = h("div", { class: "pdf-page", "data-page": String(i + 1), title: "Doble clic: ir al código" });
        s = { el, ...d, canvas: null, drawnGen: -1, drawnScale: 0, text: null, textDivs: [], textGen: -1, marks: null, task: null };
        this.slots.push(s);
        this.el.append(el);
        this.io.observe(el);
      } else {
        Object.assign(s, d);
      }
    });
    this.pxPerPt = this.computeScale();
    this.layout();
    this.onZoom(this.fit, this.label());
    this.page = 0;
    this.trackPage();
    this.onPages(doc.numPages);
    void old?.loadingTask.destroy();
    void this.pump();

    // Texto de todas las páginas (en segundo plano): contar palabras y poder buscar.
    this.index = [];
    this.indexReady = (async () => {
      let words = 0;
      const index: PageIndex[] = [];
      for (let i = 0; i < dims.length; i++) {
        const content = await this.textOf(i);
        if (gen !== this.gen) return;
        const r = indexPage(content, dims[i].y0, dims[i].y1);
        index.push(r.index);
        words += r.words;
      }
      this.index = index;
      this.onWords(words);
    })().catch(() => { /* se cambió de PDF a mitad */ });
    if (this.query) void this.find(this.query, false);
  }

  private textOf(i: number): Promise<TextContent> {
    let p = this.texts.get(i);
    if (!p) {
      p = this.doc!.getPage(i + 1).then((page) => page.getTextContent());
      this.texts.set(i, p);
    }
    return p;
  }

  private computeScale(): number {
    const ref = this.slots[0];
    if (!ref) return PT;
    if (typeof this.fit === "number") return this.fit * PT;
    if (this.el.clientWidth === 0) return this.pxPerPt; // oculto: se recalcula al volver
    const availW = Math.max(160, this.el.clientWidth - 2 * PAD);
    const availH = Math.max(160, this.el.clientHeight - 2 * PAD);
    const width = this.fit === "width" ? availW : Math.min(availW, availH * ref.w / ref.h);
    return width / ref.w;
  }

  private layout(): void {
    for (const s of this.slots) {
      s.el.style.width = `${Math.floor(s.w * this.pxPerPt)}px`;
      s.el.style.height = `${Math.floor(s.h * this.pxPerPt)}px`;
      s.el.style.setProperty("--total-scale-factor", String(this.pxPerPt));
    }
  }

  private redrawT: number | undefined;

  /** Aplica el ajuste actual: cambia el tamaño al momento y redibuja nítido poco después. */
  private applyScale(anchor?: { x: number; y: number }): void {
    const next = this.computeScale();
    if (!this.slots.length || Math.abs(next - this.pxPerPt) < 1e-4) {
      this.pxPerPt = next;
      this.onZoom(this.fit, this.label());
      return;
    }
    // El punto del documento bajo el ancla se queda donde estaba.
    const ax = anchor?.x ?? this.el.clientWidth / 2;
    const ay = anchor?.y ?? this.el.clientHeight / 2;
    const top = this.el.scrollTop + ay;
    let ref = this.slots[0];
    for (const s of this.slots) { if (s.el.offsetTop <= top) ref = s; else break; }
    const fy = (top - ref.el.offsetTop) / Math.max(1, ref.el.offsetHeight);
    const fx = (this.el.scrollLeft + ax - ref.el.offsetLeft) / Math.max(1, ref.el.offsetWidth);
    this.pxPerPt = next;
    this.layout();
    this.el.scrollTop = ref.el.offsetTop + fy * ref.el.offsetHeight - ay;
    this.el.scrollLeft = ref.el.offsetLeft + fx * ref.el.offsetWidth - ax;
    this.onZoom(this.fit, this.label());
    this.trackPage();
    window.clearTimeout(this.redrawT);
    this.redrawT = window.setTimeout(() => void this.pump(), 140);
  }

  /** Libera lo dibujado de una página que ya no está cerca de la vista. */
  private release(s: Slot): void {
    s.task?.cancel();
    if (s.canvas) { s.canvas.width = 0; s.canvas.remove(); s.canvas = null; }
    s.text?.remove();
    s.marks?.remove();
    s.text = s.marks = null;
    s.textDivs = [];
    s.drawnGen = s.textGen = -1;
  }

  /** Dibuja, de una en una y empezando por la más cercana, las páginas a la vista que lo necesiten. */
  private async pump(): Promise<void> {
    if (this.pumping) return;
    this.pumping = true;
    try {
      for (;;) {
        const here = this.page - 1;
        const todo = [...this.near]
          .filter((s) => s.drawnGen !== this.gen || s.drawnScale !== this.pxPerPt || s.textGen !== this.gen)
          .sort((a, b) => Math.abs(this.slots.indexOf(a) - here) - Math.abs(this.slots.indexOf(b) - here))[0];
        if (!todo || !this.doc) return;
        const gen = this.gen;
        try {
          await this.draw(todo);
        } catch (e) {
          // Cancelada (cambió el PDF o la página salió de la vista): el bucle decide de nuevo.
          // Cualquier otro fallo (página dañada): darla por hecha para no reintentar sin fin.
          if (gen === this.gen && (e as Error | null)?.name !== "RenderingCancelledException") {
            todo.drawnGen = todo.textGen = gen;
            todo.drawnScale = this.pxPerPt;
          }
        }
      }
    } finally {
      this.pumping = false;
    }
  }

  private async draw(s: Slot): Promise<void> {
    const gen = this.gen;
    const scale = this.pxPerPt;
    const i = this.slots.indexOf(s);
    const page = await this.doc!.getPage(i + 1);
    if (s.drawnGen !== gen || s.drawnScale !== scale) {
      let out = window.devicePixelRatio || 1;
      const css = s.w * scale * s.h * scale;
      if (css * out * out > MAX_CANVAS_PX) out = Math.sqrt(MAX_CANVAS_PX / css);
      const vp = page.getViewport({ scale: scale * out });
      const canvas = document.createElement("canvas");
      canvas.width = Math.floor(vp.width);
      canvas.height = Math.floor(vp.height);
      const task = page.render({ canvas, viewport: vp });
      s.task = task;
      try { await task.promise; } finally { if (s.task === task) s.task = null; }
      if (gen !== this.gen || !this.near.has(s)) { canvas.width = 0; return; }
      const old = s.canvas;
      if (old) {
        // Encima de la anterior, con un fundido; la vieja se quita al terminar.
        canvas.className = "fresh";
        old.after(canvas);
        window.setTimeout(() => { old.width = 0; old.remove(); }, 220);
      } else {
        s.el.prepend(canvas);
      }
      s.canvas = canvas;
      s.drawnGen = gen;
      s.drawnScale = scale;
    }
    if (s.textGen !== gen) {
      const content = await this.textOf(i);
      if (gen !== this.gen || !this.near.has(s)) return;
      const div = h("div", { class: "textLayer" });
      const layer = new pdfjs.TextLayer({ textContentSource: content, container: div, viewport: page.getViewport({ scale: 1 }) });
      s.el.append(div);
      try { await layer.render(); } catch (e) { div.remove(); throw e; }
      if (gen !== this.gen || !this.near.has(s)) { div.remove(); return; }
      s.text?.remove();
      s.text = div;
      s.textDivs = layer.textDivs;
      s.textGen = gen;
      this.paintMatches(i);
    }
  }

  /**
   * Marca en azul la zona del PDF. `live`: marca fija (modo «seguir el cursor»),
   * que solo desplaza la vista si la zona no está ya a la vista.
   */
  highlight(rect: PdfRect, live = false): void {
    const slot = this.slots[rect.page - 1];
    if (!slot) return;
    const page = slot.el;
    const k = page.clientWidth / slot.w;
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

  // ── Búsqueda ──

  /** Busca `query` en todo el PDF (sin distinguir mayúsculas ni tildes). `reveal`: ir a la primera coincidencia. */
  async find(query: string, reveal = true): Promise<void> {
    const gen = ++this.findGen;
    this.query = query;
    const q = foldQuery(query);
    if (q) await this.indexReady;
    if (gen !== this.findGen) return;
    const before = this.current;
    this.matches = [];
    if (q) {
      outer: for (let p = 0; p < this.index.length; p++) {
        const text = this.index[p].norm;
        for (let at = text.indexOf(q); at >= 0; at = text.indexOf(q, at + q.length)) {
          this.matches.push({ page: p, from: at, to: at + q.length - 1 });
          if (this.matches.length >= MAX_MATCHES) break outer;
        }
      }
    }
    if (!this.matches.length) this.current = -1;
    else if (reveal) {
      // La primera desde la página que se está viendo.
      const from = this.matches.findIndex((m) => m.page >= this.page - 1);
      this.current = from >= 0 ? from : 0;
    } else this.current = Math.min(Math.max(0, before), this.matches.length - 1);
    this.pendingReveal = -1;
    for (let i = 0; i < this.slots.length; i++) this.paintMatches(i);
    this.onFind(this.current + 1, this.matches.length);
    if (reveal && this.current >= 0) this.reveal(this.current);
  }

  /** Coincidencia siguiente (1) o anterior (−1). */
  findStep(dir: 1 | -1): void {
    const n = this.matches.length;
    if (!n) return;
    this.current = (this.current + dir + n) % n;
    this.el.querySelectorAll(".find-mark.sel").forEach((m) => m.classList.remove("sel"));
    this.el.querySelectorAll(`.find-mark[data-m="${this.current}"]`).forEach((m) => m.classList.add("sel"));
    this.onFind(this.current + 1, n);
    this.reveal(this.current);
  }

  clearFind(): void {
    void this.find("", false);
  }

  /** Dibuja los rectángulos de las coincidencias de una página (si tiene ya su capa de texto). */
  private paintMatches(i: number): void {
    const s = this.slots[i];
    s.marks?.remove();
    s.marks = null;
    const idx = this.index[i];
    if (!s.text || s.textGen !== this.gen || !idx || !this.matches.length) return;
    const box = s.el.getBoundingClientRect();
    if (!box.width || !box.height) return;
    const layer = h("div", { class: "find-layer" });
    const node = (k: number) => { const n = s.textDivs[k]?.firstChild; return n && n.nodeType === Node.TEXT_NODE ? (n as Text) : null; };
    for (let m = 0; m < this.matches.length; m++) {
      const match = this.matches[m];
      if (match.page !== i) continue;
      const a = node(idx.item[match.from]);
      const b = node(idx.item[match.to]);
      if (!a || !b) continue;
      const range = document.createRange();
      try {
        range.setStart(a, Math.min(idx.off[match.from], a.length));
        range.setEnd(b, Math.min(idx.off[match.to] + 1, b.length));
      } catch { continue; }
      for (const r of range.getClientRects()) {
        if (r.width < 0.5 || r.height < 0.5) continue;
        const mark = h("div", { class: m === this.current ? "find-mark sel" : "find-mark", "data-m": String(m) });
        // En porcentajes: siguen en su sitio al hacer zoom.
        Object.assign(mark.style, {
          left: `${(r.left - box.left) / box.width * 100}%`, top: `${(r.top - box.top) / box.height * 100}%`,
          width: `${r.width / box.width * 100}%`, height: `${r.height / box.height * 100}%`,
        });
        layer.append(mark);
      }
    }
    s.el.insertBefore(layer, s.text);
    s.marks = layer;
    if (this.pendingReveal >= 0 && this.matches[this.pendingReveal]?.page === i) this.reveal(this.pendingReveal);
  }

  /** Lleva la vista a una coincidencia (aproximadamente si su página aún no está dibujada; se afina al dibujarla). */
  private reveal(m: number): void {
    const match = this.matches[m];
    const s = match && this.slots[match.page];
    if (!s) return;
    const mark = s.marks?.querySelector<HTMLElement>(`.find-mark[data-m="${m}"]`);
    let y: number;
    if (mark) {
      this.pendingReveal = -1;
      y = s.el.offsetTop + mark.offsetTop + mark.offsetHeight / 2;
    } else {
      this.pendingReveal = m;
      const idx = this.index[match.page];
      y = s.el.offsetTop + (idx?.y[idx.item[match.from]] ?? 0) * s.el.offsetHeight;
    }
    const view0 = this.el.scrollTop, view1 = view0 + this.el.clientHeight;
    if (y < view0 + 60 || y > view1 - 60) this.el.scrollTo({ top: Math.max(0, y - this.el.clientHeight / 2) });
  }
}

/** − [Ajustar al ancho ▾] +  para la barra del visor. */
export function pdfZoomControl(view: PdfView): HTMLElement {
  const PRESETS: [string, string][] = [
    ["width", "Ajustar al ancho"], ["page", "Página completa"],
    ["0.5", "50 %"], ["0.75", "75 %"], ["1", "100 %"], ["1.25", "125 %"], ["1.5", "150 %"], ["2", "200 %"], ["3", "300 %"],
  ];
  // Opción extra para escalas que no están en la lista (p. ej. 130 % con Ctrl+rueda).
  const custom = h("option", { value: "custom", hidden: true }, "");
  const sel = h("select", { class: "zoom-select", title: "Zoom (también: Ctrl + rueda, pellizco, o Ctrl con + y −)", "aria-label": "Zoom" },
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
    h("button", { class: "icon-btn", title: "Alejar (Ctrl −)", "aria-label": "Alejar", onclick: () => view.setZoom(-0.1) }, icons.zoomOut()),
    sel,
    h("button", { class: "icon-btn", title: "Acercar (Ctrl +)", "aria-label": "Acercar", onclick: () => view.setZoom(0.1) }, icons.zoomIn()));
}

/**
 * Búsqueda en el PDF: un botón para la barra y una cajita flotante (va dentro de
 * un contenedor con `position: relative`, encima del PDF). Ctrl/Cmd+F la abre,
 * salvo cuando se está escribiendo en el editor de código (que tiene su propia búsqueda).
 */
export function pdfFindControl(view: PdfView): { button: HTMLElement; bar: HTMLElement; open: () => void } {
  const input = h("input", { class: "pdf-find-in", type: "search", placeholder: "Buscar en el PDF", "aria-label": "Buscar en el PDF", spellcheck: "false", autocomplete: "off" }) as HTMLInputElement;
  const count = h("span", { class: "pdf-find-count" });
  const bar = h("div", { class: "pdf-find", hidden: true, role: "search" },
    icons.search(), input, count,
    h("button", { class: "icon-btn", title: "Anterior (Mayús+Enter)", "aria-label": "Coincidencia anterior", onclick: () => view.findStep(-1) }, icons.up()),
    h("button", { class: "icon-btn", title: "Siguiente (Enter)", "aria-label": "Coincidencia siguiente", onclick: () => view.findStep(1) }, icons.down()),
    h("button", { class: "icon-btn", title: "Cerrar (Esc)", "aria-label": "Cerrar la búsqueda", onclick: () => close() }, icons.x()));
  const button = h("button", { class: "btn ghost", title: "Buscar en el PDF (Ctrl+F)", "aria-label": "Buscar en el PDF", onclick: () => (bar.hidden ? open() : close()) }, icons.search());

  const open = () => {
    bar.hidden = false;
    button.classList.add("on");
    input.focus();
    input.select();
    if (input.value) void view.find(input.value);
  };
  const close = () => {
    bar.hidden = true;
    button.classList.remove("on");
    view.clearFind();
  };
  view.onFind = (current, total) => {
    count.textContent = input.value.trim() ? (total ? `${current} / ${total}` : "Sin resultados") : "";
    bar.classList.toggle("none", !!input.value.trim() && total === 0);
  };
  let t: number | undefined;
  input.addEventListener("input", () => {
    window.clearTimeout(t);
    t = window.setTimeout(() => void view.find(input.value), 140);
  });
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") { e.preventDefault(); view.findStep(e.shiftKey ? -1 : 1); }
    else if (e.key === "Escape") { e.preventDefault(); close(); }
  });
  window.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== "f" || !view.el.isConnected) return;
    if ((document.activeElement as HTMLElement | null)?.closest(".cm-editor, dialog")) return;
    e.preventDefault();
    open();
  });
  return { button, bar, open };
}
