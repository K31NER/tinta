// Biblioteca en la portada: papers en cuadrícula, filtro por tema, añadir y editar.
import { addPaper, appInfo, deletePaper, editPaper, listPapers, paperPdfUrl, savePaper, type Paper, type PaperFields } from "../api";
import { h } from "../dom";
import { icons } from "../icons";
import { askConfirm, contextMenu } from "../ui";

const remember = (k: string, v: string) => { try { localStorage.setItem(k, v); } catch { /* nada */ } };
const recall = (k: string) => { try { return localStorage.getItem(k); } catch { return null; } };

/** URL abrible: solo http(s). */
export const safeUrl = (u: string | null): string | null => {
  if (!u) return null;
  try { const p = new URL(u); return p.protocol === "http:" || p.protocol === "https:" ? p.href : null; } catch { return null; }
};

export const paperHref = (id: string) => `/biblioteca/${encodeURIComponent(id)}`;

/** «Traducido», «Traduciendo 45 %»… o null. */
export function badgeText(p: Paper): string | null {
  const t = p.translation;
  if (t.state === "translated") return "Traducido";
  if (t.state === "running") return t.total ? `Traduciendo ${Math.floor((t.done / t.total) * 100)} %` : "Traduciendo…";
  if (t.state === "error") return "Traducción sin terminar";
  return null;
}

let desktopP: Promise<boolean> | null = null;
/** Descarga el original o la traducción. En la app de escritorio se guarda en
 *  Descargas (la descarga del WebView falla en macOS). */
export async function downloadPaper(p: Paper, which: "original" | "traducido"): Promise<void> {
  desktopP ??= appInfo().then((i) => i.desktop, () => false);
  if (await desktopP) {
    await savePaper(p.id, which);
    return;
  }
  const a = h("a", { href: paperPdfUrl(p.id, which), download: `${p.title}${which === "traducido" ? " (español)" : ""}.pdf` });
  document.body.append(a);
  a.click();
  a.remove();
}

/** Título que trae el propio PDF en sus metadatos (si lo trae). */
async function pdfTitle(file: File): Promise<string> {
  try {
    const pdfjs = await import("pdfjs-dist");
    pdfjs.GlobalWorkerOptions.workerSrc = "/assets/pdf.worker.js";
    const task = pdfjs.getDocument({ data: new Uint8Array(await file.arrayBuffer()) });
    try {
      const meta = await (await task.promise).getMetadata();
      const t = (meta.info as { Title?: unknown }).Title;
      return typeof t === "string" ? t.trim() : "";
    } finally {
      await task.destroy();
    }
  } catch {
    return "";
  }
}

/** Diálogo «Añadir paper» (con PDF) o «Editar datos» (sin PDF). `submit` devuelve un
 *  mensaje de error (el diálogo sigue abierto) o null si todo fue bien. */
