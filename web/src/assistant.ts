// Asistente de IA en el editor: un colaborador más que lee el documento abierto
// y lo cambia (título, resumen, tablas, figuras…) con bloques «buscar → reemplazar».
//
// - Los cambios se aplican sobre el documento compartido (Yjs): los ven todos y
//   no pisan lo que otros escriben a la vez.
// - Cada respuesta que cambia el documento se puede deshacer, sin deshacer lo de los demás.
import * as Y from "yjs";
import { aiChat, type ChatMsg, type Diagnostic } from "./api";
import { h } from "./dom";
import { icons } from "./icons";

export const AI_ORIGIN = "tinta-ai";
const CURSOR = "⟦CURSOR⟧";
const SEL_OPEN = "⟦SELECCIÓN⟧";
const SEL_CLOSE = "⟦/SELECCIÓN⟧";
const MAX_DOC = 60_000;
const MAX_HISTORY = 40;

export interface AssistantHost {
  project: string;
  /** Archivo abierto (texto compartido), o null si no hay uno de texto. */
  text: () => { path: string; ytext: Y.Text } | null;
  /** Selección y cursor actuales en el editor (posiciones en el texto). */
  selection: () => { from: number; to: number; head: number };
  files: () => string[];
  main: () => string | null;
  problems: () => Diagnostic[];
  /** Mostrar al usuario dónde quedó un cambio. */
  reveal: (from: number, to: number) => void;
  /** Botón de voz (lo añade la fase de voz), opcional. */
  voice?: (insert: (text: string) => void) => HTMLElement | null;
}

/** Un bloque de cambio del modelo. `search` vacío = insertar en el cursor. */
export interface EditBlock { search: string; replace: string }

const BLOCK_RE = /^[ \t]*<{5,9}[ \t]*BUSCAR[^\n]*\n([\s\S]*?)^[ \t]*={5,9}[ \t]*\n([\s\S]*?)^[ \t]*>{5,9}[ \t]*REEMPLAZAR[^\n]*$/gm;

export function parseBlocks(answer: string): EditBlock[] {
  const out: EditBlock[] = [];
  for (const m of answer.matchAll(BLOCK_RE)) {
    out.push({ search: m[1].replace(/\n$/, ""), replace: m[2].replace(/\n$/, "") });
  }
  return out;
}

const stripMarks = (s: string) => s.split(CURSOR).join("").split(SEL_OPEN).join("").split(SEL_CLOSE).join("");

/** Dónde está `search` en `doc` (exacto o ignorando espacios al principio/final de cada línea). */
export function locate(doc: string, search: string, near: number): { from: number; to: number } | null {
  const s = stripMarks(search);
  if (!s.trim()) return null;
  // 1. Exacto: la aparición más cercana al cursor.
  let best: { from: number; to: number } | null = null;
  for (let i = doc.indexOf(s); i >= 0; i = doc.indexOf(s, i + 1)) {
    if (!best || Math.abs(i - near) < Math.abs(best.from - near)) best = { from: i, to: i + s.length };
  }
  if (best) return best;
  // 2. Por líneas, sin tener en cuenta la sangría ni los espacios finales.
  const want = s.split("\n").map((l) => l.trim());
  while (want.length && !want[0]) want.shift();
  while (want.length && !want[want.length - 1]) want.pop();
  if (!want.length) return null;
  const lines = doc.split("\n");
  const starts: number[] = [];
  let pos = 0;
  for (const l of lines) { starts.push(pos); pos += l.length + 1; }
  for (let i = 0; i + want.length <= lines.length; i++) {
    let ok = true;
    for (let j = 0; j < want.length && ok; j++) ok = lines[i + j].trim() === want[j];
    if (ok) {
      const from = starts[i];
      const last = i + want.length - 1;
      const cand = { from, to: starts[last] + lines[last].length };
      if (!best || Math.abs(cand.from - near) < Math.abs(best.from - near)) best = cand;
    }
  }
  return best;
}

