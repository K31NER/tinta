// Órdenes de la hoja (las usan la barra de herramientas y los atajos).
import { Fragment, Slice, type MarkType, type Node as PMNode, type NodeType } from "prosemirror-model";
import { TextSelection, type Command, type EditorState } from "prosemirror-state";
import { setBlockType, toggleMark } from "prosemirror-commands";
import { liftListItem, sinkListItem, wrapInList } from "prosemirror-schema-list";
import { addColumnAfter, addRowAfter, deleteColumn, deleteRow, isInTable } from "prosemirror-tables";
import { parseBlock, parseInline, scanBlocks } from "./parse.ts";
import { nodeFrom, schema } from "./schema.ts";

const S = schema.nodes;

export const markActive = (state: EditorState, type: MarkType): boolean => {
  const { from, $from, to, empty } = state.selection;
  if (empty) return !!type.isInSet(state.storedMarks || $from.marks());
  return state.doc.rangeHasMark(from, to, type);
};

/** Estilo del bloque donde está el cursor: 0 = normal, 1–3 = título. -1 si no aplica. */
export function blockStyle(state: EditorState): number {
  const p = state.selection.$from.parent;
  if (p.type === S.heading) return Number(p.attrs.level);
  if (p.type === S.paragraph) return 0;
  return -1;
}

export function setStyle(level: number): Command {
  return level === 0 ? setBlockType(S.paragraph) : setBlockType(S.heading, { level, numbered: true, label: "" });
}

/** Alineación de los párrafos de primer nivel de la selección. */
export function setAlign(align: string): Command {
  return (state, dispatch) => {
    const { from, to } = state.selection;
    const tr = state.tr;
    state.doc.nodesBetween(from, to, (node, pos, parent) => {
      if (node.type === S.paragraph && parent === state.doc) tr.setNodeMarkup(pos, null, { ...node.attrs, align });
      return parent === null || node.type === S.doc;
    });
    if (!tr.docChanged) return false;
    dispatch?.(tr);
    return true;
  };
}

export function currentAlign(state: EditorState): string | null {
  const $f = state.selection.$from;
  return $f.depth === 1 && $f.parent.type === S.paragraph ? String($f.parent.attrs.align) : null;
}

/** La lista que contiene el cursor (la más cercana), o null. */
export function listAround(state: EditorState): { node: PMNode; pos: number } | null {
  const $f = state.selection.$from;
  for (let d = $f.depth; d > 0; d--) {
    const n = $f.node(d);
    if (n.type === S.bullet_list || n.type === S.ordered_list) return { node: n, pos: $f.before(d) };
  }
  return null;
}

/** Lista con viñetas o numerada: la pone, la quita o cambia de una a otra. */
export function toggleList(type: NodeType): Command {
  return (state, dispatch) => {
    const l = listAround(state);
    if (!l) return wrapInList(type)(state, dispatch);
    if (l.node.type === type) return liftListItem(S.list_item)(state, dispatch);
    dispatch?.(state.tr.setNodeMarkup(l.pos, type));
    return true;
  };
}

export const indent: Command = (state, dispatch) => sinkListItem(S.list_item)(state, dispatch);
export const outdent: Command = (state, dispatch) => liftListItem(S.list_item)(state, dispatch);

