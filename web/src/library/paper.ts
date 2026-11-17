// Vista de un paper: original y traducción lado a lado (o solo uno), con la
// traducción al español. `/biblioteca/<id>/traduccion` muestra solo la traducción
// (para otra ventana o pantalla).
import {
  downloadTranslator, editPaper, fetchPaperPdf, getPaper, getTranslation, listPapers, putTranslatedPdf, startTranslation, translatorStatus,
  type Paper,
} from "../api";
import { h } from "../dom";
import { icons } from "../icons";
import { PdfView, pdfFindControl, pdfZoomControl } from "../pdf";
import { askConfirm, contextMenu } from "../ui";
import { askPaper, downloadPaper, safeUrl } from "./home";
import type { Block } from "./extract";

type Mode = "original" | "side" | "translated";
const remember = (k: string, v: string) => { try { localStorage.setItem(k, v); } catch { /* nada */ } };
const recall = (k: string) => { try { return localStorage.getItem(k); } catch { return null; } };
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const MB = (b: number) => Math.round(b / 1e6);

/** Muestra un texto (la cita) con un botón Copiar. */
function showCite(cite: string): void {
  const copy = h("button", { class: "btn primary", type: "button" }, icons.copy(), "Copiar");
  const dlg = h("dialog", { class: "modal small-modal lib-cite" },
    h("h2", {}, "Cita"),
    h("pre", { class: "lib-cite-text" }, cite),
    h("div", { class: "modal-actions" }, h("button", { class: "btn", type: "button", onclick: () => { dlg.close(); dlg.remove(); } }, "Cerrar"), copy));
  copy.addEventListener("click", () => {
    void navigator.clipboard.writeText(cite).then(() => { copy.lastChild!.textContent = "Copiada"; }, () => { copy.lastChild!.textContent = "No se pudo copiar"; });
  });
  dlg.addEventListener("close", () => dlg.remove());
  document.body.append(dlg);
  dlg.showModal();
}

/** Desplazamiento sincronizado: manda el panel sobre el que está el puntero. */
function syncScroll(a: PdfView, b: PdfView): void {
  let lead: HTMLElement = a.el;
  for (const v of [a, b]) {
    v.el.addEventListener("pointerenter", () => { lead = v.el; });
    v.el.addEventListener("focusin", () => { lead = v.el; });
    v.el.addEventListener("scroll", () => {
      if (lead !== v.el) return;
      const other = v === a ? b.el : a.el;
      if (other.offsetParent === null) return;
      const max = v.el.scrollHeight - v.el.clientHeight;
      other.scrollTop = max > 0 ? (v.el.scrollTop / max) * (other.scrollHeight - other.clientHeight) : 0;
      other.scrollLeft = v.el.scrollLeft;
    }, { passive: true });
  }
}

/** Solo la traducción, para otra ventana. */
async function renderAlone(root: HTMLElement, p: Paper): Promise<void> {
  document.title = `${p.title} · Traducción`;
  document.body.classList.add("viewer-body");
  const view = new PdfView();
  view.showMessage("Cargando…");
  const finder = pdfFindControl(view);
  root.replaceChildren(h("div", { class: "viewer" },
    h("header", { class: "viewer-bar" },
      h("span", { class: "project-name" }, p.title), h("span", { class: "muted lib-alone-tag" }, "· Traducción"),
      h("span", { class: "spacer" }),
      pdfZoomControl(view), finder.button),
    h("div", { class: "pdf-stage" }, view.el, finder.bar)));
  for (;;) {
    const data = await fetchPaperPdf(p.id, "traducido").catch(() => null);
    if (data) { await view.show(data); return; }
    view.showMessage("Aún no hay traducción. Se mostrará aquí en cuanto termine.");
    await sleep(4000);
  }
}

