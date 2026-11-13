// Comentarios entre colaboradores. Un comentario es una línea del propio documento:
//
//     % NOTA [Ana · 12 nov]: revisar esta cifra
//
// LaTeX la ignora (empieza por %), viaja con el archivo (git, .zip, Overleaf) y
// todos la ven al instante porque es texto compartido. En el editor se pinta como
// una nota, y el panel «Comentarios» las lista para saltar a ellas o resolverlas.
import { RangeSetBuilder, type Extension, type Text } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from "@codemirror/view";

const NOTE = /^\s*%\s*NOTA\s*\[([^\]]*)\]:\s?(.*)$/;

export interface Note { line: number; from: number; to: number; author: string; text: string }

/** Comentarios de un documento, en orden. */
export function findNotes(doc: Text): Note[] {
  const out: Note[] = [];
  for (let n = 1; n <= doc.lines; n++) {
    const line = doc.line(n);
    if (line.length > 2000 || !line.text.includes("NOTA")) continue;
    const m = NOTE.exec(line.text);
    if (m) out.push({ line: n, from: line.from, to: line.to, author: m[1].trim(), text: m[2].trim() });
  }
  return out;
}

/** La línea de un comentario nuevo (sin salto de línea final). */
export function noteLine(author: string, text: string): string {
  const day = new Date().toLocaleDateString("es", { day: "numeric", month: "short" });
  const who = author.replace(/[[\]\n]/g, " ").trim() || "Anónimo";
  return `% NOTA [${who} · ${day}]: ${text.replace(/\s+/g, " ").trim()}`;
}

const mark = Decoration.line({ class: "cm-note-line" });

/** Pinta las líneas de comentario como notas. */
export function notesExtension(): Extension {
  const build = (view: EditorView): DecorationSet => {
    const b = new RangeSetBuilder<Decoration>();
    for (const { from, to } of view.visibleRanges) {
      for (let pos = from; pos <= to;) {
        const line = view.state.doc.lineAt(pos);
        if (line.text.includes("NOTA") && NOTE.test(line.text)) b.add(line.from, line.from, mark);
        pos = line.to + 1;
      }
    }
    return b.finish();
  };
  return ViewPlugin.fromClass(class {
    decorations: DecorationSet;
    constructor(view: EditorView) { this.decorations = build(view); }
    update(u: ViewUpdate) { if (u.docChanged || u.viewportChanged) this.decorations = build(u.view); }
  }, { decorations: (v) => v.decorations });
}
