// Vista: lista y creación de proyectos.
import { createProject, listProjects } from "./api";
import { h } from "./dom";

export async function renderHome(root: HTMLElement): Promise<void> {
  document.title = "Tinta";
  const list = h("ul", { class: "project-list" });
  const err = h("div", { class: "error-msg" });
  const input = h("input", { placeholder: "Nombre del proyecto nuevo", "aria-label": "Nombre del proyecto nuevo" });
  const where = h("p", { class: "sub" }, "Editor LaTeX local y colaborativo");

  const form = h("form", { class: "new-project", onsubmit: async (e: Event) => {
    e.preventDefault();
    const name = input.value.trim();
    if (!name) return;
    err.textContent = "";
    try {
      await createProject(name);
      location.href = `/p/${encodeURIComponent(name)}`;
    } catch (ex) {
      err.textContent = (ex as Error).message;
    }
  } }, input, h("button", { class: "primary", type: "submit" }, "Crear proyecto"));

  root.replaceChildren(h("main", { class: "home" }, h("h1", {}, "Tinta"), where, form, err, list));

  try {
    const { projects, root: dir } = await listProjects();
    where.textContent = `Proyectos en ${dir}`;
    if (projects.length === 0) {
      list.replaceChildren(h("li", { class: "empty" }, "Aún no hay proyectos. Crea el primero arriba."));
      return;
    }
    list.replaceChildren(...projects.map((p) =>
      h("li", {}, h("a", { href: `/p/${encodeURIComponent(p.name)}` },
        h("span", {}, p.name),
        h("span", { class: "date" }, new Date(p.modified * 1000).toLocaleString()),
      )),
    ));
  } catch (ex) {
    err.textContent = (ex as Error).message;
  }
}
