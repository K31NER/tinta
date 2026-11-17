// PDF traducido: el mismo PDF, con el texto de cada bloque traducido escrito en su
// caja. El inglés de esos bloques se quita del contenido de la página (no solo se
// tapa), para que buscar o copiar no lo mezcle con el español. Figuras, fórmulas y
// todo lo demás quedan tal cual.

import { PDFArray, PDFDocument, PDFName, PDFRawStream, StandardFonts, decodePDFRawStream, rgb, type PDFFont, type PDFPage } from "pdf-lib";
import type { Block } from "./extract.ts";

const MIN_SIZE = 5;
/** Interlineado, en múltiplos del tamaño de letra. */
const LEADING = 1.12;

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Reparte `text` en líneas de ancho `w` dentro de alto `h`, bajando el tamaño de
 *  0,5 en 0,5 pt desde `size` hasta 5 pt. `null` si no cabe ni así. */
export function fitText(text: string, w: number, h: number, size: number, measure: (s: string, size: number) => number): { lines: string[]; size: number } | null {
  const words = text.split(/\s+/u).filter(Boolean);
  for (let s = Math.floor(size * 2) / 2; s >= MIN_SIZE; s -= 0.5) {
    const lines: string[] = [];
    let cur = "";
    let ok = true;
    for (const word of words) {
      if (measure(word, s) > w) {
        ok = false;
        break;
      }
      const next = cur ? `${cur} ${word}` : word;
      if (measure(next, s) <= w) cur = next;
      else {
        lines.push(cur);
        cur = word;
      }
    }
    if (!ok) continue;
    if (cur) lines.push(cur);
    if ((lines.length - 1) * s * LEADING + s * 1.15 <= h + 0.5) return { lines, size: s };
  }
  return null;
}

// ── Contenido de la página ──

type M = [number, number, number, number, number, number];
const ID: M = [1, 0, 0, 1, 0, 0];
const mul = (a: M, b: M): M => [
  a[0] * b[0] + a[1] * b[2],
  a[0] * b[1] + a[1] * b[3],
  a[2] * b[0] + a[3] * b[2],
  a[2] * b[1] + a[3] * b[3],
  a[4] * b[0] + a[5] * b[2] + b[4],
  a[4] * b[1] + a[5] * b[3] + b[5],
];

const isWhite = (c: number) => c === 0 || c === 9 || c === 10 || c === 12 || c === 13 || c === 32;
const isDelim = (c: number) => c === 40 || c === 41 || c === 60 || c === 62 || c === 91 || c === 93 || c === 123 || c === 125 || c === 47 || c === 37;

/** Quita del flujo de contenido las órdenes de texto (`Tj`, `TJ`, `'`, `"`) que
 *  empiezan dentro de alguna caja. Sigue `cm`, `q`/`Q` y la matriz de texto. */
export function stripTextIn(src: Uint8Array, boxes: Box[]): Uint8Array {
  const cuts: [number, number, string][] = [];
  const inside = (x: number, y: number) => boxes.some((b) => x >= b.x - 1 && x <= b.x + b.w + 1 && y >= b.y - 1 && y <= b.y + b.h + 1);
  let ctm: M = ID;
  const stack: M[] = [];
  let tm: M = ID;
  let tlm: M = ID;
  let leading = 0;
  let nums: number[] = [];
  let opStart = -1; // dónde empiezan los operandos de la orden en curso
  let depth = 0; // dentro de [ ] o << >>
  const n = src.length;
  let i = 0;
  const td = (tx: number, ty: number) => {
    tlm = mul([1, 0, 0, 1, tx, ty], tlm);
    tm = tlm;
  };
  const operand = (start: number) => {
    if (opStart < 0) opStart = start;
  };
  while (i < n) {
    const c = src[i];
    if (isWhite(c)) {
      i++;
      continue;
    }
    if (c === 37) {
      // comentario
      while (i < n && src[i] !== 10 && src[i] !== 13) i++;
      continue;
    }
    const start = i;
    if (c === 40) {
      // (cadena) con paréntesis anidados y escapes
      let lvl = 0;
      for (; i < n; i++) {
        if (src[i] === 92) i++;
        else if (src[i] === 40) lvl++;
        else if (src[i] === 41 && --lvl === 0) break;
      }
      i++;
      operand(start);
      if (depth === 0) nums.push(NaN);
      continue;
    }
    if (c === 60 && src[i + 1] === 60) {
      depth++;
      i += 2;
      operand(start);
      continue;
    }
    if (c === 62 && src[i + 1] === 62) {
      depth--;
      i += 2;
      continue;
    }
    if (c === 60) {
      // <hex>
      while (i < n && src[i] !== 62) i++;
      i++;
      operand(start);
      if (depth === 0) nums.push(NaN);
      continue;
    }
    if (c === 91 || c === 123) {
      depth++;
      i++;
      operand(start);
      continue;
    }
    if (c === 93 || c === 125) {
      depth--;
      i++;
      if (depth === 0) nums.push(NaN);
      continue;
    }
    // nombre, número u orden
    i++;
    while (i < n && !isWhite(src[i]) && !isDelim(src[i])) i++;
    let tok = "";
    for (let k = start; k < i; k++) tok += String.fromCharCode(src[k]);
    if (c === 47 || depth > 0) {
      operand(start);
      if (depth === 0 && c === 47) nums.push(NaN);
      continue;
    }
    const v = Number(tok);
    if (tok !== "" && !Number.isNaN(v) && /^[+\-.\d]/u.test(tok)) {
      operand(start);
      nums.push(v);
      continue;
    }
    // Es una orden.
    const from = opStart < 0 ? start : opStart;
    const a = nums;
    const show = () => {
      const p = mul(tm, ctm);
      return inside(p[4], p[5]);
    };
    switch (tok) {
      case "q":
        stack.push(ctm);
        break;
      case "Q":
        ctm = stack.pop() ?? ID;
        break;
      case "cm":
        if (a.length >= 6) ctm = mul(a.slice(-6) as M, ctm);
        break;
      case "BT":
        tm = tlm = ID;
        break;
      case "Tm":
        if (a.length >= 6) tm = tlm = a.slice(-6) as M;
        break;
      case "Td":
        td(a[a.length - 2] ?? 0, a[a.length - 1] ?? 0);
        break;
      case "TD":
        leading = -(a[a.length - 1] ?? 0);
        td(a[a.length - 2] ?? 0, a[a.length - 1] ?? 0);
        break;
      case "TL":
        leading = a[a.length - 1] ?? 0;
        break;
      case "T*":
        td(0, -leading);
        break;
      case "Tj":
      case "TJ":
        if (show()) cuts.push([from, i, ""]);
        break;
      case "'":
      case '"':
        td(0, -leading);
        if (show()) cuts.push([from, i, "T*"]);
        break;
      case "BI": {
        // Imagen en línea: saltar hasta « EI ».
        while (i < n && !(isWhite(src[i - 1]) && src[i] === 69 && src[i + 1] === 73 && (i + 2 >= n || isWhite(src[i + 2])))) i++;
        i += 2;
        break;
      }
    }
    nums = [];
    opStart = -1;
  }
  if (!cuts.length) return src;
  const parts: Uint8Array[] = [];
  let last = 0;
  for (const [s, e, rep] of cuts) {
    parts.push(src.subarray(last, s), new TextEncoder().encode(rep));
    last = e;
  }
  parts.push(src.subarray(last));
  const out = new Uint8Array(parts.reduce((t, p) => t + p.length, 0));
  let o = 0;
  for (const p of parts) {
    out.set(p, o);
    o += p.length;
  }
  return out;
}

