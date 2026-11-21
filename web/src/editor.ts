// Vista: espacio de trabajo de un proyecto (archivos + editor colaborativo + PDF).
import { EditorView, basicSetup } from "codemirror";
import { Compartment, EditorState, Prec } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { stex } from "@codemirror/legacy-modes/mode/stex";
import { tags as t } from "@lezer/highlight";
import { lintGutter, setDiagnostics, type Diagnostic as LintDiagnostic } from "@codemirror/lint";
import * as Y from "yjs";
import { yCollab } from "y-codemirror.next";
import {
  appInfo, compile, createFolder, getCloud, deleteEntry, exportUrl, moveEntry, saveToDownloads, fetchPdf, setMyName, fileUrl, listFiles, me as whoAmI, putFile, synctexEdit, synctexView, trustFile,
  type CompileResult, type FileEntry, type Heading,
} from "./api";
import { hasSavedName, localUser, openDoc, projectEvents, saveUserName, type DocSession } from "./collab";
import { openInviteDialog } from "./invite";
import { h } from "./dom";
import { askConfirm, askText, contextMenu } from "./ui";
import { openChartTool } from "./tools/chart";
import type { ToolContext } from "./tools/common";
import { DATA_EXT } from "./tools/data";
import { openDiagramTool } from "./tools/diagram";
import { openFormulaTool } from "./tools/formula";
import { icons } from "./icons";
import { PdfView, pdfFindControl, pdfZoomControl } from "./pdf";
import { latexAssist, ProjectSymbols } from "./assist";
import { createAssistant, type AssistantDock } from "./assistant";
import { micButton, unloadVoice } from "./voice";
import { findNotes, noteLine, notesExtension } from "./notes";
import { openPalette, type PaletteMode } from "./palette";
import { openHistory } from "./history";
import { indicatorFor, type Indicator } from "./cloud/indicator";
import { isDark, onThemeChange } from "./theme";
import type { Sheet } from "./visual/sheet";

/** Primera línea de un documento que se abre en modo Visual (ver visual/parse.ts). */
const VISUAL_MARK = "% !TINTA modo=visual";

const TEXT_EXT = /\.(tex|bib|sty|cls|txt|md|bbx|cbx|def|cfg)$/i;
/** Archivos de apoyo que se pueden marcar de confianza (igual que `trust::TRUSTABLE_EXT` en el servidor). */
const TRUSTABLE_EXT = /\.(cls|sty|bst|clo|cfg|def|bbx|cbx|lbx|dbx)$/i;
const IMG_EXT = /\.(png|jpe?g|gif|pdf|eps|svg)$/i;
const MMD_EXT = /\.mmd$/i;

// Colores del código: variables CSS (--syn-*, en styles.css), suaves y con poco
// contraste entre sí para leer durante horas. Cambian solas con el tema.
const highlight = HighlightStyle.define([
  { tag: t.keyword, color: "var(--syn-keyword)" },
  { tag: [t.tagName, t.typeName], color: "var(--syn-tag)" },
  { tag: t.atom, color: "var(--syn-atom)" },
  { tag: t.bracket, color: "var(--syn-bracket)" },
  { tag: t.comment, color: "var(--syn-comment)", fontStyle: "italic" },
  { tag: [t.number, t.string], color: "var(--syn-string)" },
  { tag: t.variableName, color: "var(--syn-atom)" },
]);
const editorTheme = (isDark: boolean) => [
  EditorView.theme({
    "&": { color: "var(--text)", backgroundColor: "var(--bg)" },
    ".cm-content": { caretColor: "var(--accent)" },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--accent)", borderLeftWidth: "2px" },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, ::selection":
      { backgroundColor: "var(--selection) !important" },
    ".cm-matchingBracket": { backgroundColor: "var(--bg-hover)", outline: "1px solid var(--border-strong)", color: "inherit !important" },
    ".cm-searchMatch": { backgroundColor: "color-mix(in srgb, #ffcc00 30%, transparent)" },
    ".cm-foldPlaceholder": { backgroundColor: "var(--bg-hover)", border: "none", color: "var(--muted)" },
  }, { dark: isDark }),
  syntaxHighlighting(highlight),
];