export async function renderPaper(root: HTMLElement, id: string, alone: boolean): Promise<void> {
  let paper: Paper;
  try {
    paper = await getPaper(id);
  } catch (e) {
    root.replaceChildren(h("div", { class: "empty lib-missing" }, h("strong", {}, (e as Error).message), h("a", { href: "/?biblioteca" }, "Volver a la biblioteca")));
    return;
  }
  if (alone) return renderAlone(root, paper);
  document.title = `${paper.title} · Biblioteca`;

  const left = new PdfView();
  const right = new PdfView();
  left.showMessage("Cargando…");
  right.showMessage("Aún no hay traducción.");
  syncScroll(left, right);
  const zoom = pdfZoomControl(left);
  // El zoom de la barra se aplica a los dos PDF (mismas páginas, misma escala).
  const onLeftZoom = left.onZoom;
  left.onZoom = (fit, label) => { onLeftZoom(fit, label); right.setFit(fit); };
  const finder = pdfFindControl(left);

  let mode: Mode = (recall("tinta.libMode") as Mode | null) ?? "side";
  let original: ArrayBuffer | null = null;
  let translated: ArrayBuffer | null = null;
  let blocksP: Promise<Block[]> | null = null;
  let busy = false;
  const blocks = () => (blocksP ??= import("./extract").then(({ extractBlocks }) => extractBlocks(original!)));

  // ── Barra ──
  const titleEl = h("h1", { class: "lib-title" });
  const meta = h("span", { class: "lib-meta" });
  const drawMeta = () => {
    titleEl.textContent = paper.title;
    titleEl.title = paper.title;
    const url = safeUrl(paper.url);
    meta.replaceChildren(...[
      h("span", { class: "lib-chip" }, paper.topic),
      url ? h("a", { class: "btn ghost", href: url, target: "_blank", rel: "noopener noreferrer", title: url }, icons.link(), "Enlace") : null,
      paper.cite ? h("button", { class: "btn ghost", title: "Ver y copiar la cita", onclick: () => showCite(paper.cite!) }, icons.quote(), "Cita") : null].filter((x): x is HTMLElement => x !== null));
  };
  const seg = h("div", { class: "seg lib-modes", role: "group", "aria-label": "Qué mostrar" });
  const status = h("div", { class: "lib-status", role: "status" });
  const translateBtn = h("button", { class: "btn primary", onclick: () => void translate(false) }, icons.book(), "Traducir al español");
  const apart = h("button", {
    class: "btn", title: "Abrir solo la traducción en otra ventana (para otra pantalla)",
    onclick: () => { window.open(`/biblioteca/${encodeURIComponent(id)}/traduccion`, `tinta-traduccion-${id}`, "popup,width=900,height=1000"); },
  }, icons.external(), "Aparte");
  const more = h("button", {
    class: "btn ghost", title: "Más acciones", "aria-label": "Más acciones",
    onclick: (e: Event) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); menu(r.left, r.bottom + 4); },
  }, icons.more());

  const panes = h("div", { class: "lib-panes" },
    h("div", { class: "pdf-stage lib-pane-left" }, left.el, finder.bar),
    h("div", { class: "pdf-stage lib-pane-right" }, right.el));

  const drawMode = () => {
    const has = translated !== null;
    const m: Mode = has ? mode : "original";
    panes.dataset.mode = m;
    seg.hidden = !has;
    apart.hidden = !has;
    translateBtn.hidden = has || busy || paper.translation.state === "running";
    seg.replaceChildren(...([["original", "Original"], ["side", "Lado a lado"], ["translated", "Traducción"]] as [Mode, string][]).map(([k, label]) =>
      h("button", { class: m === k ? "on" : "", "aria-pressed": String(m === k), onclick: () => { mode = k; remember("tinta.libMode", k); drawMode(); } }, label)));
  };

  const setStatus = (text: string, progress: number | null = null, action?: HTMLElement) => {
    status.replaceChildren(...[
      text ? h("span", {}, text) : null,
      progress === null ? null : h("progress", { max: "100", value: String(Math.round(progress * 100)) }),
      action ?? null].filter((x): x is HTMLElement => x !== null));
  };

  const menu = (x: number, y: number) => {
    const t = paper.translation.state;
    contextMenu(x, y, [
      { label: "Editar datos", icon: icons.pencil(), run: () => void edit() },
      ...(translated && !busy && t !== "running" ? [{ label: "Volver a traducir", icon: icons.book(), run: () => void retranslate() }] : []),
      "sep",
      { label: "Descargar original", icon: icons.download(), run: () => void downloadPaper(paper, "original").catch((e) => setStatus((e as Error).message)) },
      ...(translated ? [{ label: "Descargar traducción", icon: icons.download(), run: () => void downloadPaper(paper, "traducido").catch((e) => setStatus((e as Error).message)) }] : []),
    ]);
  };

  const edit = async () => {
    const topics = await listPapers().then((ps) => [...new Set(ps.map((x) => x.topic))], () => []);
    await askPaper({
      paper, topics,
      submit: async (f) => { try { paper = await editPaper(id, f); drawMeta(); document.title = `${paper.title} · Biblioteca`; return null; } catch (e) { return (e as Error).message; } },
    });
  };

  // ── Traducción ──

  /** Descarga el modelo si falta (pregunta antes). false si se cancela o falla. */
  const ensureModel = async (): Promise<boolean> => {
    let st = await translatorStatus();
    if (st.installed) return true;
    if (!st.downloading) {
      const ok = await askConfirm("Descargar el traductor",
        `Para traducir, Tinta descarga una sola vez el modelo de traducción (${MB(st.bytes)} MB). Traduce en tu equipo: el texto del paper no sale de tu ordenador. Modelo opus-mt-tc-big-en-es, de Helsinki-NLP (licencia CC-BY-4.0).`,
        `Descargar (${MB(st.bytes)} MB)`);
      if (!ok) return false;
      st = await downloadTranslator();
    }
    while (!st.installed) {
      if (!st.downloading && st.error) { setStatus(st.error, null, h("button", { class: "btn", onclick: () => void translate(false) }, "Reintentar")); return false; }
      setStatus(`Descargando el traductor… ${MB(st.done)} de ${MB(st.total || st.bytes)} MB`, st.total ? st.done / st.total : 0);
      await sleep(700);
      st = await translatorStatus();
    }
    return true;
  };

  /** Espera a que termine el trabajo del servidor y compone el PDF traducido. */
  const follow = async () => {
    for (;;) {
      paper = await getPaper(id);
      const t = paper.translation;
      if (t.state === "running") {
        setStatus(t.total ? `Traduciendo… ${t.done} de ${t.total} frases` : "Traduciendo…", t.total ? t.done / t.total : 0);
        await sleep(1500);
        continue;
      }
      if (t.state === "error") {
        setStatus(`La traducción se cortó: ${t.error ?? "error desconocido"}`, null, h("button", { class: "btn", onclick: () => void translate(false) }, "Seguir donde se quedó"));
        return;
      }
      if (t.state === "translated") await compose();
      return;
    }
  };

  const compose = async () => {
    setStatus("Componiendo el PDF traducido…", null);
    const [tr, bs, { composeTranslated }] = await Promise.all([getTranslation(id), blocks(), import("./compose")]);
    const pdf = await composeTranslated(original!, bs, tr.blocks);
    await putTranslatedPdf(id, pdf);
    translated = pdf.buffer.slice(pdf.byteOffset, pdf.byteOffset + pdf.byteLength) as ArrayBuffer;
    await right.show(translated);
    if (mode === "original") mode = "side";
    setStatus("");
    drawMode();
  };

  const translate = async (restart: boolean) => {
    if (busy || !original) return;
    busy = true;
    drawMode();
    try {
      setStatus("Preparando…", null);
      if (!(await ensureModel())) return;
      setStatus("Leyendo el texto del PDF…", null);
      const bs = await blocks();
      if (!bs.length) { setStatus("Este PDF no tiene texto seleccionable (¿es un escaneo?), así que no se puede traducir."); return; }
      await startTranslation(id, bs.filter((b) => b.translate).map((b) => ({ id: b.id, text: b.text })), restart);
      await follow();
    } catch (e) {
      setStatus((e as Error).message, null, h("button", { class: "btn", onclick: () => void translate(false) }, "Reintentar"));
    } finally {
      busy = false;
      drawMode();
    }
  };

  const retranslate = async () => {
    const ok = await askConfirm("¿Volver a traducir?", "Se borra la traducción actual y se traduce de nuevo todo el paper. Tarda unos minutos.", "Volver a traducir");
    if (!ok) return;
    translated = null;
    right.showMessage("Traduciendo…");
    drawMode();
    await translate(true);
  };

  // ── Montaje ──
  drawMeta();
  drawMode();
  root.replaceChildren(h("div", { class: "lib-view" },
    h("header", { class: "lib-bar" },
      h("a", { class: "btn ghost lib-back", href: "/?biblioteca", title: "Volver a la biblioteca" }, icons.prev(), "Biblioteca"),
      titleEl, meta,
      h("span", { class: "spacer" }),
      status, translateBtn, seg, zoom, finder.button, apart, more),
    panes));

  try {
    original = await fetchPaperPdf(id, "original");
    if (!original) throw new Error("No se encontró el PDF de este paper.");
    await left.show(original);
    translated = await fetchPaperPdf(id, "traducido");
    if (translated) await right.show(translated);
  } catch (e) {
    left.showMessage((e as Error).message);
    return;
  }
  drawMode();

  const ask = new URLSearchParams(location.search).get("traducir");
  if (ask) history.replaceState(null, "", location.pathname);
  const t = paper.translation.state;
  if (t === "running") {
    busy = true;
    drawMode();
    await follow().catch((e) => setStatus((e as Error).message));
    busy = false;
    drawMode();
  } else if (t === "translated" && !translated) {
    // Terminó, pero se cerró antes de guardar el PDF: se compone ahora.
    await compose().catch((e) => setStatus((e as Error).message));
  } else if (ask === "otra-vez" && translated) {
    await retranslate();
  } else if (ask && !translated) {
    await translate(false);
  } else if (t === "error") {
    setStatus(`La traducción se cortó: ${paper.translation.error ?? ""}`, null, h("button", { class: "btn", onclick: () => void translate(false) }, "Seguir donde se quedó"));
  }
}
