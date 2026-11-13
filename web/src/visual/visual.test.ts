// Pruebas del analizador y el serializador del modo Visual.
//   cd web && npm test
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import { analizar, parseBlock } from "./parse.ts";
import { serializar } from "./serialize.ts";
import { CELL_ATTRS, type Block, type JMark, type JNode, type Parsed } from "./model.ts";

const BS = "\\";

/** Las plantillas de src/templates.rs y projects.rs (cadenas r"…"). */
function rustTemplates(): string[] {
  const out: string[] = [];
  for (const f of ["../src/templates.rs", "../src/projects.rs"]) {
    const src = fs.readFileSync(new URL(`../../${f}`, import.meta.url), "utf8");
    for (const m of src.matchAll(/r#?"(\\documentclass[\s\S]*?|% !TINTA[\s\S]*?)"#?;/g)) out.push(m[1]);
  }
  return out;
}

// Comprobación de seguridad del compilador (src/compile/texcheck.rs), las partes que
// dependen del texto y no de comandos: rutas absolutas, `..` y `^^`.
const RE_DOTDOT = /(?:^|[^\w.])\.\.(?:[/\\]|$)|[/\\]\.\.(?:[/\\\s}\],]|$)/m;
const RE_ABS = /(?:^|[{[\s,="(])(?:\/[\w.~-]|~\/|[A-Za-z]:[/\\])/m;
const texcheck = (s: string) => (s.includes("^^") ? "^^" : RE_DOTDOT.exec(s)?.[0] ?? RE_ABS.exec(s)?.[0] ?? null);

const roundtrip = (x: string) => assert.equal(serializar(analizar(x)).text, x);

const SAMPLE = [
  "% !TINTA modo=visual",
  `${BS}documentclass[11pt,a4paper]{article}`,
  `${BS}begin{document}`,
  "",
  `${BS}title{Mi trabajo}`,
  `${BS}author{Ana}`,
  `${BS}date{${BS}today}`,
  `${BS}maketitle`,
  "",
  `${BS}section{Introducción}${BS}label{sec:intro}`,
  `Texto con ${BS}textbf{negrita} y ${BS}emph{énfasis}, 50${BS}% y $x^2$.`,
  "Sigue en otra línea.",
  "",
  `${BS}begin{itemize}`,
  "  \\item Uno",
  "  \\item Dos",
  `  ${BS}begin{enumerate}`,
  "    \\item Dos.uno",
  `  ${BS}end{enumerate}`,
  `${BS}end{itemize}`,
  "",
  "% NOTA [Ana · 1 ene]: revisar",
  `${BS}begin{table}[h]`,
  `  ${BS}centering`,
  `  ${BS}begin{tabular}{lr}`,
  `    ${BS}toprule`,
  `    A & B ${BS}${BS}`,
  `    ${BS}midrule`,
  `    1 & 2 ${BS}${BS}`,
  `    ${BS}bottomrule`,
  `  ${BS}end{tabular}`,
  `  ${BS}caption{Tabla.}`,
  `${BS}end{table}`,
  "",
  `${BS}vspace{1cm}`,
  `${BS}newpage`,
  `${BS}end{document}`,
  "",
].join("\n");

test("ida y vuelta exacta con las plantillas", () => {
  const ts = rustTemplates();
  assert.ok(ts.length >= 7, `solo ${ts.length} plantillas`);
  for (const t of ts) roundtrip(t);
});

test("ida y vuelta exacta con entradas deformes", () => {
  for (const x of [
    "", "\n", "   ", "hola", `${BS}begin{document}`, `${BS}begin{document}\n${BS}end{document}`,
    `${BS}documentclass{article}\n${BS}usepackage{x}\n`, // solo preámbulo
    `${BS}begin{document}\n${BS}textbf{sin cerrar\n\nmás\n${BS}end{document}\n`,
    `${BS}begin{document}\n${BS}begin{itemize}\n${BS}item a\n${BS}end{enumerate}\n${BS}end{document}`,
    `${BS}begin{document}\n${BS}begin{center}x\n${BS}end{document}`,
    `${BS}begin{document}\n$x\n\n}{ & # ^ _ ~ ${BS}\n${BS}[ sin cerrar\n${BS}end{document}`,
    `${BS}begin{document}\r\nWindows\r\n\r\nlíneas\r\n${BS}end{document}\r\n`,
    `a${BS}end{document}b${BS}end{document}c`,
    SAMPLE,
  ]) roundtrip(x);
});

test("lo que entiende y lo que deja como LaTeX", () => {
  const types = analizar(SAMPLE).blocks.map((b) => b.node.type);
  assert.deepEqual(types, ["titleblock", "heading", "paragraph", "bullet_list", "note", "tablefig", "raw", "page_break"]);
  const h = analizar(SAMPLE).blocks[1].node;
  assert.deepEqual(h.attrs, { level: 1, numbered: true, label: "sec:intro" });
  assert.equal(parseBlock(`${BS}begin{tikzpicture}\n${BS}end{tikzpicture}`).type, "raw");
  assert.equal(parseBlock(`${BS}begin{itemize}[nosep]\n${BS}item a\n${BS}end{itemize}`).type, "raw");
});

test("cambiar un bloque solo cambia su tramo", () => {
  const p = analizar(SAMPLE);
  const before = serializar(p).text;
  const i = p.blocks.findIndex((b) => b.node.type === "paragraph");
  const node = structuredClone(p.blocks[i].node);
  node.content![0].text = "Texto distinto";
  const after = serializar({ ...p, blocks: p.blocks.map((b, k) => (k === i ? { node } : b)) }).text;
  assert.notEqual(after, before);
  let a = 0;
  while (a < before.length && before[a] === after[a]) a++;
  let z = 0;
  while (before[before.length - 1 - z] === after[after.length - 1 - z] && z < before.length - a) z++;
  const start = before.indexOf(p.blocks[i].src!);
  assert.ok(a >= start && before.length - z <= start + p.blocks[i].src!.length, "el cambio se sale del párrafo");
});

test("bloques nuevos: separación correcta al añadir al final y en medio", () => {
  const p = analizar(`${BS}begin{document}\nUno\n${BS}end{document}\n`);
  const blocks: Block[] = [...p.blocks, { node: { type: "paragraph", attrs: { align: "justify" }, content: [{ type: "text", text: "Dos" }] } }];
  const t = serializar({ ...p, blocks }).text;
  assert.equal(t, `${BS}begin{document}\nUno\n\nDos\n${BS}end{document}\n`);
  assert.deepEqual(analizar(t).blocks.map((b) => b.node.type), ["titleblock", "paragraph", "paragraph"]);
});

test("el texto escrito nunca dispara la validación de seguridad", () => {
  const nasty = ["C:\\Windows", "a:/b", "km /h", "../x", "x/..", "..", "x ..", "~/casa", "a ^^ b", "(/x", "=/y", ":\\", "\u00a0/z", "...", "/..."];
  for (const s of nasty) {
    const doc = mk([para([{ type: "text", text: s }])]);
    const out = serializar(doc).text;
    assert.equal(texcheck(out), null, `«${s}» → ${out}`);
    assert.deepEqual(analizar(out).blocks[1].node, para([{ type: "text", text: s }]), `«${s}» no vuelve igual`);
  }
});

// ── Documentos al azar dentro del subconjunto ──

function para(content: JNode[], align = "justify"): JNode { return { type: "paragraph", attrs: { align }, content }; }
function mk(nodes: JNode[]): Parsed {
  return { head: `${BS}begin{document}\n`, blocks: [{ node: emptyTitle() }, ...nodes.map((node) => ({ node }))], tail: `${BS}end{document}\n` };
}
const emptyTitle = (): JNode => ({ type: "titleblock", content: [{ type: "doc_title", content: [] }, { type: "doc_author", content: [] }, { type: "doc_date", content: [] }] });

function rng(seed: number) {
  let s = seed >>> 0;
  return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 2 ** 32);
}

function gen(seed: number): JNode[] {
  const r = rng(seed);
  const pick = <T,>(xs: T[]): T => xs[Math.floor(r() * xs.length)];
  const ALPHA = "abcdeáéñü XYZ01,;:!?¿¡()\\{}&%$#_~^/.<>|\"'-\u00a0";
  const word = () => {
    let s = "";
    for (let i = 0, n = 1 + Math.floor(r() * 8); i < n; i++) s += pick([...ALPHA]);
    return s;
  };
  const MARKS: JMark[] = [{ type: "link", attrs: { href: "https://example.com/a" } }, { type: "color", attrs: { name: "red" } }, { type: "bold" },
    { type: "italic", attrs: { cmd: "textit" } }, { type: "italic", attrs: { cmd: "emph" } }, { type: "underline" }, { type: "code" }];
  const RANK = ["link", "color", "bold", "italic", "underline", "code"];
  const marks = (): JMark[] | undefined => {
    const out: JMark[] = [];
    for (const m of MARKS) if (r() < 0.15 && !out.some((x) => x.type === m.type)) out.push(m);
    out.sort((a, b) => RANK.indexOf(a.type) - RANK.indexOf(b.type));
    return out.length ? out : undefined;
  };
  /** Contenido en línea normalizado como lo dejaría ProseMirror (textos vecinos con las mismas marcas, unidos). */
  const inline = (opts: { breaks: boolean }): JNode[] => {
    const out: JNode[] = [];
    const n = Math.floor(r() * 6);
    for (let i = 0; i < n; i++) {
      const k = r();
      const m = marks();
      const withM = (x: JNode): JNode => (m ? { ...x, marks: m } : x);
      if (k < 0.55) out.push(withM({ type: "text", text: word() }));
      else if (k < 0.65) out.push(withM({ type: "math_inline", attrs: { tex: pick(["x^2", "a_b", "\\frac{1}{2}"]), delim: pick(["$", "paren"]) } }));
      else if (k < 0.72) out.push(withM({ type: "footnote", attrs: { text: word() } }));
      else if (k < 0.8) out.push(withM({ type: "raw_inline", attrs: { tex: pick(["\\today", "\\ref{fig:a}", "\\,", "\\cite{x}"]) } }));
      else if (opts.breaks && k < 0.9) out.push(withM({ type: "softbreak", attrs: { ws: pick(["\n", "\n  "]) } }));
      else if (opts.breaks) out.push(withM({ type: "hard_break", attrs: { ws: "\n" } }));
    }
    // Normalizar: nada de saltos al principio, al final ni seguidos; sin espacios junto a un salto ni en los bordes.
    const isBreak = (x?: JNode) => x?.type === "softbreak" || x?.type === "hard_break";
    let res: JNode[] = [];
    for (const x of out) {
      const last = res[res.length - 1];
      if (isBreak(x) && (!last || isBreak(last))) continue;
      if (x.type === "text" && last?.type === "text" && JSON.stringify(last.marks) === JSON.stringify(x.marks)) { last.text += x.text!; continue; }
      res.push(x);
    }
    while (isBreak(res[res.length - 1])) res.pop();
    res = res.map((x, i) => {
      if (x.type !== "text") return x;
      let t = x.text!;
      if (i === 0 || isBreak(res[i - 1])) t = t.replace(/^[\s\u00a0]+/, "");
      if (i === res.length - 1 || isBreak(res[i + 1])) t = t.replace(/[\s\u00a0]+$/, "");
      // Tras un comando con nombre, un espacio desaparecería al compilar, pero el texto se conserva.
      return { ...x, text: t };
    }).filter((x) => x.type !== "text" || x.text);
    // Volver a unir textos que quedaron juntos tras filtrar.
    const merged: JNode[] = [];
    for (const x of res) {
      const last = merged[merged.length - 1];
      if (x.type === "text" && last?.type === "text" && JSON.stringify(last.marks) === JSON.stringify(x.marks)) last.text += x.text!;
      else merged.push(x);
    }
    // Al quitar textos vacíos pueden quedar saltos en los bordes o seguidos: otra pasada.
    const clean: JNode[] = [];
    for (const x of merged) if (!(isBreak(x) && (!clean.length || isBreak(clean[clean.length - 1])))) clean.push(x);
    while (isBreak(clean[clean.length - 1])) clean.pop();
    const again = clean.some((x, i) => x.type === "text" && ((i === 0 || isBreak(clean[i - 1])) && /^[\s ]/.test(x.text!) || (i === clean.length - 1 || isBreak(clean[i + 1])) && /[\s ]$/.test(x.text!)));
    return again ? [] : clean;
  };
  const simple = () => inline({ breaks: false });
  const list = (depth: number): JNode => ({
    type: pick(["bullet_list", "ordered_list"]),
    content: Array.from({ length: 1 + Math.floor(r() * 3) }, () => {
      const kids: JNode[] = [para(inline({ breaks: true }))];
      if (depth < 2 && r() < 0.3) kids.push(list(depth + 1));
      if (r() < 0.2 && kids[0].content!.length) kids.push(para(inline({ breaks: true })));
      // Un párrafo extra vacío no se puede representar en LaTeX: se evita.
      return { type: "list_item", content: kids.filter((k, i) => i === 0 || k.type !== "paragraph" || k.content!.length) };
    }),
  });
  const blocks: JNode[] = [];
  for (let i = 0, n = 1 + Math.floor(r() * 8); i < n; i++) {
    const k = r();
    if (k < 0.3) {
      const c = inline({ breaks: true });
      if (c.length) blocks.push(para(c, pick(["justify", "justify", "center", "left", "right"])));
    } else if (k < 0.42) blocks.push({ type: "heading", attrs: { level: pick([1, 2, 3]), numbered: r() < 0.7, label: pick(["", "sec:x"]) }, content: simple() });
    else if (k < 0.55) blocks.push(list(0));
    else if (k < 0.6) {
      const ps = [para(inline({ breaks: true })), ...(r() < 0.5 ? [para(simple())] : [])].filter((p) => p.content!.length);
      blocks.push({ type: "blockquote", content: ps.length ? ps : [para([])] });
    }
    else if (k < 0.68) {
      const float = r() < 0.7;
      const cap = float ? simple() : [];
      blocks.push({
        type: "figure",
        attrs: {
          path: pick(["figuras/a.png", "graficas/b"]), kind: "image", width: pick([null, 1, 0.5, 0.75]), unit: pick(["linewidth", "textwidth"]), opts: null,
          float, placement: float ? pick(["", "h", "htbp"]) : "", centered: float && r() < 0.8, label: float ? pick(["", "fig:a"]) : "", captionAbove: float && cap.length > 0 && r() < 0.3,
        },
        content: [{ type: "caption", content: cap }],
      });
      const a = blocks[blocks.length - 1].attrs!;
      if (a.width === null) a.unit = "linewidth";
    } else if (k < 0.76) {
      const cols = 1 + Math.floor(r() * 3);
      const rows = 1 + Math.floor(r() * 3);
      const cap = simple();
      blocks.push({
        type: "tablefig",
        attrs: { cols: Array.from({ length: cols }, () => pick(["l", "c", "r"])).join(""), placement: pick(["", "h"]), centered: r() < 0.8, label: pick(["", "tab:a"]), captionAbove: cap.length > 0 && r() < 0.3 },
        content: [
          { type: "table", content: Array.from({ length: rows }, (_, ri) => ({ type: "table_row", content: Array.from({ length: cols }, () => ({ type: ri ? "table_cell" : "table_header", attrs: { ...CELL_ATTRS }, content: simple() })) })) },
          { type: "caption", content: cap },
        ],
      });
    } else if (k < 0.82) blocks.push({ type: "math_display", attrs: { tex: pick(["x = 1", "  a^2\n  + b^2", ""]), env: pick(["bracket", "equation", "align*"]) } });
    else if (k < 0.86) blocks.push({ type: "page_break" });
    else if (k < 0.89) blocks.push({ type: "toc" });
    else if (k < 0.93) blocks.push({ type: "note", attrs: { line: "% NOTA [Ana · 1 ene]: hola" } });
    else blocks.push({ type: "raw", attrs: { tex: pick([`${BS}vspace{1cm}`, `${BS}begin{tikzpicture}\n${BS}end{tikzpicture}`]) } });
  }
  if (!blocks.length) blocks.push(para([{ type: "text", text: "x" }]));
  return blocks;
}

test("analizar(serializar(d)) equivale a d para documentos al azar", () => {
  for (let seed = 1; seed <= 3000; seed++) {
    const nodes = gen(seed);
    const title: JNode = seed % 3 ? emptyTitle() : { type: "titleblock", content: [{ type: "doc_title", content: [{ type: "text", text: "T" }] }, { type: "doc_author", content: [] }, { type: "doc_date", content: [] }] };
    const doc: Parsed = { head: `${BS}begin{document}\n`, blocks: [{ node: title }, ...nodes.map((node) => ({ node }))], tail: `${BS}end{document}\n` };
    const out = serializar(doc).text;
    const back = analizar(out).blocks.map((b) => b.node);
    assert.deepEqual(back, [title, ...nodes], `semilla ${seed}:\n${out}`);
    assert.equal(texcheck(out), null, `semilla ${seed} dispara la validación:\n${out}`);
    roundtrip(out);
  }
});
