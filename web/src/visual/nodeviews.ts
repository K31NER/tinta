// Cómo se pintan en la hoja los nodos especiales: imágenes (con tirador de ancho),
// fórmulas (KaTeX), bloques de LaTeX que el modo Visual no entiende, comentarios
// y notas al pie.
import katex from "katex";
import type { Node as PMNode } from "prosemirror-model";
import { NodeSelection } from "prosemirror-state";
import type { EditorView, NodeView, ViewMutationRecord } from "prosemirror-view";
import { h } from "../dom";
import { NOTE_RE } from "./parse.ts";

export interface ViewCtx {
  fileUrl(path: string): string;
  canEdit: boolean;
  editMath(pos: number, node: PMNode): void;
  editRaw(pos: number, node: PMNode): void;
  editFootnote(pos: number, node: PMNode): void;
  editNote(pos: number, node: PMNode): void;
}

type GetPos = () => number | undefined;
const BROWSER_IMG = /\.(png|jpe?g|gif|svg|webp)$/i;

/** KaTeX en un elemento (sin lanzar errores: una fórmula mal escrita se ve en rojo). */
export function renderMath(el: HTMLElement, tex: string, env: string, display: boolean): void {
  let src = tex.replace(/\\label\{[^}]*\}/g, "").trim();
  if (/^align\*?$/.test(env)) src = `\\begin{aligned}${src}\\end{aligned}`;
  else if (/^gather\*?$|^multline\*?$/.test(env)) src = `\\begin{gathered}${src}\\end{gathered}`;
  if (!src) { el.replaceChildren(h("span", { class: "v-math-empty" }, display ? "Fórmula vacía · doble clic para editarla" : "fórmula")); return; }
  try {
    katex.render(src, el, { displayMode: display, throwOnError: false, strict: "ignore", trust: false });
  } catch {
    el.textContent = tex;
  }
}

class MathView implements NodeView {
  dom: HTMLElement;
  constructor(private node: PMNode, view: EditorView, getPos: GetPos, ctx: ViewCtx, display: boolean) {
    this.dom = h(display ? "div" : "span", { class: display ? "v-math-block" : "v-math", title: "Doble clic para editar la fórmula" });
    this.draw(display);
    this.dom.addEventListener("dblclick", (e) => {
      e.preventDefault();
      const pos = getPos();
      if (pos !== undefined && ctx.canEdit) ctx.editMath(pos, this.node);
    });
    void view;
  }
  private draw(display: boolean) {
    renderMath(this.dom, String(this.node.attrs.tex), String(this.node.attrs.env ?? ""), display);
    if (display && this.node.attrs.env && this.node.attrs.env !== "bracket" && !String(this.node.attrs.env).endsWith("*")) {
      this.dom.append(h("span", { class: "v-eqno", title: "Se numera al compilar" }, "(#)"));
    }
  }
  update(node: PMNode) {
    if (node.type !== this.node.type) return false;
    if (node.attrs.tex !== this.node.attrs.tex || node.attrs.env !== this.node.attrs.env) { this.node = node; this.draw(this.dom.tagName === "DIV"); }
    this.node = node;
    return true;
  }
  ignoreMutation() { return true; }
}

class RawView implements NodeView {
  dom: HTMLElement;
  private pre: HTMLElement;
  constructor(private node: PMNode, getPos: GetPos, ctx: ViewCtx) {
    this.pre = h("pre", {}, String(node.attrs.tex));
    this.dom = h("div", { class: "v-raw", title: "Código LaTeX que el modo Visual no sabe mostrar. Doble clic para editarlo (o abre el modo Código)." },
      h("span", { class: "v-raw-tag" }, "LaTeX"), this.pre);
    this.dom.addEventListener("dblclick", (e) => {
      e.preventDefault();
      const pos = getPos();
      if (pos !== undefined && ctx.canEdit) ctx.editRaw(pos, this.node);
    });
  }
  update(node: PMNode) {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.pre.textContent = String(node.attrs.tex);
    return true;
  }
  ignoreMutation() { return true; }
}

