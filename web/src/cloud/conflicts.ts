// Vista de conflictos con la nube, «lado a lado» (boceto A): a la izquierda los archivos en
// conflicto; a la derecha, por bloque, la versión de este equipo y la de la nube, y se elige
// «Usar la mía», «Usar la de la nube» o «Las dos». Solo se mandan elecciones, nunca texto.
//
// Todo lo que viene del proyecto o de la nube (rutas, líneas, nombres de equipo) se pinta como
// texto (`h`), nunca como HTML.
import { conflictObjectUrl, fileUrl, getCloud, getConflicts, resolveConflicts, type CloudProjectStatus } from "../api";
import { h } from "../dom";
import { icons } from "../icons";
import {
  ago, blockLines, blocksOf, fileDone, linesLabel, readyToApply, resolutionsOf, shownLine,
  type Chunk, type FileConflict, type FileRef, type Pick,
} from "./picks";

export { readyToApply } from "./picks";

/** Líneas iguales que se muestran alrededor de cada bloque. */
const CONTEXT = 2;
const IMAGE = /\.(png|jpe?g|gif|webp)$/i;

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
const size = (b: number) => b < 1024 ? `${b} B` : b < 1024 * 1024 ? `${Math.round(b / 1024)} kB` : `${(b / 1024 / 1024).toFixed(1)} MB`;

