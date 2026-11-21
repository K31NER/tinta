// Interfaz del teléfono (/movil): ver los proyectos que hay en la nube y mantenerlos al día.
// Solo lectura: no se compila ni se edita nada. Pantallas: «Proyectos», un proyecto (PDF y
// archivos) y «Nube» (destinos). La navegación usa el historial, así que el botón «atrás»
// de Android vuelve del proyecto a la lista.
import {
  backupNow, deleteProject, fetchPdf, fileUrl, getCloud, listFiles, listProjects, readFile,
  type CloudOverview, type FileEntry,
} from "../api";
import { cloudPane } from "../cloud/home";
import { askConfirm } from "../ui";
import { h } from "../dom";
import { icons } from "../icons";
import { PdfView, pdfFindControl, pdfZoomControl } from "../pdf";
import { dirEntries, fileKind, formatSize, parentDir } from "./files";
import { parseRoute, routeUrl, type Route } from "./route";
import { filterNames, isOrphan, isSyncing, lastSyncLabel, projectLine, projectNames } from "./status";

const POLL_MS = 5000;
/** Tras pulsar «Sincronizar», el botón sigue girando al menos esto aunque el servidor aún no diga nada. */
const KICK_MS = 4000;
/** Archivos de texto más grandes no se muestran (el teléfono se atasca). */
const MAX_TEXT = 2 * 1024 * 1024;