/** Inserta bloques donde está el cursor (partiendo el párrafo si hace falta). */
export function insertBlocks(nodes: PMNode[]): Command {
  return (state, dispatch) => {
    if (!nodes.length) return false;
    const tr = state.tr;
    const $f = state.selection.$from;
    // En un párrafo vacío de primer nivel: lo sustituye.
    if ($f.depth === 1 && $f.parent.type === S.paragraph && $f.parent.content.size === 0 && state.selection.empty) {
      tr.replaceWith($f.before(1), $f.after(1), nodes);
    } else {
      tr.replaceSelection(new Slice(Fragment.from(nodes), 0, 0));
    }
    // Si quedó al final del documento, un párrafo detrás para seguir escribiendo.
    const last = tr.doc.lastChild!;
    if (last.type !== S.paragraph) tr.insert(tr.doc.content.size, S.paragraph.create());
    // El cursor, dentro de lo insertado (la primera celda de una tabla, el pie de una imagen…).
    let at = -1;
    tr.doc.descendants((n, pos) => {
      if (at >= 0) return false;
      if (n === nodes[0]) { at = pos; return false; }
      return true;
    });
    if (at >= 0) {
      const first = nodes[0];
      if (first.isAtom) tr.setSelection(TextSelection.near(tr.doc.resolve(at + first.nodeSize)));
      else tr.setSelection(TextSelection.near(tr.doc.resolve(at + 1)));
    }
    dispatch?.(tr.scrollIntoView());
    return true;
  };
}

/** Inserta LaTeX (lo que devuelven las herramientas Fórmula, Gráfica o Diagrama) como nodos de la hoja. */
export function insertLatex(text: string): Command {
  return (state, dispatch) => {
    const blocks = scanBlocks(text.trim()).map((b) => {
      const json = parseBlock(b.src);
      // Una fórmula nueva se escribe limpia (sin los espacios de quien la generó).
      if (json.type === "math_display" && json.attrs) json.attrs = { ...json.attrs, tex: String(json.attrs.tex).trim() };
      return { json, src: b.src };
    });
    if (!blocks.length) return false;
    if (blocks.length === 1 && blocks[0].json.type === "paragraph") {
      const nodes = parseInline(text.trim()).map((j) => schema.nodeFromJSON(j));
      dispatch?.(state.tr.replaceSelection(new Slice(Fragment.from(nodes), 0, 0)).scrollIntoView());
      return true;
    }
    return insertBlocks(blocks.map((b) => nodeFrom(b.json, b.src)))(state, dispatch);
  };
}

export function insertNode(node: PMNode): Command {
  return (state, dispatch) => {
    if (node.isInline) {
      dispatch?.(state.tr.replaceSelectionWith(node).scrollIntoView());
      return true;
    }
    return insertBlocks([node])(state, dispatch);
  };
}

/** Tabla nueva: cabecera y dos filas. */
export function newTable(cols = 3, rows = 3): PMNode {
  const row = (header: boolean) => S.table_row.create(null, Array.from({ length: cols }, () => (header ? S.table_header : S.table_cell).create()));
  return S.tablefig.create({ cols: "l".repeat(cols), placement: "h", centered: true, label: "", captionAbove: false }, [
    S.table.create(null, [row(true), ...Array.from({ length: rows - 1 }, () => row(false))]),
    S.caption.create(),
  ]);
}

/** La tabla (tablefig) que contiene el cursor. */
export function tableAround(state: EditorState): { node: PMNode; pos: number; col: number } | null {
  const $f = state.selection.$from;
  let col = 0;
  for (let d = $f.depth; d > 0; d--) {
    const n = $f.node(d);
    if (n.type === S.table_cell || n.type === S.table_header) col = $f.index(d - 1);
    if (n.type === S.tablefig) return { node: n, pos: $f.before(d), col };
  }
  return null;
}

/** Ajusta la alineación de columnas (`cols`) al número de columnas real de cada tabla. */
export function fixTableCols(state: EditorState) {
  let tr = null as ReturnType<EditorState["tr"]["setNodeMarkup"]> | null;
  state.doc.descendants((n, pos) => {
    if (n.type !== S.tablefig) return n.type === S.doc || n.isBlock;
    const ncols = n.firstChild?.firstChild?.childCount ?? 0;
    const cols = String(n.attrs.cols);
    if (ncols && cols.length !== ncols) {
      tr = (tr ?? state.tr).setNodeMarkup(pos, null, { ...n.attrs, cols: (cols + "l".repeat(ncols)).slice(0, ncols) });
    }
    return false;
  });
  return tr;
}

