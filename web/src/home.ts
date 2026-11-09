// Vista: lista y creación de proyectos.
import { createProject, deleteProject, listProjects, renameProject } from "./api";
import { askConfirm, askText } from "./ui";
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
    const render = (projects: { name: string; modified: number }[]) => {
      if (projects.length === 0) {
        grid.replaceChildren(h("li", { class: "empty" }, "Aún no hay proyectos. Crea el primero arriba."));
        return;
      }
      grid.replaceChildren(...projects.map((p) =>
        h("li", { class: "project-item" },
          h("a", { class: "project-card", href: `/p/${encodeURIComponent(p.name)}` },
            icons.file("icon doc-icon"),
            h("div", {}, h("div", { class: "name" }, p.name), h("div", { class: "date" }, `Editado ${fmtDate(p.modified)}`)),
          ),
          h("div", { class: "card-actions" },
            h("button", { class: "btn ghost", title: "Renombrar", "aria-label": `Renombrar ${p.name}`, onclick: () => void rename(p.name) }, icons.pencil()),
            h("button", { class: "btn ghost del", title: "Eliminar", "aria-label": `Eliminar ${p.name}`, onclick: () => void remove(p.name) }, icons.trash()),
          ),
        ),
      ));
    };
    const reload = async () => render((await listProjects()).projects);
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
    render(projects);
  } catch (ex) {
    err.textContent = (ex as Error).message;
  }
}