class RawInlineView implements NodeView {
  dom: HTMLElement;
  constructor(private node: PMNode, getPos: GetPos, ctx: ViewCtx) {
    // \today se ve como la fecha (es lo que saldrá en el PDF).
    if (String(node.attrs.tex).trim() === "\\today") {
      const today = new Date().toLocaleDateString("es", { day: "numeric", month: "long", year: "numeric" });
      this.dom = h("span", { class: "v-today", title: "Fecha de hoy (se actualiza al compilar) · doble clic para cambiarla" }, today);
    } else {
      this.dom = h("code", { class: "v-rawi", title: "Código LaTeX · doble clic para editarlo" }, String(node.attrs.tex).trimEnd());
    }
    this.dom.addEventListener("dblclick", (e) => {
      e.preventDefault();
      const pos = getPos();
      if (pos !== undefined && ctx.canEdit) ctx.editRaw(pos, this.node);
    });
  }
  update(node: PMNode) {
    if (node.type !== this.node.type || node.attrs.tex !== this.node.attrs.tex) return false;
    this.node = node;
    return true;
  }
  ignoreMutation() { return true; }
}

class FootnoteView implements NodeView {
  dom: HTMLElement;
  constructor(private node: PMNode, getPos: GetPos, ctx: ViewCtx) {
    this.dom = h("sup", { class: "v-fn" });
    this.paint();
    this.dom.addEventListener("click", (e) => {
      e.preventDefault();
      const pos = getPos();
      if (pos !== undefined && ctx.canEdit) ctx.editFootnote(pos, this.node);
    });
  }
  private paint() { this.dom.title = `Nota al pie: ${this.node.attrs.text}\n(clic para editarla)`; }
  update(node: PMNode) {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.paint();
    return true;
  }
  ignoreMutation() { return true; }
}

class NoteView implements NodeView {
  dom: HTMLElement;
  constructor(private node: PMNode, private view: EditorView, private getPos: GetPos, private ctx: ViewCtx) {
    this.dom = h("aside", { class: "v-note", contenteditable: "false" });
    this.paint();
  }
  private paint() {
    const m = NOTE_RE.exec(String(this.node.attrs.line));
    const who = m?.[1].trim() || "Nota";
    const text = m?.[2].trim() || "";
    this.dom.replaceChildren(
      h("span", { class: "v-note-who" }, who),
      h("span", { class: "v-note-text", title: "Doble clic para editar" }, text || "(vacío)"),
      this.ctx.canEdit ? h("button", {
        class: "v-note-done", title: "Resolver: quita el comentario", "aria-label": "Resolver comentario",
        onclick: (e: Event) => {
          e.preventDefault();
          const pos = this.getPos();
          if (pos !== undefined) this.view.dispatch(this.view.state.tr.delete(pos, pos + this.node.nodeSize));
        },
      }, "✓") : "");
    this.dom.querySelector(".v-note-text")?.addEventListener("dblclick", () => {
      const pos = this.getPos();
      if (pos !== undefined && this.ctx.canEdit) this.ctx.editNote(pos, this.node);
    });
  }
  update(node: PMNode) {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.paint();
    return true;
  }
  stopEvent(e: Event) { return (e.target as HTMLElement).closest?.("button") !== null; }
  ignoreMutation() { return true; }
}

