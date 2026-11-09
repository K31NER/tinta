// Vista: lista y creación de proyectos, con favoritos y grupos.
import {
  appInfo, createProject, deleteProject, exportUrl, getOrganize, importProject, listProjects, renameProject, saveOrganize, uninstallApp,
  type Organize,
} from "./api";
import { askConfirm, askText, contextMenu, type MenuItem } from "./ui";
import { openSettings } from "./settings";
import { h } from "./dom";
import { icons } from "./icons";

type Proj = { name: string; modified: number };

const fmtDate = (s: number) => {
  const mins = Math.round((Date.now() / 1000 - s) / 60);
  const rtf = new Intl.RelativeTimeFormat("es", { numeric: "auto" });
  if (mins < 1) return "ahora mismo";
  if (mins < 60) return rtf.format(-mins, "minute");
  if (mins < 60 * 24) return rtf.format(-Math.round(mins / 60), "hour");
  if (mins < 60 * 24 * 7) return rtf.format(-Math.round(mins / 1440), "day");
  return new Date(s * 1000).toLocaleDateString("es", { day: "numeric", month: "short", year: "numeric" });
};
const greeting = () => {
  const hr = new Date().getHours();
  return hr < 6 ? "Buenas noches" : hr < 12 ? "Buenos días" : hr < 20 ? "Buenas tardes" : "Buenas noches";
};
/** Tono estable por proyecto (para la «portada» de su tarjeta). */
const hue = (name: string) => [...name].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7) % 360;
const paper = () => h("div", { class: "paper", "aria-hidden": "true" },
  h("i", { class: "l t" }), h("i", { class: "l" }), h("i", { class: "l" }), h("i", { class: "l s" }), h("i", { class: "l" }), h("i", { class: "l m" }));

