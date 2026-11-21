// Portada: barra lateral (todos, favoritos y grupos) y proyectos en cuadrícula o lista.
import {
  appInfo, createProject, deleteProject, exportUrl, getOrganize, importProject, joinInvite, listProjects, renameProject, saveOrganize,
  type Organize,
} from "./api";
import { askConfirm, askConfirmCheck, askJoin, askText, contextMenu, type MenuItem } from "./ui";
import { openSettings } from "./settings";
import { h } from "./dom";
import { icons } from "./icons";
import { libraryPane } from "./library/home";
import { cloudPane } from "./cloud/home";

type Proj = { name: string; modified: number };
type View = "grid" | "list";
type Sort = "modified" | "name";

const fmtDate = (s: number) => {
  const mins = Math.round((Date.now() / 1000 - s) / 60);
  const rtf = new Intl.RelativeTimeFormat("es", { numeric: "auto" });
  if (mins < 1) return "ahora mismo";
  if (mins < 60) return rtf.format(-mins, "minute");
  if (mins < 60 * 24) return rtf.format(-Math.round(mins / 60), "hour");
  if (mins < 60 * 24 * 30) return rtf.format(-Math.round(mins / 1440), "day");
  if (mins < 60 * 24 * 365) return rtf.format(-Math.round(mins / 43200), "month");
  return new Date(s * 1000).toLocaleDateString("es", { day: "numeric", month: "short", year: "numeric" });
};
const remember = (k: string, v: string) => { try { localStorage.setItem(k, v); } catch { /* nada */ } };
const recall = (k: string) => { try { return localStorage.getItem(k); } catch { return null; } };

/** Hoja en blanco con renglones (mientras carga la miniatura o si no hay PDF). */
const paper = () => h("div", { class: "paper", "aria-hidden": "true" },
  h("i", { class: "l t" }), h("i", { class: "l" }), h("i", { class: "l" }), h("i", { class: "l s" }), h("i", { class: "l" }), h("i", { class: "l m" }));

/** Miniatura del PDF; se carga cuando la tarjeta entra en pantalla. */
const thumbObserver = new IntersectionObserver((entries) => {
  for (const e of entries) {
    if (!e.isIntersecting) continue;
    thumbObserver.unobserve(e.target);
    const el = e.target as HTMLElement;
    void import("./thumb").then(({ pdfThumb }) => pdfThumb(el.dataset.name!)).then((url) => {
      if (!url) return;
      const img = h("img", { src: url, alt: "", draggable: "false" });
      el.replaceChildren(img);
      el.classList.add("has-img");
    }).catch(() => {});
  }
}, { rootMargin: "200px" });
const thumb = (p: Proj, cls: string) => {
  const el = h("div", { class: cls, "data-name": p.name, "data-modified": String(p.modified) }, paper());
  thumbObserver.observe(el);
  return el;
};

// Plantillas para un proyecto nuevo (las define el servidor: src/templates.rs).
const TEMPLATES: { id: string; name: string; desc: string }[] = [
  { id: "articulo", name: "Artículo", desc: "Título, secciones y una fórmula" },
  { id: "trabajo", name: "Trabajo de clase", desc: "Portada, índice, tabla y referencias" },
  { id: "informe", name: "Informe o tesis", desc: "Capítulos, resumen e índice" },
  { id: "presentacion", name: "Presentación", desc: "Diapositivas con Beamer" },
  { id: "carta", name: "Carta", desc: "Carta formal con firma" },
  { id: "cv", name: "Currículum", desc: "Una página, por secciones" },
  { id: "vacio", name: "En blanco", desc: "Solo lo mínimo para empezar" },
];

// Plantillas del modo Visual.
const VISUAL_TEMPLATES: { id: string; name: string; desc: string }[] = [
  { id: "visual-blanco", name: "En blanco", desc: "Una hoja vacía para escribir" },
  { id: "visual-trabajo", name: "Trabajo de clase", desc: "Título, índice, lista, tabla y referencias" },
  { id: "visual-articulo", name: "Artículo", desc: "Título y secciones" },
];