/** Imagen o gráfica: se pinta la imagen (si el navegador sabe), con su pie y un tirador para el ancho. */
class FigureView implements NodeView {
  dom: HTMLElement;
  contentDOM: HTMLElement;
  private media: HTMLElement;
  private drawn = "";
  constructor(private node: PMNode, private view: EditorView, private getPos: GetPos, private ctx: ViewCtx) {
    this.media = h("div", { class: "v-fig-media", contenteditable: "false" });
    this.contentDOM = h("figcaption");
    this.dom = h("figure", { class: "v-figure" }, this.media, this.contentDOM);
    this.paint();
  }
  private widthOf(n: PMNode) {
    if (typeof n.attrs.width === "number") return Math.max(0.1, Math.min(1, n.attrs.width));
    return n.attrs.opts ? 0.6 : 1;
  }
  private paint() {
    const a = this.node.attrs;
    this.dom.className = `v-figure${a.float ? "" : " loose"}${a.captionAbove ? " cap-above" : ""}${a.centered || !a.float ? " centered" : ""}`;
    this.media.style.width = `${Math.round(this.widthOf(this.node) * 100)}%`;
    const key = `${a.path}|${a.kind}`;
    if (key === this.drawn) return;
    this.drawn = key;
    const path = String(a.path);
    const img = a.kind === "image" && BROWSER_IMG.test(path)
      ? h("img", { src: this.ctx.fileUrl(path), alt: path, draggable: false })
      : h("div", { class: "v-fig-ph" },
          h("strong", {}, a.kind === "input" ? "Gráfica" : "Imagen"),
          h("span", {}, path),
          h("small", {}, a.kind === "input" ? "Se dibuja al compilar (Ver PDF)" : "Vista previa no disponible para este formato; sí sale en el PDF"));
    const handle = h("span", { class: "v-fig-handle", title: "Arrastra para cambiar el ancho" });
    handle.addEventListener("pointerdown", (e) => this.drag(e as PointerEvent, handle));
    this.media.replaceChildren(img, this.ctx.canEdit ? handle : "");
  }
  private drag(e: PointerEvent, handle: HTMLElement) {
    e.preventDefault();
    e.stopPropagation();
    handle.setPointerCapture(e.pointerId);
    const box = this.dom.getBoundingClientRect();
    const center = box.left + box.width / 2;
    let w = this.widthOf(this.node);
    const move = (ev: PointerEvent) => {
      w = Math.round(Math.min(1, Math.max(0.2, (2 * Math.abs(ev.clientX - center)) / box.width)) * 20) / 20;
      this.media.style.width = `${Math.round(w * 100)}%`;
      this.media.dataset.w = `${Math.round(w * 100)} %`;
    };
    const up = () => {
      handle.removeEventListener("pointermove", move);
      delete this.media.dataset.w;
      const pos = this.getPos();
      if (pos === undefined) return;
      this.view.dispatch(this.view.state.tr.setNodeMarkup(pos, null, { ...this.node.attrs, width: w, opts: null }));
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up, { once: true });
    handle.addEventListener("pointercancel", up, { once: true });
  }
  update(node: PMNode) {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.paint();
    return true;
  }
  selectNode() { this.dom.classList.add("selected"); }
  deselectNode() { this.dom.classList.remove("selected"); }
  stopEvent(e: Event) { return (e.target as HTMLElement).classList?.contains("v-fig-handle") ?? false; }
  ignoreMutation(m: ViewMutationRecord) { return !this.contentDOM.contains(m.target); }
}

export function nodeViews(ctx: ViewCtx) {
  return {
    math_inline: (n: PMNode, v: EditorView, g: GetPos) => new MathView(n, v, g, ctx, false),
    math_display: (n: PMNode, v: EditorView, g: GetPos) => new MathView(n, v, g, ctx, true),
    raw: (n: PMNode, _v: EditorView, g: GetPos) => new RawView(n, g, ctx),
    raw_inline: (n: PMNode, _v: EditorView, g: GetPos) => new RawInlineView(n, g, ctx),
    footnote: (n: PMNode, _v: EditorView, g: GetPos) => new FootnoteView(n, g, ctx),
    note: (n: PMNode, v: EditorView, g: GetPos) => new NoteView(n, v, g, ctx),
    figure: (n: PMNode, v: EditorView, g: GetPos) => new FigureView(n, v, g, ctx),
  };
}

/** Selecciona un nodo (p. ej. al insertar una imagen). */
export const selectNodeAt = (view: EditorView, pos: number) => view.dispatch(view.state.tr.setSelection(NodeSelection.create(view.state.doc, pos)));
