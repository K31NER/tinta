// De documento a LaTeX (modo Visual). Puro y determinista.
//
// Los bloques que no se han tocado se escriben con su texto original (`src`);
// solo los nuevos o cambiados se generan. Así editar un párrafo cambia solo ese
// trozo del archivo y no reformatea nada más.
import { markRank, type Block, type JMark, type JNode, type Parsed } from "./model.ts";

/**
 * Escritor con memoria del último carácter: algunos textos inocentes, una vez en
 * LaTeX, parecerían rutas (`a:\…`, ` /home`, `../`) y la validación de seguridad
 * del compilador los rechazaría. Delante de esos caracteres se pone `{}`, que no
 * imprime nada y el analizador ignora.
 */
class Writer {
  buf = "";
  /** Tras un comando con nombre (\today) o un `\\` pegado: la letra, «[» o «*» siguiente necesita `{}`. */
  private guard: "" | "word" | "break" = "";
  /** Tras un comentario `%…` sin salto de línea: lo siguiente va en otra línea. */
  private needNewline = false;

  private prev(k = 1) { return this.buf[this.buf.length - k] ?? "\n"; }

  private settle(next: string) {
    if (this.needNewline) { this.buf += "\n"; this.needNewline = false; }
    // Tras \LaTeX, TeX se come también el espacio: `\LaTeX{} es` (si no, «LaTeXes»).
    if (this.guard && (this.guard === "word" ? /^[a-zA-Z@[*\s]/ : /^[[*]/).test(next)) this.buf += "{}";
    this.guard = "";
  }

  raw(s: string) {
    if (!s) return;
    this.settle(s);
    this.put(s);
  }

  /** «x:\…» parece una ruta de Windows: tras «:» una barra invertida lleva `{}` delante. */
  private put(s: string) {
    if (s[0] === "\\" && this.prev() === ":") this.buf += "{}";
    this.buf += s;
  }

  /** Código de un comando o trozo LaTeX (tras él puede hacer falta `{}`). */
  code(s: string) {
    if (!s) return;
    this.raw(s);
    if (s.startsWith("%") && !s.endsWith("\n")) this.needNewline = true;
    else if (/\\[a-zA-Z@]+\*?$/.test(s)) this.guard = "word";
  }

  hardBreak(ws: string) {
    this.raw("\\\\" + ws);
    // `\\` busca un `[` o `*` saltándose los espacios y el salto de línea.
    this.guard = "break";
  }

  /** Texto normal: se escapa carácter a carácter. */
  text(s: string) {
    for (const c of s) {
      this.settle(c);
      this.put(this.escape(c));
    }
  }

  private escape(c: string): string {
    const p = this.prev(), p2 = this.prev(2);
    switch (c) {
      case "\\": return "\\textbackslash{}";
      case "{": case "}": case "&": case "%": case "$": case "#": case "_": return "\\" + c;
      case "~": return "\\textasciitilde{}";
      case "^": return "\\textasciicircum{}";
      case "\u00a0": return "~";
      case "\n": case "\r": case "\t": return " ";
      case "/": return /[\s{[,="(:~]/.test(p) || (p === "." && p2 === ".") ? "{}/" : "/";
      case ".": return p === "/" || (p === "." && !/[\w.]/.test(p2)) ? "{}." : ".";
      default: return c;
    }
  }

  /** Cierra lo pendiente al terminar un trozo en línea. */
  end() {
    if (this.needNewline) { this.buf += "\n"; this.needNewline = false; }
    this.guard = "";
  }
}

function openMark(m: JMark): string {
  const a = m.attrs ?? {};
  switch (m.type) {
    case "link": return `\\href{${String(a.href ?? "").replace(/[%#]/g, "\\$&")}}{`;
    case "color": return `\\textcolor{${String(a.name ?? "black")}}{`;
    case "bold": return "\\textbf{";
    case "italic": return `\\${a.cmd === "emph" ? "emph" : "textit"}{`;
    case "underline": return "\\underline{";
    case "code": return "\\texttt{";
  }
}

const sameMark = (a: JMark, b: JMark) => a.type === b.type && JSON.stringify(a.attrs ?? {}) === JSON.stringify(b.attrs ?? {});

/**
 * Escribe contenido en línea. Si se pasa `rec`, anota para cada posición de
 * ProseMirror dentro del bloque (0 = inicio del contenido) dónde cae en el texto.
 */
export function genInline(nodes: JNode[] = [], w = new Writer(), rec?: number[]): string {
  const stack: JMark[] = [];
  let pm = 0;
  const start = w.buf.length;
  for (const node of nodes) {
    const target = [...(node.marks ?? [])].sort((a, b) => markRank(a) - markRank(b));
    let k = 0;
    while (k < stack.length && k < target.length && sameMark(stack[k], target[k])) k++;
    while (stack.length > k) { stack.pop(); w.raw("}"); }
    for (const m of target.slice(k)) { w.raw(openMark(m)); stack.push(m); }
    const a = node.attrs ?? {};
    if (node.type === "text") {
      for (const c of node.text ?? "") {
        if (rec) rec[pm] = w.buf.length - start;
        w.text(c);
        pm += c.length;
      }
      continue;
    }
    if (rec) rec[pm] = w.buf.length - start;
    pm += 1;
    switch (node.type) {
      case "softbreak": w.raw(/\n/.test(String(a.ws ?? "")) ? String(a.ws) : "\n"); break;
      case "hard_break": w.hardBreak(String(a.ws ?? "\n")); break;
      case "math_inline": w.raw(a.delim === "paren" ? `\\(${a.tex}\\)` : `$${a.tex}$`); break;
      case "footnote": w.raw("\\footnote{"); w.text(String(a.text ?? "")); w.raw("}"); break;
      case "raw_inline": w.code(String(a.tex ?? "")); break;
    }
  }
  while (stack.length) { stack.pop(); w.raw("}"); }
  w.end();
  if (rec) rec[pm] = w.buf.length - start;
  return w.buf.slice(start);
}

const inline = (n: JNode | undefined) => genInline(n?.content ?? []);
const HEADING_CMD = ["section", "subsection", "subsubsection"];
const ALIGN_ENV: Record<string, string> = { center: "center", left: "flushleft", right: "flushright" };

function genList(node: JNode, depth: number): string {
  const ind = "  ".repeat(depth);
  const env = node.type === "ordered_list" ? "enumerate" : "itemize";
  const items = (node.content ?? []).map((item) => {
    const ind2 = ind + "  ";
    const [first, ...rest] = item.content ?? [];
    let s = `${ind2}\\item`;
    const t = first?.type === "paragraph" ? inline(first) : "";
    // «[1] Pérez» no es la etiqueta del elemento: `\item {}[1] Pérez`.
    if (t) s += " " + (/^[[*]/.test(t) ? "{}" : "") + t;
    for (const k of first?.type === "paragraph" ? rest : item.content ?? []) {
      if (k.type === "paragraph") s += `\n\n${ind2}  ${inline(k)}`;
      else s += "\n" + genList(k, depth + 2);
    }
    return s;
  });
  return `${ind}\\begin{${env}}\n${items.join("\n")}\n${ind}\\end{${env}}`;
}

function graphic(a: Record<string, unknown>): string {
  if (a.kind === "input") return `\\input{${a.path}}`;
  let opt = "";
  if (typeof a.opts === "string") opt = `[${a.opts}]`;
  else if (typeof a.width === "number") {
    const w = a.width === 1 ? "" : String(Math.round(a.width * 100) / 100);
    opt = `[width=${w}\\${a.unit === "textwidth" ? "textwidth" : "linewidth"}]`;
  }
  return `\\includegraphics${opt}{${a.path}}`;
}

function genFloat(env: string, a: Record<string, unknown>, inner: string, caption: JNode | undefined): string {
  const cap = caption && caption.content?.length ? `  \\caption{${inline(caption)}}` : null;
  const lines = [
    `\\begin{${env}}${a.placement ? `[${a.placement}]` : ""}`,
    a.centered ? "  \\centering" : null,
    a.captionAbove ? cap : null,
    inner,
    a.captionAbove ? null : cap,
    a.label ? `  \\label{${a.label}}` : null,
    `\\end{${env}}`,
  ];
  return lines.filter((l) => l !== null).join("\n");
}

function genTable(node: JNode): string {
  const [table, caption] = node.content ?? [];
  const rows = table?.content ?? [];
  const ncols = Math.max(1, ...rows.map((r) => r.content?.length ?? 0));
  let cols = String(node.attrs?.cols ?? "").replace(/[^lcr]/g, "");
  cols = (cols + "l".repeat(ncols)).slice(0, ncols);
  // Una fila va tras `\toprule`, `\midrule` o `\\`, que leerían un «[» o «*» inicial como opción.
  const row = (r: JNode) => {
    const cells = (r.content ?? []).map((c) => genInline(c.content ?? [])).join(" & ");
    return `    ${/^[[*]/.test(cells) ? "{}" : ""}${cells} \\\\`;
  };
  const body = [
    `  \\begin{tabular}{${cols}}`,
    "    \\toprule",
    ...(rows.length ? [row(rows[0]), "    \\midrule", ...rows.slice(1).map(row)] : ["    \\midrule"]),
    "    \\bottomrule",
    "  \\end{tabular}",
  ].join("\n");
  return genFloat("table", node.attrs ?? {}, body, caption);
}

/** LaTeX de un bloque. `rec` (solo párrafos y títulos) anota el mapa de posiciones. */
export function genBlock(node: JNode, rec?: number[]): string {
  const a = node.attrs ?? {};
  switch (node.type) {
    case "paragraph": {
      const env = ALIGN_ENV[String(a.align)];
      if (!env) return genInline(node.content, undefined, rec);
      const pre = `\\begin{${env}}\n`;
      const map: number[] = [];
      const body = genInline(node.content, undefined, map);
      if (rec) map.forEach((v, i) => (rec[i] = v + pre.length));
      return `${pre}${body}\n\\end{${env}}`;
    }
    case "heading": {
      const pre = `\\${HEADING_CMD[Math.min(3, Math.max(1, Number(a.level) || 1)) - 1]}${a.numbered === false ? "*" : ""}{`;
      const map: number[] = [];
      const body = genInline(node.content, undefined, map);
      if (rec) map.forEach((v, i) => (rec[i] = v + pre.length));
      return `${pre}${body}}${a.label ? `\\label{${a.label}}` : ""}`;
    }
    case "bullet_list": case "ordered_list": return genList(node, 0);
    // Un párrafo vacío no existe en LaTeX: se omite.
    case "blockquote": return `\\begin{quote}\n${(node.content ?? []).map(inline).filter(Boolean).join("\n\n")}\n\\end{quote}`;
    case "figure": {
      if (!a.float) return graphic(a);
      return genFloat("figure", a, `  ${graphic(a)}`, node.content?.[0]);
    }
    case "tablefig": return genTable(node);
    case "math_display": {
      const tex = String(a.tex ?? "");
      return a.env === "bracket" || !a.env ? `\\[\n${tex}\n\\]` : `\\begin{${a.env}}\n${tex}\n\\end{${a.env}}`;
    }
    case "page_break": return "\\newpage";
    case "toc": return "\\tableofcontents";
    case "note": return String(a.line ?? "");
    case "raw": return String(a.tex ?? "");
    case "titleblock": {
      const [t, au, d] = node.content ?? [];
      if (!t?.content?.length && !au?.content?.length && !d?.content?.length) return "";
      return `\\title{${inline(t)}}\n\\author{${inline(au)}}\n\\date{${inline(d)}}\n\\maketitle`;
    }
    default: return "";
  }
}

const isPlainPara = (n: JNode) => n.type === "paragraph" && (n.attrs?.align ?? "justify") === "justify";

export interface Serialized {
  text: string;
  /** Dónde empieza en `text` cada bloque (-1 si no ocupa nada). */
  starts: number[];
  /** Texto de cada bloque tal como quedó escrito. */
  srcs: string[];
  /** Separador escrito tras cada bloque. */
  seps: string[];
}

/** Escribe el archivo completo. Un bloque con `src` se escribe tal cual. */
export function serializar(p: Parsed): Serialized {
  const texts = p.blocks.map((b) => (b.src !== undefined ? b.src : genBlock(b.node)));
  let out = p.head;
  const starts: number[] = [], seps: string[] = [];
  for (let i = 0; i < p.blocks.length; i++) {
    const t = texts[i];
    if (t === "") { starts.push(-1); seps.push(""); continue; }
    starts.push(out.length);
    out += t;
    let j = i + 1;
    while (j < texts.length && texts[j] === "") j++;
    const b = p.blocks[i];
    let sep: string;
    if (j >= texts.length) sep = b.sep ?? "\n";
    else {
      sep = b.sep ?? "\n\n";
      if (!sep.includes("\n")) sep = "\n" + sep;
      if (isPlainPara(b.node) && isPlainPara(p.blocks[j].node) && !/\n[ \t\r]*\n/.test(sep)) sep = "\n\n";
    }
    seps.push(sep);
    out += sep;
  }
  return { text: out + p.tail, starts, srcs: texts, seps };
}
