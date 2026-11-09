// Vista: espacio de trabajo de un proyecto (archivos + editor colaborativo + PDF).
import { EditorView, basicSetup } from "codemirror";
import { EditorState } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { stex } from "@codemirror/legacy-modes/mode/stex";
import { oneDark } from "@codemirror/theme-one-dark";
import { tags as t } from "@lezer/highlight";
import * as Y from "yjs";
import { yCollab } from "y-codemirror.next";
import { compile, fetchPdf, listFiles, type CompileResult, type Diagnostic, type FileEntry } from "./api";
import { localUser, openDoc, projectEvents, saveUserName, type DocSession } from "./collab";
import { h } from "./dom";
import { icons } from "./icons";
import { PdfView } from "./pdf";

const TEXT_EXT = /\.(tex|bib|sty|cls|txt|md|bbx|cbx|def|cfg)$/i;
const IMG_EXT = /\.(png|jpe?g|gif|pdf|eps|svg)$/i;
const dark = () => window.matchMedia("(prefers-color-scheme: dark)").matches;

const lightHighlight = HighlightStyle.define([
  { tag: t.keyword, color: "#8250df" },
  { tag: [t.tagName, t.typeName], color: "#0550ae" },
  { tag: t.atom, color: "#0a3069" },
  { tag: t.bracket, color: "#57606a" },
  { tag: t.comment, color: "#8c959f", fontStyle: "italic" },
  { tag: [t.number, t.string], color: "#116329" },
  { tag: t.variableName, color: "#953800" },
]);

