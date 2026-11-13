// De LaTeX a documento (modo Visual). Puro: sin DOM ni ProseMirror, para poder
// probarlo con Node.
//
// Entiende un subconjunto de LaTeX (títulos, párrafos con formato, listas, citas,
// imágenes, tablas sencillas, fórmulas…). Lo que no entiende se queda como un
// bloque «raw» con su texto original intacto: nunca se pierde ni se reescribe nada.
// Cada bloque de primer nivel recuerda el trozo exacto del que salió (`src`) y el
// espacio en blanco que lo sigue (`sep`), de modo que serializar sin cambios
// devuelve exactamente el mismo texto.
import { CELL_ATTRS, markRank, para, safeHref, sameMarks, text, type Block, type JMark, type JNode, type Parsed } from "./model.ts";

export const NOTE_RE = /^\s*%\s*NOTA\s*\[([^\]]*)\]:\s?(.*)$/;
export const MODE_LINE = "% !TINTA modo=visual";

/** Comandos que, al empezar una línea, empiezan un párrafo (no un bloque aparte). */
const PARA_CMDS = new Set([
  "textbf", "textit", "emph", "underline", "texttt", "textcolor", "href", "footnote", "url",
  "textbackslash", "textasciitilde", "textasciicircum", "textless", "textgreater", "textbar",
  "ref", "eqref", "cite", "pageref", "today", "LaTeX", "TeX", "noindent", "textsuperscript", "textsubscript",
]);
const HEADINGS: Record<string, number> = { section: 1, subsection: 2, subsubsection: 3 };
const MATH_ENVS = new Set(["equation", "equation*", "align", "align*", "gather", "gather*", "multline", "multline*"]);
/** Caracteres que se escriben como `\X` en LaTeX. */
const ESCAPED = new Set(["%", "&", "#", "$", "_", "{", "}"]);
const CHAR_CMDS: Record<string, string> = {
  textbackslash: "\\", textasciitilde: "~", textasciicircum: "^", textless: "<", textgreater: ">", textbar: "|",
};

// ── Lectura de grupos y comandos ──

/** Índice tras el cierre del grupo que abre en `s[i]`, o -1 si no se cierra. */
export function readGroup(s: string, i: number, open = "{", close = "}"): number {
  let depth = 0;
  for (let j = i; j < s.length; j++) {
    const c = s[j];
    if (c === "\\") { j++; continue; }
    if (c === open) depth++;
    else if (c === close && --depth === 0) return j + 1;
  }
  return -1;
}

export interface Cmd { name: string; star: boolean; opts: string[]; args: string[]; end: number }

/**
 * Lee un comando en `s[i] === "\\"`: nombre, asterisco y los grupos `[…]` y `{…}`
 * que lo sigan (en la misma línea). `nargs` limita cuántos `{…}` lee; con
 * `keepEmpty: false` no se come un `{}` vacío (es solo un separador).
 */
export function readCmd(s: string, i: number, nargs = Infinity, keepEmpty = true): Cmd | null {
  let j = i + 1;
  let name: string;
  if (/[a-zA-Z@]/.test(s[j] ?? "")) {
    const m = /^[a-zA-Z@]+/.exec(s.slice(j, j + 64))!;
    name = m[0];
    j += name.length;
  } else if (j < s.length) {
    name = s[j++];
  } else return null;
  let star = false;
  if (s[j] === "*" && /[a-zA-Z]/.test(name)) { star = true; j++; }
  const opts: string[] = [], args: string[] = [];
  for (;;) {
    let k = j;
    while (s[k] === " " || s[k] === "\t") k++;
    if (s[k] === "[" && args.length === 0 && opts.length < 2) {
      const e = readGroup(s, k, "[", "]");
      if (e < 0) return null;
      opts.push(s.slice(k + 1, e - 1));
      j = e;
    } else if (s[k] === "{" && args.length < nargs) {
      if (!keepEmpty && s[k + 1] === "}") break;
      const e = readGroup(s, k);
      if (e < 0) return null;
      args.push(s.slice(k + 1, e - 1));
      j = e;
    } else break;
  }
  return { name, star, opts, args, end: j };
}