export async function renderEditor(root: HTMLElement, project: string): Promise<void> {
  document.title = `${project} · Tinta`;
  const who = await whoAmI().catch(() => ({ role: "local" as const, name: "" }));
  const role = who.role;
  if (role === "remote" && !hasSavedName()) {
    const n = await askText("¿Cómo te llamas?", { label: "Lo verán los demás junto a tu cursor.", ok: "Entrar", required: true });
    if (n) saveUserName(n);
  }
  const me = localUser(who.name);
  if (role === "remote") void setMyName(me.name);
  // Permisos: local = todo; invitado = según su enlace (solo ver / editor / completo).
  const access = role === "local" ? "full" : (who.access ?? "edit");
  const canEdit = access !== "view";
  const ACCESS_LABEL = { view: "Solo ver", edit: "Editor", full: "Completo" } as const;
  /** Invitado que entró desde la app de escritorio de Tinta («Unirse»), no desde el navegador. */
  const inApp = role === "remote" && (window as unknown as { __tintaApp?: boolean }).__tintaApp === true;

  // ── Estructura ──
  const statusPill = h("span", { class: "status-pill" });
  // Estado del respaldo en la nube (solo en el equipo local y si hay algún destino).
  const cloudInd = h("a", { class: "cloud-ind", href: "/nube", hidden: true });
  const cloudNotice = h("div", { class: "cloud-notice", role: "status", hidden: true });
  // Visible solo mientras el PDF está en su ventana aparte (y la vista previa oculta aquí).
  const previewBackBtn = h("button", { class: "btn ghost small preview-back", hidden: true, title: "El PDF está abierto en otra ventana; clic para verlo también aquí" });
  const connDot = h("span", { class: "conn", title: "Desconectado" });
  const presence = h("div", { class: "presence" });
  // «Seguir el cursor»: mientras está activo, la parte del PDF de la línea donde
  // está el cursor queda marcada en azul y se actualiza al moverse.
  let follow = (() => { try { return localStorage.getItem("tinta.followCursor") === "1"; } catch { return false; } })();
  const followBtn = h("button", { class: "btn ghost" }, icons.locate());
  const paintFollow = () => {
    followBtn.classList.toggle("on", follow);
    followBtn.setAttribute("aria-pressed", String(follow));
    followBtn.title = follow
      ? "Siguiendo el cursor en el PDF (clic para desactivar)"
      : "Seguir el cursor en el PDF: marca en azul la parte de la línea donde escribes (Alt+Enter: ir una vez)";
  };
  paintFollow();
  let followKey = "";
  let followGen = 0;
  let followT: number | undefined;
  const followNow = async (force: boolean) => {
    if (!follow || !session || !TEXT_EXT.test(currentPath)) return;
    const line = view.state.doc.lineAt(Math.min(curSel().head, view.state.doc.length)).number;
    const key = `${currentPath}:${line}`;
    if (!force && key === followKey) return;
    followKey = key;
    const gen = ++followGen;
    try {
      const r = await synctexView(project, currentPath, line);
      if (gen === followGen && follow) pdf.highlight(r, true);
    } catch {
      if (gen === followGen) pdf.clearMark(); // línea sin texto en el PDF (preámbulo, comentario…)
    }
  };
  const scheduleFollow = (force = false, ms = 120) => {
    if (!follow) return;
    clearTimeout(followT);
    followT = window.setTimeout(() => void followNow(force), ms);
  };
  followBtn.addEventListener("click", () => {
    follow = !follow;
    try { localStorage.setItem("tinta.followCursor", follow ? "1" : "0"); } catch { /* sin almacenamiento */ }
    paintFollow();
    if (follow) scheduleFollow(true, 0); else pdf.clearMark();
  });
  const compileBtn = h("button", { class: "btn primary", title: "Compilar (Ctrl+S)" }, icons.play(), "Compilar");
  // Visual | Código: cómo ver el documento principal (lo recuerda cada navegador por proyecto).
  const modeBtn = (mode: "visual" | "code", label: string, title: string) => h("button", {
    class: "seg", type: "button", "data-mode": mode, title, onclick: () => void switchMode(mode),
  }, label);
  const modeSeg = h("div", { class: "segmented mode-seg", role: "group", "aria-label": "Modo de edición", hidden: true },
    modeBtn("visual", "Visual", "Escribir sobre la hoja, como en un procesador de textos"),
    modeBtn("code", "Código", "Ver y editar el código LaTeX"));
  const fileList = h("ul", { class: "file-list" });
  const outlineList = h("ul", { class: "outline" });
  const notesHead = h("div", { class: "sidebar-head outline-head", hidden: true }, h("p", { class: "section-label" }, "Comentarios"));
  const notesList = h("ul", { class: "notes" });
  const sym = new ProjectSymbols(project);
  // Carpeta destino: donde se crean archivos/carpetas y se suben imágenes (clic en una carpeta para elegirla).
  let targetDir = "";
  const targetBar = h("div", { class: "target-bar", hidden: true });
  const setTarget = (dir: string) => {
    targetDir = dir;
    targetBar.hidden = !dir;
    targetBar.replaceChildren(icons.folder(), h("span", {}, `Destino: ${dir}/`),
      h("button", { class: "icon-btn", title: "Volver a la raíz del proyecto", onclick: () => setTarget("") }, "×"));
    for (const b of fileList.querySelectorAll<HTMLElement>("li.folder > button")) b.classList.toggle("target", b.dataset.dir === dir);
  };
  const uploadInput = h("input", { type: "file", multiple: true, accept: "image/png,image/jpeg,application/pdf,.eps", hidden: true });
  const sidebar = h("aside", { class: "sidebar" },
    h("div", { class: "sidebar-head" },
      h("p", { class: "section-label" }, "Archivos"),
      h("button", { class: "btn ghost needs-edit", title: "Nuevo archivo", onclick: () => void newFile() }, icons.newFile()),
      h("button", { class: "btn ghost needs-edit", title: "Nueva carpeta", onclick: () => void newFolder() }, icons.newFolder()),
      h("button", { class: "btn ghost needs-edit", title: "Subir imágenes", onclick: () => uploadInput.click() }, icons.upload()),
    ),
    targetBar, fileList, uploadInput,
    h("p", { class: "sidebar-hint needs-edit" }, "Arrastra aquí imágenes para subirlas."),
    h("div", { class: "sidebar-head outline-head" }, h("p", { class: "section-label" }, "Esquema")),
    outlineList,
    notesHead, notesList,
  );
  const editorHost = h("div", { class: "editor-host" }, h("div", { class: "loading" }, "Cargando…"));
  const toolBtn = (label: string, title: string, icon: Element, run: () => void, cls = "needs-edit") =>
    h("button", { class: `tool-btn ${cls}`, title, "aria-label": title, onclick: run }, h("span", { class: "tool-ico" }, icon), label || null);
  // Ortografía: el corrector del sistema (subraya en rojo; clic derecho para ver sugerencias).
  let spell = (() => { try { return localStorage.getItem("tinta.spell") === "1"; } catch { return false; } })();
  const spellBox = new Compartment();
  const themeBox = new Compartment();
  const spellAttrs = () => EditorView.contentAttributes.of(spell ? { spellcheck: "true", lang: "es", autocorrect: "off" } : { spellcheck: "false" });
  const spellBtn = toolBtn("", "", icons.spell(), () => {
    spell = !spell;
    try { localStorage.setItem("tinta.spell", spell ? "1" : "0"); } catch { /* sin almacenamiento */ }
    paintSpell();
    if (session) view.dispatch({ effects: spellBox.reconfigure(spellAttrs()) });
  }, "icon-only");
  const paintSpell = () => {
    spellBtn.classList.toggle("on", spell);
    spellBtn.setAttribute("aria-pressed", String(spell));
    spellBtn.title = spell ? "Corrector ortográfico activado (clic para desactivar)" : "Corrector ortográfico: subraya las palabras mal escritas (usa el diccionario del sistema)";
  };
  paintSpell();
  const sideBtn = h("button", { class: "tool-btn side-toggle", title: "Mostrar u ocultar el panel de archivos", "aria-label": "Mostrar u ocultar el panel de archivos", onclick: () => toggleSide() }, icons.sidebar());
  const toolbar = h("div", { class: "editor-tools" },
    sideBtn,
    toolBtn("Fórmula", "Escribir una fórmula con vista previa (paleta de símbolos)", icons.sigma(), () => void openFormulaTool(toolCtx)),
    toolBtn("Gráfica", "Crear una gráfica a partir de CSV, JSON, Excel o Parquet", icons.chart(), () => void openChartTool(toolCtx)),
    toolBtn("Diagrama", "Dibujar un diagrama de flujo, secuencia, estados… (sintaxis Mermaid)", icons.diagram(), () => void openDiagramTool(toolCtx)),
    h("span", { class: "spacer" }),
    toolBtn("", "Comentar esta línea (Ctrl+Alt+M): deja una nota que ven todos los que editan", icons.comment(), () => void addNote(), "icon-only needs-edit"),
    spellBtn,
    role === "local" ? toolBtn("", "Historial de versiones de este archivo", icons.history(), () => showHistory(), "icon-only") : null,
    toolBtn("", "Ir a un archivo (Ctrl+P) o buscar en todo el proyecto (Ctrl+Mayús+F)", icons.search(), () => palette("files"), "icon-only"),
  );
  const editorPane = h("div", { class: "pane-editor" }, toolbar, editorHost);
  // El asistente (solo el usuario local: usa su API key). Se crea más abajo, cuando existe el editor.
  let assistantDock: AssistantDock | null = null;
  const problems = h("div", { class: "problems" });
  const pages = h("span", {}, "");
  const pdf = new PdfView();
  let pageCount = 0;
  let wordCount: number | null = null;
  const renderPages = () => {
    const parts = [`${pageCount} ${pageCount === 1 ? "página" : "páginas"}`];
    if (wordCount !== null) parts.push(`${wordCount.toLocaleString()} ${wordCount === 1 ? "palabra" : "palabras"}`);
    pages.textContent = parts.join(" · ");
    pages.title = "Palabras del PDF compilado (sin contar números sueltos)";
  };
  pdf.onPages = (n) => { pageCount = n; renderPages(); renderPill(); scheduleFollow(true, 300); };
  const zoom = pdfZoomControl(pdf);
  const finder = pdfFindControl(pdf);
  // Pastilla flotante para moverse por las páginas.
  const pageIn = h("input", { class: "pdf-pill-in", inputmode: "numeric", "aria-label": "Página", value: "1" }) as HTMLInputElement;
  const pageTotal = h("span", { class: "pdf-pill-total" });
  const pill = h("div", { class: "pdf-pill", hidden: true },
    h("button", { class: "icon-btn", title: "Página anterior", "aria-label": "Página anterior", onclick: () => pdf.goToPage(Math.max(1, pdf.currentPage - 1)) }, icons.prev()),
    pageIn, pageTotal,
    h("button", { class: "icon-btn", title: "Página siguiente", "aria-label": "Página siguiente", onclick: () => pdf.goToPage(Math.min(pageCount, pdf.currentPage + 1)) }, icons.next()));
  const renderPill = () => {
    pill.hidden = pageCount < 2;
    pageTotal.textContent = `/ ${pageCount}`;
    if (document.activeElement !== pageIn) pageIn.value = String(pdf.currentPage || 1);
  };
  pdf.onPage = () => renderPill();
  pageIn.addEventListener("focus", () => pageIn.select());
  pageIn.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      const n = Math.round(Number(pageIn.value));
      if (n >= 1 && n <= pageCount) pdf.goToPage(n);
      pageIn.blur();
    } else if (e.key === "Escape") { pageIn.blur(); }
  });
  pageIn.addEventListener("blur", renderPill);
  pdf.onWords = (w) => { wordCount = w; renderPages(); };
  const pdfUrl = `/api/projects/${encodeURIComponent(project)}/pdf`;

  root.replaceChildren(h("div", { class: `workspace${canEdit ? "" : " read-only"}` },
    h("header", { class: "topbar" },
      role === "local"
        ? h("nav", { class: "crumbs" },
            h("a", { href: "/", title: "Proyectos" }, icons.logo(), "Proyectos"),
            h("span", { class: "sep" }, "/"),
            h("span", { class: "project-name" }, project))
        : h("nav", { class: "crumbs" },
            h("span", { class: "guest-brand" }, icons.logo(), "Tinta"),
            h("span", { class: "sep" }, "/"),
            h("span", { class: "project-name" }, project),
            h("span", { class: "guest-badge", title: "Tus permisos en este proyecto" }, `Invitado · ${ACCESS_LABEL[access]}`)),
      modeSeg,
      h("span", { class: "spacer" }),
      presence, connDot, cloudInd, statusPill, previewBackBtn,
      access === "full"
        ? h("a", {
            class: "btn", href: exportUrl(project), download: `${project}.zip`, onclick: (e: Event) => saveHere(e, "zip"),
            title: role === "local" ? "Descargar el proyecto completo en .zip"
              : inApp ? "Copiar el proyecto en tus proyectos de Tinta"
              : "Descargar una copia del proyecto en .zip (se puede importar en Tinta u Overleaf)",
          }, icons.download(), role === "local" ? "Exportar" : "Clonar")
        : null,
      role === "local" ? h("button", { class: "btn", onclick: () => openInviteDialog(project) }, icons.share(), "Invitar") : null,
      canEdit ? compileBtn : null,
    ),
    h("div", { class: "panes" },
      sidebar,
      editorPane,
      h("section", { class: "pane-preview" },
        h("div", { class: "preview-bar" },
          pages,
          h("span", { class: "spacer" }),
          zoom,
          h("span", { class: "bar-sep" }),
          finder.button,
          followBtn,
          h("button", {
            class: "btn ghost", title: "Abrir el PDF en otra ventana (lectura o presentación; se actualiza al compilar)",
            onclick: () => { window.open(`/p/${encodeURIComponent(project)}/vista`, `tinta-vista-${project}`, "popup,width=1100,height=850"); },
          }, icons.external()),
          h("a", { class: "btn ghost", href: `${pdfUrl}?download=true`, download: `${project}.pdf`, title: "Descargar PDF", onclick: (e: Event) => saveHere(e, "pdf") }, icons.download()),
          h("button", {
            class: "btn ghost vis-only", title: "Ocultar el PDF (la hoja ocupa todo el ancho)",
            onclick: () => { pdfOpen = false; remember("tinta.visualPdf", null); setVisualUi(!!sheet); },
          }, icons.x()),
        ),
        h("div", { class: "pdf-stage" }, pdf.el, finder.bar, pill), problems,
      ),
    ),
  ));

  // ── Paneles redimensionables: se arrastran los bordes entre archivos, código y PDF.
  //    Doble clic en un borde vuelve al tamaño por defecto. Se recuerda por navegador.
  const panesEl = root.querySelector<HTMLElement>(".panes")!;
  const recall = (k: string) => { try { return localStorage.getItem(k); } catch { return null; } };
  const remember = (k: string, v: string | null) => { try { if (v === null) localStorage.removeItem(k); else localStorage.setItem(k, v); } catch { /* sin almacenamiento */ } };
  const applySide = (px: number | null) => { if (px === null) panesEl.style.removeProperty("--side"); else panesEl.style.setProperty("--side", `${Math.round(px)}px`); };
  const applySplit = (ratio: number | null) => {
    if (ratio === null) { panesEl.style.removeProperty("--ed"); panesEl.style.removeProperty("--pv"); return; }
    panesEl.style.setProperty("--ed", `${ratio.toFixed(4)}fr`);
    panesEl.style.setProperty("--pv", `${(1 - ratio).toFixed(4)}fr`);
  };
  {
    const side = Number(recall("tinta.sideWidth"));
    if (side >= 150 && side <= 600) applySide(side);
    const split = Number(recall("tinta.split"));
    if (split >= 0.15 && split <= 0.85) applySplit(split);
    if (recall("tinta.sideHidden") === "1") panesEl.classList.add("no-side");
    const sideGrip = h("div", { class: "pane-grip grip-side", role: "separator", "aria-orientation": "vertical", title: "Arrastra para cambiar el ancho · doble clic: tamaño por defecto" });
    const splitGrip = h("div", { class: "pane-grip grip-split", role: "separator", "aria-orientation": "vertical", title: "Arrastra para repartir el espacio entre el código y el PDF · doble clic: mitad y mitad" });
    panesEl.append(sideGrip, splitGrip);
    const place = () => {
      sideGrip.style.left = `${editorPane.offsetLeft}px`;
      splitGrip.style.left = `${editorPane.offsetLeft + editorPane.offsetWidth}px`;
    };
    new ResizeObserver(place).observe(editorPane);
    new ResizeObserver(place).observe(panesEl);
    const drag = (grip: HTMLElement, move: (x: number, box: DOMRect) => void, done: () => void) => {
      grip.addEventListener("pointerdown", (e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        grip.setPointerCapture(e.pointerId);
        grip.classList.add("dragging");
        document.body.classList.add("resizing");
        const onMove = (ev: PointerEvent) => { move(ev.clientX, panesEl.getBoundingClientRect()); place(); };
        const onUp = () => {
          grip.removeEventListener("pointermove", onMove);
          grip.classList.remove("dragging");
          document.body.classList.remove("resizing");
          done();
          view.requestMeasure();
        };
        grip.addEventListener("pointermove", onMove);
        grip.addEventListener("pointerup", onUp, { once: true });
        grip.addEventListener("pointercancel", onUp, { once: true });
      });
    };
    let sideW = 0;
    drag(sideGrip, (x, box) => { sideW = Math.min(Math.max(150, x - box.left), Math.min(600, box.width - 400)); applySide(sideW); },
      () => { if (sideW) remember("tinta.sideWidth", String(Math.round(sideW))); });
    let ratio = 0;
    drag(splitGrip, (x, box) => {
      const start = editorPane.getBoundingClientRect().left;
      const rest = box.right - start;
      ratio = Math.min(0.85, Math.max(0.15, (x - start) / Math.max(1, rest)));
      applySplit(ratio);
    }, () => { if (ratio) remember("tinta.split", ratio.toFixed(4)); });
    sideGrip.addEventListener("dblclick", () => { applySide(null); remember("tinta.sideWidth", null); });
    splitGrip.addEventListener("dblclick", () => { applySplit(null); remember("tinta.split", null); });
  }
  function toggleSide(): void {
    const hidden = panesEl.classList.toggle("no-side");
    remember("tinta.sideHidden", hidden ? "1" : null);
    view.requestMeasure();
  }

  // En la app de escritorio las descargas no pasan por el WebView (en macOS fallaban):
  // Tinta guarda el archivo directamente en la carpeta Descargas y lo muestra.
  let desktop = false;
  if (role === "local") void appInfo().then((i) => { desktop = i.desktop; }, () => {});
  function saveHere(e: Event, what: "pdf" | "zip"): void {
    // Invitado dentro de la app de Tinta: «Clonar» abre la descarga como página y
    // la app la intercepta para copiar el proyecto en sus proyectos.
    if (role === "remote" && inApp && what === "zip") {
      e.preventDefault();
      setStatus("Copiando en tus proyectos…", "busy");
      location.assign(exportUrl(project));
      setTimeout(() => setStatus(""), 4000);
      return;
    }
    if (!desktop) return; // navegador: descarga normal del enlace
    e.preventDefault();
    setStatus("Guardando en Descargas…", "busy");
    saveToDownloads(project, what).then(
      (r) => setStatus(`Guardado en Descargas: ${r.name}`, "ok"),
      (err) => setStatus((err as Error).message, "err"));
  }

  const setStatus = (text: string, kind: "" | "ok" | "err" | "busy" = "") => {
    statusPill.className = `status-pill ${kind === "busy" ? "" : kind}`;
    statusPill.replaceChildren(...(kind === "busy" ? [h("span", { class: "spinner" })] : []), h("span", { class: "label" }, text));
  };

  // ── Nube: icono con el estado del respaldo y aviso si hay conflictos. Se consulta cada
  //    10 s con la pestaña visible; si no hay destinos, se deja de consultar.
  if (role === "local") {
    const conflictsUrl = `/nube/conflictos/${encodeURIComponent(project)}`;
    let shown = "";
    let dismissed = false;
    let timer: number | undefined;
    const paintCloud = (ind: Indicator | null) => {
      cloudInd.hidden = !ind;
      if (!ind) { cloudNotice.hidden = true; return; }
      const key = `${ind.state}|${ind.label}`;
      if (key !== shown) {
        shown = key;
        cloudInd.className = `cloud-ind ${ind.state}`;
        cloudInd.title = ind.label;
        cloudInd.setAttribute("aria-label", ind.label);
        cloudInd.href = ind.state === "conflict" ? conflictsUrl : "/nube";
        cloudInd.replaceChildren(icons.cloud(), h("span", { class: "cloud-ind-dot", "aria-hidden": "true" }));
      }
      if (ind.state !== "conflict") dismissed = false;
      cloudNotice.hidden = ind.state !== "conflict" || dismissed;
    };
    cloudNotice.append(
      h("span", {}, "Este proyecto tiene conflictos con la nube: hay cambios de otro equipo en las mismas líneas."),
      h("a", { class: "btn small primary", href: conflictsUrl }, "Ver conflictos"),
      h("button", { class: "btn ghost small", "aria-label": "Cerrar aviso", onclick: () => { dismissed = true; cloudNotice.hidden = true; } }, icons.x()));
    document.body.append(cloudNotice);
    const pollCloud = async () => {
      if (document.visibilityState !== "visible") return;
      try {
        const o = await getCloud();
        if (o.settings.destinations.length === 0) { window.clearInterval(timer); timer = undefined; }
        paintCloud(indicatorFor(o, project));
      } catch { /* sin servidor un momento: se reintenta en la próxima vuelta */ }
    };
    const startCloud = () => { timer = window.setInterval(() => void pollCloud(), 10000); void pollCloud(); };
    document.addEventListener("visibilitychange", () => { if (timer !== undefined && document.visibilityState === "visible") void pollCloud(); });
    // Al salir del editor se deja de consultar (y se retoma si el navegador lo devuelve de su caché).
    window.addEventListener("pagehide", () => { window.clearInterval(timer); timer = undefined; });
    window.addEventListener("pageshow", (e) => { if (e.persisted && timer === undefined) startCloud(); });
    startCloud();
  }

  // ── Editor colaborativo ──
  let session: DocSession | null = null;
  let currentPath = "";
  const view = new EditorView({});
  (window as unknown as { __tintaView: EditorView }).__tintaView = view; // para pruebas automáticas

  // ── Modo Visual: la hoja es otra vista del mismo texto. CodeMirror sigue enlazado
  //    (oculto) al mismo Y.Text, así que notas, historial, esquema, asistente y
  //    SyncTeX siguen trabajando con posiciones del texto.
  let sheet: Sheet | null = null;
  const viewKey = `tinta.view:${project}`;
  const wantsVisual = (text: string) => { const pref = recall(viewKey); return pref ? pref === "visual" : text.startsWith(VISUAL_MARK); };
  let pdfOpen = recall("tinta.visualPdf") === "1";
  function closeSheet(): void {
    sheet?.destroy();
    sheet = null;
  }
  /** Selección actual en posiciones del texto (de la hoja o del código). */
  function curSel(): { from: number; to: number; head: number } {
    if (sheet) return sheet.textSelection();
    const r = view.state.selection.main;
    return { from: r.from, to: r.to, head: r.head };
  }
  /** Selecciona un tramo del texto y lo muestra (en la hoja o en el código). */
  function revealText(from: number, to = from): void {
    const len = view.state.doc.length;
    if (sheet) { sheet.reveal(Math.min(from, len), Math.min(to, len)); return; }
    view.dispatch({ selection: { anchor: Math.min(from, len), head: Math.min(to, len) }, scrollIntoView: true });
    view.focus();
  }
  function setVisualUi(on: boolean): void {
    const ws = root.querySelector<HTMLElement>(".workspace");
    ws?.classList.toggle("visual", on);
    toolbar.hidden = on;
    root.querySelector<HTMLElement>(".panes")?.classList.toggle("vis-closed", on && !pdfOpen);
    compileBtn.replaceChildren(icons.play(), on ? (pdfOpen ? "Actualizar PDF" : "Ver PDF") : "Compilar");
    compileBtn.title = on ? "Compila y muestra el PDF a la derecha (Ctrl+S)" : "Compilar (Ctrl+S)";
    modeSeg.hidden = !(currentPath && currentPath === mainPath && /\.tex$/i.test(currentPath));
    for (const b of modeSeg.querySelectorAll<HTMLElement>("button")) {
      const active = (b.dataset.mode === "visual") === on;
      b.classList.toggle("on", active);
      b.setAttribute("aria-pressed", String(active));
    }
    view.requestMeasure();
  }
  /** Cambia entre Visual y Código. Al pasar a Visual un documento sin la marca, se le añade. */
  async function switchMode(mode: "visual" | "code"): Promise<void> {
    if (!session || (mode === "visual") === !!sheet) return;
    const s = session;
    if (mode === "visual" && !s.text.toString().startsWith(VISUAL_MARK)) {
      const { analizar } = await import("./visual/parse");
      const raws = analizar(s.text.toString()).blocks.filter((b) => b.node.type === "raw").length;
      if (raws && recall("tinta.visualWarned") !== "1") {
        const ok = await askConfirm("Pasar a modo Visual",
          `${raws === 1 ? "Una parte" : `${raws} partes`} del documento ${raws === 1 ? "usa" : "usan"} LaTeX que la hoja no sabe mostrar: se ${raws === 1 ? "verá" : "verán"} como ${raws === 1 ? "un bloque" : "bloques"} de código, sin perderse ni cambiar. Doble clic en uno para editarlo.`,
          "Pasar a Visual");
        if (!ok) return;
        remember("tinta.visualWarned", "1");
      }
      if (canEdit && session === s) s.doc.transact(() => s.text.insert(0, `${VISUAL_MARK}\n`));
    }
    remember(viewKey, mode);
    const p = currentPath;
    currentPath = "";
    await openFile(p);
  }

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
          onclick: isMe ? async () => {
            const n = await askText("Tu nombre", { label: "Así te verán los demás.", value: u.name, ok: "Guardar" });
            if (n) { saveUserName(n); me.name = n; session?.provider.awareness.setLocalStateField("user", me); if (role === "remote") void setMyName(n); }
          } : undefined,
        }, initials);
      }));
  };

  const openFile = async (path: string) => {
    if (path === currentPath) return;
    closeSheet();
    session?.destroy();
    session = null;
    currentPath = path;
    markActive();
    setVisualUi(false);
    if (!TEXT_EXT.test(path)) { showImage(path); return; }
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
    const visual = path === mainPath && /\.tex$/i.test(path) && wantsVisual(s.text.toString());
    view.setState(EditorState.create({
      doc: s.text.toString(),
      extensions: [
        basicSetup,
        lintGutter(),
        StreamLanguage.define(stex),
        themeBox.of(editorTheme(isDark())),
        spellBox.of(spellAttrs()),
        notesExtension(),
        EditorView.domEventHandlers({
          paste: (e) => takeImages(e, e.clipboardData?.files),
          drop: (e) => takeImages(e, e.dataTransfer?.files),
        }),
        EditorView.lineWrapping,
        EditorState.readOnly.of(!canEdit),
        EditorView.editable.of(canEdit),
        // En Visual el cursor lo publica la hoja: CodeMirror (oculto) no debe pisarlo.
        yCollab(s.text, visual ? null : s.provider.awareness, { undoManager }),
        latexAssist(sym, () => projectFiles),
        EditorView.updateListener.of((u) => {
          if (u.selectionSet || u.docChanged) { markOutline(); scheduleFollow(); }
          if (u.docChanged) scheduleNotes();
          if (u.selectionSet) assistantDock?.refreshSelection?.();
        }),
        // Con prioridad: van antes que los atajos de serie (Ctrl+Mayús+F no debe abrir la búsqueda del archivo).
        Prec.high(keymap.of([
          { key: "Mod-s", preventDefault: true, run: () => { void compileNow(); return true; } },
          { key: "Alt-Enter", preventDefault: true, run: () => { void syncToPdf(); return true; } },
          { key: "Mod-p", preventDefault: true, run: () => { palette("files"); return true; } },
          { key: "Mod-Shift-f", preventDefault: true, run: () => { palette("search"); return true; } },
          { key: "Mod-Alt-m", preventDefault: true, run: () => { void addNote(); return true; } },
          { key: "Mod-i", preventDefault: true, run: () => { assistantDock?.querySelector<HTMLTextAreaElement>(".ai-input")?.focus(); return true; } },
        ])),
      ],
    }));
    if (visual) {
      editorHost.replaceChildren(h("div", { class: "loading" }, "Preparando la hoja…"));
      const { mountSheet } = await import("./visual/sheet");
      if (session !== s) return;
      sheet = mountSheet({
        ytext: s.text, awareness: s.provider.awareness, user: me, canEdit,
        fileUrl: (p) => fileUrl(project, p),
        uploadImages: (files) => uploadFigures(files),
        tools: toolCtx,
        openFormula: (c) => void openFormulaTool(c),
        openChart: (c) => void openChartTool(c),
        openDiagram: (c) => void openDiagramTool(c),
        status: (m, k = "ok") => setStatus(m, k),
        onChange: () => { markOutline(); scheduleFollow(); assistantDock?.refreshSelection?.(); },
        onKey: (e) => {
          const mod = e.ctrlKey || e.metaKey;
          const k = e.key.toLowerCase();
          let run: (() => void) | null = null;
          if (mod && !e.shiftKey && !e.altKey && k === "s") run = () => void compileNow();
          else if (mod && !e.shiftKey && !e.altKey && k === "p") run = () => palette("files");
          else if (mod && e.shiftKey && !e.altKey && k === "f") run = () => palette("search");
          else if (e.altKey && !mod && e.key === "Enter") run = () => void syncToPdf();
          else if (mod && e.shiftKey && k === "i") run = () => assistantDock?.querySelector<HTMLTextAreaElement>(".ai-input")?.focus();
          if (!run) return false;
          e.preventDefault();
          run();
          return true;
        },
        openCode: () => void switchMode("code"),
      });
      editorHost.replaceChildren(sheet.dom);
      setVisualUi(true);
      if (lastResult) showProblems(lastResult);
      renderNotes();
      renderPresence();
      sheet.focus();
      markOutline();
      scheduleFollow(true);
      return;
    }
    editorHost.replaceChildren(view.dom);
    setVisualUi(false);
    paintLint();
    renderNotes();
    renderPresence();
    view.focus();
    markOutline();
    scheduleFollow(true);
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

  // Las advertencias se pueden ocultar (los errores siempre se ven). Se recuerda por navegador.
  let hideWarnings = false;
  try { hideWarnings = localStorage.getItem("tinta.hideWarnings") === "1"; } catch { /* sin almacenamiento */ }
  let lastResult: CompileResult | null = null;
  /** Subraya en el código (y marca en el margen) los problemas de la última compilación que son del archivo abierto. */
  const paintLint = () => {
    if (!session || !TEXT_EXT.test(currentPath)) return;
    const doc = view.state.doc;
    const marks: LintDiagnostic[] = [];
    for (const d of lastResult?.diagnostics ?? []) {
      if (d.file !== currentPath || !d.line || d.line > doc.lines) continue;
      if (hideWarnings && d.severity !== "error") continue;
      const line = doc.line(d.line);
      // Sin la sangría del principio; una línea vacía se marca con un punto.
      const from = line.from + (line.text.length - line.text.trimStart().length);
      marks.push({ from: Math.min(from, line.to), to: line.to, severity: d.severity === "error" ? "error" : "warning", message: d.message, source: "LaTeX" });
    }
    view.dispatch(setDiagnostics(view.state, marks));
  };
  let probTab: "list" | "log" = "list";
  let probOpen = (() => { try { return localStorage.getItem("tinta.problemsOpen") !== "0"; } catch { return true; } })();
  const showProblems = (res: CompileResult) => {
    lastResult = res;
    paintLint();
    const all = res.diagnostics;
    const errors = all.filter((d) => d.severity === "error").length;
    const warnings = all.length - errors;
    sheet?.setErrors(!res.ok ? { count: Math.max(1, errors), repair: assistantDock ? () => void autoRepair(all, res.log) : undefined } : null);
    if (all.length === 0 && res.ok) { problems.replaceChildren(); return; }
    const redraw = () => { if (lastResult) showProblems(lastResult); };
    const diags = hideWarnings ? all.filter((d) => d.severity === "error") : all;
    const tab = (id: "list" | "log", ...kids: (Node | string | null)[]) => h("button", {
      class: `ptab${probTab === id && probOpen ? " on" : ""}`, role: "tab", "aria-selected": String(probTab === id && probOpen),
      onclick: () => { probOpen = !(probOpen && probTab === id); probTab = id; remember("tinta.problemsOpen", probOpen ? null : "0"); redraw(); },
    }, ...kids);
    const fixBtn = assistantDock && diags.length ? h("button", {
      class: "btn small fix-btn",
      title: "El asistente corrige los errores y advertencias en el código; luego se recompila solo",
      onclick: () => void autoRepair(diags, res.log),
    }, icons.sparkle(), errors ? "Autoreparar" : "Reparar advertencias") : null;
    // Clases y estilos de revista (sn-jnl.cls, sn-nature.bst…) bloqueados por usar
    // \csname o \catcode: el usuario local puede aceptarlos tal como están.
    const blocked = role === "local"
      ? [...new Set(all.filter((d) => d.message.startsWith("Seguridad:") && d.file && TRUSTABLE_EXT.test(d.file)).map((d) => d.file as string))]
      : [];
    const trustBtn = blocked.length ? h("button", {
      class: "btn small",
      title: "Compilar con estos archivos de clase o estilo tal como están ahora. Si cambian (por ejemplo, porque un invitado los edita), se vuelven a revisar.",
      onclick: async () => {
        const ok = await askConfirm("Confiar en archivos de plantilla",
          `${blocked.join(", ")} usa${blocked.length === 1 ? "" : "n"} comandos que Tinta bloquea por seguridad (\\csname, \\catcode…). ` +
          "Es normal en las plantillas oficiales de revistas. Confía solo si el archivo viene de una fuente fiable (la revista, CTAN, Overleaf). " +
          "Si su contenido cambia, se volverá a revisar.", "Confiar y compilar");
        if (!ok) return;
        try {
          for (const f of blocked) await trustFile(project, f);
          await compileNow();
        } catch (e) {
          setStatus((e as Error).message, "err");
        }
      },
    }, `Confiar en ${blocked.length === 1 ? blocked[0] : `${blocked.length} archivos`}`) : null;
    const toggle = warnings > 0 ? h("button", {
      class: "link-btn",
      onclick: () => {
        hideWarnings = !hideWarnings;
        try { localStorage.setItem("tinta.hideWarnings", hideWarnings ? "1" : "0"); } catch { /* da igual */ }
        redraw();
      },
    }, hideWarnings ? "Mostrar advertencias" : "Ocultar advertencias") : null;
    const head = h("div", { class: "problems-head", role: "tablist" },
      tab("list", "Problemas",
        errors ? h("span", { class: "pcount err", title: `${errors} error(es)` }, String(errors)) : null,
        warnings ? h("span", { class: "pcount warn", title: `${warnings} advertencia(s)${hideWarnings ? " (ocultas)" : ""}` }, String(warnings)) : null),
      res.log ? tab("log", "Registro") : null,
      h("span", { class: "spacer" }), trustBtn, fixBtn, toggle,
      h("button", {
        class: "icon-btn pfold", title: probOpen ? "Plegar el panel" : "Desplegar el panel", "aria-label": probOpen ? "Plegar el panel" : "Desplegar el panel",
        onclick: () => { probOpen = !probOpen; remember("tinta.problemsOpen", probOpen ? null : "0"); redraw(); },
      }, probOpen ? icons.down() : icons.up()));
    const body = !probOpen ? null
      : probTab === "log" && res.log ? h("pre", { class: "problems-log" }, res.log)
      : diags.length ? h("ul", {}, ...diags.map((d) => h("li", { onclick: () => void jumpTo(d) },
          h("span", { class: `sev-${d.severity}` }, d.severity === "error" ? "Error" : "Aviso"),
          d.file ? h("span", { class: "loc" }, `${d.file}${d.line ? `:${d.line}` : ""}`) : null,
          h("span", {}, d.message))))
      : h("p", { class: "problems-none muted" }, `${warnings} advertencia(s) oculta(s).`);
    problems.replaceChildren(head, body ?? "");
  };

  /** «Autoreparar»: abre el archivo con el primer problema y le pide al asistente que lo corrija. */
  const autoRepair = async (diags: CompileResult["diagnostics"], log: string) => {
    if (!assistantDock?.ask) return;
    // Primero los errores; el archivo a reparar es el del primero que tenga archivo de texto.
    const sorted = [...diags].sort((a, b) => (a.severity === "error" ? 0 : 1) - (b.severity === "error" ? 0 : 1));
    const target = sorted.find((d) => d.file && TEXT_EXT.test(d.file))?.file ?? (TEXT_EXT.test(currentPath) ? currentPath : mainPath);
    if (target && target !== currentPath) await openFile(target);
    const mine = sorted.filter((d) => !d.file || d.file === target).slice(0, 15);
    const lines = mine.map((d) => `- ${d.severity === "error" ? "Error" : "Advertencia"}${d.line ? ` (línea ${d.line})` : ""}: ${d.message}`).join("\n");
    const others = sorted.length - mine.length;
    // Sin línea concreta, la salida del compilador ayuda a encontrar la causa.
    const tail = mine.some((d) => !d.line) && log ? `\n\nFinal de la salida del compilador:\n${log.slice(-1500)}` : "";
    await assistantDock.ask(
      `Arregla estos problemas de la última compilación en ${target ?? "el documento"} con cambios mínimos, sin cambiar el contenido ni el estilo del texto. ` +
      `Si una advertencia no se puede o no conviene corregir (p. ej. una caja un poco ancha), dilo en vez de forzarla.\n${lines}` +
      (others > 0 ? `\n(Hay ${others} problema(s) más en otros archivos; ignóralos por ahora.)` : "") + tail,
    );
  };

  const jumpTo = async (d: { file: string | null; line: number | null }) => {
    if (d.file && d.file !== currentPath && TEXT_EXT.test(d.file)) await openFile(d.file);
    if (d.line && session) {
      const line = view.state.doc.line(Math.min(Math.max(1, d.line), view.state.doc.lines));
      revealText(line.from);
    }
  };

  // ── Esquema del documento (secciones en orden de lectura, siguiendo \input) ──
  let outline: Heading[] = [];
  let outlineTimer: number | undefined;
  const refreshOutline = () => {
    window.clearTimeout(outlineTimer);
    outlineTimer = window.setTimeout(async () => {
      sym.invalidate();
      outline = (await sym.get()).outline;
      renderOutline();
    }, 300);
  };
  const renderOutline = () => {
    if (outline.length === 0) {
      outlineList.replaceChildren(h("li", { class: "outline-empty" }, "Sin secciones todavía. Aparecerán aquí al escribir \\section{…}."));
      return;
    }
    const min = Math.min(...outline.map((o) => o.level));
    outlineList.replaceChildren(...outline.map((o, i) =>
      h("li", {}, h("button", {
        "data-i": String(i),
        class: `lvl-${o.level - min}`,
        title: `${o.title} · ${o.file}:${o.line}`,
        onclick: () => void jumpTo({ file: o.file, line: o.line }),
      }, o.title || "(sin título)"))));
    markOutline();
  };
  /** Marca la sección en la que está el cursor (si es del archivo abierto). */
  const markOutline = () => {
    if (!session || outline.length === 0) return;
    const line = view.state.doc.lineAt(Math.min(curSel().head, view.state.doc.length)).number;
    let current = -1;
    outline.forEach((o, i) => { if (o.file === currentPath && o.line <= line) current = i; });
    for (const b of outlineList.querySelectorAll<HTMLElement>("button[data-i]")) b.classList.toggle("active", Number(b.dataset.i) === current);
  };

  compileBtn.addEventListener("click", () => {
    // En Visual el PDF va oculto: «Ver PDF» lo muestra a la derecha.
    if (sheet && !pdfOpen) { pdfOpen = true; remember("tinta.visualPdf", "1"); setVisualUi(true); }
    void compileNow();
  });
  onThemeChange(() => { if (session) view.dispatch({ effects: themeBox.reconfigure(editorTheme(isDark())) }); });

  // ── PDF en ventana aparte: mientras esté abierta, la vista previa de aquí se
  //    oculta y el código ocupa ese espacio. El visor avisa por BroadcastChannel
  //    al abrirse, cada 2 s («latido») y al cerrarse; si deja de latir (p. ej. se
  //    cerró de golpe), la vista previa vuelve sola.
  {
    const panes = root.querySelector<HTMLElement>(".panes")!;
    let lastBeat = 0;
    let showAnyway = false;
    const apply = () => {
      const external = Date.now() - lastBeat < 5000;
      if (!external) showAnyway = false;
      const hide = external && !showAnyway;
      if (panes.classList.contains("no-preview") !== hide) {
        panes.classList.toggle("no-preview", hide);
        view.requestMeasure();
      }
      previewBackBtn.hidden = !external;
      previewBackBtn.replaceChildren(icons.external(), showAnyway ? "Ocultar vista previa" : "PDF en otra ventana");
      previewBackBtn.title = showAnyway
        ? "Ocultar la vista previa de aquí (el PDF sigue en su ventana)"
        : "El PDF está abierto en otra ventana; clic para verlo también aquí";
    };
    previewBackBtn.addEventListener("click", () => { showAnyway = !showAnyway; apply(); });
    try {
      const chan = new BroadcastChannel(`tinta-vista:${project}`);
      chan.onmessage = (e: MessageEvent) => {
        if (e.data?.type === "viewer-open") lastBeat = Date.now();
        else if (e.data?.type === "viewer-closed") lastBeat = 0;
        apply();
      };
      chan.postMessage({ type: "ping" }); // por si el visor ya estaba abierto
      window.setInterval(apply, 1500);
    } catch { /* sin BroadcastChannel: la vista previa se queda siempre */ }
  }

  const stopEvents = projectEvents(project, (ev) => {
    if (ev.type === "compiling") setStatus("Compilando…", "busy");
    else if (ev.type === "compiled") void showResult(ev.result as CompileResult);
    else if (ev.type === "error") setStatus(ev.message, "err");
    else if (ev.type === "files_changed") { void refreshFiles(); refreshOutline(); }
    else if (ev.type === "external_change") { setStatus(`${ev.path} cambió en disco · actualizado`, "ok"); refreshOutline(); }
    else if (ev.type === "saved") refreshOutline();
  }, (up) => {
    eventsUp = up;
    if (!up && role === "remote") void checkAccess();
  });

  // Invitado: si la invitación se revoca o el túnel se cierra, avisar y dejar de reconectar.
  let ended = false;
  const checkAccess = async () => {
    if (ended) return;
    let status = 0;
    try { status = (await fetch("/api/me", { cache: "no-store" })).status; } catch { status = 0; }
    if (ended) return;
    if (status === 200) {
      // ¿Cambiaron sus permisos? Recargar para aplicar los nuevos.
      try {
        const now = await whoAmI();
        if (now.access && now.access !== access) location.reload();
      } catch { /* se reintenta */ }
      return;
    }
    if (status !== 401 && status !== 403 && status < 500) return;
    ended = true;
    stopEvents();
    closeSheet();
    session?.destroy();
    session = null;
    document.body.append(h("div", { class: "overlay" }, h("div", { class: "card" },
      h("h2", {}, "La sesión terminó"),
      h("p", { class: "muted" }, "Quien te invitó revocó el enlace o cerró el túnel. Tus cambios ya estaban guardados en su equipo. Pide un enlace nuevo para volver a entrar."),
    )));
  };

  // Invitado: revisar de vez en cuando si cambiaron sus permisos o terminó la sesión.
  if (role === "remote") window.setInterval(() => void checkAccess(), 8000);

  const refreshFiles = async () => {
    try {
      const { files, main, dirs } = await listFiles(project);
      renderFiles(files, main, dirs);
    } catch { /* se reintenta en el próximo evento */ }
  };

  // ── Archivos: árbol de carpetas ──
  interface Dir { dirs: Map<string, Dir>; files: string[] }
  const closed = new Set<string>();
  let knownFiles = new Set<string>();

  let mainPath: string | null = null;
  let projectFiles: string[] = [];
  if (role === "local") {
    assistantDock = createAssistant({
      project,
      text: () => (session && TEXT_EXT.test(currentPath) ? { path: currentPath, ytext: session.text } : null),
      selection: () => curSel(),
      files: () => projectFiles,
      main: () => mainPath,
      problems: () => lastResult?.diagnostics ?? [],
      reveal: (from, to) => revealText(from, to),
      voice: (insert) => ("mediaDevices" in navigator && typeof MediaRecorder !== "undefined" ? micButton(insert, (msg, kind) => setStatus(msg, kind)) : null),
    });
    editorPane.append(assistantDock);
    // Al salir del proyecto se libera la memoria del modelo de voz.
    window.addEventListener("pagehide", unloadVoice);
  }

  // ── Herramientas (fórmulas, gráficas, diagramas) ──
  const toolCtx: ToolContext = {
    project,
    selection: () => {
      if (!session) return "";
      const r = view.state.selection.main;
      return view.state.sliceDoc(r.from, r.to);
    },
    insert: (text) => {
      if (sheet) { sheet.insertLatex(text); return; }
      if (!session || !TEXT_EXT.test(currentPath)) { setStatus("Abre un archivo .tex para insertar ahí", "err"); return; }
      const r = view.state.selection.main;
      const lineStart = view.state.doc.lineAt(r.from).from;
      // Los bloques (figure, ecuaciones) empiezan en su propia línea.
      const block = /^\\(begin|\[)/.test(text);
      const prefix = block && r.from > lineStart && view.state.sliceDoc(lineStart, r.from).trim() ? "\n" : "";
      view.dispatch({ changes: { from: r.from, to: r.to, insert: prefix + text }, selection: { anchor: r.from + prefix.length + text.length }, scrollIntoView: true, userEvent: "input" });
      view.focus();
    },
    ai: role === "local",
    files: async () => (await listFiles(project)).files.map((f) => f.path),
    ensurePreamble: async (lines) => {
      const main = mainPath;
      if (!main) return [];
      const live = session && currentPath === main;
      const text = live ? view.state.doc.toString() : await (await fetch(fileUrl(project, main))).text();
      const at = text.indexOf("\\begin{document}");
      if (at < 0) return [];
      const preamble = text.slice(0, at).replace(/(^|[^\\])%.*$/gm, "$1");
      const missing = lines.filter((l) => !l.test.test(preamble)).map((l) => l.line);
      if (!missing.length) return [];
      const insert = missing.join("\n") + "\n";
      if (live) view.dispatch({ changes: { from: at, insert }, userEvent: "input" });
      else await putFile(project, main, text.slice(0, at) + insert + text.slice(at), true);
      return missing;
    },
    status: (msg, kind = "ok") => setStatus(msg, kind),
    refreshFiles: () => refreshFiles(),
  };

  const markActive = () => {
    for (const b of fileList.querySelectorAll<HTMLElement>("button[data-path]")) b.classList.toggle("active", b.dataset.path === currentPath);
  };

  const delBtn = (path: string, isDir: boolean) => h("button", {
    class: "row-del", title: isDir ? `Eliminar la carpeta ${path}/` : `Eliminar ${path}`, "aria-label": `Eliminar ${path}`,
    onclick: (e: Event) => { e.stopPropagation(); void removeEntry(path, isDir); },
  }, icons.trash());

  // Clic derecho en el árbol: menú propio (abrir, copiar, eliminar).
  fileList.addEventListener("contextmenu", (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLElement>("li > button[data-path], li > button[data-dir]");
    if (!btn) return;
    e.preventDefault();
    const path = btn.dataset.path ?? btn.dataset.dir!;
    const isDir = !btn.dataset.path;
    const copy = (text: string, what: string) => void navigator.clipboard.writeText(text)
      .then(() => setStatus(`${what} copiado`, "ok"), () => setStatus("No se pudo copiar", "err"));
    const items: Parameters<typeof contextMenu>[2] = [];
    if (!canEdit) {
      if (!isDir) items.push({ label: "Abrir", icon: icons.file(), run: () => btn.click() });
      items.push({ label: "Copiar ruta", icon: icons.copy(), run: () => copy(path, "Ruta") });
      contextMenu(e.clientX, e.clientY, items);
      return;
    }
    if (isDir) {
      items.push({ label: "Usar como destino", icon: icons.folder(), run: () => setTarget(path) });
    } else {
      items.push({ label: "Abrir", icon: icons.file(), run: () => btn.click() });
      if (IMG_EXT.test(path)) items.push({ label: "Copiar \\includegraphics", icon: icons.image(), run: () => copy(`\\includegraphics[width=\\linewidth]{${path}}`, "Código") });
      else if (path.endsWith(".tex")) items.push({ label: "Copiar \\input", icon: icons.file(), run: () => copy(`\\input{${path.replace(/\.tex$/, "")}}`, "Código") });
    }
    items.push({ label: "Copiar ruta", icon: icons.copy(), run: () => copy(path, "Ruta") },
      { label: isDir ? "Renombrar o mover carpeta…" : "Renombrar o mover…", icon: icons.pencil(), run: () => void renameEntry(path, isDir) }, "sep",
      { label: isDir ? "Eliminar carpeta" : "Eliminar", icon: icons.trash(), danger: true, run: () => void removeEntry(path, isDir) });
    contextMenu(e.clientX, e.clientY, items);
  });

  /** Renombra o mueve un archivo o carpeta (si está abierto aquí, se cierra, se mueve y se vuelve a abrir). */
  const renameEntry = async (path: string, isDir: boolean) => {
    const asked = await askText(isDir ? "Renombrar o mover la carpeta" : "Renombrar o mover el archivo", {
      label: "Ruta nueva dentro del proyecto. Cambia el nombre, o la carpeta para moverlo (p. ej. capitulos/intro.tex).", value: path, ok: "Renombrar",
    });
    if (!asked) return;
    const to = asked.replace(/\\/g, "/").replace(/^\/+|\/+$/g, "");
    if (!to || to === path) return;
    const inside = (p: string | null) => !!p && (p === path || p.startsWith(path + "/"));
    const wasOpen = inside(currentPath) ? currentPath : "";
    if (wasOpen) {
      closeSheet();
      session?.destroy();
      session = null;
      currentPath = "";
      editorHost.replaceChildren(h("div", { class: "loading" }, "Renombrando…"));
    }
    let dest = "";
    for (let i = 0; ; i++) {
      try {
        dest = await moveEntry(project, path, to);
        break;
      } catch (e) {
        const msg = (e as Error).message;
        // La conexión del editor tarda un instante en cerrarse: reintentar un poco.
        if (i < 10 && /abierto en el editor/.test(msg) && !session) { await new Promise((r) => setTimeout(r, 250)); continue; }
        setStatus(msg, "err");
        await refreshFiles();
        if (wasOpen) await openFile(wasOpen);
        return;
      }
    }
    if (inside(targetDir)) targetDir = dest + targetDir.slice(path.length);
    await refreshFiles();
    if (wasOpen) await openFile(dest + wasOpen.slice(path.length));
    const used = /\.tex$/i.test(path) ? " · revisa los \\input que lo usen" : IMG_EXT.test(path) ? " · revisa los \\includegraphics que lo usen" : "";
    setStatus(`«${path}» ahora es «${dest}»${used}`, "ok");
  };

  // ── Ir a un archivo / buscar en el proyecto ──
  const palette = (mode: PaletteMode) => openPalette({
    project,
    files: () => [...knownFiles],
    selection: () => { if (!session) return ""; const r = curSel(); return view.state.sliceDoc(Math.min(r.from, r.to), Math.max(r.from, r.to)); },
    open: (file, line, col, len) => void (async () => {
      if (line && TEXT_EXT.test(file)) {
        await jumpTo({ file, line });
        if (session && currentPath === file && col !== undefined) {
          const l = view.state.doc.line(Math.min(line, view.state.doc.lines));
          const from = Math.min(l.from + col, l.to);
          revealText(from, Math.min(from + (len ?? 0), l.to));
        }
        return;
      }
      // Igual que un clic en el árbol (los diagramas y los datos abren su herramienta).
      const btn = [...fileList.querySelectorAll<HTMLElement>("button[data-path]")].find((b) => b.dataset.path === file);
      if (btn) btn.click(); else await openFile(file);
    })(),
  }, mode);
  window.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || !root.isConnected) return;
    if ((document.activeElement as HTMLElement | null)?.closest(".cm-editor, .ProseMirror, dialog")) return; // el editor tiene sus atajos
    const k = e.key.toLowerCase();
    if (k === "p" && !e.shiftKey) { e.preventDefault(); palette("files"); }
    else if (k === "f" && e.shiftKey) { e.preventDefault(); palette("search"); }
  });

  // ── Historial de versiones ──
  const showHistory = () => {
    if (!session || !TEXT_EXT.test(currentPath)) { setStatus("Abre un archivo de texto para ver su historial", "err"); return; }
    void openHistory({
      project, path: currentPath,
      restore: (text) => {
        if (!canEdit) return;
        // En Visual pasa por la hoja, para que su propio Ctrl+Z lo deshaga.
        if (sheet) { sheet.restore(text); setStatus("Versión restaurada · Ctrl+Z para deshacer", "ok"); return; }
        // Solo se cambia el tramo que difiere (los cursores de los demás no saltan). Ctrl+Z lo deshace.
        const now = view.state.doc.toString();
        let a = 0;
        while (a < now.length && a < text.length && now[a] === text[a]) a++;
        let b = 0;
        while (b < now.length - a && b < text.length - a && now[now.length - 1 - b] === text[text.length - 1 - b]) b++;
        view.dispatch({ changes: { from: a, to: now.length - b, insert: text.slice(a, text.length - b) }, userEvent: "input" });
        setStatus("Versión restaurada · Ctrl+Z para deshacer", "ok");
      },
    });
  };

  // ── Comentarios (líneas «% NOTA [autor]: texto» del propio documento) ──
  let notesT: number | undefined;
  const scheduleNotes = () => { window.clearTimeout(notesT); notesT = window.setTimeout(renderNotes, 250); };
  function renderNotes(): void {
    const notes = session && TEXT_EXT.test(currentPath) ? findNotes(view.state.doc) : [];
    notesHead.hidden = notes.length === 0;
    notesList.replaceChildren(...notes.map((n) => h("li", {},
      h("button", {
        class: "note", title: `Línea ${n.line} · clic para ir`,
        onclick: () => revealText(n.from),
      }, h("span", { class: "note-who" }, n.author || "Nota"), h("span", { class: "note-text" }, n.text || "(vacío)")),
      canEdit ? h("button", {
        class: "row-del note-done", title: "Resolver: quita el comentario", "aria-label": "Resolver comentario",
        onclick: () => {
          // Se vuelve a buscar: el documento pudo cambiar desde que se pintó la lista.
          const cur = findNotes(view.state.doc).find((x) => x.line === n.line && x.text === n.text) ?? findNotes(view.state.doc).find((x) => x.text === n.text && x.author === n.author);
          if (!cur) return;
          view.dispatch({ changes: { from: cur.from, to: Math.min(cur.to + 1, view.state.doc.length) }, userEvent: "delete" });
        },
      }, icons.check()) : null)));
  }
  async function addNote(): Promise<void> {
    if (sheet) { sheet.addComment(); return; }
    if (!canEdit || !session || !TEXT_EXT.test(currentPath)) return;
    const at = view.state.doc.lineAt(view.state.selection.main.head);
    const text = await askText("Comentar esta línea", { label: `Línea ${at.number}. Lo verán todos los que editan el documento; no sale en el PDF.`, ok: "Comentar" });
    if (!text || !session) return;
    const line = view.state.doc.line(Math.min(at.number, view.state.doc.lines));
    const indent = /^\s*/.exec(line.text)![0];
    view.dispatch({ changes: { from: line.from, insert: `${indent}${noteLine(me.name, text)}\n` }, userEvent: "input" });
    view.focus();
  }

  // ── Pegar o soltar imágenes en el código: se suben a figuras/ y se insertan ──
  /** Sube imágenes a figuras/ (las capturas pegadas reciben un nombre con la fecha). Devuelve sus rutas. */
  async function uploadFigures(files: File[]): Promise<string[]> {
    const out: string[] = [];
    for (const file of files) {
      const ext = /\.(png|jpe?g|pdf|eps)$/i.exec(file.name)?.[1].toLowerCase() ?? (file.type === "image/jpeg" ? "jpg" : "png");
      const generic = !file.name || /^image\.(png|jpe?g)$/i.test(file.name);
      const d = new Date();
      const two = (n: number) => String(n).padStart(2, "0");
      const stem = generic ? `imagen-${d.getFullYear()}${two(d.getMonth() + 1)}${two(d.getDate())}-${two(d.getHours())}${two(d.getMinutes())}${two(d.getSeconds())}` : safeName(file.name.replace(/\.[^.]+$/, ""));
      let name = `figuras/${stem}.${ext}`;
      for (let n = 2; knownFiles.has(name) || out.includes(name); n++) name = `figuras/${stem}-${n}.${ext}`;
      setStatus(`Subiendo ${name}…`, "busy");
      await putFile(project, name, file);
      knownFiles.add(name);
      out.push(name);
    }
    await refreshFiles();
    return out;
  }

  function takeImages(e: Event, list: FileList | null | undefined): boolean {
    const files = [...(list ?? [])].filter((f) => /^image\/(png|jpeg)$/.test(f.type) || /\.(png|jpe?g|pdf|eps)$/i.test(f.name));
    if (!files.length || !canEdit || !session) return false;
    // Si el portapapeles trae texto (Excel, Word… añaden además una imagen), se pega el texto.
    const types = [...((e as ClipboardEvent).clipboardData?.types ?? [])];
    if (e.type === "paste" && (types.includes("text/html") || types.includes("text/plain"))) return false;
    e.preventDefault();
    void (async () => {
      let paths: string[];
      try {
        paths = await uploadFigures(files);
      } catch (err) {
        setStatus((err as Error).message, "err");
        return;
      }
      toolCtx.insert(paths.map((name) => `\\includegraphics[width=0.8\\linewidth]{${name}}`).join("\n"));
      const added = await toolCtx.ensurePreamble([{ test: /\\usepackage(\[[^\]]*\])?\{[^}]*\bgraphicx\b/, line: "\\usepackage{graphicx}" }]);
      setStatus(`Imagen insertada${added.length ? " · añadí \\usepackage{graphicx}" : ""}`, "ok");
    })();
    return true;
  }

  /** Mueve a la papelera del sistema un archivo o carpeta (con confirmación). */
  const removeEntry = async (path: string, isDir: boolean) => {
    const inside = (p: string | null) => !!p && (p === path || p.startsWith(path + "/"));
    const what = isDir ? `La carpeta «${path}/» y todo lo que contiene se moverán` : `«${path}» se moverá`;
    const warnMain = inside(mainPath) ? " Ojo: es el archivo principal del documento; sin él no se podrá compilar." : "";
    const ok = await askConfirm(isDir ? "¿Eliminar la carpeta?" : "¿Eliminar el archivo?",
      `${what} a la Papelera de tu sistema; podrás recuperarlo desde ahí.${warnMain}`, "Mover a la papelera", true);
    if (!ok) return;
    // Si está abierto aquí, cerrarlo antes (el servidor no borra lo que se está editando).
    if (inside(currentPath)) {
      closeSheet();
      session?.destroy();
      session = null;
      currentPath = "";
      editorHost.replaceChildren(h("div", { class: "loading" }, "Eliminando…"));
    }
    for (let i = 0; ; i++) {
      try {
        await deleteEntry(project, path);
        break;
      } catch (e) {
        const msg = (e as Error).message;
        // La conexión del editor tarda un instante en cerrarse: reintentar un poco.
        if (i < 10 && /abierto en el editor/.test(msg) && !session) { await new Promise((r) => setTimeout(r, 250)); continue; }
        setStatus(msg, "err");
        await refreshFiles();
        return;
      }
    }
    if (inside(targetDir)) setTarget("");
    await refreshFiles();
    if (!currentPath) {
      const next = mainPath && knownFiles.has(mainPath) ? mainPath : [...knownFiles].find((f) => TEXT_EXT.test(f));
      if (next) await openFile(next);
      else editorHost.replaceChildren(h("div", { class: "loading" }, "No hay archivos .tex. Crea uno con el botón de arriba."));
    }
    setStatus(`«${path}» movido a la papelera`, "ok");
  };

  const renderFiles = (files: FileEntry[], main: string | null, dirs: string[] = []) => {
    mainPath = main;
    projectFiles = files.map((f) => f.path);
    const shown = files.filter((f) => TEXT_EXT.test(f.path) || IMG_EXT.test(f.path) || MMD_EXT.test(f.path) || DATA_EXT.test(f.path)).map((f) => f.path);
    knownFiles = new Set(shown);
    const tree: Dir = { dirs: new Map(), files: [] };
    for (const dir of dirs) {
      let d = tree;
      for (const seg of dir.split("/")) {
        if (!d.dirs.has(seg)) d.dirs.set(seg, { dirs: new Map(), files: [] });
        d = d.dirs.get(seg)!;
      }
    }
    if (targetDir && !dirs.includes(targetDir)) targetDir = "";
    for (const path of shown) {
      const parts = path.split("/");
      let d = tree;
      for (const seg of parts.slice(0, -1)) {
        if (!d.dirs.has(seg)) d.dirs.set(seg, { dirs: new Map(), files: [] });
        d = d.dirs.get(seg)!;
      }
      d.files.push(path);
    }
    const byName = (a: string, b: string) => a.localeCompare(b, undefined, { numeric: true, sensitivity: "base" });
    const build = (d: Dir, prefix: string): HTMLElement[] => [
      ...[...d.dirs.keys()].sort(byName).map((name) => {
        const key = prefix + name;
        const li = h("li", { class: `folder${closed.has(key) ? " closed" : ""}` });
        li.append(
          h("button", {
            title: `${key} · clic: abrir/cerrar y elegir como destino`,
            "data-dir": key,
            onclick: () => {
              // Primer clic en una carpeta abierta: solo la elige como destino; si ya lo era, la pliega.
              if (targetDir === key || li.classList.contains("closed")) {
                li.classList.toggle("closed");
                if (closed.has(key)) closed.delete(key); else closed.add(key);
              }
              setTarget(key);
            },
          }, icons.chevron(), icons.folder(), h("span", {}, name)),
          delBtn(key, true),
          h("ul", {}, ...build(d.dirs.get(name)!, `${key}/`)),
        );
        return li;
      }),
      ...d.files.sort((a, b) => (a === main ? -1 : b === main ? 1 : byName(a, b))).map((path) => {
        const isTool = MMD_EXT.test(path) || (DATA_EXT.test(path) && !TEXT_EXT.test(path));
        const b = h("button", {
          "data-path": path,
          title: MMD_EXT.test(path) ? `${path} · clic para editar el diagrama` : isTool ? `${path} · clic para hacer una gráfica` : path,
          onclick: () => void (MMD_EXT.test(path) ? openDiagramTool(toolCtx, path) : isTool ? openChartTool(toolCtx, path) : openFile(path)),
        }, MMD_EXT.test(path) ? icons.diagram() : isTool ? icons.table() : TEXT_EXT.test(path) ? icons.file() : icons.image(), h("span", {}, path.slice(prefix.length)));
        if (path === main) b.append(h("span", { class: "main-badge" }, "main"));
        return h("li", { class: "file" }, b, delBtn(path, false));
      }),
    ];
    fileList.replaceChildren(...build(tree, ""));
    setTarget(targetDir);
    markActive();
  };

  // ── Visor de imágenes ──
  const BROWSER_IMG = /\.(png|jpe?g|gif|svg)$/i;
  const showImage = (path: string) => {
    const snippet = `\\includegraphics[width=\\linewidth]{${path}}`;
    const copy = h("button", { class: "btn" }, "Copiar");
    copy.addEventListener("click", async () => {
      try { await navigator.clipboard.writeText(snippet); copy.textContent = "¡Copiado!"; } catch { copy.textContent = "Selecciona y copia"; }
      setTimeout(() => (copy.textContent = "Copiar"), 1500);
    });
    editorHost.replaceChildren(h("div", { class: "image-view" },
      BROWSER_IMG.test(path)
        ? h("img", { src: `${fileUrl(project, path)}&v=${Date.now()}`, alt: path })
        : h("p", { class: "muted" }, "Vista previa no disponible para este formato (sí funciona al compilar)."),
      h("p", { class: "muted" }, path),
      h("div", { class: "snippet" }, h("code", {}, snippet), copy),
      h("p", { class: "muted small" }, "Pega esta línea donde quieras la imagen (necesita \\usepackage{graphicx})."),
    ));
  };

  // ── Crear y subir archivos ──
  const safeName = (name: string) => name.normalize("NFC").trim()
    .replace(/[\s/\\:*?"<>|%~#{}$^&]+/g, "-").replace(/^[.-]+/, "").replace(/-+/g, "-") || "archivo";

  const newFile = async () => {
    let name = await askText("Nuevo archivo", { label: targetDir ? `Se creará en ${targetDir}/` : "Puede incluir carpetas, p. ej. capitulos/intro.tex", value: "capitulo.tex", ok: "Crear" });
    if (!name) return;
    name = name.replace(/\\/g, "/").replace(/^\/+/, "");
    if (targetDir) name = `${targetDir}/${name}`;
    if (!/\.[a-z]+$/i.test(name)) name += ".tex";
    try {
      await putFile(project, name, name.endsWith(".tex") ? "% " + name + "\n" : "");
      await refreshFiles();
      await openFile(name);
      setStatus(`Creado ${name} · inclúyelo con \\input{${name.replace(/\.tex$/, "")}}`, "ok");
    } catch (e) {
      setStatus((e as Error).message, "err");
    }
  };

  const newFolder = async () => {
    const name = await askText("Nueva carpeta", { label: targetDir ? `Dentro de ${targetDir}/` : "Por ejemplo: figuras", value: "figuras", ok: "Crear", required: true });
    if (!name) return;
    const path = (targetDir ? targetDir + "/" : "") + name.replace(/\\/g, "/").split("/").filter(Boolean).map(safeName).join("/");
    try {
      await createFolder(project, path);
      await refreshFiles();
      setTarget(path);
      setStatus(`Carpeta ${path}/ creada · lo que subas irá ahí`, "ok");
    } catch (e) {
      setStatus((e as Error).message, "err");
    }
  };

  const upload = async (list: FileList | File[], dir = targetDir) => {
    let last = "";
    for (const file of Array.from(list)) {
      if (!IMG_EXT.test(file.name) || /\.svg$/i.test(file.name)) {
        setStatus(`${file.name}: solo imágenes PNG, JPG, PDF o EPS`, "err");
        continue;
      }
      const name = (dir ? dir + "/" : "") + safeName(file.name);
      const exists = knownFiles.has(name);
      if (exists && !(await askConfirm("Reemplazar archivo", `Ya existe «${name}». ¿Reemplazarlo por el que estás subiendo?`, "Reemplazar", true))) continue;
      setStatus(`Subiendo ${name}…`, "busy");
      try {
        await putFile(project, name, file, exists);
        last = name;
      } catch (e) {
        setStatus(`${name}: ${(e as Error).message}`, "err");
        return;
      }
    }
    if (!last) return;
    await refreshFiles();
    currentPath = "";
    await openFile(last);
    setStatus(`Subido ${last}`, "ok");
  };

  uploadInput.addEventListener("change", () => { if (uploadInput.files) void upload(uploadInput.files); uploadInput.value = ""; });
  sidebar.addEventListener("dragover", (e) => { if (canEdit && e.dataTransfer?.types.includes("Files")) { e.preventDefault(); sidebar.classList.add("drop"); } });
  sidebar.addEventListener("dragleave", (e) => { if (!sidebar.contains(e.relatedTarget as Node)) sidebar.classList.remove("drop"); });
  sidebar.addEventListener("drop", (e) => {
    e.preventDefault();
    sidebar.classList.remove("drop");
    // Soltar encima de una carpeta del árbol sube a esa carpeta.
    const folder = (e.target as HTMLElement).closest("li.folder")?.querySelector<HTMLElement>(":scope > button")?.dataset.dir;
    if (canEdit && e.dataTransfer?.files.length) void upload(e.dataTransfer.files, folder ?? targetDir);
  });

  // ── SyncTeX ──
  const syncToPdf = async () => {
    if (!session || !TEXT_EXT.test(currentPath)) return;
    const line = view.state.doc.lineAt(Math.min(curSel().head, view.state.doc.length)).number;
    try {
      pdf.highlight(await synctexView(project, currentPath, line));
    } catch (e) {
      setStatus((e as Error).message, "err");
    }
  };

  pdf.onSyncClick = async (page, x, y) => {
    try {
      await jumpTo(await synctexEdit(project, page, x, y));
    } catch (e) {
      setStatus((e as Error).message, "err");
    }
  };

  try {
    setStatus("Compilando…", "busy");
    const { files, main, dirs } = await listFiles(project);
    renderFiles(files, main, dirs);
    const first = main ?? files.find((f) => TEXT_EXT.test(f.path))?.path;
    // El PDF de la última vez se carga a la vez que el código (no lo retrasa).
    const v0 = pdfVersion;
    void fetchPdf(project).then((existing) => { if (existing && pdfVersion === v0) return pdf.show(existing); }).catch(() => {});
    if (!first) { setStatus("No hay archivos .tex", "err"); return; }
    refreshOutline();
    await openFile(first);
    void compileNow();
  } catch (e) {
    setStatus((e as Error).message, "err");
  }
}
