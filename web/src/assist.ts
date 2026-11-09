// Ayudas para redactar: autocompletado de \ref y \cite con lo que hay en el proyecto.
import { startCompletion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
import { EditorState, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { symbols, type Symbols } from "./api";

/** Etiquetas, bibliografía y esquema del proyecto, con una caché corta.
 *  `latest` es la última copia conocida: el autocompletado la usa al instante
 *  (sin esperar a la red) y pide una actualización en segundo plano. */
export class ProjectSymbols {
  private cache: { at: number; data: Promise<Symbols> } | null = null;
  latest: Symbols = { labels: [], bib: [], outline: [] };
  constructor(private project: string) {}

  get(): Promise<Symbols> {
    if (!this.cache || Date.now() - this.cache.at > 3000) {
      const data = symbols(this.project)
        .then((s) => (this.latest = s))
        .catch(() => this.latest);
      this.cache = { at: Date.now(), data };
    }
    return this.cache.data;
  }

  invalidate(): void { this.cache = null; }
}

// Comandos de referencia y de cita habituales (amsmath, hyperref, cleveref, natbib, biblatex).
const REF = /\\(?:ref|eqref|autoref|[cC]ref|cpageref|pageref|nameref|vref|labelcref)\*?\{([^{}]*)$/;
const CITE = /\\(?:cite[a-zA-Z]*|[pP]arencite|[tT]extcite|[aA]utocite|footcite|smartcite|supercite|fullcite|nocite)\*?(?:\[[^\]]*\]){0,2}\{([^{}]*)$/;

const shortAuthors = (a: string) => {
  const names = a.split(/\s+and\s+/i).map((n) => (n.includes(",") ? n.split(",")[0] : n.trim().split(/\s+/).pop() ?? "").trim()).filter(Boolean);
  return names.length > 2 ? `${names[0]} et al.` : names.join(" y ");
};

function source(sym: ProjectSymbols) {
  return (ctx: CompletionContext): CompletionResult | null => {
    const line = ctx.state.doc.lineAt(ctx.pos);
    const before = line.text.slice(0, ctx.pos - line.from);
    const ref = REF.exec(before);
    const cite = ref ? null : CITE.exec(before);
    const m = ref ?? cite;
    if (!m) return null;
    // En \cite{a, b|} solo se completa la clave que se está escribiendo.
    const typed = cite ? m[1].slice(m[1].lastIndexOf(",") + 1).replace(/^\s+/, "") : m[1];
    const from = ctx.pos - typed.length;
    const s = sym.latest;
    void sym.get(); // refresca en segundo plano para la próxima vez
    const options = ref
      ? s.labels.map((l) => ({ label: l.key, detail: l.context, info: `${l.file}:${l.line}`, type: "variable" }))
      : s.bib.map((b) => ({
          label: b.key,
          detail: [shortAuthors(b.author), b.year].filter(Boolean).join(", "),
          info: b.title ? `${b.title}\n${b.file}` : b.file,
          type: "text",
        }));
    if (options.length === 0) {
      return { from, options: [{ label: typed || " ", displayLabel: ref ? "No hay \\label en el proyecto" : "No hay entradas en los .bib del proyecto", apply: typed, type: "keyword", boost: -99 }], filter: false };
    }
    return { from, options, validFor: /^[^,}\s]*$/ };
  };
}

/** Autocompletado de \ref{…} y \cite{…}; se abre solo al escribir la llave (o la coma en \cite). */
export function latexAssist(sym: ProjectSymbols): Extension {
  // La fuente se crea UNA vez: CodeMirror la compara por identidad en cada
  // transacción; si fuera nueva cada vez, descartaría los resultados en bucle.
  const data = [{ autocomplete: source(sym) }];
  return [
    EditorState.languageData.of(() => data),
    EditorView.updateListener.of((u) => {
      if (!u.docChanged || !u.transactions.some((tr) => tr.isUserEvent("input.type"))) return;
      const pos = u.state.selection.main.head;
      const line = u.state.doc.lineAt(pos);
      const before = line.text.slice(0, pos - line.from);
      if (/[{,]\s*$/.test(before) && (REF.test(before) || CITE.test(before))) {
        setTimeout(() => startCompletion(u.view), 0);
      }
    }),
  ];
}
