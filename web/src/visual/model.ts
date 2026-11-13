// Modelo del modo Visual, sin dependencias (lo usan el analizador, el serializador
// y sus pruebas con Node). Los nodos tienen la misma forma que el JSON de
// ProseMirror, así que `schema.nodeFromJSON` los convierte directamente.

export interface JMark { type: MarkName; attrs?: Record<string, unknown> }
export interface JNode {
  type: string;
  attrs?: Record<string, unknown>;
  content?: JNode[];
  text?: string;
  marks?: JMark[];
}

/** Un bloque de primer nivel y el trozo exacto de `.tex` del que salió. */
export interface Block {
  node: JNode;
  /** Texto original del bloque (sin el separador). Ausente si el bloque es nuevo. */
  src?: string;
  /** Espacio en blanco tras el bloque (saltos de línea, líneas en blanco). */
  sep?: string;
}

export interface Parsed {
  /** Todo hasta `\begin{document}` incluido, más el espacio en blanco que lo sigue. */
  head: string;
  blocks: Block[];
  /** Desde `\end{document}` hasta el final. */
  tail: string;
}

/** Marcas de texto, de fuera hacia dentro (el orden en que se anidan al escribir LaTeX). */
export const MARK_ORDER = ["link", "color", "bold", "italic", "underline", "code"] as const;
export type MarkName = (typeof MARK_ORDER)[number];

/** Colores de la paleta corta (nombres de `xcolor` sin paquetes extra). */
export const COLORS: { name: string; label: string; css: string }[] = [
  { name: "black", label: "Negro", css: "#000000" },
  { name: "darkgray", label: "Gris", css: "#404040" },
  { name: "red", label: "Rojo", css: "#ff0000" },
  { name: "orange", label: "Naranja", css: "#ff8000" },
  { name: "olive", label: "Oliva", css: "#808000" },
  { name: "teal", label: "Verde azulado", css: "#008080" },
  { name: "blue", label: "Azul", css: "#0000ff" },
  { name: "violet", label: "Violeta", css: "#800080" },
  { name: "magenta", label: "Magenta", css: "#ff00ff" },
  { name: "brown", label: "Marrón", css: "#bf8040" },
];

/** Atributos por defecto de una celda (los que añade prosemirror-tables). */
export const CELL_ATTRS = { colspan: 1, rowspan: 1, colwidth: null };

export const markRank = (m: JMark) => MARK_ORDER.indexOf(m.type);

export function sameMark(a: JMark, b: JMark): boolean {
  if (a.type !== b.type) return false;
  const x = a.attrs ?? {}, y = b.attrs ?? {};
  const keys = new Set([...Object.keys(x), ...Object.keys(y)]);
  for (const k of keys) if (x[k] !== y[k]) return false;
  return true;
}

export function sameMarks(a: JMark[] = [], b: JMark[] = []): boolean {
  return a.length === b.length && a.every((m, i) => sameMark(m, b[i]));
}

export const text = (t: string, marks?: JMark[]): JNode => (marks && marks.length ? { type: "text", text: t, marks } : { type: "text", text: t });
export const para = (content: JNode[] = [], align = "justify"): JNode => ({ type: "paragraph", attrs: { align }, content });

/** ¿Dirección de enlace aceptable? Solo web o correo, sin espacios ni llaves, y nada que la
 *  validación de seguridad del compilador tome por una ruta (`=/home`, `/../`). */
export function safeHref(u: string): boolean {
  if (!/^(https?:\/\/|mailto:)[^\s{}\\]+$/.test(u)) return false;
  return !/[{[\s,="(](\/[\w.~-]|~\/|[A-Za-z]:[/\\])|[/\\]\.\.([/\\\s}\],]|$)|\^\^/.test("{" + u);
}
