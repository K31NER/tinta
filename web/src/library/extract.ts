// Texto del PDF en bloques (párrafos) con su caja, para traducirlos y volver a
// escribirlos en el mismo sitio. Coordenadas en puntos PDF (origen abajo a la
// izquierda), las mismas que usa pdf-lib.

export interface Block {
  id: string;
  page: number;
  x: number;
  y: number;
  w: number;
  h: number;
  size: number;
  text: string;
  /** false: fórmula, número suelto o bibliografía: se queda como en el original. */
  translate: boolean;
  /** La fuente original es sin serifa (Helvetica al recomponer). */
  sans: boolean;
}

/** Lo que usamos de un ítem de texto de pdf.js. */
export interface TextItemLike {
  str: string;
  transform: number[];
  width: number;
  height: number;
  fontName?: string;
}

interface Line {
  text: string;
  x: number;
  right: number;
  y: number;
  size: number;
  sans: boolean;
}

/** Mismo criterio que `is_mostly_symbols` del servidor: menos de la mitad son palabras. */
export function isMostlySymbols(text: string): boolean {
  const total = [...text].filter((c) => !/\s/u.test(c)).length;
  if (total === 0) return true;
  let wordy = 0;
  for (const tok of text.split(/\s+/u)) {
    const core = tok.replace(/^[,.;:"'“”()]+|[,.;:"'“”()]+$/gu, "");
    const letters = [...core].length;
    const formula = /\p{Lu}/u.test([...core].slice(1).join("")) && /\p{Ll}/u.test(core);
    if (letters >= 3 && /^[\p{L}-]+$/u.test(core) && !formula) wordy += letters;
  }
  return wordy * 2 < total;
}

/** Al menos una palabra de verdad (3 letras o más, con minúsculas): «QKT dk» no lo es. */
function hasWord(text: string): boolean {
  return text.split(/[^\p{L}]+/u).some((w) => [...w].length >= 3 && /\p{Ll}/u.test(w));
}

const REFERENCES = /^(\d+\.?\s*)?(references|bibliography|referencias|bibliografía)$/iu;

/** Índice del título de la bibliografía, o `blocks.length` si no hay. */
export function referencesStart(blocks: Block[]): number {
  const i = blocks.findIndex((b) => REFERENCES.test(b.text.trim()));
  return i < 0 ? blocks.length : i;
}

function markReferences(blocks: Block[]): Block[] {
  for (let i = referencesStart(blocks); i < blocks.length; i++) blocks[i].translate = false;
  return blocks;
}

function joinText(a: string, b: string): string {
  // «transduc-» + «tion» → «transduction».
  if (/\p{L}-$/u.test(a) && /^\p{Ll}/u.test(b)) return a.slice(0, -1) + b;
  return `${a} ${b}`;
}

/** Bloques de una página a partir de sus ítems de texto (en el orden de pdf.js). */
export function blocksFromItems(page: number, items: TextItemLike[], sansFonts: Set<string> = new Set()): Block[] {
  // 1. Líneas: ítems seguidos a la misma altura y sin un hueco grande.
  const lines: Line[] = [];
  for (const it of items) {
    const str = it.str.replace(/\s+/gu, " ");
    if (!str.trim()) continue;
    const [a, b, , d, x, y] = it.transform;
    const size = Math.round(Math.max(Math.hypot(a, b), Math.abs(d), it.height || 0) * 10) / 10;
    const right = x + it.width;
    // La línea a la que pertenece: una de las últimas, a su altura y dentro de su
    // anchura o justo a continuación (pdf.js entrega a veces símbolos como √ fuera
    // de orden, en medio de una línea ya empezada).
    const last = lines
      .slice(-4)
      .reverse()
      .find((l) => Math.abs(l.y - y) < Math.max(size, l.size) * 0.45 && x >= l.x - size && x - l.right < size * 1.5);
    if (last) {
      const gap = x - last.right > size * 0.15 || /\s$/u.test(last.text) || /^\s/u.test(str);
      last.text = gap ? `${last.text.trimEnd()} ${str.trimStart()}` : last.text + str;
      last.right = Math.max(last.right, right);
      last.size = Math.max(last.size, size);
      continue;
    }
    lines.push({ text: str, x, right, y, size, sans: sansFonts.has(it.fontName ?? "") });
  }

  // 2. Párrafos: líneas consecutivas del mismo tamaño, del mismo margen y sin un salto grande.
  type Para = { lines: Line[]; leading: number | null };
  const paras: Para[] = [];
  for (const l of lines) {
    const p = paras[paras.length - 1];
    const prev = p?.lines[p.lines.length - 1];
    if (p && prev) {
      const gap = prev.y - l.y;
      const leading = p.leading ?? l.size * 1.2;
      const sameSize = Math.abs(prev.size - l.size) < 0.6;
      const sameColumn = Math.abs(p.lines[0].x - l.x) < l.size * 2 || Math.abs(prev.x - l.x) < l.size * 0.5;
      if (sameSize && sameColumn && gap > 0 && gap <= leading * 1.4) {
        p.leading ??= gap;
        p.lines.push(l);
        continue;
      }
    }
    paras.push({ lines: [l], leading: null });
  }

  // 3. Bloques con su caja.
  const blocks = paras.map((p, i): Block => {
    const size = Math.max(...p.lines.map((l) => l.size));
    const x = Math.min(...p.lines.map((l) => l.x));
    const right = Math.max(...p.lines.map((l) => l.right));
    const top = p.lines[0].y + size * 0.9;
    const bottom = p.lines[p.lines.length - 1].y - size * 0.25;
    const text = p.lines.map((l) => l.text.trim()).reduce(joinText);
    return {
      id: `p${page}-${i}`,
      page,
      x,
      y: bottom,
      w: right - x,
      h: top - bottom,
      size,
      text,
      translate: !isMostlySymbols(text) && hasWord(text),
      sans: p.lines.filter((l) => l.sans).length * 2 > p.lines.length,
    };
  });
  return markReferences(blocks);
}

/** Todos los bloques del PDF (vacío si no tiene texto seleccionable). */
export async function extractBlocks(data: ArrayBuffer): Promise<Block[]> {
  const pdfjs = await import("pdfjs-dist");
  pdfjs.GlobalWorkerOptions.workerSrc = "/assets/pdf.worker.js";
  const task = pdfjs.getDocument({ data: new Uint8Array(data.slice(0)) });
  const doc = await task.promise;
  try {
    const out: Block[] = [];
    for (let n = 1; n <= doc.numPages; n++) {
      const page = await doc.getPage(n);
      const content = await page.getTextContent();
      // pdf.js da «sans-serif» o «serif» genéricos para las fuentes incrustadas: solo
      // un nombre concreto (Helvetica, Arial, … Sans) cuenta como sin serifa.
      const sans = new Set(Object.entries(content.styles).filter(([, s]) => !/^(sans-serif|serif|monospace)$/iu.test(s.fontFamily) && /sans|helvetica|arial/iu.test(s.fontFamily)).map(([k]) => k));
      const items = content.items.filter((i): i is (typeof i & TextItemLike) => "str" in i);
      out.push(...blocksFromItems(n, items, sans));
    }
    return markReferences(out);
  } finally {
    void task.destroy();
  }
}