const now = () => Math.floor(Date.now() / 1000);
const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export function renderMobile(app: HTMLElement): void {
  document.body.classList.add("m-page");
  document.title = "Tinta";

  let overview: CloudOverview | null = null;
  let local: string[] = [];
  let loaded = false;
  let loadError = "";
  let syncKick = 0;
  let wasSyncing = false;
  let statusSig = "";

  const route = (): Route => parseRoute(location.pathname, location.search) ?? { view: "projects" };
  const go = (r: Route, replace = false) => {
    const url = routeUrl(r);
    if (url === location.pathname + location.search) return;
    if (replace) history.replaceState({ movil: history.state?.movil ?? false }, "", url);
    else history.pushState({ movil: true }, "", url);
    render();
  };
  /** Atrás dentro de la app (si se llegó navegando) o a `fallback`. */
  const back = (fallback: Route) => {
    if (history.state?.movil) history.back();
    else go(fallback, true);
  };
  /** Enlace que navega sin recargar la página. */
  const link = (r: Route, attrs: Record<string, string>, ...children: (Node | string | null)[]) => {
    const a = h("a", { ...attrs, href: routeUrl(r) }, ...children);
    a.addEventListener("click", (e) => {
      if (e.ctrlKey || e.metaKey || e.shiftKey) return;
      e.preventDefault();
      go(r);
    });
    return a;
  };

  // ── Barra de pestañas de abajo ──
  const tabProjects = link({ view: "projects" }, { class: "m-tab" }, icons.list(), h("span", {}, "Proyectos"));
  const tabCloud = link({ view: "cloud" }, { class: "m-tab" }, icons.cloud(), h("span", {}, "Nube"));
  const tabs = h("nav", { class: "m-tabs", "aria-label": "Secciones" }, tabProjects, tabCloud);
  const screen = h("div", { class: "m-screen" });
  app.replaceChildren(h("div", { class: "m-app" }, screen, tabs));

  // ── Proyectos ──
  const syncLabel = h("span", {}, "Sincronizar");
  const syncBtn = h("button", { class: "btn primary m-sync", type: "button" }, icons.sync(), syncLabel) as HTMLButtonElement;
  const lastLine = h("p", { class: "m-last", "aria-live": "polite" });
  const listErr = h("p", { class: "error-msg m-pad", role: "alert" });
  const health = h("div", { class: "cloud-alert m-alert", role: "alert", hidden: true });
  const list = h("div", { class: "m-list" });
  // Buscador: filtra la lista por nombre mientras se escribe.
  const searchInput = h("input", { type: "search", class: "m-search-input", placeholder: "Buscar proyecto", "aria-label": "Buscar proyecto", enterkeyhint: "search" }) as HTMLInputElement;
  const search = h("label", { class: "m-search", hidden: true }, icons.search(), searchInput);
  searchInput.addEventListener("input", () => paintProjects());
  const projectsEl = h("div", { class: "m-view" },
    h("header", { class: "m-bar" },
      h("span", { class: "m-brand" }, icons.logo(), h("span", {}, "Tinta")),
      h("span", { class: "m-grow" }),
      syncBtn),
    h("div", { class: "m-scroll" }, lastLine, health, listErr, search, list));

  syncBtn.addEventListener("click", async () => {
    listErr.textContent = "";
    syncKick = Date.now();
    paintSync();
    try { await backupNow(); } catch (e) { listErr.textContent = (e as Error).message; syncKick = 0; }
    // Se pregunta pronto para ver «Sincronizando…» en cuanto empiece.
    window.setTimeout(() => void poll(), 800);
  });

  const syncing = () => isSyncing(overview) || Date.now() - syncKick < KICK_MS;
  function paintSync() {
    const on = syncing();
    syncBtn.disabled = on || !overview?.settings.destinations.length;
    syncBtn.classList.toggle("busy", on);
    syncBtn.firstElementChild!.replaceWith(on ? h("span", { class: "spinner m-spinner", "aria-hidden": "true" }) : icons.sync());
    syncLabel.textContent = on ? "Sincronizando…" : "Sincronizar";
    lastLine.textContent = on ? "Sincronizando con la nube…" : lastSyncLabel(overview, now());
    const msg = overview?.error ?? overview?.status.health ?? null;
    health.hidden = !msg;
    health.textContent = msg ?? "";
  }

  const projectCard = (name: string) => {
    const { text, tone, notices } = projectLine(overview?.status.projects[name]);
    return link({ view: "project", name, tab: "pdf", dir: "", file: null }, { class: "m-card" },
      h("span", { class: "m-card-icon", "aria-hidden": "true" }, icons.file()),
      h("span", { class: "m-card-body" },
        h("strong", { class: "m-card-name" }, name),
        h("span", { class: `cloud-state ${tone}` }, text),
        ...notices.map((n) => h("span", { class: "m-notice" }, n))),
      h("span", { class: "m-chev", "aria-hidden": "true" }, icons.next()));
  };

  function paintProjects() {
    paintSync();
    if (!loaded) { list.replaceChildren(h("p", { class: "m-empty-line" }, "Cargando…")); return; }
    const names = projectNames(local, overview);
    const items: HTMLElement[] = [];
    if (overview && !overview.settings.destinations.length) {
      items.push(h("div", { class: "m-cta" },
        h("span", { class: "m-cta-icon", "aria-hidden": "true" }, icons.cloud()),
        h("h2", {}, "Conecta tu nube"),
        h("p", {}, "Usa el mismo almacenamiento donde Tinta respalda tus proyectos en el PC. Aquí se bajan solos y puedes leerlos y ver su PDF."),
        link({ view: "cloud" }, { class: "btn primary m-big" }, "Conecta tu nube")));
    } else if (!names.length) {
      items.push(h("div", { class: "m-cta" },
        h("span", { class: "m-cta-icon", "aria-hidden": "true" }, icons.folder()),
        h("h2", {}, "Aún no hay proyectos en tu nube"),
        h("p", {}, "Respáldalos desde Tinta en el PC: aparecerán aquí al sincronizar.")));
    }
    search.hidden = names.length < 2;
    const shown = search.hidden ? names : filterNames(names, searchInput.value);
    items.push(...shown.map(projectCard));
    if (names.length && !shown.length) items.push(h("p", { class: "m-empty-line" }, "Ningún proyecto coincide con la búsqueda."));
    if (loadError) items.push(h("p", { class: "error-msg m-pad" }, loadError));
    list.replaceChildren(...items);
  }

  // ── Nube ──
  const pane = cloudPane({ projects: () => [], onChange: () => void poll(), phone: true });
  const cloudBody = h("div", { class: "m-scroll m-cloud" });
  const cloudEl = h("div", { class: "m-view" },
    h("header", { class: "m-bar" }, h("h1", { class: "m-title" }, "Nube")),
    h("div", { class: "m-scroll-wrap" },
      h("p", { class: "cloud-hint m-cloud-hint" }, "Este teléfono solo baja de la nube lo que respaldas en el PC; no sube cambios."),
      cloudBody));

  // ── Proyecto ──
  let proj: ReturnType<typeof projectScreen> | null = null;

  function projectScreen(name: string) {
    const view = new PdfView();
    view.enableTouchPinch();
    view.showMessage("Cargando el PDF…");
    const finder = pdfFindControl(view);
    const counter = h("span", { class: "m-counter" });
    let pages = 0;
    view.onPages = (n) => { pages = n; counter.textContent = n ? `${Math.max(1, view.currentPage)} / ${n}` : ""; };
    view.onPage = (n) => { counter.textContent = pages ? `${n} / ${pages}` : ""; };
    // Compartir (app de Android): el menú del sistema para mandarlo o guardarlo en Archivos/Drive.
    const share = h("button", { type: "button", class: "btn ghost m-icon-btn", "aria-label": "Compartir el PDF", title: "Compartir el PDF",
      onclick: () => androidBridge()?.sharePdf(`/api/projects/${encodeURIComponent(name)}/pdf`, `${name}.pdf`) }, icons.share());
    share.hidden = !androidBridge();
    const tools = h("div", { class: "m-pdf-tools", hidden: true }, pdfZoomControl(view), h("span", { class: "m-grow" }), counter, finder.button, share);
    const pdfPane = h("div", { class: "m-pdf" }, tools,
      h("div", { class: "pdf-stage m-pdf-stage" }, view.el, finder.bar));
    let hasPdf = false;
    const loadPdf = async () => {
      try {
        const data = await fetchPdf(name);
        if (!data) {
          if (!hasPdf) view.showMessage("Este proyecto aún no tiene PDF en la nube: compílalo en el PC y respáldalo.");
          return;
        }
        hasPdf = true;
        tools.hidden = false;
        await view.show(data);
      } catch (e) {
        if (!hasPdf) view.showMessage(`No se pudo abrir el PDF: ${(e as Error).message}`);
      }
    };

    let files: FileEntry[] | null = null;
    let dirs: string[] = [];
    let filesErr = "";
    const filesPane = h("div", { class: "m-files" });
    const loadFiles = async () => {
      try { const r = await listFiles(name); files = r.files; dirs = r.dirs; filesErr = ""; } catch (e) { filesErr = (e as Error).message; }
    };

    const notices = h("div", { class: "m-proj-notices" });
    const segPdf = h("button", { type: "button", class: "seg", role: "tab" }, "PDF");
    const segFiles = h("button", { type: "button", class: "seg", role: "tab" }, "Archivos");
    segPdf.addEventListener("click", () => go({ view: "project", name, tab: "pdf", dir: "", file: null }, true));
    segFiles.addEventListener("click", () => go({ view: "project", name, tab: "files", dir: "", file: null }, true));
    const el = h("div", { class: "m-view m-project" },
      h("header", { class: "m-bar" },
        h("button", { type: "button", class: "m-icon-btn", "aria-label": "Volver a Proyectos", title: "Volver", onclick: () => back({ view: "projects" }) }, icons.back()),
        h("h1", { class: "m-title m-ellipsis" }, name)),
      h("div", { class: "m-seg-wrap" }, h("div", { class: "segmented m-seg", role: "tablist", "aria-label": "Ver" }, segPdf, segFiles)),
      notices, pdfPane, filesPane);

    // Pinta la carpeta o el archivo de la ruta.
    let shownFile: string | null = null;
    const paintFiles = (r: Extract<Route, { view: "project" }>) => {
      if (!files) {
        filesPane.replaceChildren(h("p", { class: filesErr ? "error-msg m-pad" : "m-empty-line" }, filesErr || "Cargando…"));
        return;
      }
      if (r.file !== null) {
        if (shownFile === r.file && filesPane.firstElementChild?.classList.contains("m-viewer")) return;
        shownFile = r.file;
        filesPane.replaceChildren(fileViewer(r.file));
        return;
      }
      shownFile = null;
      const { folders, files: here } = dirEntries(files, dirs, r.dir);
      const at = (dir: string, file: string | null = null): Route => ({ view: "project", name, tab: "files", dir, file });
      // Migas: Archivos / carpeta / subcarpeta
      const crumbs: (HTMLElement | string)[] = [link(at(""), { class: "m-crumb" }, "Archivos")];
      let acc = "";
      for (const part of r.dir ? r.dir.split("/") : []) {
        acc = acc ? `${acc}/${part}` : part;
        crumbs.push(h("span", { class: "m-crumb-sep", "aria-hidden": "true" }, "/"), link(at(acc), { class: "m-crumb" }, part));
      }
      const rows = [
        ...folders.map((f) => link(at(f.path), { class: "m-row" },
          h("span", { class: "m-row-icon", "aria-hidden": "true" }, icons.folder()),
          h("span", { class: "m-row-name" }, f.name),
          h("span", { class: "m-row-meta" }, plural(f.count, "archivo", "archivos")),
          h("span", { class: "m-chev", "aria-hidden": "true" }, icons.next()))),
        ...here.map((f) => link(at(r.dir, f.path), { class: "m-row" },
          h("span", { class: "m-row-icon", "aria-hidden": "true" }, fileKind(f.path) === "image" ? icons.image() : icons.file()),
          h("span", { class: "m-row-name" }, f.name),
          h("span", { class: "m-row-meta" }, formatSize(f.size)))),
      ];
      filesPane.replaceChildren(
        h("nav", { class: "m-crumbs", "aria-label": "Carpeta" }, ...crumbs),
        rows.length ? h("div", { class: "m-rows" }, ...rows) : h("p", { class: "m-empty-line" }, "Esta carpeta está vacía."));
    };

    const fileViewer = (path: string) => {
      const entry = files?.find((f) => f.path === path);
      const fname = path.slice(path.lastIndexOf("/") + 1);
      const body = h("div", { class: "m-viewer-body" });
      const head = h("div", { class: "m-viewer-head" },
        h("button", { type: "button", class: "m-icon-btn", "aria-label": "Volver a la carpeta", title: "Volver",
          onclick: () => back({ view: "project", name, tab: "files", dir: parentDir(path), file: null }) }, icons.back()),
        h("span", { class: "m-viewer-name" }, h("strong", { class: "m-ellipsis" }, fname),
          h("span", { class: "m-row-meta" }, [parentDir(path), entry ? formatSize(entry.size) : ""].filter(Boolean).join(" · "))));
      const kind = fileKind(path);
      if (!entry) {
        body.append(h("p", { class: "m-empty-line" }, "Este archivo ya no está en el proyecto."));
      } else if (kind === "image") {
        const img = h("img", { class: "m-image", src: fileUrl(name, path), alt: fname });
        img.addEventListener("error", () => img.replaceWith(h("p", { class: "m-empty-line" }, "No se pudo mostrar la imagen.")));
        body.append(img);
      } else if (kind === "text" && entry.size <= MAX_TEXT) {
        body.append(h("p", { class: "m-empty-line" }, "Cargando…"));
        void readFile(name, path).then((text) => {
          const lines = text.replace(/\r\n?/g, "\n").replace(/\n$/, "").split("\n");
          const gutter = h("pre", { class: "m-gutter", "aria-hidden": "true" });
          gutter.textContent = lines.map((_, i) => String(i + 1)).join("\n");
          const code = h("pre", { class: "m-code-text" });
          code.textContent = lines.join("\n");
          body.replaceChildren(h("div", { class: "m-code", tabindex: "0", "aria-label": `Contenido de ${fname}` }, gutter, code));
        }, (e) => body.replaceChildren(h("p", { class: "error-msg m-pad" }, (e as Error).message)));
      } else {
        body.append(h("div", { class: "m-other" },
          h("span", { class: "m-cta-icon", "aria-hidden": "true" }, icons.file()),
          h("strong", {}, fname),
          h("span", { class: "muted" }, formatSize(entry.size)),
          h("p", { class: "muted" }, kind === "text" ? "Es demasiado grande para mostrarlo en el teléfono." : "Este tipo de archivo no se puede ver en el teléfono.")));
      }
      return h("div", { class: "m-viewer" }, head, body);
    };

    const removeHere = async () => {
      const ok = await askConfirm(`¿Quitar «${name}» del teléfono?`,
        "Ya no está en tu nube, así que esta copia no se actualiza. Se borra solo de este teléfono; en el PC no cambia nada.",
        "Quitar", true);
      if (!ok) return;
      try {
        await deleteProject(name);
        back({ view: "projects" });
        void loadLocal().then(() => paintProjects());
      } catch (e) {
        notices.append(h("p", { class: "m-notice error" }, (e as Error).message));
      }
    };

    const paintNotices = () => {
      const { tone, text, notices: n } = projectLine(overview?.status.projects[name]);
      const items = [...n];
      if (tone === "error") items.unshift(text);
      const nodes: HTMLElement[] = items.map((t) => h("p", { class: `m-notice${tone === "error" && t === text ? " error" : ""}` }, t));
      // Ya no está en la nube: no se actualizará nunca. Se puede quitar del teléfono.
      if (isOrphan(overview?.status.projects[name])) nodes.push(h("button", { type: "button", class: "btn danger m-remove", onclick: removeHere }, "Quitar del teléfono"));
      notices.replaceChildren(...nodes);
      notices.hidden = !nodes.length;
    };

    const show = (r: Extract<Route, { view: "project" }>) => {
      const pdf = r.tab === "pdf";
      segPdf.classList.toggle("on", pdf);
      segFiles.classList.toggle("on", !pdf);
      segPdf.setAttribute("aria-selected", String(pdf));
      segFiles.setAttribute("aria-selected", String(!pdf));
      pdfPane.hidden = !pdf;
      filesPane.hidden = pdf;
      paintNotices();
      if (!pdf) paintFiles(r);
    };

    void loadPdf();
    void loadFiles().then(() => { const r = route(); if (r.view === "project" && r.name === name) show(r); });

    return {
      name, el, show, paintNotices,
      /** La nube trajo cambios: se vuelven a leer el PDF y los archivos. */
      refresh: async () => {
        await Promise.all([loadPdf(), loadFiles()]);
        const r = route();
        if (r.view === "project" && r.name === name) { shownFile = null; show(r); }
      },
    };
  }

  // ── Pintar según la ruta ──
  function render() {
    const r = route();
    tabs.hidden = r.view === "project";
    tabProjects.classList.toggle("on", r.view === "projects");
    tabCloud.classList.toggle("on", r.view === "cloud");
    tabProjects.setAttribute("aria-current", r.view === "projects" ? "page" : "false");
    tabCloud.setAttribute("aria-current", r.view === "cloud" ? "page" : "false");
    if (r.view !== "cloud") pane.stop();
    if (r.view === "projects") {
      document.title = "Tinta";
      if (screen.firstElementChild !== projectsEl) screen.replaceChildren(projectsEl);
      paintProjects();
    } else if (r.view === "cloud") {
      document.title = "Nube · Tinta";
      if (screen.firstElementChild !== cloudEl) screen.replaceChildren(cloudEl);
      pane.draw(cloudBody);
    } else {
      document.title = `${r.name} · Tinta`;
      if (!proj || proj.name !== r.name) proj = projectScreen(r.name);
      if (screen.firstElementChild !== proj.el) screen.replaceChildren(proj.el);
      proj.show(r);
    }
    tick();
  }

  // ── Estado de la nube cada 5 s mientras se ve ──
  let timer: number | undefined;
  const loadLocal = async () => {
    try { local = (await listProjects()).projects.map((p) => p.name); loadError = ""; } catch (e) { loadError = (e as Error).message; }
    loaded = true;
  };
  async function poll() {
    try { overview = await getCloud(); } catch { /* se reintenta en el siguiente */ }
    const busy = isSyncing(overview);
    const sig = JSON.stringify(Object.entries(overview?.status.projects ?? {}).map(([n, s]) => [n, s.state, s.files ?? null]));
    const finished = wasSyncing && !busy;
    const changed = sig !== statusSig;
    wasSyncing = busy;
    statusSig = sig;
    if (finished || changed) {
      await loadLocal();
      if (finished && proj) void proj.refresh();
    }
    const r = route();
    if (r.view === "projects") paintProjects();
    else if (r.view === "project" && proj) proj.paintNotices();
    tick();
  }
  function tick() {
    window.clearTimeout(timer);
    if (document.visibilityState !== "visible") return;
    // Mientras sincroniza se pregunta más a menudo, para quitar el «Sincronizando…» enseguida.
    timer = window.setTimeout(() => void poll(), syncing() ? 1500 : POLL_MS);
  }
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") void poll();
    else window.clearTimeout(timer);
  });
  // «Hace 5 min» avanza aunque no cambie nada.
  window.setInterval(() => { if (route().view === "projects" && !syncing()) lastLine.textContent = lastSyncLabel(overview, now()); }, 30_000);
  window.addEventListener("popstate", render);

  history.replaceState({ movil: false }, "", location.pathname + location.search);
  render();
  // La primera vuelta lee también la lista de proyectos (la firma del estado cambia siempre).
  void poll();
}

/** Puente con la app de Android (MainActivity.kt). No existe en el navegador. */
interface AndroidBridge {
  sharePdf(path: string, fileName: string): void;
  openUrl(url: string): void;
}

function androidBridge(): AndroidBridge | null {
  return (window as unknown as { TintaAndroid?: AndroidBridge }).TintaAndroid ?? null;
}

// En la app de Android, los enlaces externos (ayuda de las claves…) se abren en el navegador
// del sistema: el WebView de la app solo muestra Tinta.
document.addEventListener("click", (e) => {
  const bridge = androidBridge();
  const a = (e.target as Element | null)?.closest?.("a[href]") as HTMLAnchorElement | null;
  if (!bridge || !a || a.origin === location.origin || !/^https?:$/.test(a.protocol)) return;
  e.preventDefault();
  bridge.openUrl(a.href);
});
