// Enlace entre la hoja (ProseMirror) y el texto compartido (`Y.Text` de main.tex).
//
//  - Hoja → texto: tras cada cambio local se serializa el documento (los bloques
//    sin tocar conservan su texto exacto) y se aplica al Y.Text solo el tramo que
//    difiere, con el origen «tinta-visual».
//  - Texto → hoja: un cambio de otro origen (un colaborador, el asistente, el disco,
//    el modo Código en otra ventana, deshacer) se vuelve a analizar y en la hoja se
//    reemplazan solo los bloques que cambian, conservando la selección.
//  - Deshacer: Y.UndoManager que solo sigue lo hecho desde esta hoja.
//  - Posiciones: hoja ↔ texto, para los cursores de los demás y para el resto de
//    Tinta (asistente, esquema, PDF), que trabajan con posiciones del texto.
import * as Y from "yjs";
import type { Node as PMNode } from "prosemirror-model";
import { EditorState, type Transaction } from "prosemirror-state";
import { analizar } from "./parse.ts";
import { genBlock, serializar } from "./serialize.ts";
import type { Block, JNode } from "./model.ts";
import { nodeFrom, schema } from "./schema.ts";

export const ORIGIN = "tinta-visual";
/** Meta de las transacciones que vienen del texto (no se vuelven a escribir en él). */
export const FROM_TEXT = "tinta-from-text";

interface Src { src: string; sep: string }

/** Un cambio simple: en `pos` se borran `del` caracteres y se insertan `ins`. */
export interface Op { pos: number; del: number; ins: number }

/** Dónde queda la posición `p` tras el cambio `o`. `right`: si cae justo donde se
 *  inserta, queda detrás de lo insertado. */
export function mapPos(o: Op, p: number, right: boolean): number {
  if (p < o.pos) return p;
  if (p <= o.pos + o.del && (o.del > 0 || p === o.pos)) return right ? o.pos + o.ins : o.pos;
  return p - o.del + o.ins;
}

/** El tramo que cambia de `a` a `b` (prefijo y sufijo comunes), sin partir pares sustitutos. */
export function diffRange(a: string, b: string): Op {
  let s = 0;
  const max = Math.min(a.length, b.length);
  while (s < max && a.charCodeAt(s) === b.charCodeAt(s)) s++;
  let e = 0;
  while (e < max - s && a.charCodeAt(a.length - 1 - e) === b.charCodeAt(b.length - 1 - e)) e++;
  if (s > 0 && /[\uD800-\uDBFF]/.test(a[s - 1])) s--;
  if (e > 0 && /[\uDC00-\uDFFF]/.test(a[a.length - e])) e--;
  return { pos: s, del: a.length - e - s, ins: b.length - e - s };
}

export class Binding {
  /** Texto original de cada bloque de primer nivel, por identidad del nodo. Un nodo
   *  que ProseMirror no ha tocado es el mismo objeto: si está aquí, no ha cambiado. */
  private srcs = new WeakMap<PMNode, Src>();
  private head = "";
  private tail = "";
  /** Dónde empieza en el texto cada bloque de primer nivel (según la última escritura o análisis). */
  private starts: number[] = [];
  private maps = new WeakMap<PMNode, number[] | null>();
  readonly undo: Y.UndoManager;
  /** Se llama tras aplicar al documento cambios que vienen del texto. */
  onRemote: () => void = () => {};
  private pending = 0;
  /** Los bloques de primer nivel tras la última escritura o análisis (por identidad). */
  private lastKids: PMNode[] = [];
  /** El texto al que corresponde la hoja (tras su última escritura o análisis). */
  private base = "";
  /** Cambios ajenos llegados desde entonces, en orden (posiciones del texto de cada momento). */
  private remote: Op[] = [];
  private view: { state: EditorState; dispatch(tr: Transaction): void; composing: boolean } | null = null;

  readonly ytext: Y.Text;
  constructor(ytext: Y.Text) {
    this.ytext = ytext;
    this.undo = new Y.UndoManager(ytext, { trackedOrigins: new Set([ORIGIN]), captureTimeout: 600 });
  }