const SYSTEM = `Eres el asistente de escritura de Tinta, un editor LaTeX colaborativo. Trabajas como un colaborador más: lees el documento y lo cambias directamente cuando te lo piden.

Reglas:
- Responde en el idioma del usuario, breve y claro. Explica en una o dos frases qué hiciste.
- Para CAMBIAR el documento escribe uno o más bloques exactamente con este formato (sin envolverlos en \`\`\`):

<<<<<<< BUSCAR
texto que existe ahora en el documento, copiado tal cual
=======
texto nuevo que lo reemplaza
>>>>>>> REEMPLAZAR

- BUSCAR debe copiar el texto actual al pie de la letra (sin las marcas ${CURSOR}, ${SEL_OPEN} ni ${SEL_CLOSE}). Usa fragmentos cortos pero que no se repitan en el documento.
- Para INSERTAR algo donde está el cursor (${CURSOR}), deja BUSCAR vacío.
- Si hay una selección (${SEL_OPEN}…${SEL_CLOSE}) y te piden cambiar "esto", "la selección" o similar, BUSCAR es el texto seleccionado.
- Para borrar, deja vacío el texto nuevo.
- Si solo te hacen una pregunta, responde sin bloques.
- Escribe LaTeX válido. Si usas un paquete que no está en el preámbulo (por ejemplo graphicx, booktabs, amsmath), añádelo con otro bloque.
- Imágenes: usa solo archivos que existen en el proyecto (lista abajo), con su ruta relativa, p. ej. \\includegraphics[width=0.8\\linewidth]{figuras/foto.png} dentro de un entorno figure con \\caption y \\label.
- Tablas: usa tabular (con booktabs si está disponible), \\caption y \\label.
- No inventes datos, citas ni referencias bibliográficas.`;

function context(host: AssistantHost, doc: string, sel: { from: number; to: number; head: number } | null, path: string): string {
  let marked: string;
  if (sel && sel.to > sel.from) {
    marked = doc.slice(0, sel.from) + SEL_OPEN + doc.slice(sel.from, sel.to) + SEL_CLOSE + doc.slice(sel.to);
  } else {
    const c = sel ? sel.head : doc.length;
    marked = doc.slice(0, c) + CURSOR + doc.slice(c);
  }
  let note = "";
  if (marked.length > MAX_DOC) {
    // Documento muy largo: una ventana alrededor del cursor.
    const c = Math.max(marked.indexOf(CURSOR), marked.indexOf(SEL_OPEN));
    const start = Math.max(0, c - MAX_DOC / 2);
    marked = marked.slice(start, start + MAX_DOC);
    note = " (fragmento alrededor del cursor; el documento completo es más largo)";
  }
  const fmt = (d: Diagnostic) => `- ${d.severity === "error" ? "Error" : "Advertencia"} en ${d.file ?? "?"}${d.line ? `:${d.line}` : ""}: ${d.message}`;
  const probs = host.problems();
  const errors = [...probs.filter((d) => d.severity === "error").slice(0, 10), ...probs.filter((d) => d.severity !== "error").slice(0, 10)]
    .map(fmt).join("\n");
  return [
    `Proyecto: ${host.project}`,
    `Archivo abierto: ${path}${host.main() === path ? " (archivo principal)" : ""}`,
    `Archivos del proyecto:\n${host.files().map((f) => `- ${f}`).join("\n") || "(ninguno)"}`,
    errors ? `Errores y advertencias de la última compilación:\n${errors}` : "La última compilación no tuvo errores ni advertencias (o aún no se ha compilado).",
    `Documento${note}:\n<<<DOCUMENTO\n${marked}\nDOCUMENTO>>>`,
  ].join("\n\n");
}

