// La hoja del modo Visual: monta ProseMirror sobre el Y.Text de main.tex, con su
// barra de herramientas, atajos, cursores de los demás e imágenes.
// Va en un trozo aparte (import dinámico): el modo Código no carga nada de esto.
import * as Y from "yjs";
import type { Awareness } from "y-protocols/awareness";
import type { Node as PMNode } from "prosemirror-model";
import { EditorState, Plugin, PluginKey, TextSelection, type Transaction } from "prosemirror-state";
import { Decoration, DecorationSet, EditorView } from "prosemirror-view";
import { baseKeymap, chainCommands, exitCode, toggleMark } from "prosemirror-commands";
import { keymap } from "prosemirror-keymap";
import { inputRules, textblockTypeInputRule, wrappingInputRule } from "prosemirror-inputrules";
import { splitListItem } from "prosemirror-schema-list";
import { goToNextCell, isInTable, tableEditing } from "prosemirror-tables";
import { dropCursor } from "prosemirror-dropcursor";
import { gapCursor } from "prosemirror-gapcursor";
import { h } from "../dom";
import { askText } from "../ui";
import { noteLine } from "../notes";
import { loadCss, type ToolContext } from "../tools/common";
import { Binding, FROM_TEXT } from "./bind.ts";
import { schema } from "./schema.ts";
import { nodeViews, type ViewCtx } from "./nodeviews.ts";
import { buildToolbar } from "./toolbar.ts";
import { fixTableCols, indent, insertBlocks, insertLatex, insertNode, newTable, outdent, setLink, setStyle, titleEnter, toggleList } from "./commands.ts";
import { parseBlock, parseInline, scanBlocks } from "./parse.ts";
import { DEFAULT_FORMAT, readFormat, sheetVars, writeFormat } from "./preamble.ts";
import { safeHref } from "./model.ts";
import { openFormatDialog } from "./format.ts";

export interface SheetOptions {
  ytext: Y.Text;
  awareness: Awareness;
  user: { name: string; color: string; colorLight: string };
  canEdit: boolean;
  fileUrl(path: string): string;
  /** Sube imágenes a figuras/ y devuelve sus rutas. */
  uploadImages(files: File[]): Promise<string[]>;
  /** Contexto de las herramientas (Fórmula, Gráfica, Diagrama) del editor. */
  tools: ToolContext;
  openFormula(ctx: ToolContext): void;
  openChart(ctx: ToolContext): void;
  openDiagram(ctx: ToolContext): void;
  status(msg: string, kind?: "ok" | "err" | "busy"): void;
  /** El cursor o el documento cambiaron (para el esquema, el PDF, el asistente). */
  onChange(): void;
  /** Atajos que maneja el editor (Ctrl+S, Ctrl+P…): true si lo atendió. */
  onKey(e: KeyboardEvent): boolean;
  /** Ver el documento en modo Código. */
  openCode(): void;
}

export interface Sheet {
  dom: HTMLElement;
  view: EditorView;
  /** Selección en posiciones del texto. */
  textSelection(): { from: number; to: number; head: number };
  /** Selecciona un tramo del texto (posiciones del texto) y lo muestra. */
  reveal(from: number, to?: number): void;
  /** Inserta LaTeX donde está el cursor (como nodos de la hoja). */
  insertLatex(text: string): void;
  addComment(): void;
  /** Restaurar una versión del historial (Ctrl+Z en la hoja lo deshace). */
  restore(text: string): void;
  /** Banda de errores de compilación (null: ocultarla). */
  setErrors(info: { count: number; repair?: () => void } | null): void;
  focus(): void;
  destroy(): void;
}

const cursorsKey = new PluginKey<DecorationSet>("tinta-cursors");

