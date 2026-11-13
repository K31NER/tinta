// Ayudas para redactar: autocompletado de comandos, entornos (\begin…\end),
// rutas de archivos del proyecto, y de \ref y \cite con lo que hay en el proyecto.
import { snippet, snippetCompletion, startCompletion, type Completion, type CompletionContext, type CompletionResult } from "@codemirror/autocomplete";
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
// Comandos que llevan una ruta de archivo del proyecto.
const PATH = /\\(includegraphics|input|include|subfile|bibliography|addbibresource|lstinputlisting)(?:\[[^\]]*\])?\{([^{}]*)$/;
const BEGIN = /\\begin\{([a-zA-Z*]*)$/;
const COMMAND = /\\[a-zA-Z]*$/;

const shortAuthors = (a: string) => {
  const names = a.split(/\s+and\s+/i).map((n) => (n.includes(",") ? n.split(",")[0] : n.trim().split(/\s+/).pop() ?? "").trim()).filter(Boolean);
  return names.length > 2 ? `${names[0]} et al.` : names.join(" y ");
};

function refSource(sym: ProjectSymbols) {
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

// ── Comandos ──
// [comando, qué es, plantilla opcional (con ${huecos} que se recorren con Tab)]
const COMMANDS: [string, string, string?][] = [
  ["\\section", "sección", "\\section{${título}}"],
  ["\\subsection", "subsección", "\\subsection{${título}}"],
  ["\\subsubsection", "apartado", "\\subsubsection{${título}}"],
  ["\\paragraph", "párrafo con título", "\\paragraph{${título}}"],
  ["\\chapter", "capítulo (report, book)", "\\chapter{${título}}"],
  ["\\textbf", "negrita", "\\textbf{${texto}}"],
  ["\\textit", "cursiva", "\\textit{${texto}}"],
  ["\\emph", "énfasis", "\\emph{${texto}}"],
  ["\\underline", "subrayado", "\\underline{${texto}}"],
  ["\\texttt", "letra de máquina", "\\texttt{${texto}}"],
  ["\\textsc", "versalitas", "\\textsc{${texto}}"],
  ["\\textcolor", "texto de color (xcolor)", "\\textcolor{${color}}{${texto}}"],
  ["\\footnote", "nota al pie", "\\footnote{${texto}}"],
  ["\\label", "etiqueta para referenciar", "\\label{${clave}}"],
  ["\\ref", "referencia a una etiqueta", "\\ref{${}}"],
  ["\\eqref", "referencia a una ecuación", "\\eqref{${}}"],
  ["\\cite", "cita bibliográfica", "\\cite{${}}"],
  ["\\href", "enlace (hyperref)", "\\href{${url}}{${texto}}"],
  ["\\url", "dirección web", "\\url{${url}}"],
  ["\\includegraphics", "imagen (graphicx)", "\\includegraphics[width=${0.8}\\linewidth]{${}}"],
  ["\\caption", "pie de figura o tabla", "\\caption{${texto}}"],
  ["\\centering", "centrar el contenido"],
  ["\\item", "elemento de lista"],
  ["\\input", "incluir otro archivo .tex", "\\input{${}}"],
  ["\\include", "incluir un capítulo", "\\include{${}}"],
  ["\\usepackage", "cargar un paquete", "\\usepackage{${paquete}}"],
  ["\\documentclass", "clase del documento", "\\documentclass[${11pt}]{${article}}"],
  ["\\title", "título del documento", "\\title{${título}}"],
  ["\\author", "autor", "\\author{${nombre}}"],
  ["\\date", "fecha", "\\date{${\\today}}"],
  ["\\maketitle", "escribir el título"],
  ["\\tableofcontents", "índice"],
  ["\\listoffigures", "índice de figuras"],
  ["\\listoftables", "índice de tablas"],
  ["\\newpage", "salto de página"],
  ["\\clearpage", "salto de página (coloca antes las figuras)"],
  ["\\noindent", "sin sangría"],
  ["\\vspace", "espacio vertical", "\\vspace{${1em}}"],
  ["\\hspace", "espacio horizontal", "\\hspace{${1em}}"],
  ["\\newcommand", "definir un comando", "\\newcommand{\\${nombre}}[${1}]{${definición}}"],
  ["\\bibliography", "archivo .bib (BibTeX)", "\\bibliography{${}}"],
  ["\\bibliographystyle", "estilo de la bibliografía", "\\bibliographystyle{${plain}}"],
  ["\\printbibliography", "bibliografía (biblatex)"],
  ["\\toprule", "línea superior de tabla (booktabs)"],
  ["\\midrule", "línea intermedia de tabla (booktabs)"],
  ["\\bottomrule", "línea inferior de tabla (booktabs)"],
  ["\\hline", "línea horizontal de tabla"],
  ["\\multicolumn", "celda que ocupa varias columnas", "\\multicolumn{${2}}{${c}}{${texto}}"],
  // Matemáticas
  ["\\frac", "fracción", "\\frac{${num}}{${den}}"],
  ["\\sqrt", "raíz", "\\sqrt{${x}}"],
  ["\\sum", "sumatoria", "\\sum_{${i=1}}^{${n}}"],
  ["\\prod", "productoria", "\\prod_{${i=1}}^{${n}}"],
  ["\\int", "integral", "\\int_{${a}}^{${b}}"],
  ["\\lim", "límite", "\\lim_{${x \\to \\infty}}"],
  ["\\left", "delimitador que crece", "\\left( ${} \\right)"],
  ["\\mathbb", "letra de conjunto", "\\mathbb{${R}}"],
  ["\\mathbf", "negrita matemática", "\\mathbf{${x}}"],
  ["\\mathrm", "letra recta en fórmulas", "\\mathrm{${d}}"],
  ["\\text", "texto dentro de una fórmula", "\\text{${texto}}"],
  ["\\overline", "barra encima", "\\overline{${x}}"],
  ["\\hat", "sombrero", "\\hat{${x}}"],
  ["\\vec", "vector", "\\vec{${v}}"],
  ...["alpha", "beta", "gamma", "delta", "epsilon", "theta", "lambda", "mu", "pi", "rho", "sigma", "tau", "phi", "omega", "Delta", "Sigma", "Omega"]
    .map((g): [string, string] => [`\\${g}`, "letra griega"]),
  ...([["cdot", "punto de multiplicar"], ["times", "por"], ["div", "dividido"], ["pm", "más menos"], ["leq", "menor o igual"], ["geq", "mayor o igual"],
    ["neq", "distinto"], ["approx", "aproximadamente"], ["infty", "infinito"], ["partial", "derivada parcial"], ["nabla", "nabla"],
    ["in", "pertenece"], ["subset", "subconjunto"], ["cup", "unión"], ["cap", "intersección"], ["forall", "para todo"], ["exists", "existe"],
    ["rightarrow", "flecha"], ["Rightarrow", "implica"], ["Leftrightarrow", "si y solo si"], ["ldots", "puntos suspensivos"], ["quad", "espacio"]] as [string, string][])
    .map(([c, d]): [string, string] => [`\\${c}`, d]),
];

const commandOptions: Completion[] = COMMANDS.map(([label, detail, tpl]) =>
  tpl ? snippetCompletion(tpl, { label, detail, type: "function" }) : { label, detail, type: "keyword" });
// \begin como comando: deja el cursor en la llave para elegir el entorno.
commandOptions.push({ label: "\\begin", detail: "entorno (figura, tabla, lista…)", type: "keyword", boost: 5, apply: (view, _c, from, to) => {
  view.dispatch({ changes: { from, to, insert: "\\begin{" }, selection: { anchor: from + 7 }, userEvent: "input.complete" });
  setTimeout(() => startCompletion(view), 0);
} });

function commandSource(ctx: CompletionContext): CompletionResult | null {
  const m = ctx.matchBefore(COMMAND);
  // Solo al escribir al menos una letra tras la barra (o al pedirlo con Ctrl+Espacio).
  if (!m || (m.text.length < 2 && !ctx.explicit)) return null;
  // «\\» es un salto de línea, no el comienzo de un comando.
  if (m.from > 0 && ctx.state.sliceDoc(m.from - 1, m.from) === "\\") return null;
  return { from: m.from, options: commandOptions, validFor: /^\\[a-zA-Z]*$/ };
}

// ── Entornos: \begin{…} escribe también su \end{…} y lo de dentro ──
// [entorno, qué es, cuerpo (${} = cursor)]
const ENVS: [string, string, string][] = [
  ["itemize", "lista con viñetas", "\\item ${}"],
  ["enumerate", "lista numerada", "\\item ${}"],
  ["description", "lista de definiciones", "\\item[${término}] ${}"],
  ["figure", "figura con pie", "\\centering\n\\includegraphics[width=${0.8}\\linewidth]{${archivo}}\n\\caption{${Descripción}}\n\\label{fig:${clave}}"],
  ["table", "tabla con pie", "\\centering\n\\begin{tabular}{${lcc}}\n\t\\toprule\n\t${A} & ${B} & ${C} \\\\\n\t\\midrule\n\t${1} & ${2} & ${3} \\\\\n\t\\bottomrule\n\\end{tabular}\n\\caption{${Descripción}}\n\\label{tab:${clave}}"],
  ["tabular", "tabla (solo la cuadrícula)", "${A} & ${B} \\\\\n${1} & ${2} \\\\"],
  ["equation", "ecuación numerada", "${}"],
  ["equation*", "ecuación sin número", "${}"],
  ["align", "ecuaciones alineadas (amsmath)", "${a} &= ${b} \\\\\n${c} &= ${d}"],
  ["align*", "ecuaciones alineadas sin número", "${a} &= ${b} \\\\\n${c} &= ${d}"],
  ["cases", "función por casos", "${a} & \\text{si } ${x} \\\\\n${b} & \\text{en otro caso}"],
  ["matrix", "matriz sin paréntesis", "${a} & ${b} \\\\\n${c} & ${d}"],
  ["pmatrix", "matriz entre paréntesis", "${a} & ${b} \\\\\n${c} & ${d}"],
  ["bmatrix", "matriz entre corchetes", "${a} & ${b} \\\\\n${c} & ${d}"],
  ["center", "contenido centrado", "${}"],
  ["abstract", "resumen", "${}"],
  ["quote", "cita en bloque", "${}"],
  ["verbatim", "texto literal", "${}"],
  ["minipage", "caja con ancho propio", "${}"],
  ["frame", "diapositiva (beamer)", "${}"],
  ["columns", "columnas (beamer)", "\\begin{column}{0.5\\textwidth}\n\t${}\n\\end{column}\n\\begin{column}{0.5\\textwidth}\n\t\n\\end{column}"],
  ["thebibliography", "bibliografía escrita a mano", "\\bibitem{${clave}} ${Autor. Título. Año.}"],
  ["document", "cuerpo del documento", "${}"],
];
const ENV_ARGS: Record<string, string> = { tabular: "{${lcc}}", minipage: "{${0.5}\\linewidth}", thebibliography: "{${9}}", figure: "[${h}]", table: "[${h}]", frame: "{${Título}}" };

function beginSource(ctx: CompletionContext): CompletionResult | null {
  const line = ctx.state.doc.lineAt(ctx.pos);
  const m = BEGIN.exec(line.text.slice(0, ctx.pos - line.from));
  if (!m) return null;
  const from = ctx.pos - m[1].length;
  const indent = /^\s*/.exec(line.text)![0];
  const options: Completion[] = ENVS.map(([name, detail, body]) => ({
    label: name, detail, type: "class",
    apply: (view, completion, f, t) => {
      // Si el editor ya cerró la llave («\begin{|}»), se sustituye también.
      const closed = view.state.sliceDoc(t, t + 1) === "}";
      const inner = body.split("\n").map((l) => `${indent}\t${l}`).join("\n");
      const tpl = `${name}}${ENV_ARGS[name] ?? ""}\n${inner}\n${indent}\\end{${name}}`;
      snippet(tpl)(view, completion, f, closed ? t + 1 : t);
    },
  }));
  return { from, options, validFor: /^[a-zA-Z*]*$/ };
}

// ── Rutas de archivos del proyecto ──
const IMG = /\.(png|jpe?g|pdf|eps)$/i;

function pathSource(files: () => string[]) {
  return (ctx: CompletionContext): CompletionResult | null => {
    const line = ctx.state.doc.lineAt(ctx.pos);
    const m = PATH.exec(line.text.slice(0, ctx.pos - line.from));
    if (!m) return null;
    const cmd = m[1];
    const typed = cmd === "bibliography" ? m[2].slice(m[2].lastIndexOf(",") + 1).replace(/^\s+/, "") : m[2];
    const all = files();
    const pick = (re: RegExp, strip: boolean) => all.filter((f) => re.test(f)).map((f) => (strip ? f.replace(/\.[^./]+$/, "") : f));
    const paths = cmd === "includegraphics" ? pick(IMG, false)
      : cmd === "bibliography" ? pick(/\.bib$/i, true)
      : cmd === "addbibresource" ? pick(/\.bib$/i, false)
      : cmd === "lstinputlisting" ? all.filter((f) => !IMG.test(f))
      : pick(/\.tex$/i, true);
    const from = ctx.pos - typed.length;
    if (paths.length === 0) {
      const what = cmd === "includegraphics" ? "imágenes" : /bib/.test(cmd) ? "archivos .bib" : "otros archivos .tex";
      return { from, options: [{ label: typed || " ", displayLabel: `No hay ${what} en el proyecto`, apply: typed, type: "keyword" }], filter: false };
    }
    return { from, options: paths.map((p) => ({ label: p, type: "text", detail: cmd === "includegraphics" ? "imagen" : "archivo" })), validFor: /^[^,}\s]*$/ };
  };
}

/**
 * Autocompletado de LaTeX. Se abre solo al escribir un comando (\sec…), al abrir
 * la llave de \begin, \ref, \cite o de un comando con ruta, y con Ctrl+Espacio.
 */
export function latexAssist(sym: ProjectSymbols, files: () => string[] = () => []): Extension {
  // Las fuentes se crean UNA vez: CodeMirror las compara por identidad en cada
  // transacción; si fueran nuevas cada vez, descartaría los resultados en bucle.
  const data = [{ autocomplete: refSource(sym) }, { autocomplete: pathSource(files) }, { autocomplete: beginSource }, { autocomplete: commandSource }];
  return [
    EditorState.languageData.of(() => data),
    EditorView.updateListener.of((u) => {
      if (!u.docChanged || !u.transactions.some((tr) => tr.isUserEvent("input.type"))) return;
      const pos = u.state.selection.main.head;
      const line = u.state.doc.lineAt(pos);
      const before = line.text.slice(0, pos - line.from);
      if (/[{,]\s*$/.test(before) && (REF.test(before) || CITE.test(before) || PATH.test(before) || BEGIN.test(before))) {
        setTimeout(() => startCompletion(u.view), 0);
      }
    }),
  ];
}