  /** Estado inicial de la hoja a partir del texto actual. */
  initialDoc(): PMNode {
    this.base = this.ytext.toString();
    this.remote = [];
    const p = analizar(this.base);
    this.head = p.head;
    this.tail = p.tail;
    const nodes = p.blocks.map((b) => nodeFrom(b.node, b.src));
    nodes.forEach((n, i) => this.srcs.set(n, { src: p.blocks[i].src ?? "", sep: p.blocks[i].sep ?? "" }));
    this.starts = serializar(p).starts;
    this.lastKids = nodes;
    return schema.nodes.doc.create(null, nodes);
  }

  attach(view: { state: EditorState; dispatch(tr: Transaction): void; composing: boolean }): void {
    this.view = view;
    this.ytext.observe(this.observer);
  }

  destroy(): void {
    this.ytext.unobserve(this.observer);
    cancelAnimationFrame(this.pending);
    clearTimeout(this.timer);
    this.undo.destroy();
    this.view = null;
  }

  // ── Hoja → texto ──

  /** Escribe en el Y.Text el documento de la hoja (solo lo que cambió). */
  write(doc: PMNode): void {
    const kids: PMNode[] = [];
    doc.forEach((c) => kids.push(c));
    // Un bloque editado hereda el separador del que ocupaba su sitio (p. ej. el salto simple
    // entre un párrafo y su fórmula), para que el cambio no se salga de su tramo.
    const old = this.lastKids;
    let a = 0;
    while (a < kids.length && a < old.length && kids[a] === old[a]) a++;
    let b = 0;
    while (b < kids.length - a && b < old.length - a && kids[kids.length - 1 - b] === old[old.length - 1 - b]) b++;
    const inherited = new Map<PMNode, string>();
    if (kids.length === old.length) {
      for (let k = a; k < kids.length - b; k++) {
        const s = this.srcs.get(old[k]);
        if (s) inherited.set(kids[k], s.sep);
      }
    }
    const blocks: Block[] = kids.map((child) => {
      const s = this.srcs.get(child);
      return s ? { node: { type: child.type.name, attrs: child.attrs }, src: s.src, sep: s.sep } : { node: child.toJSON() as JNode, sep: inherited.get(child) };
    });
    this.lastKids = kids;
    const out = serializar({ head: this.head, blocks, tail: this.tail });
    let k = 0;
    doc.forEach((child) => { this.srcs.set(child, { src: out.srcs[k], sep: out.seps[k] }); k++; });
    this.starts = out.starts;
    if (!this.remote.length) {
      this.applyText(out.text, ORIGIN);
      this.base = out.text;
      return;
    }
    // Hay cambios de otros que la hoja aún no ha recogido: el cambio propio se calcula
    // contra el texto que la hoja conoce y se traslada por encima de los ajenos (sin tocarlos).
    const { pos, del, ins } = diffRange(this.base, out.text);
    if (!del && !ins) return;
    const insText = out.text.slice(pos, pos + ins);
    let o: Op = { pos, del, ins };
    const moved: Op[] = [];
    for (const r of this.remote) {
      const rp = mapPos(o, r.pos, false), re = mapPos(o, r.pos + r.del, false);
      moved.push({ pos: rp, del: Math.max(0, re - rp), ins: r.ins });
      const op = mapPos(r, o.pos, true), oe = mapPos(r, o.pos + o.del, false);
      o = { pos: op, del: Math.max(0, oe - op), ins: o.ins };
    }
    const len = this.ytext.length;
    const at = Math.min(o.pos, len);
    this.ytext.doc!.transact(() => {
      if (o.del) this.ytext.delete(at, Math.min(o.del, len - at));
      if (insText) this.ytext.insert(at, insText);
    }, ORIGIN);
    this.base = out.text;
    this.remote = moved;
  }

  /** Sustituye todo el texto (restaurar una versión) como cambio propio de la hoja: su Ctrl+Z lo deshace. */
  replaceAll(text: string): void {
    if (this.remote.length) this.pull();
    this.undo.stopCapturing();
    this.applyText(text, ORIGIN);
    this.undo.stopCapturing();
    // Lo escrito con el origen propio no pasa por el observador: se analiza aquí.
    this.pull();
  }

  /** Cambia la cabecera (preámbulo): desde el diálogo «Formato». */
  setHead(head: string): void {
    if (this.remote.length) this.pull();
    if (head === this.head) return;
    const now = this.ytext.toString();
    if (!now.startsWith(this.head)) return;
    const next = head + now.slice(this.head.length);
    const delta = head.length - this.head.length;
    this.head = head;
    this.starts = this.starts.map((s) => (s < 0 ? s : s + delta));
    this.applyText(next, ORIGIN);
    this.base = next;
  }
  getHead(): string { return this.head; }

