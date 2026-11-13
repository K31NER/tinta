// Historial de versiones de un archivo: lista de copias guardadas, qué cambió
// desde cada una y restaurarla. Las copias las guarda el servidor en .tinta/history.
import { historyList, historyVersion, type DiffLine, type HistoryVersion } from "./api";
import { h } from "./dom";
import { icons } from "./icons";

export interface HistoryHost {
  project: string;
  path: string;
  /** Sustituye el contenido del archivo abierto por `text` (se puede deshacer con Ctrl+Z). */
  restore: (text: string) => void;
}

function when(id: number): string {
  const d = new Date(id * 1000);
  const now = new Date();
  const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const day0 = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((day0(now) - day0(d)) / 86400000);
  if (days === 0) return `Hoy, ${time}`;
  if (days === 1) return `Ayer, ${time}`;
  return `${d.toLocaleDateString([], { day: "numeric", month: "short", year: d.getFullYear() === now.getFullYear() ? undefined : "numeric" })}, ${time}`;
}

/** Diferencias con las zonas iguales largas plegadas. */
function renderDiff(diff: DiffLine[]): HTMLElement[] {
  const KEEP = 3;
  const out: HTMLElement[] = [];
  let i = 0;
  while (i < diff.length) {
    if (diff[i].tag !== "eq") {
      out.push(h("div", { class: `diff-line ${diff[i].tag}` }, h("span", { class: "diff-sign" }, diff[i].tag === "del" ? "−" : "+"), h("span", {}, diff[i].text || " ")));
      i++;
      continue;
    }
    let j = i;
    while (j < diff.length && diff[j].tag === "eq") j++;
    const run = diff.slice(i, j);
    const head = i === 0 ? 0 : KEEP;
    const tail = j === diff.length ? 0 : KEEP;
    const line = (d: DiffLine) => h("div", { class: "diff-line eq" }, h("span", { class: "diff-sign" }, ""), h("span", {}, d.text || " "));
    if (run.length <= head + tail + 1) out.push(...run.map(line));
    else {
      out.push(...run.slice(0, head).map(line));
      out.push(h("div", { class: "diff-skip" }, `⋯ ${run.length - head - tail} líneas sin cambios`));
      out.push(...run.slice(run.length - tail).map(line));
    }
    i = j;
  }
  return out;
}

export async function openHistory(host: HistoryHost): Promise<void> {
  const list = h("ul", { class: "history-list" });
  const view = h("div", { class: "history-diff" }, h("p", { class: "muted" }, "Cargando…"));
  const summary = h("span", { class: "muted small" });
  const restoreBtn = h("button", { class: "btn primary", disabled: true }, icons.undo(), "Restaurar esta versión") as HTMLButtonElement;
  const dlg = h("dialog", { class: "modal history-modal" },
    h("div", { class: "modal-head" },
      h("h2", {}, "Historial de ", h("code", {}, host.path)),
      h("button", { class: "btn ghost close", "aria-label": "Cerrar", onclick: () => dlg.close() }, "✕")),
    h("p", { class: "muted small" }, "Tinta guarda una copia al abrir el archivo y cada pocos minutos mientras se edita. Solo están en este equipo."),
    h("div", { class: "history-body" }, list, view),
    h("div", { class: "modal-foot" }, summary, h("span", { class: "spacer" }), h("button", { class: "btn", onclick: () => dlg.close() }, "Cerrar"), restoreBtn));
  dlg.addEventListener("close", () => dlg.remove());
  document.body.append(dlg);
  dlg.showModal();

  let versions: HistoryVersion[] = [];
  try { versions = (await historyList(host.project, host.path)).versions; } catch (e) { view.replaceChildren(h("p", { class: "error-msg" }, (e as Error).message)); return; }
  if (versions.length === 0) { view.replaceChildren(h("p", { class: "muted" }, "Todavía no hay versiones guardadas de este archivo.")); return; }

  let chosen = "";
  let gen = 0;
  const pick = async (v: HistoryVersion, li: HTMLElement) => {
    const mine = ++gen;
    for (const el of list.children) el.classList.toggle("active", el === li);
    restoreBtn.disabled = true;
    view.replaceChildren(h("p", { class: "muted" }, "Cargando…"));
    try {
      const r = await historyVersion(host.project, host.path, v.id);
      if (mine !== gen) return;
      chosen = r.text;
      const added = r.diff.filter((d) => d.tag === "ins").length;
      const removed = r.diff.filter((d) => d.tag === "del").length;
      if (added + removed === 0) {
        view.replaceChildren(h("p", { class: "muted" }, "Es igual al documento actual."));
        summary.textContent = "";
        return;
      }
      view.replaceChildren(...renderDiff(r.diff));
      summary.textContent = `Desde esta versión: ${added} ${added === 1 ? "línea añadida" : "líneas añadidas"} (verde) y ${removed} ${removed === 1 ? "quitada" : "quitadas"} (rojo). Al restaurar, vuelven las rojas y se van las verdes.`;
      restoreBtn.disabled = false;
    } catch (e) {
      if (mine === gen) view.replaceChildren(h("p", { class: "error-msg" }, (e as Error).message));
    }
  };
  restoreBtn.addEventListener("click", () => { host.restore(chosen); dlg.close(); });
  const items = versions.map((v, i) => {
    const li = h("li", {}, h("button", {}, h("span", {}, i === 0 ? "Ahora" : when(v.id)), h("span", { class: "muted small" }, i === 0 ? when(v.id) : `${Math.max(1, Math.round(v.size / 1024))} kB`)));
    li.firstElementChild!.addEventListener("click", () => void pick(v, li));
    return li;
  });
  list.replaceChildren(...items);
  // La primera es el estado actual: se abre la anterior, que es la que tiene diferencias.
  const first = versions.length > 1 ? 1 : 0;
  void pick(versions[first], items[first]);
}