export async function renderEditor(root: HTMLElement, project: string): Promise<void> {
  document.title = `${project} · Tinta`;
  const me = localUser();

  // ── Estructura ──
  const statusPill = h("span", { class: "status-pill" });
  const connDot = h("span", { class: "conn", title: "Desconectado" });
  const presence = h("div", { class: "presence" });
  const compileBtn = h("button", { class: "btn primary", title: "Compilar (Ctrl+S)" }, icons.play(), "Compilar");
  const fileList = h("ul", { class: "file-list" });
  const editorHost = h("div", { class: "pane-editor" }, h("div", { class: "loading" }, "Cargando…"));
  const problems = h("div", { class: "problems" });
  const pages = h("span", {}, "");
  const pdf = new PdfView();
  pdf.onPages = (n) => { pages.textContent = `${n} ${n === 1 ? "página" : "páginas"}`; };
  const pdfUrl = `/api/projects/${encodeURIComponent(project)}/pdf`;

  root.replaceChildren(h("div", { class: "workspace" },
    h("header", { class: "topbar" },
      h("nav", { class: "crumbs" },
        h("a", { href: "/", title: "Proyectos" }, icons.logo(), "Proyectos"),
        h("span", { class: "sep" }, "/"),
        h("span", { class: "project-name" }, project),
      ),
      h("span", { class: "spacer" }),
      presence, connDot, statusPill, compileBtn,
    ),
    h("div", { class: "panes" },
      h("aside", { class: "sidebar" }, h("p", { class: "section-label" }, "Archivos"), fileList),
      editorHost,
      h("section", { class: "pane-preview" },
        h("div", { class: "preview-bar" },
          pages,
          h("span", { class: "spacer" }),
          h("button", { class: "btn ghost", title: "Alejar", onclick: () => pdf.setZoom(-0.1) }, icons.zoomOut()),
          h("button", { class: "btn ghost", title: "Acercar", onclick: () => pdf.setZoom(0.1) }, icons.zoomIn()),
          h("a", { class: "btn ghost", href: pdfUrl, download: `${project}.pdf`, title: "Descargar PDF" }, icons.download()),
        ),
        pdf.el, problems,
      ),
    ),
  ));

  const setStatus = (text: string, kind: "" | "ok" | "err" | "busy" = "") => {
    statusPill.className = `status-pill ${kind === "busy" ? "" : kind}`;
    statusPill.replaceChildren(...(kind === "busy" ? [h("span", { class: "spinner" })] : []), h("span", { class: "label" }, text));
  };

  // ── Editor colaborativo ──
  let session: DocSession | null = null;
  let currentPath = "";
  const view = new EditorView({});

  const renderPresence = () => {
    if (!session) return;
    const states = [...session.provider.awareness.getStates().entries()];
    const myId = session.provider.awareness.clientID;
    states.sort(([a], [b]) => (a === myId ? -1 : b === myId ? 1 : a - b));
    presence.replaceChildren(...states
      .filter(([, s]) => s.user)
      .map(([id, s]) => {
        const u = s.user as { name: string; color: string };
        const initials = u.name.split(/\s+/).map((w) => w[0] ?? "").join("").slice(0, 2).toUpperCase();
        const isMe = id === myId;
        return h("span", {
          class: `avatar${isMe ? " me" : ""}`,
          style: `background:${u.color}`,
          title: isMe ? `${u.name} (tú) · clic para cambiar tu nombre` : u.name,
          onclick: isMe ? () => {
            const n = prompt("Tu nombre visible para los demás:", u.name)?.trim();
            if (n) { saveUserName(n); me.name = n; session?.provider.awareness.setLocalStateField("user", me); }
          } : undefined,
        }, initials);
      }));
  };

  const openFile = async (path: string) => {
    if (path === currentPath) return;
    session?.destroy();
    currentPath = path;
    for (const b of fileList.querySelectorAll("button")) b.classList.toggle("active", b.dataset.path === path);
    editorHost.replaceChildren(h("div", { class: "loading" }, "Conectando…"));
    const s = openDoc(project, path, me);
    session = s;
    s.provider.on("status", ({ status }: { status: string }) => {
      connDot.className = `conn${status === "connected" ? " on" : ""}`;
      connDot.title = status === "connected" ? "Conectado" : "Reconectando…";
    });
    s.provider.awareness.on("change", renderPresence);
    await s.synced;
    if (session !== s) return; // se cambió de archivo mientras tanto
    const undoManager = new Y.UndoManager(s.text);
    view.setState(EditorState.create({
      doc: s.text.toString(),
      extensions: [
        basicSetup,
        StreamLanguage.define(stex),
        dark() ? oneDark : syntaxHighlighting(lightHighlight),
        EditorView.lineWrapping,
        yCollab(s.text, s.provider.awareness, { undoManager }),
        keymap.of([{ key: "Mod-s", preventDefault: true, run: () => { void compileNow(); return true; } }]),
      ],
    }));
    editorHost.replaceChildren(view.dom);
    renderPresence();
    view.focus();
  };

  // ── Compilación (el servidor compila solo tras guardar; los resultados llegan por eventos) ──
  let eventsUp = false;
  let pdfVersion = 0;

  const showResult = async (res: CompileResult) => {
    showProblems(res);
    if (res.ok) {
      const v = ++pdfVersion;
      const data = await fetchPdf(project);
      if (data && v === pdfVersion) await pdf.show(data);
      setStatus(`Compilado · ${(res.duration_ms / 1000).toFixed(1)} s`, "ok");
    } else {
      const n = res.diagnostics.filter((d) => d.severity === "error").length;
      setStatus(n ? `${n} error${n === 1 ? "" : "es"}` : "Error de compilación", "err");
      pdf.showMessage("No se pudo compilar. Revisa los errores abajo.");
    }
  };

  const compileNow = async () => {
    compileBtn.disabled = true;
    setStatus("Compilando…", "busy");
    try {
      const res = await compile(project);
      if (!eventsUp) await showResult(res);
    } catch (e) {
      setStatus((e as Error).message, "err");
    } finally {
      compileBtn.disabled = false;
    }
  };

  const showProblems = (res: CompileResult) => {
    const diags = res.diagnostics;
    if (diags.length === 0 && res.ok) { problems.replaceChildren(); return; }
    const errors = diags.filter((d) => d.severity === "error").length;
    const parts: Node[] = [
      h("h3", {}, res.ok ? `${diags.length} advertencia(s)` : `${errors} error(es) · ${diags.length - errors} advertencia(s)`),
      h("ul", {}, ...diags.map((d) => h("li", { onclick: () => void jumpTo(d) },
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

  compileBtn.addEventListener("click", () => void compileNow());

  projectEvents(project, (ev) => {
    if (ev.type === "compiling") setStatus("Compilando…", "busy");
    else if (ev.type === "compiled") void showResult(ev.result as CompileResult);
    else if (ev.type === "error") setStatus(ev.message, "err");
    else if (ev.type === "files_changed") void refreshFiles();
    else if (ev.type === "external_change") setStatus(`${ev.path} cambió en disco · actualizado`, "ok");
  }, (up) => { eventsUp = up; });

  const refreshFiles = async () => {
    try {
      const { files, main } = await listFiles(project);
      renderFiles(files, main);
      for (const b of fileList.querySelectorAll("button")) b.classList.toggle("active", b.dataset.path === currentPath);
    } catch { /* se reintenta en el próximo evento */ }
  };

  // ── Archivos ──
  const renderFiles = (files: FileEntry[], main: string | null) => {
    fileList.replaceChildren(...files
      .filter((f) => TEXT_EXT.test(f.path) || IMG_EXT.test(f.path))
      .map((f) => {
        const editable = TEXT_EXT.test(f.path);
        const b = h("button", {
          "data-path": f.path,
          disabled: !editable,
          title: f.path,
          onclick: editable ? () => void openFile(f.path) : undefined,
        }, editable ? icons.file() : icons.image(), h("span", {}, f.path));
        if (f.path === main) b.append(h("span", { class: "main-badge" }, "main"));
        return h("li", {}, b);
      }));
  };

  try {
    setStatus("Compilando…", "busy");
    const { files, main } = await listFiles(project);
    renderFiles(files, main);
    const first = main ?? files.find((f) => TEXT_EXT.test(f.path))?.path;
    const existing = await fetchPdf(project);
    if (existing) await pdf.show(existing);
    if (!first) { setStatus("No hay archivos .tex", "err"); return; }
    await openFile(first);
    void compileNow();
  } catch (e) {
    setStatus((e as Error).message, "err");
  }
}