export function askPaper(opts: { paper?: Paper; topics: string[]; submit: (f: PaperFields, pdf: File | null) => Promise<string | null> }): Promise<boolean> {
  return new Promise((resolve) => {
    const p = opts.paper;
    let file: File | null = null;
    const field = (attrs: Record<string, string>) => h("input", { class: "field", autocomplete: "off", spellcheck: "false", ...attrs }) as HTMLInputElement;
    const title = field({ value: p?.title ?? "", placeholder: "Attention Is All You Need", maxlength: "300" });
    const listId = `lib-topics-${Math.random().toString(36).slice(2)}`;
    const topic = field({ value: p?.topic ?? "", placeholder: "IA, Sistemas, Redes…", list: listId, maxlength: "60" });
    const url = field({ value: p?.url ?? "", placeholder: "https://arxiv.org/abs/…", type: "url" });
    const cite = h("textarea", { class: "field lib-cite-in", rows: "3", placeholder: "@article{…} o la cita en el formato que uses", spellcheck: "false" }, p?.cite ?? "") as HTMLTextAreaElement;
    const msg = h("p", { class: "error-msg", role: "alert" });
    const fileInput = h("input", { type: "file", accept: "application/pdf,.pdf", hidden: true }) as HTMLInputElement;
    const fileName = h("span", { class: "lib-drop-name" }, "Elige el PDF o arrástralo aquí");
    const drop = h("button", { type: "button", class: "lib-drop", onclick: () => fileInput.click() }, icons.upload(), fileName);
    const setFile = async (f: File | undefined) => {
      if (!f) return;
      if (!/\.pdf$/i.test(f.name) && f.type !== "application/pdf") { msg.textContent = "El archivo tiene que ser un PDF."; return; }
      file = f;
      msg.textContent = "";
      fileName.textContent = f.name;
      drop.classList.add("has-file");
      if (!title.value.trim()) {
        const t = await pdfTitle(f);
        if (t && !title.value.trim()) title.value = t;
      }
    };
    fileInput.addEventListener("change", () => void setFile(fileInput.files?.[0]));
    drop.addEventListener("dragover", (e) => { e.preventDefault(); drop.classList.add("over"); });
    drop.addEventListener("dragleave", () => drop.classList.remove("over"));
    drop.addEventListener("drop", (e) => { e.preventDefault(); drop.classList.remove("over"); void setFile(e.dataTransfer?.files[0]); });

    const okBtn = h("button", { type: "submit", class: "btn primary" }, p ? "Guardar" : "Añadir") as HTMLButtonElement;
    let done = false;
    const finish = (v: boolean) => {
      if (done) return;
      done = true;
      dlg.close();
      dlg.remove();
      resolve(v);
    };
    const send = async (e: Event) => {
      e.preventDefault();
      if (!p && !file) { msg.textContent = "Falta el PDF."; drop.focus(); return; }
      if (!title.value.trim()) { msg.textContent = "Falta el título."; title.focus(); return; }
      if (!topic.value.trim()) { msg.textContent = "Falta el tema."; topic.focus(); return; }
      okBtn.disabled = true;
      msg.textContent = "";
      const err = await opts.submit({ title: title.value, topic: topic.value, url: url.value, cite: cite.value }, file);
      okBtn.disabled = false;
      if (err) msg.textContent = err; else finish(true);
    };
    const dlg = h("dialog", { class: "modal lib-dialog" },
      h("form", { onsubmit: (e: Event) => void send(e) },
        h("h2", {}, p ? "Editar datos del paper" : "Añadir paper"),
        p ? null : drop, fileInput,
        h("label", { class: "field-label" }, "Título", title),
        h("label", { class: "field-label" }, "Tema", topic),
        h("datalist", { id: listId }, ...opts.topics.map((t) => h("option", { value: t }))),
        h("label", { class: "field-label" }, h("span", {}, "URL ", h("span", { class: "muted" }, "(opcional)")), url),
        h("label", { class: "field-label" }, h("span", {}, "Cita ", h("span", { class: "muted" }, "(opcional)")), cite),
        msg,
        h("div", { class: "modal-actions" },
          h("button", { type: "button", class: "btn", onclick: () => finish(false) }, "Cancelar"),
          okBtn)));
    dlg.addEventListener("cancel", (e) => { e.preventDefault(); finish(false); });
    document.body.append(dlg);
    dlg.showModal();
    (p ? title : drop).focus();
  });
}

/** Miniatura de la primera página; se carga cuando la tarjeta entra en pantalla. */
const thumbObserver = new IntersectionObserver((entries) => {
  for (const e of entries) {
    if (!e.isIntersecting) continue;
    thumbObserver.unobserve(e.target);
    const el = e.target as HTMLElement;
    void import("../thumb").then(({ paperThumb }) => paperThumb(el.dataset.id!)).then((url) => {
      if (!url) return;
      el.replaceChildren(h("img", { src: url, alt: "", draggable: "false" }));
      el.classList.add("has-img");
    }).catch(() => {});
  }
}, { rootMargin: "200px" });