export async function renderConflicts(root: HTMLElement, project: string): Promise<void> {
  document.title = `Conflictos · ${project} · Tinta`;
  const back = `/nube`;
  const notice = h("div", { class: "cf-notice", role: "status", hidden: true });
  const files = h("nav", { class: "cf-files", "aria-label": "Archivos en conflicto" });
  const main = h("main", { class: "cf-main" }, h("p", { class: "muted cf-loading" }, "Buscando conflictos en la nube…"));
  const summary = h("span", { class: "cf-summary muted" });
  const applyBtn = h("button", { class: "btn primary", disabled: true }, "Aplicar") as HTMLButtonElement;
  const foot = h("footer", { class: "cf-foot", hidden: true }, summary, applyBtn);
  root.replaceChildren(h("div", { class: "cf-page" },
    h("header", { class: "topbar" },
      h("nav", { class: "crumbs" },
        h("a", { href: "/", title: "Proyectos" }, icons.logo(), h("span", { class: "cf-crumb-text" }, "Proyectos")),
        h("span", { class: "sep" }, "/"),
        h("a", { href: back }, icons.cloud(), h("span", { class: "cf-crumb-text" }, "Nube")),
        h("span", { class: "sep" }, "/"),
        h("span", { class: "project-name" }, `Conflictos de «${project}»`)),
      h("span", { class: "spacer" })),
    // Siempre presente (aunque vacío) para no descolocar las filas de la rejilla.
    h("div", { class: "cf-notice-slot" }, notice),
    h("div", { class: "cf-body" }, files, main),
    foot));

  let device = "este equipo";
  let conflicts: FileConflict[] = [];
  let picks = new Map<string, (Pick | null)[]>();
  let binaries = new Map<string, Pick | null>();
  let current = "";
  let busy = false;

  const say = (text: string, tone: "warn" | "error" | "ok" = "warn") => {
    notice.className = `cf-notice ${tone}`;
    notice.textContent = text;
    notice.hidden = !text;
  };

  const refresh = () => {
    const ready = readyToApply(conflicts, picks, binaries);
    applyBtn.disabled = busy || !ready || conflicts.length === 0;
    const faltan = conflicts.reduce((n, c) => {
      if (c.kind === "binary") return n + (binaries.get(c.path) == null ? 1 : 0);
      const p = picks.get(c.path) ?? [];
      return n + Array.from({ length: blocksOf(c) }, (_, i) => p[i] ?? null).filter((x) => x === null).length;
    }, 0);
    summary.textContent = busy ? "Aplicando…" : faltan ? `${faltan === 1 ? "Queda" : "Quedan"} ${faltan} por elegir` : "Todo elegido: ya puedes aplicar";
    for (const b of files.querySelectorAll<HTMLButtonElement>("button[data-path]")) {
      const c = conflicts.find((x) => x.path === b.dataset.path);
      if (c) b.classList.toggle("done", fileDone(c, picks, binaries));
    }
  };

  /** Botones de elección de un bloque (o de un binario). */
  const pickButtons = (options: [Pick, string, string?][], chosen: Pick | null, set: (p: Pick) => void) =>
    h("div", { class: "cf-picks", role: "group", "aria-label": "Qué versión conservar" },
      ...options.map(([p, label, title]) => {
        return h("button", { class: `btn small${chosen === p ? " on" : ""}`, "aria-pressed": String(chosen === p), title, onclick: () => set(p) }, label);
      }));

  const sideLabel = (local: boolean, c: FileConflict) => local
    ? `Este equipo (${device})`
    : `Nube (${c.remote_device || "otro equipo"}${c.remote_time ? ` · ${ago(c.remote_time)}` : ""})`;

  const lines = (ls: string[], cls: string) => ls.map((l) => h("div", { class: `diff-line ${cls}` }, h("span", {}, shownLine(l) || " ")));

  /** Una columna de un bloque de texto: contexto, líneas del bloque, contexto. */
  const textSide = (c: FileConflict, local: boolean, before: string[], block: string[], after: string[], kept: boolean | null) =>
    h("div", { class: `cf-side ${local ? "local" : "remote"}${kept === false ? " dropped" : ""}${kept ? " kept" : ""}` },
      h("div", { class: "cf-side-label" }, sideLabel(local, c), kept ? h("span", { class: "cf-kept" }, " · se conserva") : null),
      ...lines(before, "eq"),
      ...(block.length ? lines(block, local ? "del" : "ins") : [h("div", { class: "cf-empty" }, local ? "Aquí no hay estas líneas" : "En la nube no hay estas líneas")]),
      ...lines(after, "eq"));

  const kept = (p: Pick | null, local: boolean): boolean | null => p === null ? null : p === "both" || (p === "local") === local;

  const renderText = (c: Extract<FileConflict, { kind: "text" }>) => {
    const ranges = blockLines(c.chunks);
    const out: HTMLElement[] = [];
    let k = 0;
    c.chunks.forEach((ch: Chunk, i) => {
      if (!("Conflict" in ch)) return;
      const n = k++;
      const prev = c.chunks[i - 1];
      const next = c.chunks[i + 1];
      const before = prev && "Same" in prev ? prev.Same.slice(-CONTEXT) : [];
      const after = next && "Same" in next ? next.Same.slice(0, CONTEXT) : [];
      const p = picks.get(c.path)?.[n] ?? null;
      const set = (x: Pick) => {
        const arr = picks.get(c.path) ?? Array.from({ length: blocksOf(c) }, () => null);
        arr[n] = x;
        picks.set(c.path, arr);
        show(c.path, `b${n}`);
      };
      out.push(h("section", { class: `cf-hunk${p ? " done" : ""}`, "data-key": `b${n}` },
        h("div", { class: "cf-hunk-head" },
          h("span", { class: "cf-where" }, linesLabel(ranges[n])),
          pickButtons([["local", "Usar la mía"], ["remote", "Usar la de la nube"], ["both", "Las dos", "Conserva las dos: primero la de este equipo y después la de la nube"]], p, set)),
        h("div", { class: "cf-two" },
          textSide(c, true, before, ch.Conflict.local, after, kept(p, true)),
          textSide(c, false, before, ch.Conflict.remote, after, kept(p, false)))));
    });
    return out;
  };

  /** Vista previa de un lado de un binario: la imagen si lo es; si no, su tamaño. */
  const preview = (c: FileConflict, r: FileRef | null, local: boolean) => {
    if (!r) return h("div", { class: "cf-empty" }, local ? "Borrado en este equipo" : "Borrado en la nube");
    const info = h("div", { class: "muted small" }, size(r.size));
    if (!IMAGE.test(c.path)) return h("div", { class: "cf-binary" }, icons.file(), info);
    const src = local ? fileUrl(project, c.path) : conflictObjectUrl(project, r.sha256);
    const img = h("img", { class: "cf-img", src, alt: local ? "Versión de este equipo" : "Versión de la nube", loading: "lazy" });
    img.addEventListener("error", () => img.replaceWith(h("div", { class: "cf-binary" }, icons.image(), h("div", { class: "muted small" }, "No se pudo mostrar la imagen"))));
    return h("div", { class: "cf-binary" }, img, info);
  };

  const renderBinary = (c: Extract<FileConflict, { kind: "binary" }>) => {
    const p = binaries.get(c.path) ?? null;
    const set = (x: Pick) => { binaries.set(c.path, x); show(c.path, "bin"); };
    const options: [Pick, string, string?][] = [
      ["local", c.local ? "Usar la mía" : "Borrarlo"],
      ["remote", c.remote ? "Usar la de la nube" : "Borrarlo como en la nube"],
    ];
    if (c.local && c.remote) {
      const dot = c.path.lastIndexOf(".");
      const copia = dot > c.path.lastIndexOf("/") ? `${c.path.slice(0, dot)} (otro equipo)${c.path.slice(dot)}` : `${c.path} (otro equipo)`;
      options.push(["both", "Las dos", `Conserva la tuya y guarda la de la nube como «${copia}»`]);
    }
    if (!c.local) options.reverse();
    const what = !c.local ? "Lo borraste aquí y cambió en la nube" : !c.remote ? "Cambió aquí y lo borraron en la nube" : "Cambió en los dos lados";
    return [h("section", { class: `cf-hunk${p ? " done" : ""}`, "data-key": "bin" },
      h("div", { class: "cf-hunk-head" }, h("span", { class: "cf-where" }, what), pickButtons(options, p, set)),
      h("div", { class: "cf-two" },
        h("div", { class: `cf-side local${kept(p, true) === false ? " dropped" : ""}` },
          h("div", { class: "cf-side-label" }, sideLabel(true, c)), preview(c, c.local, true)),
        h("div", { class: `cf-side remote${kept(p, false) === false ? " dropped" : ""}` },
          h("div", { class: "cf-side-label" }, sideLabel(false, c)), preview(c, c.remote, false))))];
  };

  /** Pinta un archivo. `focusKey`: bloque cuyo botón tenía el foco (se le devuelve). */
  function show(path: string, focusKey?: string) {
    current = path;
    for (const b of files.querySelectorAll<HTMLButtonElement>("button[data-path]")) {
      const on = b.dataset.path === path;
      b.classList.toggle("active", on);
      b.setAttribute("aria-current", on ? "true" : "false");
    }
    const c = conflicts.find((x) => x.path === path);
    if (!c) return;
    const pressed = focusKey ? (document.activeElement?.textContent ?? "") : "";
    main.replaceChildren(
      h("h2", { class: "cf-file" }, c.path),
      ...(c.kind === "text" ? renderText(c) : renderBinary(c)));
    if (focusKey) {
      const btn = [...main.querySelectorAll<HTMLButtonElement>(`[data-key="${focusKey}"] .cf-picks button`)].find((b) => b.textContent === pressed);
      btn?.focus({ preventScroll: true });
    }
    refresh();
  }

  async function load(message = "") {
    say(message);
    main.replaceChildren(h("p", { class: "muted cf-loading" }, "Buscando conflictos en la nube…"));
    files.replaceChildren();
    foot.hidden = true;
    let merged = 0;
    try {
      const [cloud, r] = await Promise.all([getCloud(), getConflicts(project)]);
      device = cloud.settings.device_name || device;
      conflicts = r.conflicts;
      merged = r.merged;
    } catch (e) {
      main.replaceChildren(h("p", { class: "error-msg" }, (e as Error).message),
        h("p", {}, h("a", { class: "btn", href: back }, "Volver a la Nube")));
      return;
    }
    // Las elecciones no se conservan: los bloques pueden ser otros.
    picks = new Map();
    binaries = new Map();
    if (conflicts.length === 0) {
      main.replaceChildren(h("div", { class: "cf-done" },
        h("p", {}, "No hay conflictos en este proyecto."),
        h("div", { class: "cf-done-actions" },
          h("a", { class: "btn primary", href: `/p/${encodeURIComponent(project)}` }, "Abrir el proyecto"),
          h("a", { class: "btn", href: back }, "Volver a la Nube"))));
      return;
    }
    files.replaceChildren(
      h("div", { class: "cf-label" }, `Conflictos (${conflicts.length})`),
      ...conflicts.map((c) => {
        const n = blocksOf(c);
        return h("button", { class: "cf-file-btn", "data-path": c.path, title: c.path, onclick: () => show(c.path) },
          h("span", { class: "cf-mark", "aria-hidden": "true" }),
          h("span", { class: "cf-file-name" }, c.path),
          c.kind === "text" ? h("span", { class: "cf-count" }, `· ${plural(n, "bloque", "bloques")}`) : null);
      }),
      ...(merged > 0 ? [h("div", { class: "cf-merged" }, `✓ ${plural(merged, "unido solo", "unidos solos")}`)] : []));
    foot.hidden = false;
    show(conflicts.some((c) => c.path === current) ? current : conflicts[0].path);
  }

  const finished = (o: CloudProjectStatus) => {
    const text = o.state === "pulled" ? "Listo: se aplicaron tus elecciones." : "Listo: se aplicaron tus elecciones y el resultado se subió a la nube.";
    say("");
    files.replaceChildren();
    foot.hidden = true;
    main.replaceChildren(h("div", { class: "cf-done" },
      h("p", {}, text),
      h("div", { class: "cf-done-actions" },
        h("a", { class: "btn primary", href: `/p/${encodeURIComponent(project)}` }, "Abrir el proyecto"),
        h("a", { class: "btn", href: back }, "Volver a la Nube"))));
  };

  applyBtn.addEventListener("click", async () => {
    if (!readyToApply(conflicts, picks, binaries) || busy) return;
    busy = true;
    refresh();
    try {
      const r = await resolveConflicts(project, conflicts, resolutionsOf(conflicts, picks, binaries));
      busy = false;
      if (r.stale) return void await load("El archivo cambió mientras tanto; revisa de nuevo.");
      const o = r.outcome;
      if (o.state === "conflict") return void await load("Llegaron cambios nuevos de la nube mientras elegías; revisa de nuevo.");
      if (o.state === "error") { say(`No se pudo aplicar: ${o.message ?? "error desconocido"}`, "error"); refresh(); return; }
      if (o.state === "deleted_elsewhere") { say(`El proyecto se borró desde ${o.by || "otro equipo"}; no se aplicó nada.`, "error"); refresh(); return; }
      finished(o);
    } catch (e) {
      busy = false;
      say((e as Error).message, "error");
      refresh();
    }
  });

  await load();
}
