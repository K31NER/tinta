// Vista: lista y creación de proyectos.
import { createProject, listProjects } from "./api";
import { h } from "./dom";
import { icons } from "./icons";

const fmtDate = (s: number) =>
  new Date(s * 1000).toLocaleString(undefined, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });

export async function renderHome(root: HTMLElement): Promise<void> {
  document.title = "Tinta";
  const grid = h("ul", { class: "project-grid" });
  const err = h("div", { class: "error-msg" });
  const input = h("input", { class: "field", placeholder: "Nombre del proyecto nuevo", "aria-label": "Nombre del proyecto nuevo" });
  const where = h("p", { class: "sub" }, "Editor LaTeX local y colaborativo");

  const form = h("form", { class: "new-project", onsubmit: async (e: Event) => {
    e.preventDefault();
    const name = input.value.trim();
    if (!name) { input.focus(); return; }
    err.textContent = "";
    try {
      await createProject(name);
      location.href = `/p/${encodeURIComponent(name)}`;
    } catch (ex) {
      err.textContent = (ex as Error).message;
    }
  } }, input, h("button", { class: "btn primary", type: "submit" }, icons.plus(), "Nuevo proyecto"));

  root.replaceChildren(h("main", { class: "home" },
    h("div", { class: "brand" }, icons.logo(), h("h1", {}, "Tinta")),
    where, form, err,
    h("p", { class: "section-label" }, "Proyectos"),
    grid,
  ));

  try {
    const { projects, root: dir } = await listProjects();
    where.textContent = `Tus proyectos están en ${dir}`;
    if (projects.length === 0) {
      grid.replaceWith(h("div", { class: "empty" }, "Aún no hay proyectos. Crea el primero arriba."));
      return;
    }
    grid.replaceChildren(...projects.map((p) =>
      h("li", {}, h("a", { class: "project-card", href: `/p/${encodeURIComponent(p.name)}` },
        icons.file("icon doc-icon"),
        h("div", {}, h("div", { class: "name" }, p.name), h("div", { class: "date" }, `Editado ${fmtDate(p.modified)}`)),
      )),
    ));
  } catch (ex) {
    err.textContent = (ex as Error).message;
  }
}