  /** Aplica `next` al Y.Text cambiando solo el tramo central que difiere. */
  private applyText(next: string, origin: unknown): void {
    const now = this.ytext.toString();
    if (now === next) return;
    let a = 0;
    const max = Math.min(now.length, next.length);
    while (a < max && now.charCodeAt(a) === next.charCodeAt(a)) a++;
    let b = 0;
    while (b < max - a && now.charCodeAt(now.length - 1 - b) === next.charCodeAt(next.length - 1 - b)) b++;
    // No partir un par sustituto (emoji…) por la mitad.
    if (a > 0 && /[\uD800-\uDBFF]/.test(now[a - 1])) a--;
    if (b > 0 && /[\uDC00-\uDFFF]/.test(now[now.length - b])) b--;
    this.ytext.doc!.transact(() => {
      if (now.length - b > a) this.ytext.delete(a, now.length - b - a);
      if (next.length - b > a) this.ytext.insert(a, next.slice(a, next.length - b));
    }, origin);
  }

  // ── Texto → hoja ──

  private observer = (e: Y.YTextEvent, tr: Y.Transaction) => {
    if (tr.origin === ORIGIN) return;
    // Se apuntan los cambios ajenos (hasta el próximo análisis) para no pisarlos al escribir.
    let idx = 0;
    for (const d of e.delta) {
      if (d.retain) idx += d.retain;
      else if (d.insert !== undefined) {
        const n = typeof d.insert === "string" ? d.insert.length : 1;
        this.remote.push({ pos: idx, del: 0, ins: n });
        idx += n;
      } else if (d.delete) this.remote.push({ pos: idx, del: d.delete, ins: 0 });
    }
    this.schedule();
  };

  /** Agrupado: como mucho un análisis por fotograma. Con la pestaña en segundo plano
   *  no hay fotogramas, así que también un temporizador (lo que llegue antes). */
  private timer = 0;
  private schedule(): void {
    if (this.pending || this.timer) return;
    const run = () => {
      cancelAnimationFrame(this.pending);
      clearTimeout(this.timer);
      this.pending = 0;
      this.timer = 0;
      this.pull();
    };
    this.pending = requestAnimationFrame(run);
    this.timer = window.setTimeout(run, 120);
  }

  /** Vuelve a analizar el texto y actualiza la hoja (solo los bloques que cambian). */
  pull(): void {
    const view = this.view;
    if (!view) return;
    if (view.composing) { this.schedule(); return; }
    const now = this.ytext.toString();
    this.base = now;
    this.remote = [];
    const p = analizar(now);
    this.head = p.head;
    this.tail = p.tail;
    const fresh = p.blocks.map((b) => nodeFrom(b.node, b.src));
    const doc = view.state.doc;
    const old: PMNode[] = [];
    doc.forEach((c) => old.push(c));
    const emptyPara = (n: PMNode) => n.type === schema.nodes.paragraph && n.content.size === 0;
    // Igual al bloque k del texto: mismo contenido, o el mismo texto de origen que la hoja
    // escribió (p. ej. un párrafo con un espacio al final, que al analizarlo se pierde).
    const same = (o: PMNode, k: number) => {
      if (o.eq(fresh[k])) return true;
      const s = this.srcs.get(o)?.src;
      const f = p.blocks[k].src ?? "";
      // Un espacio al principio del párrafo va al separador al analizar: es el mismo bloque.
      return !!s && (s === f || (!!f && s.replace(/^[ \t]+/, "") === f));
    };

    // Prefijo y sufijo comunes. Un párrafo vacío de la hoja no existe en el texto:
    // se conserva (es donde alguien está a punto de escribir).
    let i = 0, j = 0;
    while (i < old.length && j < fresh.length) {
      if (same(old[i], j)) { i++; j++; }
      else if (emptyPara(old[i]) && !emptyPara(fresh[j])) i++;
      else break;
    }
    let oi = old.length, fj = fresh.length;
    while (oi > i && fj > j) {
      if (same(old[oi - 1], fj - 1)) { oi--; fj--; }
      else if (emptyPara(old[oi - 1]) && !emptyPara(fresh[fj - 1])) oi--;
      else break;
    }
    const tr = view.state.tr.setMeta(FROM_TEXT, true).setMeta("addToHistory", false);
    if (!(oi === i && fj === j)) {
      let from = 0;
      for (let k = 0; k < i; k++) from += old[k].nodeSize;
      let to = from;
      for (let k = i; k < oi; k++) to += old[k].nodeSize;
      const repl = fresh.slice(j, fj);
      if (oi - i === 1 && repl.length === 1 && old[i].type === repl[0].type && old[i].sameMarkup(repl[0])) {
        // Un solo bloque cambiado del mismo tipo: se reemplaza solo lo que difiere dentro.
        const a = old[i].content, b = repl[0].content;
        const start = a.findDiffStart(b);
        if (start != null) {
          let { a: endA, b: endB } = a.findDiffEnd(b)!;
          const overlap = start - Math.min(endA, endB);
          if (overlap > 0) { endA += overlap; endB += overlap; }
          tr.replace(from + 1 + start, from + 1 + endA, repl[0].slice(start, endB));
        }
      } else if (!repl.length && i === 0 && oi === old.length) {
        // No puede quedar vacía: siempre hay título y un párrafo.
      } else {
        tr.replaceWith(from, to, repl);
      }
    }
    if (tr.docChanged) view.dispatch(tr);

    // Recordar el texto original de cada bloque de la hoja.
    let k = 0;
    view.state.doc.forEach((c) => {
      if (k < fresh.length && same(c, k)) { this.srcs.set(c, { src: p.blocks[k].src ?? "", sep: p.blocks[k].sep ?? "" }); k++; }
      else if (emptyPara(c)) this.srcs.set(c, { src: "", sep: "" });
    });
    // Posiciones de cada bloque en el texto.
    const ser = serializar(p);
    const starts: number[] = [];
    k = 0;
    view.state.doc.forEach((c) => {
      if (k < fresh.length && same(c, k)) { starts.push(ser.starts[k]); k++; }
      else starts.push(-1);
    });
    this.starts = starts;
    this.lastKids = [];
    view.state.doc.forEach((c) => this.lastKids.push(c));
    this.onRemote();
  }

