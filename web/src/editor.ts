// Vista: editor de un proyecto (CodeMirror + vista previa PDF + panel de errores).
import { EditorView, basicSetup } from "codemirror";
import { EditorState } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { StreamLanguage } from "@codemirror/language";
import { stex } from "@codemirror/legacy-modes/mode/stex";
import { oneDark } from "@codemirror/theme-one-dark";
import { compile, fetchPdf, listFiles, readFile, writeFile, type CompileResult, type Diagnostic } from "./api";
import { h } from "./dom";
import { PdfView } from "./pdf";

const SAVE_DEBOUNCE_MS = 1200;
const TEXT_EXT = /\.(tex|bib|sty|cls|txt|md|bbx|cbx|def|cfg)$/i;

export async function renderEditor(root: HTMLElement, project: string): Promise<void> {
  document.title = `${project} · Tinta`;
  const status = h("span", { class: "status" }, "");
  const fileSelect = h("select", { "aria-label": "Archivo" });
  const compileBtn = h("button", { class: "primary", title: "Guardar y compilar (Ctrl+S)" }, "Compilar");
  const problems = h("div", { class: "problems" });
  const pdf = new PdfView();
  const editorHost = h("div", { class: "pane-editor" });

  root.replaceChildren(h("div", { class: "editor-page" },
    h("header", { class: "topbar" },
      h("a", { href: "/" }, "← Proyectos"),
      h("span", { class: "title" }, project),
      fileSelect,
      h("span", { class: "spacer" }),
      status,
      compileBtn,
    ),
    h("div", { class: "split" }, editorHost, h("section", { class: "pane-preview" }, pdf.el, problems)),
  ));

  const setStatus = (text: string, kind: "" | "ok" | "err" = "") => {
    status.textContent = text;
    status.className = `status ${kind}`;
  };

  let currentPath = "";
  let dirty = false;
  let saveTimer: number | undefined;
  let compiling = false;
  let compileAgain = false;

  const view = new EditorView({ parent: editorHost });

  const save = async (): Promise<void> => {
    window.clearTimeout(saveTimer);
    if (!dirty || !currentPath) return;
    dirty = false;
    setStatus("Guardando…");
    try {
      await writeFile(project, currentPath, view.state.doc.toString());
      setStatus("Guardado");
    } catch (e) {
      dirty = true;
      setStatus(`Error al guardar: ${(e as Error).message}`, "err");
      throw e;
    }
  };

  const runCompile = async (): Promise<void> => {
    if (compiling) { compileAgain = true; return; }
    compiling = true;
    compileBtn.disabled = true;
    try {
      do {
        compileAgain = false;
        setStatus("Compilando…");
        const res = await compile(project);
        showProblems(res);
        if (res.ok) {
          const data = await fetchPdf(project);
          if (data) await pdf.show(data);
          setStatus(`Compilado en ${(res.duration_ms / 1000).toFixed(1)} s`, "ok");
        } else {
          setStatus("Error de compilación", "err");
        }
      } while (compileAgain);
    } catch (e) {
      setStatus((e as Error).message, "err");
    } finally {
      compiling = false;
      compileBtn.disabled = false;
    }
  };

  const saveAndCompile = async () => {
    try { await save(); } catch { return; }
    await runCompile();
  };

  const showProblems = (res: CompileResult) => {
    const diags = res.diagnostics;
    if (diags.length === 0 && res.ok) { problems.replaceChildren(); return; }
    const errors = diags.filter((d) => d.severity === "error").length;
    const warnings = diags.length - errors;
    const parts: Node[] = [
      h("h3", {}, res.ok ? `${warnings} advertencia(s)` : `${errors} error(es), ${warnings} advertencia(s)`),
      h("ul", {}, ...diags.map((d) => h("li", { onclick: () => jumpTo(d) },
        h("span", { class: `sev-${d.severity}` }, d.severity === "error" ? "Error" : "Aviso"),
        d.file ? h("span", { class: "loc" }, `${d.file}${d.line ? `:${d.line}` : ""}`) : null,
        h("span", {}, d.message),
      ))),
    ];
    if (res.log) parts.push(h("details", {}, h("summary", {}, "Salida completa de Tectonic"), h("pre", {}, res.log)));
    problems.replaceChildren(...parts);
  };

  const jumpTo = async (d: Diagnostic) => {
    if (d.file && d.file !== currentPath && TEXT_EXT.test(d.file)) await openFile(d.file);
    if (d.line) {
      const line = view.state.doc.line(Math.min(Math.max(1, d.line), view.state.doc.lines));
      view.dispatch({ selection: { anchor: line.from }, scrollIntoView: true });
      view.focus();
    }
  };

  const openFile = async (path: string) => {
    if (dirty) await save().catch(() => {});
    const text = await readFile(project, path);
    currentPath = path;
    fileSelect.value = path;
    view.setState(EditorState.create({
      doc: text,
      extensions: [
        basicSetup,
        StreamLanguage.define(stex),
        window.matchMedia("(prefers-color-scheme: dark)").matches ? oneDark : [],
        EditorView.lineWrapping,
        keymap.of([{ key: "Mod-s", preventDefault: true, run: () => { void saveAndCompile(); return true; } }]),
        EditorView.updateListener.of((u) => {
          if (!u.docChanged) return;
          dirty = true;
          setStatus("Sin guardar");
          window.clearTimeout(saveTimer);
          saveTimer = window.setTimeout(() => void saveAndCompile(), SAVE_DEBOUNCE_MS);
        }),
      ],
    }));
  };

  compileBtn.addEventListener("click", () => void saveAndCompile());
  fileSelect.addEventListener("change", () => void openFile(fileSelect.value));
  window.addEventListener("beforeunload", (e) => { if (dirty) { void save(); e.preventDefault(); } });

  try {
    const { files, main } = await listFiles(project);
    const textFiles = files.filter((f) => TEXT_EXT.test(f.path));
    fileSelect.replaceChildren(...textFiles.map((f) => h("option", { value: f.path }, f.path)));
    const first = main ?? textFiles[0]?.path;
    if (!first) { setStatus("El proyecto no tiene archivos .tex", "err"); return; }
    await openFile(first);
    const existing = await fetchPdf(project);
    if (existing) await pdf.show(existing);
    await runCompile();
  } catch (e) {
    setStatus((e as Error).message, "err");
  }
}