/** Si la línea que empieza en `i` es un solo comando (con sus argumentos), lo devuelve. */
function standalone(s: string, i: number): Cmd | null {
  if (s[i] !== "\\") return null;
  const c = readCmd(s, i);
  if (!c || !/^[a-zA-Z@]+$/.test(c.name)) return null;
  let j = c.end;
  // Un título puede llevar su \label en la misma línea.
  if (c.name in HEADINGS) {
    let k = j;
    while (s[k] === " " || s[k] === "\t") k++;
    if (s.startsWith("\\label{", k)) {
      const l = readCmd(s, k, 1);
      if (l) j = l.end;
    }
  }
  while (s[j] === " " || s[j] === "\t") j++;
  if (j < s.length && s[j] !== "\n" && s[j] !== "\r") return null;
  return { ...c, end: j };
}

const lineEnd = (s: string, i: number) => { const n = s.indexOf("\n", i); return n < 0 ? s.length : n; };
const lineStartAfter = (s: string, i: number) => { const n = s.indexOf("\n", i); return n < 0 ? s.length : n + 1; };
const firstNonWs = (s: string, i: number) => { while (i < s.length && /\s/.test(s[i])) i++; return i; };
const isBlankLine = (s: string, i: number) => /^[ \t\r]*(\n|$)/.test(s.slice(i, i + 200));

function envEnd(s: string, i: number, name: string): number {
  const re = new RegExp(`\\\\(begin|end)\\{${name.replace(/[*]/g, "\\*")}\\}`, "g");
  re.lastIndex = i;
  let depth = 0;
  for (let m; (m = re.exec(s));) {
    if (m[1] === "begin") depth++;
    else if (--depth === 0) return lineEnd(s, m.index);
  }
  return -1;
}

/** ¿Empieza aquí un bloque (que corta un párrafo)? */
function startsBlock(s: string, i: number): boolean {
  if (s.startsWith("\\begin{", i) || s.startsWith("\\[", i)) return true;
  if (s[i] === "%") return NOTE_RE.test(s.slice(i, lineEnd(s, i)));
  const c = standalone(s, i);
  return !!c && !PARA_CMDS.has(c.name);
}

/** Fin (índice de fin de línea) del bloque que empieza en `i` (primer carácter no blanco). */
function blockEnd(s: string, i: number): number {
  const le = lineEnd(s, i);
  if (s[i] === "%") {
    if (NOTE_RE.test(s.slice(i, le))) return le;
    let end = le;
    for (let j = lineStartAfter(s, i); j < s.length;) {
      const k = firstNonWsInLine(s, j);
      if (s[k] !== "%" || NOTE_RE.test(s.slice(k, lineEnd(s, k)))) break;
      end = lineEnd(s, k);
      j = lineStartAfter(s, k);
    }
    return end;
  }
  if (s.startsWith("\\begin{", i)) {
    const name = /^\\begin\{([^}]*)\}/.exec(s.slice(i, i + 80))?.[1];
    const e = name ? envEnd(s, i, name) : -1;
    return e >= 0 ? e : untilBlank(s, i);
  }
  if (s.startsWith("\\[", i)) {
    const e = s.indexOf("\\]", i + 2);
    return e >= 0 ? lineEnd(s, e) : untilBlank(s, i);
  }
  const c = standalone(s, i);
  if (c && !PARA_CMDS.has(c.name)) {
    // \title, \author, \date seguidos de \maketitle forman un solo bloque.
    if (c.name === "title" || c.name === "author" || c.name === "date") {
      let end = c.end;
      for (let j = c.end + 1; j < s.length && s[c.end] === "\n";) {
        const k = firstNonWsInLine(s, j);
        const d = standalone(s, k);
        if (!d || !["title", "author", "date", "maketitle"].includes(d.name)) break;
        end = d.end;
        if (d.name === "maketitle") return end;
        if (s[end] !== "\n") break;
        j = end + 1;
      }
      return c.end;
    }
    return c.end;
  }
  // Párrafo: hasta una línea en blanco o una línea que empiece un bloque.
  let end = le;
  for (let j = lineStartAfter(s, i); j < s.length;) {
    if (isBlankLine(s, j)) break;
    const k = firstNonWsInLine(s, j);
    if (startsBlock(s, k)) break;
    end = lineEnd(s, k);
    j = lineStartAfter(s, k);
  }
  return end;
}