  // ── Posiciones hoja ↔ texto ──

  /** Mapa de posiciones dentro de un párrafo o título (null si no se puede calcular). */
  private mapOf(node: PMNode): number[] | null {
    if (this.maps.has(node)) return this.maps.get(node)!;
    let m: number[] | null = null;
    if (node.type === schema.nodes.paragraph || node.type === schema.nodes.heading) {
      const rec: number[] = [];
      const txt = genBlock(node.toJSON() as JNode, rec);
      const s = this.srcs.get(node);
      m = !s || s.src === txt ? rec : null;
    }
    this.maps.set(node, m);
    return m;
  }

  private blockAt(doc: PMNode, pos: number): { i: number; start: number; node: PMNode } {
    let start = 0, i = 0;
    for (; i < doc.childCount; i++) {
      const c = doc.child(i);
      if (pos < start + c.nodeSize || i === doc.childCount - 1) return { i, start, node: c };
      start += c.nodeSize;
    }
    return { i: 0, start: 0, node: doc.child(0) };
  }

  private startOf(i: number): number {
    for (let k = i; k >= 0; k--) if (this.starts[k] >= 0) return this.starts[k];
    return this.head.length;
  }

  /** Posición de la hoja → posición en el texto. */
  toText(doc: PMNode, pos: number): number {
    const { i, start, node } = this.blockAt(doc, pos);
    const base = this.startOf(i);
    const m = this.mapOf(node);
    if (!m) return base;
    const inner = Math.max(0, Math.min(pos - start - 1, m.length - 1));
    return base + (m[inner] ?? m[m.length - 1] ?? 0);
  }

  /** Posición en el texto → posición de la hoja. */
  fromText(doc: PMNode, off: number): number {
    let start = 0, best = 0, bestStart = 0;
    for (let i = 0; i < doc.childCount; i++) {
      const s = this.starts[i];
      if (s >= 0 && s <= off) { best = i; bestStart = start; }
      start += doc.child(i).nodeSize;
    }
    const node = doc.child(best);
    const m = this.mapOf(node);
    if (!m) return Math.min(bestStart + (node.isTextblock ? 1 : 0), doc.content.size);
    const rel = off - this.starts[best];
    let k = 0;
    for (let x = 0; x < m.length; x++) if (m[x] !== undefined && m[x] <= rel) k = x;
    return Math.min(bestStart + 1 + k, doc.content.size);
  }
}