const withCols = (cmd: Command, change: (cols: string, col: number) => string): Command => (state, dispatch) => {
  const t = tableAround(state);
  if (!t || !isInTable(state)) return false;
  return cmd(state, dispatch && ((tr) => {
    const node = tr.doc.nodeAt(t.pos);
    if (node?.type === S.tablefig) tr.setNodeMarkup(t.pos, null, { ...node.attrs, cols: change(String(node.attrs.cols), t.col) });
    dispatch(tr);
  }));
};

export const tableCmds = {
  addRow: addRowAfter,
  addCol: withCols(addColumnAfter, (c, i) => c.slice(0, i + 1) + "l" + c.slice(i + 1)),
  delRow: deleteRow,
  delCol: withCols(deleteColumn, (c, i) => c.slice(0, i) + c.slice(i + 1)),
  /** Alineación de la columna del cursor: izquierda → centro → derecha. */
  cycleAlign: ((state, dispatch) => {
    const t = tableAround(state);
    if (!t) return false;
    const cols = String(t.node.attrs.cols).padEnd(t.node.firstChild?.firstChild?.childCount ?? 1, "l");
    const next = { l: "c", c: "r", r: "l" }[cols[t.col] as "l" | "c" | "r"] ?? "l";
    dispatch?.(state.tr.setNodeMarkup(t.pos, null, { ...t.node.attrs, cols: cols.slice(0, t.col) + next + cols.slice(t.col + 1) }));
    return true;
  }) as Command,
};

export const toggle = (type: MarkType, attrs?: Record<string, unknown>) => toggleMark(type, attrs);

/** Pone o quita un enlace en la selección (sin selección, escribe la dirección enlazada). */
export function setLink(href: string | null): Command {
  return (state, dispatch) => {
    const { from, to, empty } = state.selection;
    const link = schema.marks.link;
    if (!href) {
      if (!dispatch) return true;
      // Quitar el enlace de toda la palabra enlazada si no hay selección.
      let a = from, b = to;
      if (empty) {
        const $p = state.selection.$from;
        const parent = $p.parent, start = $p.start();
        let pos = 0;
        parent.forEach((child, off) => {
          if (start + off <= from && from <= start + off + child.nodeSize && link.isInSet(child.marks)) { a = start + off; b = start + off + child.nodeSize; }
          pos += child.nodeSize;
        });
        void pos;
      }
      dispatch(state.tr.removeMark(a, b, link));
      return true;
    }
    if (empty) {
      const node = schema.text(href, [link.create({ href })]);
      dispatch?.(state.tr.replaceSelectionWith(node, false).scrollIntoView());
    } else {
      dispatch?.(state.tr.addMark(from, to, link.create({ href })));
    }
    return true;
  };
}

export function setColor(name: string | null): Command {
  return (state, dispatch) => {
    const { from, to, empty } = state.selection;
    const color = schema.marks.color;
    if (empty) {
      if (dispatch) dispatch(name ? state.tr.addStoredMark(color.create({ name })) : state.tr.removeStoredMark(color));
      return true;
    }
    const tr = state.tr.removeMark(from, to, color);
    if (name) tr.addMark(from, to, color.create({ name }));
    dispatch?.(tr);
    return true;
  };
}

/** Enter en el título, el autor o la fecha: pasa al campo siguiente (o al texto). */
export const titleEnter: Command = (state, dispatch) => {
  const $f = state.selection.$from;
  const t = $f.parent.type;
  if (t !== S.doc_title && t !== S.doc_author && t !== S.doc_date) return false;
  const after = $f.after();
  const target = t === S.doc_date ? after + 2 : after + 1; // al primer bloque tras el título, o al campo siguiente
  if (dispatch) {
    const pos = Math.min(target, state.doc.content.size);
    dispatch(state.tr.setSelection(TextSelection.near(state.doc.resolve(pos))).scrollIntoView());
  }
  return true;
};
