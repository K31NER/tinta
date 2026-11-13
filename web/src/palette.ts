// Paleta: abrir un archivo por su nombre (Ctrl+P) y buscar un texto en todo el
// proyecto (Ctrl+Mayús+F). Se maneja entera con el teclado.
import { searchProject, type SearchHit } from "./api";
import { h } from "./dom";
import { icons } from "./icons";

export type PaletteMode = "files" | "search";

export interface PaletteHost {
  project: string;
  files: () => string[];
  /** Abre un archivo y, si se indica, lleva el cursor a esa línea y columna. */
  open: (file: string, line?: number, col?: number, len?: number) => void;
  /** Texto seleccionado en el editor (para empezar la búsqueda con él). */
  selection: () => string;
}

/** Coincidencia aproximada: las letras de `q` aparecen en orden en `s`. Devuelve una puntuación (menor = mejor) o -1. */
function fuzzy(q: string, s: string): number {
  if (!q) return 0;
  const name = s.slice(s.lastIndexOf("/") + 1).toLowerCase();
  const full = s.toLowerCase();
  const direct = name.indexOf(q);
  if (direct >= 0) return direct;
  const inPath = full.indexOf(q);
  if (inPath >= 0) return 100 + inPath;
  let i = 0, gaps = 0, last = -1;
  for (let k = 0; k < full.length && i < q.length; k++) {
    if (full[k] === q[i]) { if (last >= 0) gaps += k - last - 1; last = k; i++; }
  }
  return i === q.length ? 1000 + gaps : -1;
}

export function openPalette(host: PaletteHost, start: PaletteMode): void {
  document.querySelector(".palette-overlay")?.remove();
  let mode = start;
  let rows: { el: HTMLElement; run: () => void }[] = [];
  let active = 0;
  let gen = 0;

  const input = h("input", { class: "palette-in", type: "text", spellcheck: "false", autocomplete: "off" }) as HTMLInputElement;
  const list = h("div", { class: "palette-list", role: "listbox" });
  const foot = h("div", { class: "palette-foot" });
  const tab = (m: PaletteMode, label: string, keys: string) => h("button", { class: "seg", "data-mode": m, title: keys, onclick: () => setMode(m) }, label);
  const tabs = h("div", { class: "segmented palette-tabs" }, tab("files", "Archivos", "Ctrl+P"), tab("search", "Buscar en el proyecto", "Ctrl+Mayús+F"));
  const box = h("div", { class: "palette", role: "dialog", "aria-label": "Ir a un archivo o buscar en el proyecto" },
    tabs, h("div", { class: "palette-field" }, icons.search(), input), list, foot);
  const overlay = h("div", { class: "palette-overlay" }, box);

  const close = () => { gen++; overlay.remove(); };
  const mark = () => rows.forEach((r, i) => {
    r.el.classList.toggle("active", i === active);
    if (i === active) r.el.scrollIntoView({ block: "nearest" });
  });
  const setRows = (next: typeof rows, empty: string) => {
    rows = next;
    active = 0;
    list.replaceChildren(...(rows.length ? rows.map((r) => r.el) : [h("div", { class: "palette-empty" }, empty)]));
    rows.forEach((r, i) => {
      r.el.addEventListener("click", () => { close(); r.run(); });
      r.el.addEventListener("mousemove", () => { if (active !== i) { active = i; mark(); } });
    });
    mark();
  };

  const showFiles = () => {
    const q = input.value.trim().toLowerCase();
    const found = host.files()
      .map((f) => ({ f, score: fuzzy(q, f) }))
      .filter((x) => x.score >= 0)
      .sort((a, b) => a.score - b.score || a.f.localeCompare(b.f))
      .slice(0, 80);
    setRows(found.map(({ f }) => {
      const cut = f.lastIndexOf("/") + 1;
      return {
        el: h("div", { class: "palette-row", role: "option" }, icons.file(),
          h("span", { class: "palette-name" }, f.slice(cut)), cut ? h("span", { class: "palette-dir" }, f.slice(0, cut - 1)) : null),
        run: () => host.open(f),
      };
    }), "Ningún archivo coincide.");
    foot.textContent = "↑ ↓ para moverse · Enter para abrir · Esc para cerrar";
  };

  let timer: number | undefined;
  const showSearch = () => {
    const q = input.value.trim();
    window.clearTimeout(timer);
    const mine = ++gen;
    if (q.length < 2) { setRows([], "Escribe al menos dos letras."); foot.textContent = "Busca en todos los archivos de texto del proyecto, sin distinguir mayúsculas."; return; }
    timer = window.setTimeout(async () => {
      let hits: SearchHit[] = [], more = false;
      try { ({ hits, more } = await searchProject(host.project, q)); } catch (e) { if (mine === gen) setRows([], (e as Error).message); return; }
      if (mine !== gen) return;
      setRows(hits.map((x) => ({
        el: h("div", { class: "palette-row hit", role: "option" },
          h("span", { class: "palette-loc" }, `${x.file}:${x.line}`),
          h("span", { class: "palette-text" }, x.text.slice(0, x.at), h("mark", {}, x.text.slice(x.at, x.at + x.len)), x.text.slice(x.at + x.len))),
        run: () => host.open(x.file, x.line, x.col, x.len),
      })), "Sin resultados.");
      const files = new Set(hits.map((x) => x.file)).size;
      foot.textContent = hits.length ? `${hits.length}${more ? "+" : ""} ${hits.length === 1 ? "resultado" : "resultados"} en ${files} ${files === 1 ? "archivo" : "archivos"}${more ? " (se muestran los primeros)" : ""}` : "";
    }, 160);
  };

  const refresh = () => (mode === "files" ? showFiles() : showSearch());
  function setMode(m: PaletteMode): void {
    mode = m;
    for (const b of tabs.querySelectorAll<HTMLElement>(".seg")) b.classList.toggle("on", b.dataset.mode === m);
    input.placeholder = m === "files" ? "Nombre del archivo…" : "Texto que buscar en todo el proyecto…";
    refresh();
    input.focus();
  }

  input.addEventListener("input", refresh);
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (rows.length) { active = (active + (e.key === "ArrowDown" ? 1 : -1) + rows.length) % rows.length; mark(); }
    } else if (e.key === "Enter") {
      e.preventDefault();
      const r = rows[active];
      if (r) { close(); r.run(); }
    } else if (e.key === "Escape") {
      e.preventDefault();
      close();
    } else if (e.key === "Tab") {
      e.preventDefault();
      setMode(mode === "files" ? "search" : "files");
    }
  });
  overlay.addEventListener("pointerdown", (e) => { if (e.target === overlay) close(); });

  document.body.append(overlay);
  if (start === "search") {
    const sel = host.selection().trim();
    if (sel && !sel.includes("\n") && sel.length <= 80) input.value = sel;
  }
  setMode(start);
  input.select();
}