/** Diálogo «Proyecto nuevo»: nombre y plantilla. */
function askNewProject(inGroup: string | null): Promise<{ name: string; template: string } | null> {
  return new Promise((resolve) => {
    let mode: "visual" | "codigo" = recall("tinta.mode") === "codigo" ? "codigo" : "visual";
    const listFor = () => (mode === "visual" ? VISUAL_TEMPLATES : TEMPLATES);
    const fallback = () => (mode === "visual" ? "visual-blanco" : "articulo");
    let template = recall("tinta.template") ?? fallback();
    if (!listFor().some((t) => t.id === template)) template = fallback();
    const input = h("input", { class: "field", placeholder: "Nombre del proyecto", "aria-label": "Nombre del proyecto", autocomplete: "off", spellcheck: "false" }) as HTMLInputElement;
    const grid = h("div", { class: "tpl-grid", role: "radiogroup", "aria-label": "Plantilla" });
    const paint = () => { for (const b of grid.children) { const on = (b as HTMLElement).dataset.id === template; b.classList.toggle("on", on); b.setAttribute("aria-checked", String(on)); } };
    const fillGrid = () => {
      grid.replaceChildren(...listFor().map((t) => h("button", {
        type: "button", class: "tpl", role: "radio", "data-id": t.id,
        onclick: () => { template = t.id; paint(); input.focus(); },
      }, h("strong", {}, t.name), h("span", {}, t.desc))));
      paint();
    };
    const modeHint = h("p", { class: "muted small mode-hint" });
    const modeSeg = h("div", { class: "segmented", role: "group", "aria-label": "Modo" });
    const paintMode = () => {
      for (const b of modeSeg.children) b.classList.toggle("on", (b as HTMLElement).dataset.m === mode);
      modeHint.textContent = mode === "visual" ? "Escribes sobre la hoja, como en Word. Sin código." : "Escribes LaTeX con vista previa del PDF.";
    };
    const setMode = (m: "visual" | "codigo") => {
      mode = m;
      if (!listFor().some((t) => t.id === template)) template = fallback();
      paintMode();
      fillGrid();
    };
    modeSeg.append(
      h("button", { type: "button", class: "seg", "data-m": "visual", onclick: () => setMode("visual") }, "Visual"),
      h("button", { type: "button", class: "seg", "data-m": "codigo", onclick: () => setMode("codigo") }, "Código"));
    paintMode();
    fillGrid();
    let done = false;
    const finish = (v: { name: string; template: string } | null) => {
      if (done) return;
      done = true;
      dlg.close();
      dlg.remove();
      resolve(v);
    };
    const dlg = h("dialog", { class: "modal new-project" },
      h("form", { onsubmit: (e: Event) => {
        e.preventDefault();
        const name = input.value.trim();
        if (!name) { input.focus(); return; }
        remember("tinta.template", template);
        remember("tinta.mode", mode);
        finish({ name, template });
      } },
        h("h2", {}, "Proyecto nuevo"),
        inGroup ? h("p", { class: "muted" }, `Entrará en el grupo «${inGroup}».`) : null,
        input,
        h("p", { class: "section-label" }, "Modo"),
        modeSeg,
        modeHint,
        h("p", { class: "section-label" }, "Plantilla"),
        grid,
        h("div", { class: "modal-actions" },
          h("button", { type: "button", class: "btn", onclick: () => finish(null) }, "Cancelar"),
          h("button", { type: "submit", class: "btn primary" }, "Crear"))));
    dlg.addEventListener("cancel", (e) => { e.preventDefault(); finish(null); });
    document.body.append(dlg);
    dlg.showModal();
    input.focus();
  });
}