const firstNonWsInLine = (s: string, i: number) => { while (s[i] === " " || s[i] === "\t") i++; return i; };

function untilBlank(s: string, i: number): number {
  let end = lineEnd(s, i);
  for (let j = lineStartAfter(s, i); j < s.length && !isBlankLine(s, j); j = lineStartAfter(s, j)) end = lineEnd(s, j);
  return end;
}

/** Parte un texto en bloques (con su texto original y el espacio que los sigue). */
export function scanBlocks(s: string): { src: string; sep: string }[] {
  const out: { src: string; sep: string }[] = [];
  let i = firstNonWs(s, 0);
  while (i < s.length) {
    const end = Math.max(blockEnd(s, i), i + 1);
    const next = firstNonWs(s, end);
    out.push({ src: s.slice(i, end), sep: s.slice(end, next) });
    i = next;
  }
  return out;
}

// ── Texto en línea ──

function addMark(marks: JMark[], m: JMark): JMark[] {
  if (marks.some((x) => x.type === m.type)) return marks;
  return [...marks, m].sort((a, b) => markRank(a) - markRank(b));
}

/** Analiza texto en línea (el contenido de un párrafo, un título, una celda…). */
export function parseInline(s: string, marks: JMark[] = []): JNode[] {
  const out: JNode[] = [];
  let buf = "";
  const flush = () => { if (buf) { push(text(buf, marks.length ? marks : undefined)); buf = ""; } };
  const push = (n: JNode) => {
    const last = out[out.length - 1];
    if (n.type === "text" && last?.type === "text" && sameMarks(last.marks, n.marks)) last.text += n.text!;
    else out.push(n);
  };
  const leaf = (type: string, attrs: Record<string, unknown>) => {
    flush();
    push(marks.length ? { type, attrs, marks } : { type, attrs });
  };
  const raw = (tex: string) => leaf("raw_inline", { tex });
  const nested = (inner: string, m: JMark) => { flush(); for (const n of parseInline(inner, addMark(marks, m))) push(n); };

  for (let i = 0; i < s.length;) {
    const c = s[i];
    if (c === " " || c === "\t" || c === "\n" || c === "\r") {
      const m = /^[ \t\r]*\n[ \t]*/.exec(s.slice(i, i + 400));
      if (m) { leaf("softbreak", { ws: m[0] }); i += m[0].length; continue; }
      buf += c === "\t" ? "\t" : c;
      i++;
      continue;
    }
    if (c === "%") {
      const m = /^%[^\n]*(\n[ \t]*)?/.exec(s.slice(i))!;
      raw(m[0]);
      i += m[0].length;
      continue;
    }
    if (c === "~") { buf += " "; i++; continue; }
    if (c === "$") {
      if (s[i + 1] === "$") {
        const e = s.indexOf("$$", i + 2);
        const end = e < 0 ? i + 2 : e + 2;
        raw(s.slice(i, end));
        i = end;
        continue;
      }
      let e = i + 1;
      while (e < s.length && s[e] !== "$") e += s[e] === "\\" ? 2 : 1;
      if (e >= s.length || e === i + 1) { raw("$"); i++; continue; }
      leaf("math_inline", { tex: s.slice(i + 1, e), delim: "$" });
      i = e + 1;
      continue;
    }
    if (c === "{") {
      if (s[i + 1] === "}") { i += 2; continue; } // separador vacío: no es nada
      const e = readGroup(s, i);
      if (e < 0) { raw("{"); i++; continue; }
      raw(s.slice(i, e));
      i = e;
      continue;
    }
    if (c === "}" || c === "&" || c === "#" || c === "^" || c === "_") { raw(c); i++; continue; }
    if (c !== "\\") { buf += c; i++; continue; }

    // Barra invertida.
    const n = s[i + 1];
    if (n === undefined) { raw("\\"); i++; continue; }
    if (ESCAPED.has(n)) { buf += n; i += 2; continue; }
    if (n === "\\") {
      if (s[i + 2] === "[" || s[i + 2] === "*") {
        const cmd = readCmd(s, i, 0);
        const end = cmd ? cmd.end : i + 2;
        raw(s.slice(i, end));
        i = end;
        continue;
      }
      const m = /^[ \t]*\n?[ \t]*/.exec(s.slice(i + 2, i + 200))!;
      leaf("hard_break", { ws: m[0] });
      i += 2 + m[0].length;
      continue;
    }
    if (n === "(") {
      const e = s.indexOf("\\)", i + 2);
      if (e < 0) { raw("\\("); i += 2; continue; }
      leaf("math_inline", { tex: s.slice(i + 2, e), delim: "paren" });
      i = e + 2;
      continue;
    }
    if (!/[a-zA-Z@]/.test(n)) { raw(s.slice(i, i + 2)); i += 2; continue; }

    const name = /^[a-zA-Z@]+/.exec(s.slice(i + 1, i + 65))![0];
    const after = i + 1 + name.length;
    if (name in CHAR_CMDS && s.startsWith("{}", after)) { buf += CHAR_CMDS[name]; i = after + 2; continue; }
    const one = (cmd: Cmd | null) => !!cmd && !cmd.star && cmd.opts.length === 0;
    if (name === "textbf" || name === "textit" || name === "emph" || name === "underline" || name === "texttt") {
      const cmd = readCmd(s, i, 1);
      if (one(cmd) && cmd!.args.length === 1) {
        const m: JMark = name === "textbf" ? { type: "bold" } : name === "underline" ? { type: "underline" } : name === "texttt" ? { type: "code" }
          : { type: "italic", attrs: { cmd: name } };
        nested(cmd!.args[0], m);
        i = cmd!.end;
        continue;
      }
    }
    if (name === "textcolor") {
      const cmd = readCmd(s, i, 2);
      if (one(cmd) && cmd!.args.length === 2 && /^[a-zA-Z]+$/.test(cmd!.args[0])) {
        nested(cmd!.args[1], { type: "color", attrs: { name: cmd!.args[0] } });
        i = cmd!.end;
        continue;
      }
    }
    if (name === "href") {
      const cmd = readCmd(s, i, 2);
      // `\%` y `\#` son como se escriben esos caracteres en la dirección.
      const href = cmd && /^(?:[^\s{}\\%#]|\\[%#])+$/.test(cmd.args[0] ?? "") ? cmd.args[0].replace(/\\([%#])/g, "$1") : "";
      if (one(cmd) && cmd!.args.length === 2 && href && safeHref(href)) {
        nested(cmd!.args[1], { type: "link", attrs: { href } });
        i = cmd!.end;
        continue;
      }
    }
    if (name === "footnote") {
      const cmd = readCmd(s, i, 1);
      if (one(cmd) && cmd!.args.length === 1) {
        const inner = parseInline(cmd!.args[0]);
        if (inner.every((x) => x.type === "text" && !x.marks)) {
          leaf("footnote", { text: inner.map((x) => x.text).join("") });
          i = cmd!.end;
          continue;
        }
      }
    }
    // Cualquier otro comando: tal cual, como un trocito de código.
    const cmd = readCmd(s, i, Infinity, false);
    const end = cmd ? cmd.end : after;
    raw(s.slice(i, end));
    i = end;
  }
  flush();
  return out;
}

// ── Bloques ──

const plainPara = (n: JNode) => n.type === "paragraph" && n.attrs?.align === "justify";

/** Contenido de un entorno de varias líneas: lo que hay entre `\begin{…}` y `\end{…}`. */
function envInner(t: string, name: string): { opt: string | null; inner: string } | null {
  const begin = `\\begin{${name}}`;
  const end = `\\end{${name}}`;
  if (!t.startsWith(begin) || !t.endsWith(end)) return null;
  let body = t.slice(begin.length, t.length - end.length);
  let opt: string | null = null;
  const om = /^\[([a-zA-Z!]*)\]/.exec(body);
  if (om) { opt = om[1]; body = body.slice(om[0].length); }
  if (body.startsWith("\n")) body = body.slice(1);
  else if (/^[ \t]*\n/.test(body)) body = body.replace(/^[ \t]*\n/, "");
  else if (name !== "equation" && !MATH_ENVS.has(name)) return null; // contenido en la misma línea que \begin
  if (body.endsWith("\n")) body = body.slice(0, -1);
  else if (/\n[ \t]*$/.test(body)) body = body.replace(/\n[ \t]*$/, "");
  return { opt, inner: body };
}

function parseList(t: string, name: string, depth: number): JNode | null {
  const env = envInner(t, name);
  if (!env || env.opt !== null || depth > 6) return null;
  const s = env.inner;
  // Posiciones de los \item de este nivel.
  const items: number[] = [];
  let depthEnv = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === "%") { i = lineEnd(s, i); continue; }
    if (c !== "\\") continue;
    if (s.startsWith("\\begin{", i)) depthEnv++;
    else if (s.startsWith("\\end{", i)) depthEnv--;
    else if (depthEnv === 0 && s.startsWith("\\item", i) && !/[a-zA-Z@]/.test(s[i + 5] ?? "")) {
      if (s[i + 5] === "[") return null;
      items.push(i);
    }
    i++;
  }
  if (!items.length || s.slice(0, items[0]).trim()) return null;
  const content: JNode[] = [];
  for (let k = 0; k < items.length; k++) {
    const body = s.slice(items[k] + 5, k + 1 < items.length ? items[k + 1] : s.length).trim();
    const kids: JNode[] = [];
    for (const b of scanBlocks(body)) {
      const n = parseBlock(b.src, depth + 1);
      if (!plainPara(n) && n.type !== "bullet_list" && n.type !== "ordered_list") return null;
      kids.push(n);
    }
    if (!kids.length || kids[0].type !== "paragraph") kids.unshift(para());
    content.push({ type: "list_item", content: kids });
  }
  return { type: name === "itemize" ? "bullet_list" : "ordered_list", content };
}