/** Paquetes que necesita un fragmento LaTeX (los olvidos típicos de los modelos). */
const NEEDS: [RegExp, string][] = [
  [/\\includegraphics/, "graphicx"],
  [/\\(toprule|midrule|bottomrule)\b/, "booktabs"],
  [/\\begin\{(align|gather|multline)\*?\}|\\(text|operatorname)\{/, "amsmath"],
  [/\\(mathbb|mathfrak)\{/, "amssymb"],
  [/\\(url|href)\{/, "hyperref"],
];

/** Paquetes que usa `added` y que faltan en el preámbulo de `doc` (si tiene preámbulo). */
export function missingPackages(doc: string, added: string): string[] {
  const begin = doc.indexOf("\\begin{document}");
  if (begin < 0 || !doc.includes("\\documentclass")) return [];
  const pre = doc.slice(0, begin);
  const has = (p: string) => new RegExp(`\\\\(usepackage|RequirePackage)(\\[[^\\]]*\\])?\\{[^}]*\\b${p}\\b[^}]*\\}`).test(pre);
  return [...new Set(NEEDS.filter(([re, p]) => re.test(added) && !has(p)).map(([, p]) => p))];
}

// ── Mensajes en pantalla ──

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);

/** Markdown mínimo (seguro: se escapa todo antes). */
function renderMarkdown(text: string): string {
  const parts = text.split(/```[a-zA-Z]*\n?([\s\S]*?)```/g);
  return parts.map((p, i) => {
    if (i % 2) return `<pre><code>${esc(p.replace(/\n$/, ""))}</code></pre>`;
    return esc(p)
      .replace(/`([^`\n]+)`/g, "<code>$1</code>")
      .replace(/\*\*([^*\n]+)\*\*/g, "<strong>$1</strong>")
      .replace(/\n/g, "<br>");
  }).join("");
}

/** Texto visible de una respuesta: los bloques de cambio se muestran aparte. */
function visibleText(answer: string, streaming: boolean): { text: string; pending: boolean } {
  let t = answer.replace(BLOCK_RE, "").replace(/```[a-z]*\s*```/g, "");
  let pending = false;
  const open = t.search(/^[ \t]*<{5,9}[ \t]*BUSCAR/m);
  if (open >= 0 && streaming) { t = t.slice(0, open); pending = true; }
  return { text: t.replace(/\n{3,}/g, "\n\n").trim(), pending };
}

interface Stored { role: "user" | "assistant"; content: string; model?: string; file?: string }

export type AssistantDock = HTMLElement & { refreshSelection?: () => void; ask?: (text: string) => Promise<void> };

export function createAssistant(host: AssistantHost): HTMLElement {
  const storeKey = `tinta.chat:${host.project}`;
  let history: Stored[] = [];
  try { history = JSON.parse(localStorage.getItem(storeKey) ?? "[]"); } catch { history = []; }
  const persist = () => { try { localStorage.setItem(storeKey, JSON.stringify(history.slice(-MAX_HISTORY))); } catch { /* sin espacio */ } };

  const thread = h("div", { class: "ai-thread", role: "log", "aria-live": "polite" });
  const input = h("textarea", { class: "ai-input", rows: "1", placeholder: "Pídele algo al asistente… (Enter para enviar)", "aria-label": "Mensaje para el asistente" }) as HTMLTextAreaElement;
  const selChip = h("button", { class: "ai-chip", hidden: true, title: "Se enviará la selección. Clic para no incluirla." });
  const sendBtn = h("button", { class: "ai-send", title: "Enviar (Enter)", "aria-label": "Enviar" }, icons.send());
  const newBtn = h("button", { class: "icon-btn", title: "Nueva conversación", "aria-label": "Nueva conversación" }, icons.plus());
  // Revisar antes de aplicar: el asistente enseña los cambios y espera a que los aceptes.
  let review = (() => { try { return localStorage.getItem("tinta.aiReview") === "1"; } catch { return false; } })();
  const reviewBtn = h("button", { class: "icon-btn" }, icons.eye());
  const paintReview = () => {
    reviewBtn.classList.toggle("on", review);
    reviewBtn.setAttribute("aria-pressed", String(review));
    reviewBtn.title = review
      ? "Revisar antes de aplicar: activado. El asistente te enseña los cambios y tú decides (clic para que los aplique directamente)"
      : "Revisar antes de aplicar: desactivado. El asistente aplica los cambios directamente y puedes deshacerlos (clic para revisarlos antes)";
    reviewBtn.setAttribute("aria-label", "Revisar los cambios antes de aplicarlos");
  };
  paintReview();
  reviewBtn.addEventListener("click", () => {
    review = !review;
    try { localStorage.setItem("tinta.aiReview", review ? "1" : "0"); } catch { /* sin almacenamiento */ }
    paintReview();
  });
  /** Los cambios propuestos, como diferencias: en rojo lo que se quita y en verde lo que se pone. */
  const diffView = (blocks: EditBlock[]) => h("div", { class: "ai-diff" }, ...blocks.map((b) => {
    const del = stripMarks(b.search);
    const ins = stripMarks(b.replace);
    const lines = (text: string, tag: "del" | "ins") => (text ? text.split("\n") : []).map((l) =>
      h("div", { class: `diff-line ${tag}` }, h("span", { class: "diff-sign" }, tag === "del" ? "−" : "+"), h("span", {}, l || " ")));
    return h("div", { class: "ai-diff-block" },
      del.trim() ? null : h("div", { class: "diff-skip" }, "Insertar donde está el cursor"),
      ...(del.trim() ? lines(del, "del") : []), ...lines(ins, "ins"),
      ins ? null : h("div", { class: "diff-skip" }, "(se elimina)"));
  }));
  const collapseBtn = h("button", { class: "icon-btn", title: "Ocultar conversación", "aria-label": "Ocultar conversación" }, icons.down());
  const head = h("div", { class: "ai-head" }, icons.sparkle(), h("span", {}, "Asistente"), h("span", { class: "spacer" }), reviewBtn, newBtn, collapseBtn);
  const voiceBtn = host.voice?.((t) => { input.value = (input.value ? input.value.trimEnd() + " " : "") + t; autosize(); input.focus(); }) ?? null;
  const bar = h("div", { class: "ai-bar" }, selChip, input, voiceBtn, sendBtn);
  const dock = h("div", { class: "ai-dock" }, h("div", { class: "ai-panel" }, head, thread), bar);

  let useSelection = true;
  let busy: AbortController | null = null;
  let lastUndo: { ytext: Y.Text; um: Y.UndoManager; btn: HTMLButtonElement } | null = null;

  const autosize = () => { input.style.height = "auto"; input.style.height = `${Math.min(input.scrollHeight, 160)}px`; };
  input.addEventListener("input", autosize);
  const setOpen = (open: boolean) => {
    dock.classList.toggle("open", open);
    collapseBtn.replaceChildren(open ? icons.down() : icons.up());
    collapseBtn.title = open ? "Ocultar conversación" : "Mostrar conversación";
  };
  collapseBtn.addEventListener("click", () => setOpen(!dock.classList.contains("open")));
  input.addEventListener("focus", () => { if (history.length) setOpen(true); });

  /** Chip con la selección actual (se actualiza desde el editor). */
  const refreshSel = () => {
    const t = host.text();
    const s = host.selection();
    if (!t || s.to <= s.from) { selChip.hidden = true; return; }
    const doc = t.ytext.toString();
    const l1 = doc.slice(0, s.from).split("\n").length;
    const l2 = doc.slice(0, s.to).split("\n").length;
    selChip.hidden = false;
    selChip.classList.toggle("off", !useSelection);
    selChip.replaceChildren(h("span", {}, useSelection ? "Selección" : "Sin selección"), h("span", { class: "muted" }, l1 === l2 ? ` · línea ${l1}` : ` · líneas ${l1}–${l2}`));
  };
  selChip.addEventListener("click", () => { useSelection = !useSelection; refreshSel(); });

  const suggestions = () => {
    const errs = host.problems().some((d) => d.severity === "error");
    const items = [
      ...(errs ? ["Arregla los errores de compilación"] : []),
      "Mejora la redacción de la selección",
      "Agrega un resumen al inicio",
      "Crea una tabla de ejemplo aquí",
      "Revisa la ortografía del documento",
    ];
    return h("div", { class: "ai-suggest" },
      h("p", { class: "muted small" }, "Puedo leer y cambiar el archivo abierto. Selecciona un texto para trabajar sobre él, o pídeme que ponga una imagen del proyecto donde está el cursor."),
      ...items.map((t) => h("button", { class: "ai-chip", onclick: () => { input.value = t; void send(); } }, t)));
  };

  const msgEl = (m: Stored) => {
    if (m.role === "user") return h("div", { class: "ai-msg user" }, h("div", { class: "bubble" }, m.content));
    const el = h("div", { class: "ai-msg bot" });
    const body = h("div", { class: "bubble" });
    body.innerHTML = renderMarkdown(visibleText(m.content, false).text) || "<span class=\"muted\">(sin texto)</span>";
    el.append(body);
    const blocks = parseBlocks(m.content);
    if (blocks.length) el.append(h("div", { class: "ai-edit old" }, icons.pencil(), h("span", {}, `${blocks.length} ${blocks.length === 1 ? "cambio" : "cambios"} en ${m.file ?? "el documento"}`)));
    if (m.model) el.append(h("div", { class: "ai-meta" }, m.model));
    return el;
  };

  const renderAll = () => {
    thread.replaceChildren(...(history.length ? history.map(msgEl) : [suggestions()]));
    thread.scrollTop = thread.scrollHeight;
  };

  newBtn.addEventListener("click", () => {
    busy?.abort();
    history = [];
    persist();
    lastUndo = null;
    renderAll();
    input.focus();
  });

  /** Aplica los bloques al texto compartido. Devuelve cuántos se aplicaron y cuáles fallaron. */
  const apply = (ytext: Y.Text, blocks: EditBlock[], cursor: Y.RelativePosition, near: Y.RelativePosition) => {
    const um = new Y.UndoManager(ytext, { trackedOrigins: new Set([AI_ORIGIN]), captureTimeout: 0 });
    const failed: number[] = [];
    let inserted = "";
    let added: string[] = [];
    let first: { from: number; to: number } | null = null;
    ytext.doc!.transact(() => {
      blocks.forEach((b, i) => {
        const doc = ytext.toString();
        const nearIdx = Y.createAbsolutePositionFromRelativePosition(near, ytext.doc!)?.index ?? 0;
        let from: number, to: number;
        let replace = stripMarks(b.replace);
        if (!stripMarks(b.search).trim()) {
          from = to = Y.createAbsolutePositionFromRelativePosition(cursor, ytext.doc!)?.index ?? doc.length;
          // Bloques (figuras, tablas, ecuaciones) en su propia línea.
          if (/^\s*\\(begin|\[|section|subsection|chapter)/.test(replace)) {
            if (from > 0 && doc[from - 1] !== "\n") replace = "\n" + replace;
            if (doc[from] !== undefined && doc[from] !== "\n") replace = replace + "\n";
          }
        } else {
          const r = locate(doc, b.search, nearIdx);
          if (!r) { failed.push(i + 1); return; }
          ({ from, to } = r);
        }
        if (to > from) ytext.delete(from, to - from);
        if (replace) ytext.insert(from, replace);
        if (!first) first = { from, to: from + replace.length };
        inserted += replace + "\n";
      });
      // Paquetes que faltan para lo insertado (graphicx, booktabs…): tras el último \usepackage.
      const doc = ytext.toString();
      const pkgs = missingPackages(doc, inserted);
      if (pkgs.length) {
        const begin = doc.indexOf("\\begin{document}");
        const lastUse = doc.slice(0, begin).lastIndexOf("\\usepackage");
        const at = lastUse >= 0 ? doc.indexOf("\n", lastUse) + 1 : doc.indexOf("\n", doc.indexOf("\\documentclass")) + 1;
        ytext.insert(at, pkgs.map((p) => `\\usepackage{${p}}\n`).join(""));
        added = pkgs;
      }
    }, AI_ORIGIN);
    um.stopCapturing();
    return { um, failed, added, first: first as { from: number; to: number } | null, applied: blocks.length - failed.length };
  };

  const send = async () => {
    const q = input.value.trim();
    if (!q || busy) return;
    const t = host.text();
    const s = host.selection();
    const sel = t ? { from: useSelection ? s.from : s.head, to: useSelection ? s.to : s.head, head: s.head } : null;
    input.value = "";
    autosize();
    setOpen(true);
    if (!history.length) thread.replaceChildren();
    const userMsg: Stored = { role: "user", content: q };
    history.push(userMsg);
    thread.append(msgEl(userMsg));

    // Posiciones relativas: siguen siendo válidas aunque alguien escriba mientras responde.
    const doc = t?.ytext.toString() ?? "";
    const cursorRel = t ? Y.createRelativePositionFromTypeIndex(t.ytext, sel ? (sel.to > sel.from ? sel.to : sel.head) : doc.length) : null;
    const nearRel = t ? Y.createRelativePositionFromTypeIndex(t.ytext, sel ? sel.from : 0) : null;
    const messages: ChatMsg[] = [
      { role: "system", content: SYSTEM },
      ...history.slice(-MAX_HISTORY, -1).map((m) => ({ role: m.role, content: m.content }) as ChatMsg),
      { role: "user", content: t ? `${context(host, doc, sel, t.path)}\n\nPetición: ${q}` : `(No hay ningún archivo de texto abierto.)\n\nPetición: ${q}` },
    ];

    const el = h("div", { class: "ai-msg bot" });
    const body = h("div", { class: "bubble" }, h("span", { class: "typing" }, h("i"), h("i"), h("i")));
    const notes = h("div", { class: "ai-notes" });
    const meta = h("div", { class: "ai-meta" });
    el.append(notes, body, meta);
    thread.append(el);
    thread.scrollTop = thread.scrollHeight;

    let answer = "", model = "", error = "";
    const started = performance.now();
    busy = new AbortController();
    sendBtn.replaceChildren(icons.stop());
    sendBtn.title = "Detener";
    const paint = (streaming: boolean) => {
      const v = visibleText(answer, streaming);
      body.innerHTML = renderMarkdown(v.text) + (v.pending ? `<div class="ai-edit pending"><span class="spinner"></span>Preparando cambios…</div>` : "");
      if (!v.text && !v.pending && streaming) body.replaceChildren(h("span", { class: "typing" }, h("i"), h("i"), h("i")));
      thread.scrollTop = thread.scrollHeight;
    };
    try {
      await aiChat(messages, (e) => {
        if (e.type === "text") { answer += e.text; paint(true); }
        else if (e.type === "model") model = e.id;
        else if (e.type === "skip") notes.append(h("div", { class: "muted small" }, `${e.id}: ${e.reason}. Probando el siguiente…`));
        else if (e.type === "error") error = e.message;
      }, busy.signal);
    } catch (e) {
      if ((e as Error).name !== "AbortError") error = (e as Error).message;
      else error = answer ? "" : "Cancelado.";
    } finally {
      busy = null;
      sendBtn.replaceChildren(icons.send());
      sendBtn.title = "Enviar (Enter)";
    }
    paint(false);
    if (error) body.append(h("div", { class: "ai-error" }, error));
    meta.textContent = model ? `${model} · ${((performance.now() - started) / 1000).toFixed(1)} s` : "";

    const stored: Stored = { role: "assistant", content: answer || (error ? `(error: ${error})` : ""), model, file: t?.path };
    history.push(stored);
    persist();

    // Aplicar los cambios.
    const blocks = parseBlocks(answer);
    if (!blocks.length) return;
    const applyNow = () => {
    const now = host.text();
    if (!t || !now || now.ytext !== t.ytext || !cursorRel || !nearRel) {
      body.append(h("div", { class: "ai-error" }, "Cambiaste de archivo mientras respondía: no apliqué los cambios."));
      return;
    }
    const r = apply(t.ytext, blocks, cursorRel, nearRel);
    if (lastUndo) { lastUndo.btn.disabled = true; lastUndo.btn.title = "Solo se puede deshacer el último cambio del asistente"; }
    const undoBtn = h("button", { class: "btn small ghost", title: "Deshacer este cambio del asistente (no toca lo que escribieron otros)" }, icons.undo(), "Deshacer") as HTMLButtonElement;
    let undone = false;
    undoBtn.addEventListener("click", () => {
      if (host.text()?.ytext !== t.ytext) { undoBtn.title = `Abre ${t.path} para deshacer`; return; }
      if (undone) r.um.redo(); else r.um.undo();
      undone = !undone;
      undoBtn.replaceChildren(icons.undo(), undone ? "Rehacer" : "Deshacer");
    });
    const card = h("div", { class: `ai-edit ${r.failed.length ? "warn" : "ok"}` }, icons.pencil(),
      h("span", {}, r.applied
        ? `${r.applied} ${r.applied === 1 ? "cambio aplicado" : "cambios aplicados"} en ${t.path}`
        : "No pude aplicar los cambios",
        r.added.length ? h("span", { class: "muted" }, ` · añadí ${r.added.map((p) => `\\usepackage{${p}}`).join(", ")}`) : null),
      r.applied ? undoBtn : null);
    body.append(card);
    if (r.failed.length) body.append(h("div", { class: "ai-error" }, `No encontré en el documento el texto del bloque ${r.failed.join(", ")} (quizá cambió mientras respondía). Pídemelo de nuevo.`));
    if (r.applied) lastUndo = { ytext: t.ytext, um: r.um, btn: undoBtn };
    if (r.first) host.reveal(r.first.from, r.first.to);
    // Qué cambió exactamente, plegado.
    body.append(h("details", { class: "ai-details" }, h("summary", {}, "Ver los cambios"), diffView(blocks)));
    };
    if (!review) { applyNow(); return; }
    // Revisión: se enseñan los cambios y no se toca el documento hasta que se acepten.
    const acceptBtn = h("button", { class: "btn small primary" }, icons.check(), "Aplicar");
    const rejectBtn = h("button", { class: "btn small" }, "Descartar");
    const proposal = h("div", { class: "ai-review" },
      h("div", { class: "ai-edit pending" }, icons.pencil(),
        h("span", {}, `${blocks.length} ${blocks.length === 1 ? "cambio propuesto" : "cambios propuestos"} en ${t?.path ?? "el documento"}`), rejectBtn, acceptBtn),
      diffView(blocks));
    body.append(proposal);
    thread.scrollTop = thread.scrollHeight;
    acceptBtn.addEventListener("click", () => { proposal.remove(); applyNow(); thread.scrollTop = thread.scrollHeight; });
    rejectBtn.addEventListener("click", () => proposal.replaceChildren(h("div", { class: "ai-edit old" }, icons.x(), h("span", {}, "Cambios descartados: el documento no se tocó."))));
  };

  sendBtn.addEventListener("click", () => { if (busy) busy.abort(); else void send(); });
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); void send(); }
    if (e.key === "Escape") { if (busy) busy.abort(); else setOpen(false); }
  });

  renderAll();
  setOpen(false);
  const api = dock as AssistantDock;
  api.refreshSelection = refreshSel;
  /** Enviar una petición directamente (p. ej. «Autoreparar»), sin usar la selección. */
  api.ask = async (text: string) => {
    if (busy) return;
    const keep = useSelection;
    useSelection = false;
    input.value = text;
    try { await send(); } finally { useSelection = keep; refreshSel(); }
  };
  return dock;
}