export async function renderHome(root: HTMLElement): Promise<void> {
  document.title = "Tinta";
  const err = h("div", { class: "error-msg" });
  const content = h("div", { class: "hs-content" });
  const groupsNav = h("nav", { class: "hs-nav", "aria-label": "Grupos" });
  const mainNav = h("nav", { class: "hs-nav", "aria-label": "Proyectos" });
  const title = h("h1", {});
  const where = h("p", { class: "hs-where" });
  const search = h("input", { class: "hs-search-in", type: "search", placeholder: "Buscar", "aria-label": "Buscar proyectos" }) as HTMLInputElement;
  const viewSeg = h("div", { class: "hs-views", role: "group", "aria-label": "Vista" });
  // «Unirse» (solo en la app de escritorio): abre la invitación de otra persona
  // en una ventana de Tinta en lugar del navegador.
  const joinBtn = h("button", { class: "btn", hidden: true, title: "Entrar al proyecto de otra persona con su enlace de invitación", onclick: () => void join() }, icons.join(), "Unirse");
  void appInfo().then((i) => { joinBtn.hidden = !i.desktop; }, () => {});
  async function join(): Promise<void> {
    let saved = "";
    try { saved = localStorage.getItem("tinta.name") ?? ""; } catch { /* nada */ }
    await askJoin(saved, async (url, name) => {
      try {
        await joinInvite(url, name);
        try { localStorage.setItem("tinta.name", name); } catch { /* nada */ }
        return null;
      } catch (e) {
        return (e as Error).message;
      }
    });
  }

  // ── Estado ──
  let all: Proj[] = [];
  let org: Organize = { favorites: [], groups: [] };
  let filter = recall("tinta.homeFilter") ?? "all"; // "all", "fav", "lib" (biblioteca), "cloud" (nube) o "g:<grupo>"
  if (new URLSearchParams(location.search).has("biblioteca") || location.pathname.startsWith("/biblioteca")) filter = "lib";
  if (new URLSearchParams(location.search).has("nube") || location.pathname.startsWith("/nube")) filter = "cloud";
  const library = libraryPane(() => draw());
  const cloud = cloudPane({ projects: () => all.map((p) => p.name), onChange: () => draw() });
  let view: View = recall("tinta.homeView") === "list" ? "list" : "grid";
  let sort: Sort = recall("tinta.homeSort") === "name" ? "name" : "modified";
  const isFav = (n: string) => org.favorites.includes(n);
  const group = (g: string) => org.groups.find((x) => x.name === g);
  const setFilter = (f: string) => { filter = f; remember("tinta.homeFilter", f); draw(); };
  const setView = (v: View) => { view = v; remember("tinta.homeView", v); draw(); };
  const setSort = (s: Sort) => { sort = s; remember("tinta.homeSort", s); draw(); };

  // ── Importar (.tex sueltos o .zip) ──
  const fileInput = h("input", { type: "file", multiple: true, hidden: true, accept: ".tex,.zip,.bib,.sty,.cls,.bst,.png,.jpg,.jpeg,.pdf,.eps" }) as HTMLInputElement;
  const doImport = async (files: File[]) => {
    if (files.length === 0) return;
    const lead = files.find((f) => /\.zip$/i.test(f.name)) ?? files.find((f) => /\.tex$/i.test(f.name));
    if (!lead) { err.textContent = "Elige al menos un archivo .tex o un .zip con el proyecto."; return; }
    const suggested = lead.name.replace(/\.(zip|tex)$/i, "").replace(/[\\/:*?"<>|%~#{}$^&]+/g, " ").trim() || "Proyecto importado";
    const others = files.length - 1;
    const name = await askText("Importar proyecto", {
      label: `Desde «${lead.name}»${others > 0 ? ` y ${others} archivo${others === 1 ? "" : "s"} más` : ""}. Nombre del proyecto nuevo:`,
      value: suggested, ok: "Importar",
    });
    if (!name) return;
    err.textContent = "";
    try {
      const rep = await importProject(name, files);
      if (rep.skipped.length > 0) {
        await askConfirm("Proyecto importado",
          `Se importaron ${rep.files} archivos. Se omitieron ${rep.skipped.length} por tener rutas no permitidas: ${rep.skipped.slice(0, 5).join(", ")}${rep.skipped.length > 5 ? "…" : ""}`, "Abrir proyecto");
      }
      location.href = `/p/${encodeURIComponent(rep.name)}`;
    } catch (ex) {
      err.textContent = (ex as Error).message;
    }
  };
  fileInput.addEventListener("change", () => { const fs = [...(fileInput.files ?? [])]; fileInput.value = ""; void doImport(fs); });

  const newProject = async () => {
    const inGroup = filter.startsWith("g:") ? filter.slice(2) : null;
    const made = await askNewProject(inGroup);
    if (!made) return;
    const { name, template } = made;
    err.textContent = "";
    try {
      await createProject(name, template);
      if (inGroup) await saveOrganize({ ...org, groups: org.groups.map((x) => x.name === inGroup ? { ...x, projects: [...x.projects, name] } : x) }).catch(() => {});
      location.href = `/p/${encodeURIComponent(name)}`;
    } catch (ex) {
      err.textContent = (ex as Error).message;
    }
  };

  // ── Favoritos y grupos ──
  /** Guarda favoritos/grupos; si falla, vuelve a lo que hay en el servidor. */
  const persist = async (next: Organize) => {
    org = next;
    draw();
    err.textContent = "";
    try { org = await saveOrganize(next); } catch (ex) { err.textContent = (ex as Error).message; org = await getOrganize().catch(() => org); }
    draw();
  };
  const toggleFav = (n: string) => void persist({ ...org, favorites: isFav(n) ? org.favorites.filter((x) => x !== n) : [...org.favorites, n] });
  const toggleInGroup = (n: string, g: string) => void persist({
    ...org,
    groups: org.groups.map((x) => x.name !== g ? x : { ...x, projects: x.projects.includes(n) ? x.projects.filter((p) => p !== n) : [...x.projects, n] }),
  });
  const newGroup = async (withProject?: string) => {
    const name = await askText("Nuevo grupo", { label: "Por ejemplo: Universidad, Trabajo, Tesis…", value: "", ok: "Crear grupo" });
    if (!name) return;
    if (org.groups.some((g) => g.name.toLowerCase() === name.toLowerCase())) { err.textContent = `Ya hay un grupo llamado «${name}».`; return; }
    await persist({ ...org, groups: [...org.groups, { name, projects: withProject ? [withProject] : [] }] });
    if (!withProject) setFilter(`g:${name}`);
  };
  const renameGroup = async (g: string) => {
    const name = await askText("Renombrar grupo", { value: g, ok: "Renombrar" });
    if (!name || name === g) return;
    if (org.groups.some((x) => x.name !== g && x.name.toLowerCase() === name.toLowerCase())) { err.textContent = `Ya hay un grupo llamado «${name}».`; return; }
    const wasActive = filter === `g:${g}`;
    await persist({ ...org, groups: org.groups.map((x) => x.name === g ? { ...x, name } : x) });
    if (wasActive) setFilter(`g:${name}`);
  };
  const deleteGroup = async (g: string) => {
    const ok = await askConfirm(`¿Eliminar el grupo «${g}»?`, "Solo se quita el grupo: los proyectos no se borran y siguen en «Todos los proyectos».", "Eliminar grupo", true);
    if (!ok) return;
    if (filter === `g:${g}`) setFilter("all");
    await persist({ ...org, groups: org.groups.filter((x) => x.name !== g) });
  };
  const groupMenu = (n: string, x: number, y: number) => {
    const items: (MenuItem | "sep")[] = org.groups.map((g) => ({
      label: g.name,
      icon: g.projects.includes(n) ? icons.check() : h("span", { class: "icon" }),
      run: () => toggleInGroup(n, g.name),
    }));
    if (items.length) items.push("sep");
    items.push({ label: "Nuevo grupo…", icon: icons.plus(), run: () => void newGroup(n) });
    contextMenu(x, y, items);
  };

  // ── Acciones de un proyecto ──
  const rename = async (name: string) => {
    const n = await askText("Renombrar proyecto", { label: "La carpeta del proyecto se renombrará también en el disco.", value: name, ok: "Renombrar" });
    if (!n || n === name) return;
    err.textContent = "";
    try { await renameProject(name, n); await reload(); } catch (ex) { err.textContent = (ex as Error).message; }
  };
  const remove = async (name: string) => {
    const title = `¿Eliminar «${name}»?`;
    const text = "La carpeta del proyecto se moverá a la Papelera de tu sistema; podrás recuperarla desde ahí. Las invitaciones a este proyecto dejarán de funcionar.";
    // Con respaldo en la nube (y algún destino), se pregunta también por la copia de la nube.
    await cloud.reload().catch(() => {});
    let nube = false;
    if (cloud.offersCloudDelete(name)) {
      const r = await askConfirmCheck(title, `${text} Sin la casilla, la copia de la nube se queda y este equipo no la vuelve a bajar solo.`,
        "Borrarlo también de la nube (los demás equipos lo moverán a su papelera)", "Mover a la papelera", true);
      if (!r) return;
      nube = r.checked;
    } else if (!await askConfirm(title, text, "Mover a la papelera", true)) {
      return;
    }
    err.textContent = "";
    try { await deleteProject(name, nube); await reload(); } catch (ex) { err.textContent = (ex as Error).message; }
  };
  const download = (name: string) => {
    const a = h("a", { href: exportUrl(name), download: `${name}.zip` });
    document.body.append(a);
    a.click();
    a.remove();
  };
  const projectMenu = (p: Proj, x: number, y: number) => {
    const fav = isFav(p.name);
    contextMenu(x, y, [
      { label: "Abrir", icon: icons.file(), run: () => { location.href = `/p/${encodeURIComponent(p.name)}`; } },
      { label: fav ? "Quitar de favoritos" : "Añadir a favoritos", icon: icons.star(!fav), run: () => toggleFav(p.name) },
      { label: "Grupos…", icon: icons.folder(), run: () => groupMenu(p.name, x, y) },
      "sep",
      { label: "Renombrar", icon: icons.pencil(), run: () => void rename(p.name) },
      { label: "Exportar en .zip", icon: icons.download(), run: () => download(p.name) },
      "sep",
      { label: "Eliminar", icon: icons.trash(), danger: true, run: () => void remove(p.name) },
    ]);
  };
  const moreBtn = (p: Proj) => h("button", {
    class: "hs-more", title: "Más acciones", "aria-label": `Más acciones de ${p.name}`,
    onclick: (e: Event) => { e.preventDefault(); e.stopPropagation(); const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); projectMenu(p, r.left, r.bottom + 4); },
  }, icons.more());
  const starBtn = (p: Proj) => {
    const fav = isFav(p.name);
    return h("button", {
      class: `hs-star${fav ? " on" : ""}`, title: fav ? "Quitar de favoritos" : "Marcar como favorito", "aria-pressed": String(fav), "aria-label": `Favorito: ${p.name}`,
      onclick: (e: Event) => { e.preventDefault(); e.stopPropagation(); toggleFav(p.name); },
    }, icons.star(fav));
  };
  const groupsOf = (n: string) => org.groups.filter((g) => g.projects.includes(n)).map((g) => g.name);
  const withMenu = <T extends HTMLElement>(el: T, p: Proj): T => {
    el.addEventListener("contextmenu", (e) => { e.preventDefault(); projectMenu(p, e.clientX, e.clientY); });
    return el;
  };

  const card = (p: Proj) => withMenu(h("li", { class: `hs-card${isFav(p.name) ? " fav" : ""}` },
    h("a", { href: `/p/${encodeURIComponent(p.name)}`, title: p.name },
      h("div", { class: "hs-thumb-wrap" }, thumb(p, "hs-thumb")),
      h("div", { class: "hs-card-name" }, p.name),
      h("div", { class: "hs-card-date" }, fmtDate(p.modified)),
    ),
    starBtn(p), moreBtn(p),
  ), p);

  const row = (p: Proj) => withMenu(h("li", { class: `hs-row${isFav(p.name) ? " fav" : ""}` },
    h("a", { href: `/p/${encodeURIComponent(p.name)}` },
      thumb(p, "hs-row-thumb"),
      h("span", { class: "hs-row-name" }, p.name),
      h("span", { class: "hs-row-groups" }, ...groupsOf(p.name).map((g) => h("span", { class: "hs-tag" }, g))),
      h("span", { class: "hs-row-date" }, fmtDate(p.modified)),
    ),
    starBtn(p), moreBtn(p),
  ), p);

  const empty = (strong: string, text: string) => h("div", { class: "empty" }, h("strong", {}, strong), h("span", {}, text));

  // ── Barra lateral ──
  const navItem = (key: string, label: string, n: number, icon: Element, extra?: Element) => {
    const b = h("button", { class: `hs-item${filter === key ? " on" : ""}`, "data-filter": key, onclick: () => setFilter(key) },
      icon, h("span", { class: "hs-item-label" }, label), h("span", { class: "hs-item-n" }, String(n)), extra ?? null);
    return b;
  };
  const drawSide = () => {
    const existing = new Set(all.map((p) => p.name));
    const nFav = org.favorites.filter((n) => existing.has(n)).length;
    mainNav.replaceChildren(
      navItem("all", "Todos los proyectos", all.length, icons.layers()),
      navItem("fav", "Favoritos", nFav, icons.star(true)),
      navItem("lib", "Biblioteca", library.count(), icons.book()),
      navItem("cloud", "Nube", cloud.count(), icons.cloud()),
    );
    groupsNav.replaceChildren(...org.groups.map((g) => {
      const menu = (x: number, y: number) => contextMenu(x, y, [
        { label: "Renombrar grupo", icon: icons.pencil(), run: () => void renameGroup(g.name) },
        { label: "Eliminar grupo", icon: icons.trash(), danger: true, run: () => void deleteGroup(g.name) },
      ]);
      const more = h("span", {
        class: "hs-item-more", role: "button", tabindex: "0", title: "Opciones del grupo", "aria-label": `Opciones del grupo ${g.name}`,
        onclick: (e: Event) => { e.stopPropagation(); const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); menu(r.left, r.bottom + 4); },
      }, icons.more());
      const b = navItem(`g:${g.name}`, g.name, g.projects.filter((n) => existing.has(n)).length, icons.folder(), more);
      b.addEventListener("contextmenu", (e) => { e.preventDefault(); menu(e.clientX, e.clientY); });
      return b;
    }), ...(org.groups.length ? [] : [h("p", { class: "hs-hint" }, "Crea grupos para ordenar tus proyectos (Universidad, Trabajo…).")]));
  };

  // ── Contenido ──
  const draw = () => {
    if (filter !== "all" && filter !== "fav" && filter !== "lib" && filter !== "cloud" && !(filter.startsWith("g:") && group(filter.slice(2)))) filter = "all";
    drawSide();
    const inLib = filter === "lib";
    const inCloud = filter === "cloud";
    for (const el of [viewSeg, joinBtnWrap, importBtn, newBtn, dropHint]) el.hidden = inLib || inCloud;
    library.addButton.hidden = !inLib;
    searchBox.hidden = inCloud;
    search.setAttribute("aria-label", inLib ? "Buscar papers por título" : "Buscar proyectos");
    if (inCloud) {
      title.textContent = "Nube";
      cloud.draw(content);
      return;
    }
    cloud.stop();
    if (inLib) {
      title.textContent = "Biblioteca";
      library.draw(content, search.value);
      return;
    }
    title.textContent = filter === "all" ? "Todos los proyectos" : filter === "fav" ? "Favoritos" : filter.slice(2);
    viewSeg.replaceChildren(
      h("button", { class: view === "list" ? "on" : "", title: "Lista", "aria-label": "Ver como lista", "aria-pressed": String(view === "list"), onclick: () => setView("list") }, icons.list()),
      h("button", { class: view === "grid" ? "on" : "", title: "Cuadrícula", "aria-label": "Ver como cuadrícula", "aria-pressed": String(view === "grid"), onclick: () => setView("grid") }, icons.grid()),
    );
    if (all.length === 0) {
      content.replaceChildren(empty("Aún no hay proyectos", "Crea el primero con «Nuevo» o importa uno de Overleaf (también puedes arrastrar aquí el .zip)."));
      return;
    }
    const q = search.value.trim().toLowerCase();
    let list = all.filter((p) => !q || p.name.toLowerCase().includes(q));
    if (filter === "fav") list = list.filter((p) => isFav(p.name));
    else if (filter.startsWith("g:")) { const g = group(filter.slice(2))!; list = list.filter((p) => g.projects.includes(p.name)); }
    // Favoritos siempre primero; luego por fecha o por nombre.
    list.sort((a, b) => Number(isFav(b.name)) - Number(isFav(a.name))
      || (sort === "name" ? a.name.localeCompare(b.name, "es", { sensitivity: "base", numeric: true }) : b.modified - a.modified));
    if (!list.length) {
      content.replaceChildren(q ? empty("Sin resultados", "Ningún proyecto coincide con la búsqueda.")
        : filter === "fav" ? empty("Aún no tienes favoritos", "Pulsa la estrella de un proyecto: aparecerá aquí y el primero en la lista.")
        : empty("Este grupo está vacío", "Añade proyectos desde su menú ⋯ → Grupos, o crea uno nuevo con «Nuevo» (entrará en este grupo)."));
      return;
    }
    if (view === "grid") {
      content.replaceChildren(h("ul", { class: "hs-grid" }, ...list.map(card)));
    } else {
      const sortBtn = (key: Sort, label: string, cls: string) => h("button", {
        class: `hs-sort ${cls}${sort === key ? " on" : ""}`, onclick: () => setSort(key), title: `Ordenar por ${label.toLowerCase()}`,
      }, label, sort === key ? icons.down() : null);
      content.replaceChildren(
        h("div", { class: "hs-list-head" }, sortBtn("name", "Nombre", "n"), h("span", { class: "g" }, "Grupos"), sortBtn("modified", "Modificado", "d")),
        h("ul", { class: "hs-list" }, ...list.map(row)),
      );
    }
  };

  const reload = async () => {
    const [p, o] = await Promise.all([listProjects(), getOrganize().catch(() => org), library.reload().catch(() => {}), cloud.reload().catch(() => {})]);
    org = o;
    all = [...p.projects];
    where.textContent = p.root.split(/[\\/]/).filter(Boolean).slice(-2).join("/");
    where.title = `Tus proyectos están en ${p.root}`;
    draw();
  };
  search.addEventListener("input", () => draw());

  const side = h("aside", { class: "hs-side" },
    h("div", { class: "hs-brand" }, icons.logo(), h("span", {}, "Tinta")),
    mainNav,
    h("div", { class: "hs-label" }, h("span", {}, "Grupos"),
      h("button", { class: "hs-add", title: "Nuevo grupo", "aria-label": "Nuevo grupo", onclick: () => void newGroup() }, icons.plus())),
    groupsNav,
    h("div", { class: "hs-foot" },
      where,
      h("button", { class: "hs-item", title: "Tu nombre, el asistente de IA y la aplicación", onclick: () => void openSettings() }, icons.gear(), h("span", { class: "hs-item-label" }, "Configuración")),
    ),
  );
  const searchBox = h("label", { class: "hs-search" }, icons.search(), search);
  const importBtn = h("button", { class: "btn", title: "Importar un .tex (con sus imágenes) o un .zip de Overleaf", onclick: () => fileInput.click() }, icons.upload(), "Importar");
  const newBtn = h("button", { class: "btn primary", onclick: () => void newProject() }, icons.plus(), "Nuevo");
  const dropHint = h("p", { class: "drop-hint" }, "Arrastra aquí un .zip de Overleaf o un .tex para importarlo.");
  // «Unirse» solo se ve en la app de escritorio; en la biblioteca, nunca.
  const joinBtnWrap = h("span", { class: "contents" }, joinBtn);
  const main = h("main", { class: "hs-main" },
    h("header", { class: "hs-head" },
      title,
      h("span", { class: "spacer" }),
      searchBox,
      viewSeg,
      joinBtnWrap,
      importBtn,
      newBtn,
      library.addButton,
    ),
    err, fileInput,
    content,
    dropHint,
  );
  // Arrastrar un .zip o .tex a la portada también importa.
  main.addEventListener("dragover", (e) => { if (filter !== "lib" && filter !== "cloud" && e.dataTransfer?.types.includes("Files")) { e.preventDefault(); main.classList.add("drop"); } });
  main.addEventListener("dragleave", (e) => { if (!main.contains(e.relatedTarget as Node)) main.classList.remove("drop"); });
  main.addEventListener("drop", (e) => { e.preventDefault(); main.classList.remove("drop"); if (filter !== "lib" && filter !== "cloud") void doImport([...(e.dataTransfer?.files ?? [])]); });
  // «/» o Ctrl+K: buscar.
  document.addEventListener("keydown", (e) => {
    if ((e.key === "/" && !(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement)) || (e.key === "k" && (e.ctrlKey || e.metaKey))) {
      e.preventDefault();
      search.focus();
    }
  });
  root.replaceChildren(h("div", { class: "hs" }, side, main));

  try {
    await reload();
  } catch (ex) {
    err.textContent = (ex as Error).message;
  }
}