function onlyParas(inner: string): JNode[] | null {
  const out: JNode[] = [];
  for (const b of scanBlocks(inner)) {
    const n = parseBlock(b.src, 1);
    if (!plainPara(n)) return null;
    out.push(n);
  }
  return out;
}

interface Graphic { path: string; kind: "image" | "input"; width: number | null; unit: string; opts: string | null }

function parseGraphic(c: Cmd): Graphic | null {
  if (c.star || c.args.length !== 1 || !/^[^\s{}\\%#$]+$/.test(c.args[0])) return null;
  if (c.name === "input") return c.opts.length ? null : { path: c.args[0], kind: "input", width: null, unit: "linewidth", opts: null };
  if (c.name !== "includegraphics" || c.opts.length > 1) return null;
  const o = c.opts[0];
  if (o === undefined) return { path: c.args[0], kind: "image", width: null, unit: "linewidth", opts: null };
  const m = /^\s*width\s*=\s*(\d*\.?\d*)\s*\\(linewidth|textwidth)\s*$/.exec(o);
  if (m && (m[1] === "" || Number(m[1]) > 0)) return { path: c.args[0], kind: "image", width: m[1] === "" ? 1 : Number(m[1]), unit: m[2], opts: null };
  return { path: c.args[0], kind: "image", width: null, unit: "linewidth", opts: o };
}

const graphicAttrs = (g: Graphic) => ({ path: g.path, kind: g.kind, width: g.width, unit: g.unit, opts: g.opts });

/** Las líneas interiores de figure/table: \centering, \caption, \label y lo propio de cada una. */
function floatLines(inner: string, other: (line: string, at: number) => boolean | null) {
  const res = { centered: false, caption: null as string | null, label: "", captionAbove: false, otherSeen: false };
  for (let i = firstNonWs(inner, 0); i < inner.length;) {
    if (inner.startsWith("\\begin{", i)) {
      const name = /^\\begin\{([^}]*)\}/.exec(inner.slice(i))?.[1] ?? "";
      const e = envEnd(inner, i, name);
      if (e < 0) return null;
      const r = other(inner.slice(i, e), i);
      if (!r) return null;
      res.otherSeen = true;
      i = firstNonWs(inner, e);
      continue;
    }
    const c = standalone(inner, i);
    if (!c) return null;
    if (c.name === "centering" && !c.args.length && !c.opts.length && !res.centered) res.centered = true;
    else if (c.name === "caption" && c.args.length === 1 && !c.opts.length && !c.star && res.caption === null) {
      res.caption = c.args[0];
      res.captionAbove = !res.otherSeen;
    } else if (c.name === "label" && c.args.length === 1 && /^[\w:.-]+$/.test(c.args[0]) && !res.label) res.label = c.args[0];
    else {
      const r = other(inner.slice(i, c.end), i);
      if (!r) return null;
      res.otherSeen = true;
    }
    i = firstNonWs(inner, c.end);
  }
  return res;
}

function parseFigure(t: string): JNode | null {
  const env = envInner(t, "figure");
  if (!env) return null;
  let g: Graphic | null = null;
  const fl = floatLines(env.inner, (line) => {
    if (g || line.startsWith("\\begin")) return null;
    const c = readCmd(line, 0);
    g = c ? parseGraphic(c) : null;
    return !!g;
  });
  if (!fl || !g) return null;
  return {
    type: "figure",
    attrs: { ...graphicAttrs(g), float: true, placement: env.opt ?? "", centered: fl.centered, label: fl.label, captionAbove: fl.captionAbove },
    content: [{ type: "caption", content: fl.caption ? parseInline(fl.caption) : [] }],
  };
}

/** Parte en celdas una fila de tabla (por `&` de primer nivel). */
function splitCells(row: string): string[] {
  const out: string[] = [];
  let depth = 0, start = 0;
  for (let i = 0; i < row.length; i++) {
    const c = row[i];
    if (c === "\\") { i++; continue; }
    if (c === "{") depth++;
    else if (c === "}") depth--;
    else if (c === "&" && depth === 0) { out.push(row.slice(start, i)); start = i + 1; }
  }
  out.push(row.slice(start));
  return out.map((x) => x.trim());
}

function parseTabular(t: string): { cols: string; rows: string[][] } | null {
  const m = /^\\begin\{tabular\}\{([lcr]+)\}/.exec(t);
  if (!m || !t.endsWith("\\end{tabular}")) return null;
  const body = t.slice(m[0].length, t.length - "\\end{tabular}".length);
  const tokens: ({ rule: string } | { row: string })[] = [];
  for (let i = firstNonWs(body, 0); i < body.length; i = firstNonWs(body, i)) {
    const r = /^\\(toprule|midrule|bottomrule)\b/.exec(body.slice(i, i + 12));
    if (r) { tokens.push({ rule: r[1] }); i += r[0].length; continue; }
    // Una fila: hasta el «\\» de primer nivel.
    let depth = 0, j = i, end = -1;
    for (; j < body.length; j++) {
      const c = body[j];
      if (c === "\\") {
        if (body[j + 1] === "\\" && depth === 0) { end = j; break; }
        j++;
        continue;
      }
      if (c === "{") depth++;
      else if (c === "}") depth--;
      else if (c === "%" || (c === "\n" && /^\n[ \t]*\n/.test(body.slice(j, j + 50)))) return null;
    }
    if (end < 0) return null;
    tokens.push({ row: body.slice(i, end) });
    i = end + 2;
    if (body[i] === "[" || body[i] === "*") return null;
  }
  const kinds = tokens.map((x) => ("rule" in x ? x.rule : "row")).join(",");
  if (!/^toprule,row,midrule(,row)*,bottomrule$/.test(kinds)) return null;
  const rows = tokens.filter((x): x is { row: string } => "row" in x).map((x) => splitCells(x.row));
  if (rows.some((r) => r.length !== m[1].length)) return null;
  return { cols: m[1], rows };
}

function parseTable(t: string): JNode | null {
  const env = envInner(t, "table");
  if (!env) return null;
  let tab: { cols: string; rows: string[][] } | null = null;
  const fl = floatLines(env.inner, (block) => {
    if (tab || !block.startsWith("\\begin{tabular}")) return null;
    tab = parseTabular(block);
    return !!tab;
  });
  if (!fl || !tab) return null;
  const { cols, rows } = tab as { cols: string; rows: string[][] };
  return {
    type: "tablefig",
    attrs: { cols, placement: env.opt ?? "", centered: fl.centered, label: fl.label, captionAbove: fl.captionAbove },
    content: [
      {
        type: "table",
        content: rows.map((r, ri) => ({
          type: "table_row",
          content: r.map((cell) => ({ type: ri === 0 ? "table_header" : "table_cell", attrs: { ...CELL_ATTRS }, content: parseInline(cell) })),
        })),
      },
      { type: "caption", content: fl.caption ? parseInline(fl.caption) : [] },
    ],
  };
}

function parseTitle(t: string): JNode | null {
  const fields: Record<string, string | null> = { title: null, author: null, date: null };
  let order = 0;
  const lines = t.split("\n");
  for (let k = 0; k < lines.length; k++) {
    const line = lines[k].trim();
    const c = standalone(line, 0);
    if (!c || c.star || c.opts.length) return null;
    const rank = ["title", "author", "date", "maketitle"].indexOf(c.name);
    if (rank < order) return null;
    order = rank + 1;
    if (c.name === "maketitle") {
      if (c.args.length || k !== lines.length - 1) return null;
    } else {
      if (c.args.length !== 1) return null;
      fields[c.name] = c.args[0];
    }
  }
  // Sin \title en el bloque, el título está en el preámbulo: si la hoja lo mostrara vacío
  // y se escribiera en él, se pisaría el autor y la fecha de allí.
  if (order !== 4 || fields.title === null) return null;
  const field = (type: string, v: string | null) => ({ type, content: v === null ? [] : parseInline(v) });
  const date = fields.date === null ? { type: "doc_date", content: [{ type: "raw_inline", attrs: { tex: "\\today" } }] } : field("doc_date", fields.date);
  return { type: "titleblock", content: [field("doc_title", fields.title), field("doc_author", fields.author ?? ""), date] };
}

/** Un bloque (ya separado por `scanBlocks`) a nodo. Lo que no se entiende queda como «raw». */
export function parseBlock(src: string, depth = 0): JNode {
  const raw: JNode = { type: "raw", attrs: { tex: src } };
  const t = src.trimEnd();
  if (t.startsWith("%")) {
    return NOTE_RE.test(t) && !t.includes("\n") ? { type: "note", attrs: { line: t } } : raw;
  }
  if (t.startsWith("\\begin{")) {
    const name = /^\\begin\{([^}]*)\}/.exec(t)![1];
    let n: JNode | null = null;
    if (name === "itemize" || name === "enumerate") n = parseList(t, name, depth);
    else if (MATH_ENVS.has(name)) {
      const env = envInner(t, name);
      if (env && env.opt === null) n = { type: "math_display", attrs: { tex: env.inner, env: name } };
    } else if (name === "quote") {
      const env = envInner(t, name);
      const ps = env && env.opt === null ? onlyParas(env.inner) : null;
      if (ps) n = { type: "blockquote", content: ps.length ? ps : [para()] };
    } else if (name === "center" || name === "flushleft" || name === "flushright") {
      const env = envInner(t, name);
      if (env && env.opt === null && !/\n[ \t\r]*\n/.test(env.inner)) {
        const ps = onlyParas(env.inner);
        if (ps && ps.length <= 1) n = para(ps[0]?.content ?? [], name === "center" ? "center" : name === "flushleft" ? "left" : "right");
      }
    } else if (name === "figure") n = parseFigure(t);
    else if (name === "table") n = parseTable(t);
    return n ?? raw;
  }
  if (t.startsWith("\\[")) {
    if (!t.endsWith("\\]")) return raw;
    let inner = t.slice(2, -2);
    if (inner.startsWith("\n")) inner = inner.slice(1);
    if (inner.endsWith("\n")) inner = inner.slice(0, -1);
    return { type: "math_display", attrs: { tex: inner, env: "bracket" } };
  }
  const c = standalone(t, 0);
  if (c && ["title", "author", "date", "maketitle"].includes(c.name)) return parseTitle(t) ?? raw;
  if (c && !PARA_CMDS.has(c.name) && c.end === t.length) {
    if (c.name in HEADINGS) {
      if (c.opts.length || c.args.length !== 1) return raw;
      const lm = /\\label\{([^{}]*)\}\s*$/.exec(t.slice(readCmd(t, 0, 1)!.end));
      if (t.slice(readCmd(t, 0, 1)!.end).trim() && !lm) return raw;
      if (lm && !/^[\w:.-]+$/.test(lm[1])) return raw;
      return { type: "heading", attrs: { level: HEADINGS[c.name], numbered: !c.star, label: lm?.[1] ?? "" }, content: parseInline(c.args[0]) };
    }
    if (c.name === "newpage" && !c.args.length && !c.opts.length && !c.star) return { type: "page_break" };
    if (c.name === "tableofcontents" && !c.args.length && !c.opts.length && !c.star) return { type: "toc" };
    if (c.name === "includegraphics") {
      const g = parseGraphic(c);
      return g ? { type: "figure", attrs: { ...graphicAttrs(g), float: false, placement: "", centered: false, label: "", captionAbove: false }, content: [{ type: "caption", content: [] }] } : raw;
    }
    if (c.name === "title" || c.name === "author" || c.name === "date" || c.name === "maketitle") return parseTitle(t) ?? raw;
    return raw;
  }
  if (/\n[ \t\r]*\n/.test(t)) return raw;
  // Los espacios al final de un párrafo se conservan como texto: quien escribe en la hoja
  // acaba de teclear uno, y si se perdieran al reanalizar (por un cambio ajeno) desaparecería.
  const sp = /[ \t]+$/.exec(src.replace(/\r+$/, ""))?.[0] ?? "";
  return para(parseInline(t + sp));
}

