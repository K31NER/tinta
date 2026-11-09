// Piezas compartidas por las herramientas (fórmulas, gráficas, diagramas).
import { aiAsk, type ChatMsg } from "../api";
import { h } from "../dom";
import { icons } from "../icons";

/** Lo que una herramienta puede hacer con el editor y el proyecto. */
export interface ToolContext {
  project: string;
  /** Texto seleccionado en el archivo abierto ("" si no hay). */
  selection(): string;
  /** Inserta en el cursor del archivo abierto (sustituye la selección). */
  insert(text: string): void;
  /** Rutas de todos los archivos del proyecto. */
  files(): Promise<string[]>;
  /** Añade al preámbulo del archivo principal las líneas que falten.
   *  Cada entrada: si `test` no aparece en el preámbulo, se añade `line`.
   *  Devuelve las líneas añadidas. */
  ensurePreamble(lines: { test: RegExp; line: string }[]): Promise<string[]>;
  status(msg: string, kind?: "ok" | "err" | "busy"): void;
  refreshFiles(): Promise<void>;
  /** Hay asistente de IA (solo el usuario local). */
  ai?: boolean;
}

/** Diálogo grande para una herramienta. Escape o la × lo cierran. */
export function toolModal(title: string, cls: string): { dlg: HTMLDialogElement; body: HTMLElement; foot: HTMLElement; closed: Promise<void>; close: () => void } {
  const body = h("div", { class: "tool-body" });
  const foot = h("div", { class: "tool-foot" });
  let resolve!: () => void;
  const closed = new Promise<void>((r) => (resolve = r));
  const close = () => { if (dlg.open) dlg.close(); dlg.remove(); resolve(); };
  const dlg = h("dialog", { class: `modal tool-modal ${cls}` },
    h("div", { class: "modal-head" },
      h("h2", {}, title),
      h("button", { class: "btn ghost close", title: "Cerrar (Esc)", onclick: close }, "×")),
    body, foot);
  dlg.addEventListener("cancel", (e) => { e.preventDefault(); close(); });
  document.body.append(dlg);
  dlg.showModal();
  return { dlg, body, foot, closed, close };
}

/** Escapa texto normal para LaTeX (nombres de columnas, etiquetas…). */
export function latexEscape(s: string): string {
  return s.replace(/[\\{}&%$#_~^]/g, (c) => ({
    "\\": "\\textbackslash{}", "{": "\\{", "}": "\\}", "&": "\\&", "%": "\\%", "$": "\\$",
    "#": "\\#", "_": "\\_", "~": "\\textasciitilde{}", "^": "\\textasciicircum{}",
  })[c]!);
}

/** Nombre de archivo seguro a partir de un texto («Ventas 2024» → «ventas-2024»). */
export function slug(s: string, fallback: string): string {
  const t = s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase()
    .replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 40);
  return t || fallback;
}

/** Primera ruta libre: base.ext, base-2.ext, base-3.ext… */
export function freePath(taken: Set<string>, base: string, ext: string): string {
  if (!taken.has(`${base}.${ext}`)) return `${base}.${ext}`;
  for (let i = 2; ; i++) if (!taken.has(`${base}-${i}.${ext}`)) return `${base}-${i}.${ext}`;
}

/** Bloque figure para insertar en el documento. */
export function figureBlock(inner: string, caption: string, label: string): string {
  return [
    "\\begin{figure}[htbp]",
    "  \\centering",
    `  ${inner}`,
    caption ? `  \\caption{${caption}}` : null,
    label ? `  \\label{${label}}` : null,
    "\\end{figure}",
    "",
  ].filter((l) => l !== null).join("\n");
}

/** Pequeño debounce. */
export function debounce<A extends unknown[]>(fn: (...a: A) => void, ms: number): (...a: A) => void {
  let t: number | undefined;
  return (...a: A) => { window.clearTimeout(t); t = window.setTimeout(() => fn(...a), ms); };
}

/** Carga una hoja de estilos una sola vez. */
const loadedCss = new Set<string>();
export function loadCss(href: string): void {
  if (loadedCss.has(href)) return;
  loadedCss.add(href);
  document.head.append(h("link", { rel: "stylesheet", href }));
}

/**
 * Fila «Pídelo con IA» para una herramienta: el usuario describe lo que quiere y
 * el asistente escribe el código (fórmula, diagrama…). Si `validate` encuentra un
 * error en lo generado, se le pide al modelo que lo corrija una vez.
 */
export function aiRow(opts: {
  placeholder: string;
  system: string;
  current: () => string;
  apply: (code: string) => void;
  validate?: (code: string) => Promise<string | null>;
}): HTMLElement {
  const input = h("input", { class: "field", placeholder: opts.placeholder, "aria-label": "Describe lo que quieres" }) as HTMLInputElement;
  const btn = h("button", { class: "btn small", type: "button" }, icons.sparkle(), "Generar") as HTMLButtonElement;
  const msg = h("span", { class: "muted small ai-row-msg" });
  const clean = (t: string) => {
    const fence = t.match(/```[a-zA-Z]*\n?([\s\S]*?)```/);
    return (fence ? fence[1] : t).trim();
  };
  const run = async () => {
    const want = input.value.trim();
    if (!want || btn.disabled) return;
    btn.disabled = true;
    msg.textContent = "Pensando…";
    const cur = opts.current().trim();
    const messages: ChatMsg[] = [
      { role: "system", content: opts.system },
      { role: "user", content: cur ? `Código actual:\n${cur}\n\nPetición: ${want}` : want },
    ];
    try {
      let { text, model } = await aiAsk(messages);
      let code = clean(text);
      const problem = opts.validate ? await opts.validate(code) : null;
      if (problem) {
        msg.textContent = "Corrigiendo un error…";
        messages.push({ role: "assistant", content: text }, { role: "user", content: `Ese código da este error:\n${problem}\nDevuelve el código completo corregido, solo el código.` });
        ({ text, model } = await aiAsk(messages));
        code = clean(text);
      }
      opts.apply(code);
      msg.textContent = model ? `Generado con ${model}` : "Listo";
    } catch (e) {
      msg.textContent = (e as Error).message;
    } finally {
      btn.disabled = false;
    }
  };
  btn.addEventListener("click", () => void run());
  input.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); void run(); } });
  return h("div", { class: "ai-row" }, icons.sparkle(), input, btn, msg);
}
