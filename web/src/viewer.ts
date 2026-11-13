// Visor del PDF en una ventana aparte: lectura continua o modo presentación
// (una página a pantalla completa). Se actualiza solo cada vez que se compila.
import * as pdfjs from "pdfjs-dist";
import { appInfo, fetchPdf, saveToDownloads } from "./api";
import { projectEvents } from "./collab";
import { h } from "./dom";
import { icons } from "./icons";
import { PdfView, pdfFindControl, pdfZoomControl } from "./pdf";

export async function renderViewer(root: HTMLElement, project: string): Promise<void> {
  document.title = `${project} · PDF`;
  document.body.classList.add("viewer-body");
  const enc = encodeURIComponent(project);

  const continuous = new PdfView();
  const finder = pdfFindControl(continuous);
  const stage = h("div", { class: "pdf-stage" }, continuous.el, finder.bar);
  // App de escritorio: guardar directamente en Descargas (la descarga del WebView fallaba en macOS).
  let desktop = false;
  void appInfo().then((i) => { desktop = i.desktop; }, () => {});
  const download = h("a", { class: "btn ghost", href: `/api/projects/${enc}/pdf?download=true`, download: `${project}.pdf`, title: "Descargar PDF" }, icons.download());
  download.addEventListener("click", (e) => {
    if (!desktop) return;
    e.preventDefault();
    download.title = "Guardando en Descargas…";
    saveToDownloads(project, "pdf").then(
      (r) => { download.title = `Guardado en Descargas: ${r.name}`; },
      (err) => { download.title = "Descargar PDF"; window.alert((err as Error).message); });
  });
  const slide = h("div", { class: "slide-stage", hidden: true });
  const canvas = h("canvas");
  slide.append(canvas);

  const counter = h("span", { class: "viewer-counter" });
  const modeBtn = h("button", { class: "btn", title: "Modo presentación: una página a pantalla completa (P)" }, icons.present(), "Presentación");
  const bar = h("header", { class: "viewer-bar" },
    h("span", { class: "project-name" }, project),
    h("span", { class: "spacer" }),
    h("button", { class: "btn ghost", title: "Página anterior (←)", onclick: () => go(-1) }, icons.prev()),
    counter,
    h("button", { class: "btn ghost", title: "Página siguiente (→, espacio)", onclick: () => go(1) }, icons.next()),
    h("span", { class: "spacer" }),
    pdfZoomControl(continuous),
    finder.button,
    modeBtn,
    h("button", { class: "btn ghost", title: "Pantalla completa (F)", onclick: () => void toggleFullscreen() }, icons.fullscreen()),
    download,
  );
  root.replaceChildren(h("div", { class: "viewer" }, bar, stage, slide));

  let data: ArrayBuffer | null = null;
  let doc: pdfjs.PDFDocumentProxy | null = null;
  let page = 1;
  let presenting = false;
  let drawGen = 0;

  const pages = () => doc?.numPages ?? 0;
  const updateCounter = () => { counter.textContent = pages() ? `${page} / ${pages()}` : "—"; };

  /** Dibuja la página actual ajustada a la pantalla (modo presentación). */
  const drawSlide = async () => {
    if (!doc || !presenting) return;
    const gen = ++drawGen;
    const p = await doc.getPage(page);
    const base = p.getViewport({ scale: 1 });
    const pad = document.fullscreenElement ? 0 : 24;
    const scale = Math.min((slide.clientWidth - pad) / base.width, (slide.clientHeight - pad) / base.height);
    const dpr = window.devicePixelRatio || 1;
    const vp = p.getViewport({ scale: scale * dpr });
    const off = document.createElement("canvas");
    off.width = Math.floor(vp.width);
    off.height = Math.floor(vp.height);
    await p.render({ canvas: off, viewport: vp }).promise;
    if (gen !== drawGen) return;
    canvas.width = off.width;
    canvas.height = off.height;
    canvas.style.width = `${Math.floor(vp.width / dpr)}px`;
    canvas.style.height = `${Math.floor(vp.height / dpr)}px`;
    canvas.getContext("2d")!.drawImage(off, 0, 0);
  };

  /** Página visible en modo continuo (la que ocupa el centro de la vista). */
  const visiblePage = () => {
    const mid = continuous.el.scrollTop + continuous.el.clientHeight / 3;
    let n = 1;
    for (const el of continuous.el.querySelectorAll<HTMLElement>(".pdf-page")) if (el.offsetTop <= mid) n = Number(el.dataset.page);
    return n;
  };
  const scrollToPage = (n: number) => {
    const el = continuous.el.querySelector<HTMLElement>(`.pdf-page[data-page="${n}"]`);
    if (el) continuous.el.scrollTo({ top: el.offsetTop - 16 });
  };
  continuous.el.addEventListener("scroll", () => { if (!presenting) { page = visiblePage(); updateCounter(); } });

  const go = (delta: number) => {
    if (!pages()) return;
    page = Math.min(pages(), Math.max(1, (presenting ? page : visiblePage()) + delta));
    updateCounter();
    if (presenting) void drawSlide(); else scrollToPage(page);
  };

  const setPresenting = (on: boolean) => {
    presenting = on;
    if (!on) page = Math.min(page, pages() || 1);
    document.body.classList.toggle("presenting", on);
    // La página que se estaba leyendo (antes de ocultar la lectura continua).
    if (on) page = continuous.currentPage || 1;
    slide.hidden = !on;
    stage.hidden = on;
    modeBtn.classList.toggle("on", on);
    modeBtn.lastChild!.textContent = on ? "Lectura" : "Presentación";
    modeBtn.title = on ? "Volver a lectura continua (P)" : "Modo presentación: una página a pantalla completa (P)";
    if (on) void drawSlide(); else requestAnimationFrame(() => scrollToPage(page));
    updateCounter();
  };
  modeBtn.addEventListener("click", () => setPresenting(!presenting));

  const toggleFullscreen = async () => {
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
    } catch { /* algunos navegadores lo bloquean; no pasa nada */ }
  };

  // Clic en la mitad derecha avanza, en la izquierda retrocede (como un proyector).
  slide.addEventListener("click", (e) => go(e.clientX > slide.clientWidth / 2 ? 1 : -1));
  window.addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const k = e.key;
    if (k === "ArrowRight" || k === "PageDown" || (k === " " && presenting) || k === "ArrowDown" && presenting) { e.preventDefault(); go(1); }
    else if (k === "ArrowLeft" || k === "PageUp" || k === "ArrowUp" && presenting) { e.preventDefault(); go(-1); }
    else if (k === "Home") { e.preventDefault(); go(-1e6); }
    else if (k === "End") { e.preventDefault(); go(1e6); }
    else if (k === "f" || k === "F") void toggleFullscreen();
    else if (k === "p" || k === "P") setPresenting(!presenting);
    else if (k === "Escape" && presenting && !document.fullscreenElement) setPresenting(false);
  });
  let resizeT: number | undefined;
  new ResizeObserver(() => { clearTimeout(resizeT); resizeT = window.setTimeout(() => void drawSlide(), 120); }).observe(slide);

  const load = async () => {
    const next = await fetchPdf(project).catch(() => null);
    if (!next) { continuous.showMessage("Todavía no hay PDF: compila el proyecto en el editor."); updateCounter(); return; }
    data = next;
    const old = doc;
    doc = await pdfjs.getDocument({ data: new Uint8Array(data.slice(0)) }).promise;
    void old?.loadingTask.destroy();
    page = Math.min(page, doc.numPages);
    await continuous.show(data);
    if (presenting) await drawSlide(); else scrollToPage(page);
    updateCounter();
  };

  // Avisar al editor de que el PDF está aquí (para que oculte su vista previa).
  try {
    const chan = new BroadcastChannel(`tinta-vista:${project}`);
    const hello = () => chan.postMessage({ type: "viewer-open" });
    chan.onmessage = (e: MessageEvent) => { if (e.data?.type === "ping") hello(); };
    hello();
    window.setInterval(hello, 2000);
    window.addEventListener("pagehide", () => chan.postMessage({ type: "viewer-closed" }));
  } catch { /* sin BroadcastChannel */ }

  projectEvents(project, (ev) => {
    if (ev.type === "compiled" && ev.result?.ok) void load();
  }, () => {});
  await load();
}
