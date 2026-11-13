// Diálogo «Formato del documento» del modo Visual.
import { h } from "../dom";
import { FONTS, sheetVars } from "./preamble.ts";
import type { FontId, Formato } from "./preamble.ts";

/** Grupo segmentado genérico; devuelve el elemento y actualiza `get/set` vía callback. */
function segmented<T extends string | number>(
  label: string, options: [T, string][], value: T, onPick: (v: T) => void,
): HTMLElement {
  const box = h("div", { class: "seg", role: "group", "aria-label": label });
  const paint = (cur: T) => {
    for (const b of Array.from(box.children) as HTMLElement[]) {
      b.classList.toggle("on", b.dataset.v === String(cur));
      b.setAttribute("aria-pressed", String(b.dataset.v === String(cur)));
    }
  };
  for (const [v, text] of options) {
    box.append(h("button", {
      type: "button", "data-v": String(v),
      onclick: () => { paint(v); onPick(v); },
    }, text));
  }
  paint(value);
  return box;
}

export function openFormatDialog(current: Formato, apply: (f: Formato) => void): void {
  const f: Formato = { ...current };

  const sample = h("div", { class: "format-sample" },
    "Así se verá el texto. Un párrafo de ejemplo para comparar la fuente, el tamaño y el interlineado elegidos; la hoja real usa estos mismos valores.");
  const paintSample = () => {
    for (const [k, v] of Object.entries(sheetVars(f))) sample.style.setProperty(k, v);
  };

  const fontSel = h("select", { class: "field", "aria-label": "Fuente" }) as HTMLSelectElement;
  for (const ft of FONTS) {
    const o = h("option", { value: ft.id }, ft.label);
    o.style.fontFamily = ft.css;
    fontSel.append(o);
  }
  fontSel.value = f.font;
  fontSel.addEventListener("change", () => { f.font = fontSel.value as FontId; paintSample(); });

  const row = (label: string, ctl: HTMLElement) =>
    h("div", { class: "look-row" }, h("span", {}, label), ctl);

  const upd = () => paintSample();
  const rows = [
    row("Fuente", fontSel),
    row("Tamaño de letra", segmented<number>("Tamaño de letra", [[10, "10 pt"], [11, "11 pt"], [12, "12 pt"]], f.size,
      (v) => { f.size = v as Formato["size"]; upd(); })),
    row("Márgenes", segmented<string>("Márgenes", [["normal", "Normal 2,5 cm"], ["estrecho", "Estrecho 2 cm"], ["ancho", "Ancho 3 cm"]], f.margin,
      (v) => { f.margin = v as Formato["margin"]; upd(); })),
    row("Interlineado", segmented<string>("Interlineado", [["1", "Sencillo"], ["1.5", "1,5"], ["2", "Doble"]], f.spacing,
      (v) => { f.spacing = v as Formato["spacing"]; upd(); })),
    row("Papel", segmented<string>("Papel", [["a4", "A4"], ["carta", "Carta"]], f.paper,
      (v) => { f.paper = v as Formato["paper"]; upd(); })),
  ];

  let done = false;
  const close = (ok: boolean) => {
    if (done) return;
    done = true;
    dlg.close();
    dlg.remove();
    if (ok) apply({ ...f });
  };

  const okBtn = h("button", { type: "button", class: "btn primary", onclick: () => close(true) }, "Aplicar");
  const dlg = h("dialog", { class: "modal small-modal format-modal" },
    h("h2", {}, "Formato del documento"),
    ...rows,
    h("p", { class: "muted small format-sample-label" }, "Así se verá el texto"),
    sample,
    h("div", { class: "modal-actions" },
      h("button", { type: "button", class: "btn", onclick: () => close(false) }, "Cancelar"),
      okBtn),
  );
  dlg.addEventListener("cancel", (e) => { e.preventDefault(); close(false); });
  paintSample();
  document.body.append(dlg);
  dlg.showModal();
  queueMicrotask(() => okBtn.focus());
}
