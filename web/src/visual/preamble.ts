// Preámbulo gestionado por Tinta en el «modo Visual». Módulo puro (sin DOM).

export type FontId = "lm" | "termes" | "heros" | "pagella";

export interface Formato {
  size: 10 | 11 | 12;
  font: FontId;
  margin: "normal" | "estrecho" | "ancho";
  spacing: "1" | "1.5" | "2";
  paper: "a4" | "carta";
}

export const DEFAULT_FORMAT: Formato = { size: 11, font: "lm", margin: "normal", spacing: "1", paper: "a4" };

export const FONTS: { id: FontId; label: string; css: string }[] = [
  { id: "lm", label: "Latin Modern (la de LaTeX)", css: '"KaTeX_Main", "Latin Modern Roman", "Times New Roman", serif' },
  { id: "termes", label: "Times", css: '"TeX Gyre Termes", "Times New Roman", Times, serif' },
  { id: "heros", label: "Helvetica / Arial", css: '"TeX Gyre Heros", Arial, Helvetica, sans-serif' },
  { id: "pagella", label: "Palatino", css: '"TeX Gyre Pagella", "Palatino Linotype", Palatino, "Book Antiqua", serif' },
];

const MARGIN_CM: Record<Formato["margin"], string> = { normal: "2.5", estrecho: "2", ancho: "3" };
const FONT_PKG: Record<string, string> = { termes: "texgyretermes", heros: "texgyreheros", pagella: "texgyrepagella" };

const MARK_MODE = "% !TINTA modo=visual";
const MARK_PRE = "% !TINTA preámbulo (lo gestiona Tinta; lo que añadas debajo de «fin» se respeta)";
const MARK_END = "% !TINTA fin";

/** Bloque canónico completo, de «% !TINTA modo=visual» a «% !TINTA fin\n». */
export function managedPreamble(f: Formato): string {
  const lines = [
    MARK_MODE,
    `\\documentclass[${f.size}pt,${f.paper === "carta" ? "letterpaper" : "a4paper"}]{article}`,
    MARK_PRE,
    "\\usepackage[spanish,es-noshorthands]{babel}",
    `\\usepackage[margin=${MARGIN_CM[f.margin]}cm]{geometry}`,
    "\\usepackage{graphicx,booktabs,xcolor,setspace,amsmath}",
  ];
  const pkg = FONT_PKG[f.font];
  if (pkg) {
    lines.push(
      "\\usepackage{fontspec}",
      `\\setmainfont{${pkg}}[Extension=.otf,UprightFont=*-regular,BoldFont=*-bold,ItalicFont=*-italic,BoldItalicFont=*-bolditalic]`,
    );
  }
  if (f.spacing === "1.5") lines.push("\\onehalfspacing");
  else if (f.spacing === "2") lines.push("\\doublespacing");
  lines.push("\\usepackage{hyperref}", MARK_END);
  return lines.join("\n") + "\n";
}

/** Posición (fin de línea incluido) del final de la línea «% !TINTA fin», o -1. */
function endOfManaged(head: string): { start: number; end: number } | null {
  const pre = /^% !TINTA preámbulo/m.exec(head);
  if (!pre) return null;
  const re = /^% !TINTA fin[^\r\n]*/gm;
  re.lastIndex = pre.index;
  const m = re.exec(head);
  if (!m) return null;
  let end = m.index + m[0].length;
  if (head[end] === "\r") end++;
  if (head[end] === "\n") end++;
  return { start: pre.index, end };
}

/** Lee el formato del preámbulo gestionado; null si no hay marcas válidas. */
export function readFormat(head: string): Formato | null {
  const span = endOfManaged(head);
  if (!span) return null;
  const before = head.slice(0, span.start);
  const cls = /\\documentclass(?:\[([^\]]*)\])?\{[^}]*\}/.exec(before);
  if (!cls) return null;
  const block = head.slice(span.start, span.end);
  const f: Formato = { ...DEFAULT_FORMAT };

  const opts = (cls[1] ?? "").split(",").map((s) => s.trim());
  for (const o of opts) {
    if (o === "10pt") f.size = 10;
    else if (o === "11pt") f.size = 11;
    else if (o === "12pt") f.size = 12;
    else if (o === "letterpaper") f.paper = "carta";
    else if (o === "a4paper") f.paper = "a4";
  }

  const geo = /\\usepackage\[[^\]]*margin=([\d.]+)cm[^\]]*\]\{geometry\}/.exec(block);
  if (geo) {
    const cm = parseFloat(geo[1]);
    f.margin = cm === 2 ? "estrecho" : cm === 3 ? "ancho" : "normal";
  }

  const font = /\\setmainfont\{([^}]*)\}/.exec(block);
  if (font) {
    const id = Object.keys(FONT_PKG).find((k) => FONT_PKG[k] === font[1].trim());
    if (id) f.font = id as FontId;
  }

  if (/^\\doublespacing\b/m.test(block)) f.spacing = "2";
  else if (/^\\onehalfspacing\b/m.test(block)) f.spacing = "1.5";
  return f;
}

/** Reescribe el bloque gestionado y deja intacto todo lo que sigue a «% !TINTA fin». */
export function writeFormat(head: string, f: Formato): string {
  if (!readFormat(head)) return head;
  const span = endOfManaged(head)!;
  // Todo lo anterior a la primera línea (el bloque canónico incluye modo y \documentclass).
  return managedPreamble(f) + head.slice(span.end);
}

/** Variables CSS para pintar la hoja (96 ppp). */
export function sheetVars(f: Formato): Record<string, string> {
  const cm = parseFloat(MARGIN_CM[f.margin]);
  const font = FONTS.find((x) => x.id === f.font) ?? FONTS[0];
  return {
    "--sheet-width": f.paper === "carta" ? "816px" : "794px",
    "--sheet-pad": `${Math.round((cm * 96) / 2.54)}px`,
    "--sheet-font": font.css,
    "--sheet-size": `${((f.size * 96) / 72).toFixed(2)}px`,
    "--sheet-leading": f.spacing === "1" ? "1.25" : f.spacing === "1.5" ? "1.6" : "2.0",
  };
}