const cache = new Map<string, JNode>();
function parseBlockCached(src: string): JNode {
  let n = cache.get(src);
  if (!n) {
    n = parseBlock(src);
    if (cache.size > 4000) cache.clear();
    cache.set(src, n);
  }
  return n;
}

const emptyTitle = (): JNode => ({ type: "titleblock", content: [{ type: "doc_title", content: [] }, { type: "doc_author", content: [] }, { type: "doc_date", content: [] }] });

/** Analiza un archivo `.tex` completo. */
export function analizar(tex: string): Parsed {
  const bm = /\\begin\{document\}[^\n]*\n?/.exec(tex);
  let head = "", body = tex, tail = "";
  if (bm) {
    head = tex.slice(0, bm.index + bm[0].length);
    body = tex.slice(head.length);
    const e = body.lastIndexOf("\\end{document}");
    if (e >= 0) { tail = body.slice(e); body = body.slice(0, e); }
  }
  // El espacio inicial del cuerpo va con la cabecera.
  const lead = firstNonWs(body, 0);
  head += body.slice(0, lead);
  body = body.slice(lead);
  const blocks: Block[] = scanBlocks(body).map((b) => ({ node: parseBlockCached(b.src), src: b.src, sep: b.sep }));
  if (blocks[0]?.node.type !== "titleblock") blocks.unshift({ node: emptyTitle(), src: "", sep: "" });
  if (blocks.length === 1) blocks.push({ node: para(), src: "", sep: "" });
  return { head, blocks, tail };
}

/** ¿El archivo está marcado para abrirse en modo Visual? */
export const isVisual = (tex: string) => tex.startsWith(MODE_LINE);