/** Panel de la biblioteca para la portada. */
export function libraryPane(onChange: () => void) {
  let papers: Paper[] = [];
  let topic = recall("tinta.libTopic") ?? "";
  let poll: number | undefined;
  const err = h("div", { class: "error-msg" });

  const topics = () => [...new Set(papers.map((p) => p.topic))].sort((a, b) => a.localeCompare(b, "es", { sensitivity: "base" }));

  const reload = async () => {
    papers = await listPapers();
    window.clearTimeout(poll);
    // Mientras se traduce algo, el distintivo se actualiza solo.
    if (papers.some((p) => p.translation.state === "running")) poll = window.setTimeout(() => void reload().then(onChange, () => {}), 2500);
  };

  const add = async () => {
    await askPaper({
      topics: topics(),
      submit: async (f, pdf) => {
        try { const p = await addPaper(f, pdf!); location.href = paperHref(p.id); return null; } catch (e) { return (e as Error).message; }
      },
    });
  };
  const edit = async (p: Paper) => {
    const ok = await askPaper({
      paper: p, topics: topics(),
      submit: async (f) => { try { await editPaper(p.id, f); return null; } catch (e) { return (e as Error).message; } },
    });
    if (ok) { await reload(); onChange(); }
  };
  const remove = async (p: Paper) => {
    const ok = await askConfirm(`¿Borrar «${p.title}»?`, "Se borran de Tinta el PDF original, su traducción y sus datos. No se puede deshacer.", "Borrar", true);
    if (!ok) return;
    err.textContent = "";
    try { await deletePaper(p.id); await reload(); onChange(); } catch (e) { err.textContent = (e as Error).message; }
  };
  const download = (p: Paper, which: "original" | "traducido") => {
    err.textContent = "";
    downloadPaper(p, which).catch((e) => { err.textContent = (e as Error).message; });
  };
  const menu = (p: Paper, x: number, y: number) => {
    const t = p.translation.state;
    contextMenu(x, y, [
      { label: "Abrir", icon: icons.file(), run: () => { location.href = paperHref(p.id); } },
      { label: "Editar datos", icon: icons.pencil(), run: () => void edit(p) },
      t === "running" ? { label: "Ver la traducción en curso", icon: icons.book(), run: () => { location.href = paperHref(p.id); } }
        : { label: t === "translated" ? "Volver a traducir" : "Traducir al español", icon: icons.book(), run: () => { location.href = `${paperHref(p.id)}?traducir=${t === "translated" ? "otra-vez" : "1"}`; } },
      "sep",
      { label: "Descargar original", icon: icons.download(), run: () => download(p, "original") },
      ...(t === "translated" ? [{ label: "Descargar traducción", icon: icons.download(), run: () => download(p, "traducido") }] : []),
      "sep",
      { label: "Borrar", icon: icons.trash(), danger: true, run: () => void remove(p) },
    ]);
  };

  const card = (p: Paper) => {
    const thumb = h("div", { class: "hs-thumb", "data-id": p.id },
      h("div", { class: "paper", "aria-hidden": "true" }, h("i", { class: "l t" }), h("i", { class: "l" }), h("i", { class: "l" }), h("i", { class: "l s" })));
    thumbObserver.observe(thumb);
    const badge = badgeText(p);
    const li = h("li", { class: "hs-card lib-card" },
      h("a", { href: paperHref(p.id), title: p.title },
        h("div", { class: "hs-thumb-wrap" }, thumb),
        h("div", { class: "lib-card-title" }, p.title),
        h("div", { class: "lib-card-meta" },
          h("span", { class: "lib-chip" }, p.topic),
          badge ? h("span", { class: `lib-badge ${p.translation.state}` }, badge) : null)),
      h("button", {
        class: "hs-more", title: "Más acciones", "aria-label": `Más acciones de ${p.title}`,
        onclick: (e: Event) => { e.preventDefault(); e.stopPropagation(); const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); menu(p, r.left, r.bottom + 4); },
      }, icons.more()));
    li.addEventListener("contextmenu", (e) => { e.preventDefault(); menu(p, e.clientX, e.clientY); });
    return li;
  };

  const draw = (content: HTMLElement, query: string) => {
    const ts = topics();
    if (topic && !ts.includes(topic)) topic = "";
    if (!papers.length) {
      content.replaceChildren(err, h("div", { class: "empty" },
        h("strong", {}, "Tu biblioteca está vacía"),
        h("span", {}, "Guarda aquí los papers que te interesan con «Añadir paper». Puedes traducirlos al español y leerlos al lado del original.")));
      return;
    }
    const q = query.trim().toLowerCase();
    const list = papers.filter((p) => (!topic || p.topic === topic) && (!q || p.title.toLowerCase().includes(q)));
    const chip = (label: string, value: string) => h("button", {
      class: `lib-topic${topic === value ? " on" : ""}`, "aria-pressed": String(topic === value),
      onclick: () => { topic = value; remember("tinta.libTopic", value); draw(content, query); },
    }, label);
    content.replaceChildren(
      err,
      h("div", { class: "lib-topics", role: "group", "aria-label": "Filtrar por tema" }, chip("Todos", ""), ...ts.map((t) => chip(t, t))),
      list.length ? h("ul", { class: "hs-grid" }, ...list.map(card))
        : h("div", { class: "empty" }, h("strong", {}, "Sin resultados"), h("span", {}, "Ningún paper coincide con la búsqueda o el tema elegido.")),
    );
  };

  return {
    addButton: h("button", { class: "btn primary", onclick: () => void add() }, icons.plus(), "Añadir paper"),
    reload,
    draw,
    count: () => papers.length,
    stop: () => window.clearTimeout(poll),
  };
}