export function mountSheet(o: SheetOptions): Sheet {
  loadCss("/assets/katex/katex.min.css");
  const binding = new Binding(o.ytext);
  const S = schema.nodes;
  /** Tras cerrar la hoja, lo que quedaba pendiente (diálogos, subidas) no debe tocarla. */
  let destroyed = false;
  /** Las notas al pie no caben en un pie de figura (\caption) ni en una celda. */
  const footnoteHere = (s: EditorState) => ![S.caption, S.table_cell, S.table_header].includes(s.selection.$from.parent.type);

  // ── Edición de nodos especiales ──
  const ctxFor = (replace: (text: string) => void, selection: string): ToolContext => ({
    ...o.tools,
    selection: () => selection,
    insert: (text) => replace(text),
  });
  const replaceWithLatex = (pos: number, node: PMNode, text: string) => {
    if (!o.canEdit) return;
    const tr = view.state.tr.setSelection(node.isInline
      ? TextSelection.create(view.state.doc, pos, pos + node.nodeSize)
      : TextSelection.create(view.state.doc, pos, pos)); // un bloque: se borra y se inserta en su sitio
    if (!node.isInline) tr.delete(pos, pos + node.nodeSize);
    view.dispatch(tr);
    if (text.trim()) insertLatex(text)(view.state, view.dispatch);
    view.focus();
  };
  const vctx: ViewCtx = {
    fileUrl: o.fileUrl,
    canEdit: o.canEdit,
    editMath: (pos, node) => {
      const tex = String(node.attrs.tex);
      const sel = node.isInline ? `$${tex}$` : node.attrs.env === "bracket" ? `\\[${tex}\\]` : `\\begin{${node.attrs.env}}${tex}\\end{${node.attrs.env}}`;
      o.openFormula(ctxFor((text) => replaceWithLatex(pos, node, node.isInline ? text.trim() : text), sel));
    },
    editRaw: (pos, node) => void editRaw(pos, node),
    editFootnote: (pos, node) => void (async () => {
      const t = await askText("Nota al pie", { label: "Aparece numerada al pie de la página. Déjala vacía para quitarla.", value: String(node.attrs.text) });
      if (t === null || destroyed) return;
      const cur = view.state.doc.nodeAt(pos);
      if (cur?.type !== S.footnote) return;
      view.dispatch(t.trim() ? view.state.tr.setNodeMarkup(pos, null, { text: t.trim() }) : view.state.tr.delete(pos, pos + cur.nodeSize));
    })(),
    editNote: (pos, node) => void (async () => {
      const m = /^(\s*%\s*NOTA\s*\[[^\]]*\]:\s?)(.*)$/.exec(String(node.attrs.line));
      const t = await askText("Editar comentario", { value: m?.[2] ?? "" });
      if (t === null || !m || destroyed) return;
      const cur = view.state.doc.nodeAt(pos);
      if (cur?.type === S.note) view.dispatch(view.state.tr.setNodeMarkup(pos, null, { line: m[1] + t.replace(/\s+/g, " ").trim() }));
    })(),
  };

  /** Editar un trozo de LaTeX que la hoja no entiende (en un cuadro de texto). */
  async function editRaw(pos: number, node: PMNode): Promise<void> {
    const ta = h("textarea", { class: "field v-raw-edit", spellcheck: false, rows: "10" }) as HTMLTextAreaElement;
    ta.value = String(node.attrs.tex);
    const done = await new Promise<string | null>((resolve) => {
      const close = (v: string | null) => { dlg.close(); dlg.remove(); resolve(v); };
      const dlg = h("dialog", { class: "modal v-raw-modal" },
        h("h2", {}, "Código LaTeX"),
        h("p", { class: "muted" }, "Esta parte usa LaTeX que la hoja no sabe mostrar. Puedes editarlo aquí; si lo dejas vacío, se borra."),
        ta,
        h("div", { class: "modal-actions" },
          h("button", { class: "btn", type: "button", onclick: () => close(null) }, "Cancelar"),
          h("button", { class: "btn primary", type: "button", onclick: () => close(ta.value) }, "Guardar")));
      dlg.addEventListener("cancel", (e) => { e.preventDefault(); close(null); });
      document.body.append(dlg);
      dlg.showModal();
      ta.focus();
    });
    if (done === null || destroyed) return;
    const cur = view.state.doc.nodeAt(pos);
    if (!cur || cur.type !== node.type) return;
    if (node.isInline) {
      const nodes = parseInline(done).map((j) => schema.nodeFromJSON(j));
      view.dispatch(view.state.tr.replaceWith(pos, pos + cur.nodeSize, nodes));
    } else {
      const blocks = scanBlocks(done).map((b) => parseBlock(b.src));
      const nodes = blocks.map((j, i) => { try { return schema.nodeFromJSON(j); } catch { return S.raw.create({ tex: scanBlocks(done)[i].src }); } });
      const tr = view.state.tr;
      if (nodes.length) tr.replaceWith(pos, pos + cur.nodeSize, nodes);
      else tr.delete(pos, pos + cur.nodeSize);
      if (tr.doc.childCount < 2) tr.insert(tr.doc.content.size, S.paragraph.create());
      view.dispatch(tr);
    }
    view.focus();
  }

  // ── Imágenes ──
  const takeImages = (files: File[]): boolean => {
    const imgs = files.filter((f) => /^image\/(png|jpeg)$/.test(f.type) || /\.(png|jpe?g|pdf)$/i.test(f.name));
    if (!imgs.length || !o.canEdit) return false;
    void o.uploadImages(imgs).then((paths) => {
      if (!paths.length || destroyed) return;
      insertBlocks(paths.map((p) => S.figure.create({ path: p, kind: "image", width: 0.8, unit: "linewidth", float: true, placement: "h", centered: true }, S.caption.create())))(view.state, view.dispatch);
      o.status(paths.length === 1 ? "Imagen insertada · escribe su pie debajo" : `${paths.length} imágenes insertadas`, "ok");
    }, (e) => o.status((e as Error).message, "err"));
    return true;
  };
  const pickImages = () => {
    const input = h("input", { type: "file", accept: "image/png,image/jpeg,application/pdf", multiple: true }) as HTMLInputElement;
    input.addEventListener("change", () => { if (input.files) takeImages([...input.files]); });
    input.click();
  };

  // ── Marcadores de texto vacío (título, autor, pies) ──
  const placeholders = new Plugin({
    props: {
      decorations(state) {
        const decos: Decoration[] = [];
        const ph: Record<string, string> = { doc_title: "Título del documento", doc_author: "Autor", doc_date: "Fecha (vacía: sin fecha)", caption: "Escribe el pie…", heading: "Título" };
        state.doc.descendants((n, pos) => {
          const label = ph[n.type.name];
          if (label && n.content.size === 0) decos.push(Decoration.node(pos, pos + n.nodeSize, { class: "v-empty", "data-ph": label }));
          // Alineación de cada columna de una tabla (l, c, r).
          if (n.type === S.tablefig) {
            const cols = String(n.attrs.cols);
            const table = n.firstChild!;
            let rowPos = pos + 2;
            table.forEach((row) => {
              let cellPos = rowPos + 1;
              row.forEach((cell, _o, ci) => {
                const a = cols[ci] === "c" ? "center" : cols[ci] === "r" ? "right" : "left";
                decos.push(Decoration.node(cellPos, cellPos + cell.nodeSize, { style: `text-align:${a}` }));
                cellPos += cell.nodeSize;
              });
              rowPos += row.nodeSize;
            });
          }
          return n.type !== S.paragraph;
        });
        // Documento sin texto: invitación a escribir en el primer párrafo.
        if (state.doc.childCount === 2 && state.doc.child(1).type === S.paragraph && state.doc.child(1).content.size === 0) {
          const pos = state.doc.child(0).nodeSize;
          decos.push(Decoration.node(pos, pos + 2, { class: "v-empty", "data-ph": "Escribe aquí…" }));
        }
        return DecorationSet.create(state.doc, decos);
      },
    },
  });

  // ── Cursores de los demás ──
  const cursors = new Plugin<DecorationSet>({
    key: cursorsKey,
    state: {
      init: () => DecorationSet.empty,
      apply: (tr, set) => tr.getMeta(cursorsKey) ?? set.map(tr.mapping, tr.doc),
    },
    props: { decorations: (s) => cursorsKey.getState(s) },
  });
  const ydoc = o.ytext.doc!;
  const drawCursors = () => {
    if (!view) return;
    const decos: Decoration[] = [];
    const doc = view.state.doc;
    o.awareness.getStates().forEach((st, id) => {
      if (id === o.awareness.clientID || !st.cursor || !st.user) return;
      const abs = (rel: unknown) => {
        try { return Y.createAbsolutePositionFromRelativePosition(Y.createRelativePositionFromJSON(rel), ydoc); } catch { return null; }
      };
      const a = abs(st.cursor.anchor), hd = abs(st.cursor.head);
      if (!a || !hd || a.type !== o.ytext || hd.type !== o.ytext) return;
      const pa = binding.fromText(doc, a.index), ph = binding.fromText(doc, hd.index);
      const raw = st.user as { name: string; color: string; colorLight?: string };
      // Los colores llegan de otros equipos: solo se aceptan colores hexadecimales.
      const hex = (c: unknown) => (typeof c === "string" && /^#[0-9a-f]{3,8}$/i.test(c) ? c : null);
      const color = hex(raw.color) ?? "#888888";
      const u = { name: String(raw.name ?? ""), color, colorLight: hex(raw.colorLight) ?? undefined };
      // El bloque con el cursor se pinta siempre entero (si no, `content-visibility`
      // recortaría la etiqueta con el nombre, que sobresale por arriba).
      const $c = doc.resolve(Math.min(ph, doc.content.size));
      if ($c.depth >= 1) decos.push(Decoration.node($c.before(1), $c.after(1), { class: "v-live" }));
      if (pa !== ph) decos.push(Decoration.inline(Math.min(pa, ph), Math.max(pa, ph), { style: `background:${u.colorLight ?? u.color + "33"}` }));
      decos.push(Decoration.widget(ph, () => {
        const caret = h("span", { class: "v-caret", style: `border-color:${u.color}` }, h("span", { class: "v-caret-name", style: `background:${u.color}` }, u.name));
        return caret;
      }, { key: `c${id}:${ph}`, side: 1 }));
    });
    view.dispatch(view.state.tr.setMeta(cursorsKey, DecorationSet.create(doc, decos)).setMeta(FROM_TEXT, true));
  };
  let cursorT = 0;
  const scheduleCursors = () => { clearTimeout(cursorT); cursorT = window.setTimeout(drawCursors, 30); };
  const onAwareness = ({ added, updated, removed }: { added: number[]; updated: number[]; removed: number[] }) => {
    if ([...added, ...updated, ...removed].some((id) => id !== o.awareness.clientID)) scheduleCursors();
  };
  o.awareness.on("change", onAwareness);

  /** Publica mi selección (en posiciones del texto, igual que el modo Código). */
  const publishCursor = () => {
    if (!view.hasFocus()) return;
    const sel = view.state.selection;
    const rel = (pos: number) => Y.relativePositionToJSON(Y.createRelativePositionFromTypeIndex(o.ytext, binding.toText(view.state.doc, pos)));
    o.awareness.setLocalStateField("cursor", { anchor: rel(sel.anchor), head: rel(sel.head) });
  };

  // ── Atajos y reglas de escritura ──
  const undo = () => { binding.undo.undo(); return true; };
  const redo = () => { binding.undo.redo(); return true; };
  const hardBreak = chainCommands(exitCode, (state, dispatch) => {
    // En una celda, un salto de línea partiría la fila del PDF: no se permite.
    if (isInTable(state)) return true;
    dispatch?.(state.tr.replaceSelectionWith(S.hard_break.create()).scrollIntoView());
    return true;
  });
  const M = schema.marks;
  const keys = keymap({
    "Mod-z": undo, "Mod-y": redo, "Mod-Shift-z": redo,
    "Mod-b": toggleMark(M.bold), "Mod-i": toggleMark(M.italic), "Mod-u": toggleMark(M.underline),
    "Mod-Alt-0": setStyle(0), "Mod-Alt-1": setStyle(1), "Mod-Alt-2": setStyle(2), "Mod-Alt-3": setStyle(3),
    "Mod-Shift-7": toggleList(S.ordered_list), "Mod-Shift-8": toggleList(S.bullet_list),
    "Mod-k": () => { void askLink(); return true; },
    "Mod-Enter": insertNode(S.page_break.create()),
    "Mod-Alt-m": () => { void addComment(); return true; },
    "Shift-Enter": hardBreak,
    // Como en Word y Docs: Alt+F10 lleva a la barra de herramientas.
    "Alt-F10": () => { toolbar.focus(); return true; },
    Enter: chainCommands(titleEnter, splitListItem(S.list_item)),
    Tab: chainCommands(goToNextCell(1), indent, () => true),
    "Shift-Tab": chainCommands(goToNextCell(-1), outdent, () => true),
  });
  const rules = inputRules({
    rules: [
      textblockTypeInputRule(/^(#{1,3})\s$/, S.heading, (m) => ({ level: m[1].length, numbered: true, label: "" })),
      wrappingInputRule(/^\s*([-*•])\s$/, S.bullet_list),
      wrappingInputRule(/^(\d+)\.\s$/, S.ordered_list),
      wrappingInputRule(/^\s*>\s$/, S.blockquote),
    ],
  });
  // Las tablas siempre con su lista de alineaciones al día.
  const tableCols = new Plugin({ appendTransaction: (trs, _o, state) => (trs.some((t) => t.docChanged) ? fixTableCols(state) : null) });

  // ── La vista ──
  const page = h("div", { class: "v-page" });
  const errBand = h("div", { class: "v-errband", hidden: true });
  const scroller = h("div", { class: "v-scroll" }, page);
  let view: EditorView;
  const toolbar = buildToolbar(() => view, {
    undo: () => void undo(), redo: () => void redo(),
    canUndo: () => binding.undo.undoStack.length > 0, canRedo: () => binding.undo.redoStack.length > 0,
    link: () => void askLink(),
    image: pickImages,
    table: () => { insertBlocks([newTable()])(view.state, view.dispatch); view.focus(); },
    formula: () => o.openFormula(ctxFor((t) => { insertLatex(t)(view.state, view.dispatch); view.focus(); }, "")),
    chart: () => o.openChart(ctxFor((t) => { insertLatex(t)(view.state, view.dispatch); view.focus(); }, "")),
    diagram: () => o.openDiagram(ctxFor((t) => { insertLatex(t)(view.state, view.dispatch); view.focus(); }, "")),
    footnote: () => void (async () => {
      if (!footnoteHere(view.state)) { o.status("Las notas al pie no pueden ir en un pie de figura ni en una tabla: ponla en el texto que la cita.", "err"); return; }
      const t = await askText("Nota al pie", { label: "Saldrá numerada al pie de la página.", ok: "Insertar" });
      if (t && !destroyed && footnoteHere(view.state)) { insertNode(S.footnote.create({ text: t }))(view.state, view.dispatch); view.focus(); }
    })(),
    pageBreak: () => { insertNode(S.page_break.create())(view.state, view.dispatch); view.focus(); },
    comment: () => void addComment(),
    format: () => {
      const head = binding.getHead();
      const f = readFormat(head);
      if (!f) { o.status("El preámbulo de este documento se escribió a mano: cambia el formato en modo Código.", "err"); return; }
      openFormatDialog(f, (nf) => { binding.setHead(writeFormat(binding.getHead(), nf)); paintPage(); });
    },
  });
  const dom = h("div", { class: `v-sheet${o.canEdit ? "" : " read-only"}` }, o.canEdit ? toolbar.dom : null, errBand, scroller);

  const paintPage = () => {
    const vars = sheetVars(readFormat(binding.getHead()) ?? DEFAULT_FORMAT);
    for (const [k, v] of Object.entries(vars)) page.style.setProperty(k, v);
  };

  async function askLink(): Promise<void> {
    const active = schema.marks.link.isInSet(view.state.selection.$from.marks());
    const url = await askText(active ? "Editar enlace" : "Insertar enlace", {
      label: "Dirección web (https://…). Déjala vacía para quitar el enlace.", value: active ? String(active.attrs.href) : "https://", ok: "Aceptar",
    });
    if (url === null || destroyed) return;
    const u = url.trim();
    if (u && u !== "https://" && !safeHref(u)) {
      o.status("Esa dirección no se puede usar: debe empezar por https:// o mailto:, sin espacios ni llaves, y sin «=/» ni «/../»", "err");
      return;
    }
    setLink(u && u !== "https://" ? u : null)(view.state, view.dispatch);
    view.focus();
  }

  async function addComment(): Promise<void> {
    if (!o.canEdit) return;
    const text = await askText("Comentar aquí", { label: "Lo verán todos los que editan el documento; no sale en el PDF.", ok: "Comentar" });
    if (!text || destroyed) return;
    // La posición se toma ahora: con el diálogo abierto otros pueden haber cambiado el texto.
    const $f = view.state.selection.$from;
    // Antes del bloque de primer nivel donde está el cursor.
    const pos = $f.depth >= 1 ? $f.before(1) : 0;
    const at = Math.max(pos, view.state.doc.child(0).nodeSize);
    view.dispatch(view.state.tr.insert(at, S.note.create({ line: noteLine(o.user.name, text) })));
    view.focus();
  }

  view = new EditorView(page, {
    state: EditorState.create({
      doc: binding.initialDoc(),
      plugins: [rules, keys, keymap(baseKeymap), dropCursor({ color: "var(--accent)" }), gapCursor(), tableEditing(), tableCols, placeholders, cursors],
    }),
    nodeViews: nodeViews(vctx),
    editable: () => o.canEdit,
    attributes: { class: "v-doc", spellcheck: "true", lang: "es", role: "textbox", "aria-multiline": "true", "aria-label": o.canEdit ? "Documento (Alt+F10: barra de herramientas)" : "Documento (solo lectura)" },
    // Si el portapapeles trae texto (Excel, Word… añaden además una imagen), se pega el texto.
    handlePaste: (_v, e) => {
      const types = [...(e.clipboardData?.types ?? [])];
      if (types.includes("text/html") || types.includes("text/plain")) return false;
      return takeImages([...(e.clipboardData?.files ?? [])]);
    },
    handleDrop: (_v, e) => takeImages([...((e as DragEvent).dataTransfer?.files ?? [])]),
    handleKeyDown: (_v, e) => o.onKey(e),
    dispatchTransaction(tr: Transaction) {
      const state = view.state.apply(tr);
      view.updateState(state);
      if (tr.docChanged && !tr.getMeta(FROM_TEXT)) {
        binding.write(state.doc);
        scheduleCursors();
      }
      if (tr.docChanged || tr.selectionSet) {
        if (!tr.getMeta(cursorsKey)) publishCursor();
        o.onChange();
      }
      toolbar.update(state);
    },
  });
  binding.attach(view);
  binding.onRemote = () => { paintPage(); scheduleCursors(); toolbar.update(view.state); o.onChange(); };
  binding.undo.on("stack-item-added", () => toolbar.update(view.state));
  binding.undo.on("stack-item-popped", () => toolbar.update(view.state));
  view.dom.addEventListener("blur", () => o.awareness.setLocalStateField("cursor", null));
  view.dom.addEventListener("focus", publishCursor);
  paintPage();
  toolbar.update(view.state);
  scheduleCursors();

  const sheet: Sheet = {
    dom, view,
    textSelection: () => {
      const s = view.state.selection;
      const d = view.state.doc;
      return { from: binding.toText(d, s.from), to: binding.toText(d, s.to), head: binding.toText(d, s.head) };
    },
    reveal: (from, to = from) => {
      const d = view.state.doc;
      const a = binding.fromText(d, from), b = binding.fromText(d, to);
      try {
        view.dispatch(view.state.tr.setSelection(TextSelection.between(d.resolve(a), d.resolve(b))).scrollIntoView());
      } catch { /* posición fuera de un bloque de texto */ }
      view.focus();
    },
    insertLatex: (text) => { if (!o.canEdit) return; insertLatex(text)(view.state, view.dispatch); view.focus(); },
    addComment: () => void addComment(),
    restore: (text) => { if (o.canEdit) binding.replaceAll(text); },
    setErrors: (info) => {
      errBand.hidden = !info;
      if (!info) return;
      errBand.replaceChildren(
        h("span", {}, info.count > 1 ? `El documento tiene ${info.count} errores de LaTeX: el PDF no se pudo generar.` : "El documento tiene un error de LaTeX: el PDF no se pudo generar."),
        h("span", { class: "spacer" }),
        info.repair ? h("button", { class: "btn small", onclick: info.repair }, "Autoreparar") : "",
        h("button", { class: "btn small", onclick: o.openCode }, "Ver en Código"));
    },
    focus: () => view.focus(),
    destroy: () => {
      destroyed = true;
      clearTimeout(cursorT);
      document.querySelector(".v-color-pop")?.remove();
      const w = window as unknown as { __tintaHoja?: { sheet: unknown } };
      if (w.__tintaHoja?.sheet === sheet) delete w.__tintaHoja;
      o.awareness.off("change", onAwareness);
      o.awareness.setLocalStateField("cursor", null);
      binding.destroy();
      view.destroy();
    },
  };
  (window as unknown as { __tintaHoja: unknown }).__tintaHoja = { view, binding, sheet };
  return sheet;
}