function overlap(a: Box, b: Box): number {
  const w = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
  const h = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
  return w > 0 && h > 0 ? w * h : 0;
}

/** Contenido decodificado de la página (todas sus partes, en orden). */
function pageContent(page: PDFPage): Uint8Array | null {
  const contents = page.node.Contents();
  const streams = contents instanceof PDFArray ? contents.asArray().map((r) => page.doc.context.lookup(r)) : [contents];
  const parts: Uint8Array[] = [];
  for (const s of streams) {
    if (!(s instanceof PDFRawStream)) return null;
    parts.push(decodePDFRawStream(s).decode(), new Uint8Array([10]));
  }
  const out = new Uint8Array(parts.reduce((t, p) => t + p.length, 0));
  let o = 0;
  for (const p of parts) {
    out.set(p, o);
    o += p.length;
  }
  return out;
}

/** El PDF original con los bloques traducidos. Un bloque se queda como en el original
 *  si su traducción es `null`, si tiene caracteres que la fuente no puede escribir o si
 *  no cabe en su caja ni a 5 pt. */
export async function composeTranslated(original: ArrayBuffer, blocks: Block[], translations: Record<string, string | null>): Promise<Uint8Array> {
  const doc = await PDFDocument.load(original.slice(0));
  const serif = await doc.embedFont(StandardFonts.TimesRoman);
  const sans = await doc.embedFont(StandardFonts.Helvetica);
  const pages = doc.getPages();
  const byPage = new Map<number, { b: Block; font: PDFFont; lines: string[]; size: number }[]>();
  for (const b of blocks) {
    const t = translations[b.id];
    if (!b.translate || typeof t !== "string" || !t.trim() || !pages[b.page - 1]) continue;
    const font = b.sans ? sans : serif;
    let fit: { lines: string[]; size: number } | null;
    try {
      fit = fitText(t, b.w, b.h, b.size, (s, size) => font.widthOfTextAtSize(s, size));
    } catch {
      continue; // carácter fuera de la codificación de la fuente
    }
    if (!fit) continue;
    const list = byPage.get(b.page) ?? [];
    // Si pisa a otro bloque ya aceptado, se queda como el original (no se tapan entre sí).
    if (list.some((o) => overlap(o.b, b) > 0.2 * Math.min(o.b.w * o.b.h, b.w * b.h))) continue;
    list.push({ b, font, ...fit });
    byPage.set(b.page, list);
  }
  for (const [n, list] of byPage) {
    const page = pages[n - 1];
    const content = pageContent(page);
    if (content) {
      const stripped = stripTextIn(content, list.map((x) => x.b));
      if (stripped !== content) page.node.set(PDFName.of("Contents"), doc.context.register(doc.context.flateStream(stripped)));
    }
    for (const { b, font, lines, size } of list) {
      page.drawRectangle({ x: b.x - 1, y: b.y - 1, width: b.w + 2, height: b.h + 2, color: rgb(1, 1, 1) });
      const top = b.y + b.h;
      lines.forEach((line, k) => page.drawText(line, { x: b.x, y: top - size * 0.9 - k * size * LEADING, size, font, color: rgb(0, 0, 0) }));
    }
  }
  return doc.save();
}