export async function renderHome(root: HTMLElement): Promise<void> {
  document.title = "Tinta";
  const grid = h("div", { class: "project-sections" });
  const filters = h("nav", { class: "filters", "aria-label": "Filtrar proyectos" });
  const err = h("div", { class: "error-msg" });
  const input = h("input", { class: "new-input", placeholder: "Nombre del proyecto nuevo…", "aria-label": "Nombre del proyecto nuevo", autocomplete: "off", spellcheck: false });
  const where = h("span", { class: "where" });
  const count = h("span", { class: "count" });
  const search = h("input", { class: "search", type: "search", placeholder: "Buscar", "aria-label": "Buscar proyectos", hidden: true });

  const form = h("form", { class: "new-project", onsubmit: async (e: Event) => {
    e.preventDefault();
    const name = input.value.trim();
    if (!name) { input.focus(); return; }
    err.textContent = "";
    try {
      await createProject(name);
      // Si estás viendo un grupo, el proyecto nuevo entra en él.
      if (filter.startsWith("g:")) {
        const g = filter.slice(2);
        await saveOrganize({ ...org, groups: org.groups.map((x) => x.name === g ? { ...x, projects: [...x.projects, name] } : x) }).catch(() => {});
      }
      location.href = `/p/${encodeURIComponent(name)}`;
    } catch (ex) {
      err.textContent = (ex as Error).message;
    }
  } }, h("span", { class: "new-plus" }, icons.plus()), input,
    h("button", { class: "btn primary", type: "submit" }, "Crear"),
  );
  const importBtn = h("button", { class: "btn ghost", type: "button", title: "Importar un .tex (con sus imágenes) o un .zip de Overleaf", onclick: () => fileInput.click() }, icons.upload(), "Importar");

  // ── Importar (.tex sueltos o .zip) ──
  const fileInput = h("input", { type: "file", multiple: true, hidden: true, accept: ".tex,.zip,.bib,.sty,.cls,.bst,.png,.jpg,.jpeg,.pdf,.eps" });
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

  // ── Desinstalar (solo en la app de escritorio instalada) ──
  const footer = h("footer", { class: "home-foot" });
  void appInfo().then((info) => {
    if (!info.uninstall) return;
    footer.append(h("button", { class: "btn ghost small", onclick: async () => {
      const ok = await askConfirm("¿Desinstalar Tinta?",
        (info.uninstall === "windows"
          ? "Se abrirá el desinstalador de Windows y Tinta se cerrará. "
          : "Tinta se moverá a la Papelera y se cerrará. ")
        + `Tus proyectos no se borran: siguen en ${info.root}.`,
        "Desinstalar", true);
      if (!ok) return;
      try { await uninstallApp(); } catch (ex) { err.textContent = (ex as Error).message; }
    } }, icons.trash(), "Desinstalar Tinta"));
  }).catch(() => { /* sin info: no se muestra */ });

  footer.prepend(where);
  const main = h("main", { class: "home" },
    h("header", { class: "home-top" }, h("div", { class: "brand" }, icons.logo(), h("span", {}, "Tinta")), h("span", { class: "spacer" }), importBtn,
      h("button", { class: "btn ghost", title: "Configuración: tu nombre y el asistente de IA", "aria-label": "Configuración", onclick: () => void openSettings() }, icons.gear(), "Configuración")),
    h("section", { class: "hero" },
      h("h1", {}, greeting()),
      h("p", { class: "sub" }, "Tus documentos LaTeX, en tu equipo. Escribe, compila y comparte."),
      form,
    ),
    fileInput, err,
    h("div", { class: "list-head" }, h("h2", {}, "Proyectos"), count, h("span", { class: "spacer" }), search),
    filters,
    grid,
    h("p", { class: "drop-hint" }, "Arrastra aquí un .zip de Overleaf o un .tex para importarlo."),
    footer,
  );
  // Arrastrar un .zip o .tex a la página también importa.
  main.addEventListener("dragover", (e) => { if (e.dataTransfer?.types.includes("Files")) { e.preventDefault(); main.classList.add("drop"); } });
  main.addEventListener("dragleave", (e) => { if (!main.contains(e.relatedTarget as Node)) main.classList.remove("drop"); });
  main.addEventListener("drop", (e) => { e.preventDefault(); main.classList.remove("drop"); void doImport([...(e.dataTransfer?.files ?? [])]); });
  root.replaceChildren(main);

  // ── Estado: proyectos, favoritos y grupos ──
  let all: Proj[] = [];
  let org: Organize = { favorites: [], groups: [] };
  // Filtro elegido: "all", "fav" o "g:<grupo>" (se recuerda en este navegador).
  let filter = "all";
  try { filter = localStorage.getItem("tinta.homeFilter") ?? "all"; } catch { /* nada */ }
  const setFilter = (f: string) => {
    filter = f;
    try { localStorage.setItem("tinta.homeFilter", f); } catch { /* nada */ }
    draw();
  };
  const isFav = (n: string) => org.favorites.includes(n);
  const group = (g: string) => org.groups.find((x) => x.name === g);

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
    const ok = await askConfirm(`¿Eliminar el grupo «${g}»?`, "Solo se quita el grupo: los proyectos no se borran y siguen en «Todos».", "Eliminar grupo", true);
    if (!ok) return;
    if (filter === `g:${g}`) setFilter("all");
    await persist({ ...org, groups: org.groups.filter((x) => x.name !== g) });
  };

  /** Menú «Grupos» de una tarjeta: marcar/desmarcar grupos y crear uno nuevo. */
  const groupMenu = (n: string, at: HTMLElement) => {
    const r = at.getBoundingClientRect();
    const items: (MenuItem | "sep")[] = org.groups.map((g) => ({
      label: g.name,
      icon: g.projects.includes(n) ? icons.check() : h("span", { class: "icon" }),
      run: () => toggleInGroup(n, g.name),
    }));
    if (items.length) items.push("sep");
    items.push({ label: "Nuevo grupo…", icon: icons.plus(), run: () => void newGroup(n) });
    contextMenu(r.left, r.bottom + 4, items);
  };

  const card = (p: Proj) => {
    const fav = isFav(p.name);
    return h("li", { class: `project-item${fav ? " fav" : ""}`, style: `--hue: ${hue(p.name)}` },
      h("a", { class: "project-card", href: `/p/${encodeURIComponent(p.name)}` },
        h("div", { class: "cover" }, paper()),
        h("div", { class: "meta" }, h("div", { class: "name" }, p.name), h("div", { class: "date" }, `Editado ${fmtDate(p.modified)}`)),
      ),
      h("button", {
        class: "star-btn", title: fav ? "Quitar de favoritos" : "Marcar como favorito", "aria-pressed": String(fav), "aria-label": `Favorito: ${p.name}`,
        onclick: () => toggleFav(p.name),
      }, icons.star(fav)),
      h("div", { class: "card-actions" },
        h("button", { class: "btn ghost", title: "Grupos", "aria-label": `Grupos de ${p.name}`, onclick: (e: Event) => groupMenu(p.name, e.currentTarget as HTMLElement) }, icons.folder()),
        h("button", { class: "btn ghost", title: "Renombrar", "aria-label": `Renombrar ${p.name}`, onclick: () => void rename(p.name) }, icons.pencil()),
        h("a", { class: "btn ghost", title: "Exportar en .zip", "aria-label": `Exportar ${p.name} en .zip`, href: exportUrl(p.name), download: `${p.name}.zip` }, icons.download()),
        h("button", { class: "btn ghost del", title: "Eliminar", "aria-label": `Eliminar ${p.name}`, onclick: () => void remove(p.name) }, icons.trash()),
      ),
    );
  };
  const section = (title: string | null, list: Proj[]) => h("section", { class: "proj-section" },
    title ? h("p", { class: "section-label" }, title) : null,
    h("ul", { class: "project-grid" }, ...list.map(card)));
  const empty = (strong: string, text: string) => h("div", { class: "empty" }, h("strong", {}, strong), h("span", {}, text));

  const chip = (key: string, label: string, n: number, icon?: Element) =>
    h("button", { class: `chip${filter === key ? " on" : ""}`, "data-filter": key, onclick: () => setFilter(key) },
      icon ?? null, h("span", {}, label), h("span", { class: "chip-n" }, String(n)));
  const drawFilters = () => {
    const existing = new Set(all.map((p) => p.name));
    const nFav = org.favorites.filter((n) => existing.has(n)).length;
    const kids: Element[] = [chip("all", "Todos", all.length), chip("fav", "Favoritos", nFav, icons.star(true))];
    for (const g of org.groups) {
      const key = `g:${g.name}`;
      const b = chip(key, g.name, g.projects.filter((n) => existing.has(n)).length, icons.folder());
      const menu = (x: number, y: number) => contextMenu(x, y, [
        { label: "Renombrar grupo", icon: icons.pencil(), run: () => void renameGroup(g.name) },
        { label: "Eliminar grupo", icon: icons.trash(), danger: true, run: () => void deleteGroup(g.name) },
      ]);
      b.addEventListener("contextmenu", (e) => { e.preventDefault(); menu(e.clientX, e.clientY); });
      kids.push(b);
      if (filter === key) {
        kids.push(h("button", {
          class: "chip-more", title: "Opciones del grupo", "aria-label": `Opciones del grupo ${g.name}`,
          onclick: (e: Event) => { const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); menu(r.left, r.bottom + 4); },
        }, icons.more()));
      }
    }
    kids.push(h("button", { class: "chip add", title: "Crear un grupo para ordenar tus proyectos", onclick: () => void newGroup() }, icons.plus(), h("span", {}, "Grupo")));
    filters.replaceChildren(...kids);
    filters.hidden = all.length === 0;
  };

  const draw = () => {
    if (filter !== "all" && filter !== "fav" && !(filter.startsWith("g:") && group(filter.slice(2)))) filter = "all";
    drawFilters();
    count.textContent = all.length ? String(all.length) : "";
    search.hidden = all.length < 6;
    if (all.length === 0) {
      grid.replaceChildren(empty("Aún no hay proyectos", "Escribe un nombre arriba para crear el primero, o importa uno de Overleaf."));
      return;
    }
    const q = search.value.trim().toLowerCase();
    const match = (p: Proj) => !q || p.name.toLowerCase().includes(q);
    if (filter === "fav") {
      const list = all.filter((p) => isFav(p.name) && match(p));
      grid.replaceChildren(list.length ? section(null, list)
        : q ? empty("Sin resultados", "Ningún favorito coincide con la búsqueda.")
        : empty("Aún no tienes favoritos", "Pulsa la estrella de un proyecto: aparecerá aquí y el primero en «Todos»."));
      return;
    }
    if (filter.startsWith("g:")) {
      const g = group(filter.slice(2))!;
      const list = all.filter((p) => g.projects.includes(p.name) && match(p));
      list.sort((a, b) => Number(isFav(b.name)) - Number(isFav(a.name)) || b.modified - a.modified);
      grid.replaceChildren(list.length ? section(null, list)
        : q ? empty("Sin resultados", "Ningún proyecto del grupo coincide con la búsqueda.")
        : empty("Este grupo está vacío", "Añade proyectos con el botón de carpeta que aparece al pasar el ratón por cada tarjeta, o crea uno nuevo arriba (entrará en este grupo)."));
      return;
    }
    const favs = all.filter((p) => isFav(p.name) && match(p));
    const rest = all.filter((p) => !isFav(p.name) && match(p));
    if (!favs.length && !rest.length) { grid.replaceChildren(empty("Sin resultados", "Ningún proyecto coincide con la búsqueda.")); return; }
    grid.replaceChildren(
      ...(favs.length ? [section("Favoritos", favs)] : []),
      ...(rest.length ? [section(favs.length ? "Todos los demás" : null, rest)] : []),
    );
  };

  const reload = async () => {
    const [p, o] = await Promise.all([listProjects(), getOrganize().catch(() => org)]);
    org = o;
    all = [...p.projects].sort((a, b) => b.modified - a.modified);
    where.textContent = p.root;
    draw();
  };
  search.addEventListener("input", () => draw());
  const rename = async (name: string) => {
    const n = await askText("Renombrar proyecto", { label: "La carpeta del proyecto se renombrará también en el disco.", value: name, ok: "Renombrar" });
    if (!n || n === name) return;
    err.textContent = "";
    try { await renameProject(name, n); await reload(); } catch (ex) { err.textContent = (ex as Error).message; }
  };
  const remove = async (name: string) => {
    const ok = await askConfirm(`¿Eliminar «${name}»?`,
      "La carpeta del proyecto se moverá a la Papelera de tu sistema; podrás recuperarla desde ahí. Las invitaciones a este proyecto dejarán de funcionar.",
      "Mover a la papelera", true);
    if (!ok) return;
    err.textContent = "";
    try { await deleteProject(name); await reload(); } catch (ex) { err.textContent = (ex as Error).message; }
  };

  where.title = "Carpeta donde se guardan tus proyectos";
  try {
    await reload();
  } catch (ex) {
    err.textContent = (ex as Error).message;
  }
}
