// Barra de herramientas de la hoja (estilo Docs): una fila de botones que reflejan
// el estado de la selección. Cada botón dice su atajo en el `title`.
import type { EditorState } from "prosemirror-state";
import type { EditorView } from "prosemirror-view";
import { isInTable } from "prosemirror-tables";
import { h } from "../dom";
import { icons } from "../icons";
import { COLORS } from "./model.ts";
import { schema } from "./schema.ts";
import {
  blockStyle, currentAlign, indent, listAround, markActive, outdent, setAlign, setColor, setStyle, tableAround, tableCmds, toggle, toggleList,
} from "./commands.ts";

export interface ToolbarActions {
  undo(): void;
  redo(): void;
  canUndo(): boolean;
  canRedo(): boolean;
  link(): void;
  image(): void;
  table(): void;
  formula(): void;
  chart(): void;
  diagram(): void;
  footnote(): void;
  pageBreak(): void;
  comment(): void;
  format(): void;
}

const MOD = /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘" : "Ctrl+";

export function buildToolbar(view: () => EditorView, act: ToolbarActions): { dom: HTMLElement; update(state: EditorState): void } {
  const run = (cmd: (s: EditorState, d?: EditorView["dispatch"]) => boolean) => () => {
    const v = view();
    cmd(v.state, v.dispatch);
    v.focus();
  };
  const updaters: ((s: EditorState) => void)[] = [];
  const btn = (title: string, icon: Element | string, onClick: () => void, state?: (s: EditorState) => { on?: boolean; off?: boolean }) => {
    const b = h("button", { class: "v-tb", type: "button", title, "aria-label": title }, typeof icon === "string" ? h("span", { class: "v-tb-txt" }, icon) : icon);
    // Sin perder la selección del documento al pulsar.
    b.addEventListener("mousedown", (e) => e.preventDefault());
    b.addEventListener("click", onClick);
    if (state) updaters.push((s) => {
      const r = state(s);
      b.classList.toggle("on", !!r.on);
      b.setAttribute("aria-pressed", String(!!r.on));
      b.disabled = !!r.off;
    });
    return b;
  };
  const sep = () => h("span", { class: "v-tb-sep" });

  // Estilo de párrafo.
  const style = h("select", { class: "v-tb-style", title: `Estilo del párrafo (${MOD}Alt+1/2/3 títulos, ${MOD}Alt+0 normal)`, "aria-label": "Estilo del párrafo" },
    h("option", { value: "0" }, "Texto normal"),
    h("option", { value: "1" }, "Título 1"),
    h("option", { value: "2" }, "Título 2"),
    h("option", { value: "3" }, "Título 3")) as HTMLSelectElement;
  style.addEventListener("change", () => run(setStyle(Number(style.value)))());
  updaters.push((s) => {
    const l = blockStyle(s);
    style.disabled = l < 0;
    style.value = String(Math.max(0, l));
  });

  // Color: botón con desplegable de la paleta corta.
  const colorBar = h("span", { class: "v-color-bar" });
  const colorBtn = btn("Color del texto", h("span", { class: "v-tb-color" }, h("span", { class: "v-tb-txt" }, "A"), colorBar), () => {
    const v = view();
    document.querySelector(".v-color-pop")?.remove();
    const pop = h("div", { class: "v-color-pop", role: "menu" },
      ...COLORS.map((c) => {
        const sw = h("button", { class: "v-swatch", type: "button", title: c.label, "aria-label": c.label, style: `background:${c.css}` });
        sw.addEventListener("mousedown", (e) => e.preventDefault());
        sw.addEventListener("click", () => { pop.remove(); run(setColor(c.name === "black" ? null : c.name))(); });
        return sw;
      }));
    const r = colorBtn.getBoundingClientRect();
    pop.style.left = `${r.left}px`;
    pop.style.top = `${r.bottom + 4}px`;
    document.body.append(pop);
    const close = (e: Event) => { if (!pop.contains(e.target as Node)) { pop.remove(); window.removeEventListener("pointerdown", close, true); } };
    window.addEventListener("pointerdown", close, true);
    void v;
  });
  updaters.push((s) => {
    const m = schema.marks.color.isInSet(s.storedMarks ?? s.selection.$from.marks());
    colorBar.style.background = COLORS.find((c) => c.name === m?.attrs.name)?.css ?? "currentColor";
  });

  const M = schema.marks, N = schema.nodes;
  const align = (a: string, label: string, icon: Element) => btn(label, icon, run(setAlign(a)), (s) => {
    const cur = currentAlign(s);
    return { on: cur === a, off: cur === null };
  });
  const inTable = (s: EditorState) => isInTable(s);
  const tableGroup = h("span", { class: "v-tb-group v-tb-table", hidden: true },
    sep(),
    btn("Añadir fila debajo", "+ Fila", run(tableCmds.addRow)),
    btn("Añadir columna a la derecha", "+ Col", run(tableCmds.addCol)),
    btn("Quitar fila", "− Fila", run(tableCmds.delRow)),
    btn("Quitar columna", "− Col", run(tableCmds.delCol)),
    btn("Alineación de la columna (izquierda, centro, derecha)", "⇤⇥", run(tableCmds.cycleAlign)),
  );
  updaters.push((s) => {
    tableGroup.hidden = !inTable(s);
    const t = tableAround(s);
    const a = t ? String(t.node.attrs.cols)[t.col] : "";
    const cyc = tableGroup.lastElementChild as HTMLElement;
    if (cyc) cyc.textContent = a === "c" ? "Centro" : a === "r" ? "Derecha" : "Izquierda";
  });

  const undoBtn = btn(`Deshacer (${MOD}Z)`, icons.undo(), () => { act.undo(); view().focus(); }, () => ({ off: !act.canUndo() }));
  const redoBtn = btn(`Rehacer (${MOD}Y)`, icons.redo(), () => { act.redo(); view().focus(); }, () => ({ off: !act.canRedo() }));

  const dom = h("div", { class: "v-toolbar", role: "toolbar", "aria-label": "Formato" },
    undoBtn, redoBtn, sep(),
    style, sep(),
    btn(`Negrita (${MOD}B)`, h("b", { class: "v-tb-txt" }, "N"), run(toggle(M.bold)), (s) => ({ on: markActive(s, M.bold) })),
    btn(`Cursiva (${MOD}I)`, h("i", { class: "v-tb-txt" }, "C"), run(toggle(M.italic)), (s) => ({ on: markActive(s, M.italic) })),
    btn(`Subrayado (${MOD}U)`, h("u", { class: "v-tb-txt" }, "S"), run(toggle(M.underline)), (s) => ({ on: markActive(s, M.underline) })),
    colorBtn,
    btn(`Enlace (${MOD}K)`, icons.link(), () => act.link(), (s) => ({ on: markActive(s, M.link) })),
    sep(),
    align("left", "Alinear a la izquierda", icons.alignLeft()),
    align("center", "Centrar", icons.alignCenter()),
    align("justify", "Justificar", icons.alignJustify()),
    sep(),
    btn(`Lista con viñetas (${MOD}Mayús+8)`, icons.listBullet(), run(toggleList(N.bullet_list)), (s) => ({ on: listAround(s)?.node.type === N.bullet_list })),
    btn(`Lista numerada (${MOD}Mayús+7)`, icons.listOrdered(), run(toggleList(N.ordered_list)), (s) => ({ on: listAround(s)?.node.type === N.ordered_list })),
    btn("Desangrar (Mayús+Tab)", icons.outdent(), run(outdent), (s) => ({ off: !outdent(s) })),
    btn("Sangrar (Tab)", icons.indent(), run(indent), (s) => ({ off: !indent(s) })),
    sep(),
    btn("Imagen (también puedes pegarla o arrastrarla)", icons.image(), () => act.image()),
    btn("Tabla", icons.table(), () => act.table(), (s) => ({ off: inTable(s) })),
    btn("Fórmula", icons.sigma(), () => act.formula()),
    btn("Gráfica a partir de datos", icons.chart(), () => act.chart()),
    btn("Diagrama", icons.diagram(), () => act.diagram()),
    btn("Nota al pie", icons.footnote(), () => act.footnote()),
    btn(`Salto de página (${MOD}Enter)`, icons.pageBreak(), () => act.pageBreak()),
    btn(`Comentario (${MOD}Alt+M)`, icons.comment(), () => act.comment()),
    tableGroup,
    h("span", { class: "spacer" }),
    btn("Formato del documento: fuente, tamaño, márgenes, interlineado", h("span", { class: "v-tb-fmt" }, icons.format(), "Formato"), () => act.format()),
  );
  return { dom, update: (s) => updaters.forEach((u) => u(s)) };
}
