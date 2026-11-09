// Vista: lista y creación de proyectos.
import { appInfo, createProject, deleteProject, importProject, listProjects, renameProject, uninstallApp } from "./api";
import { askConfirm, askText } from "./ui";
import { h } from "./dom";
import { icons } from "./icons";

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
  const grid = h("ul", { class: "project-grid" });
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
    h("header", { class: "home-top" }, h("div", { class: "brand" }, icons.logo(), h("span", {}, "Tinta")), h("span", { class: "spacer" }), importBtn),
    h("section", { class: "hero" },
      h("h1", {}, greeting()),
      h("p", { class: "sub" }, "Tus documentos LaTeX, en tu equipo. Escribe, compila y comparte."),
      form,
    ),
    fileInput, err,
    h("div", { class: "list-head" }, h("h2", {}, "Proyectos"), count, h("span", { class: "spacer" }), search),
    grid,
    h("p", { class: "drop-hint" }, "Arrastra aquí un .zip de Overleaf o un .tex para importarlo."),
    footer,
  );
  // Arrastrar un .zip o .tex a la página también importa.
  main.addEventListener("dragover", (e) => { if (e.dataTransfer?.types.includes("Files")) { e.preventDefault(); main.classList.add("drop"); } });
  main.addEventListener("dragleave", (e) => { if (!main.contains(e.relatedTarget as Node)) main.classList.remove("drop"); });
  main.addEventListener("drop", (e) => { e.preventDefault(); main.classList.remove("drop"); void doImport([...(e.dataTransfer?.files ?? [])]); });
  root.replaceChildren(main);

  try {
    const { projects, root: dir } = await listProjects();
    where.textContent = dir;
    where.title = "Carpeta donde se guardan tus proyectos";
    let all: { name: string; modified: number }[] = [];
    const render = (list: { name: string; modified: number }[]) => {
      all = [...list].sort((a, b) => b.modified - a.modified);
      count.textContent = all.length ? String(all.length) : "";
      search.hidden = all.length < 6;
      const q = search.value.trim().toLowerCase();
      const projects = q ? all.filter((p) => p.name.toLowerCase().includes(q)) : all;
      if (all.length === 0) {
        grid.replaceChildren(h("li", { class: "empty" }, h("strong", {}, "Aún no hay proyectos"), h("span", {}, "Escribe un nombre arriba para crear el primero, o importa uno de Overleaf.")));
        return;
      }
      if (projects.length === 0) { grid.replaceChildren(h("li", { class: "empty" }, "Ningún proyecto coincide con la búsqueda.")); return; }
      grid.replaceChildren(...projects.map((p) =>
        h("li", { class: "project-item", style: `--hue: ${hue(p.name)}` },
          h("a", { class: "project-card", href: `/p/${encodeURIComponent(p.name)}` },
            h("div", { class: "cover" }, paper()),
            h("div", { class: "meta" }, h("div", { class: "name" }, p.name), h("div", { class: "date" }, `Editado ${fmtDate(p.modified)}`)),
          ),
          h("div", { class: "card-actions" },
            h("button", { class: "btn ghost", title: "Renombrar", "aria-label": `Renombrar ${p.name}`, onclick: () => void rename(p.name) }, icons.pencil()),
            h("button", { class: "btn ghost del", title: "Eliminar", "aria-label": `Eliminar ${p.name}`, onclick: () => void remove(p.name) }, icons.trash()),
          ),
        ),
      ));
    };
    const reload = async () => render((await listProjects()).projects);
    search.addEventListener("input", () => render(all));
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
