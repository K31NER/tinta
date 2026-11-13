// Esquema de ProseMirror del modo Visual: los nodos y marcas del subconjunto de
// LaTeX que entiende el analizador (parse.ts). Los nombres coinciden con los del
// JSON que produce, así que `schema.nodeFromJSON` lo convierte directamente.
import { Schema, type DOMOutputSpec, type MarkSpec, type Node as PMNode } from "prosemirror-model";
import { tableNodes } from "prosemirror-tables";
import { COLORS, MARK_ORDER, safeHref } from "./model.ts";

const alignStyle = (a: string) => (a === "center" ? "center" : a === "left" ? "left" : a === "right" ? "right" : "justify");

const tables = tableNodes({ tableGroup: "", cellContent: "inline*", cellAttributes: {} });

export const schema = new Schema({
  nodes: {
    doc: { content: "titleblock block+" },
    titleblock: {
      content: "doc_title doc_author doc_date",
      isolating: true,
      selectable: false,
      toDOM: () => ["header", { class: "v-titleblock" }, 0],
    },
    doc_title: { content: "inline*", marks: "_", defining: true, toDOM: () => ["div", { class: "v-doc-title" }, 0] },
    doc_author: { content: "inline*", marks: "_", defining: true, toDOM: () => ["div", { class: "v-doc-author" }, 0] },
    doc_date: { content: "inline*", marks: "_", defining: true, toDOM: () => ["div", { class: "v-doc-date" }, 0] },
    paragraph: {
      group: "block",
      content: "inline*",
      attrs: { align: { default: "justify" } },
      parseDOM: [{
        tag: "p",
        getAttrs: (d) => {
          const a = (d as HTMLElement).style.textAlign;
          return { align: a === "center" ? "center" : a === "left" || a === "start" ? "left" : a === "right" || a === "end" ? "right" : "justify" };
        },
      }],
      toDOM: (n) => ["p", n.attrs.align === "justify" ? {} : { style: `text-align:${alignStyle(n.attrs.align)}` }, 0],
    },
    heading: {
      group: "block",
      content: "inline*",
      defining: true,
      attrs: { level: { default: 1 }, numbered: { default: true }, label: { default: "" } },
      parseDOM: [1, 2, 3].map((level) => ({ tag: `h${level}`, attrs: { level } })).concat(
        [4, 5, 6].map((l) => ({ tag: `h${l}`, attrs: { level: 3 } }))),
      toDOM: (n) => [`h${n.attrs.level}`, { class: n.attrs.numbered ? "v-num" : "v-nonum" }, 0],
    },
    bullet_list: { group: "block", content: "list_item+", parseDOM: [{ tag: "ul" }], toDOM: () => ["ul", 0] },
    ordered_list: { group: "block", content: "list_item+", parseDOM: [{ tag: "ol" }], toDOM: () => ["ol", 0] },
    list_item: {
      content: "paragraph (paragraph | bullet_list | ordered_list)*",
      defining: true,
      parseDOM: [{ tag: "li" }],
      toDOM: () => ["li", 0],
    },
    blockquote: { group: "block", content: "paragraph+", defining: true, parseDOM: [{ tag: "blockquote" }], toDOM: () => ["blockquote", 0] },
    figure: {
      group: "block",
      content: "caption",
      isolating: true,
      draggable: true,
      attrs: {
        path: { default: "" }, kind: { default: "image" }, width: { default: 0.8 }, unit: { default: "linewidth" }, opts: { default: null },
        float: { default: true }, placement: { default: "h" }, centered: { default: true }, label: { default: "" }, captionAbove: { default: false },
      },
      toDOM: () => ["figure", { class: "v-figure" }, 0],
    },
    caption: { content: "inline*", marks: "_", toDOM: () => ["figcaption", 0] },
    tablefig: {
      group: "block",
      content: "table caption",
      isolating: true,
      attrs: { cols: { default: "" }, placement: { default: "h" }, centered: { default: true }, label: { default: "" }, captionAbove: { default: false } },
      toDOM: (n) => ["div", { class: `v-tablefig${n.attrs.captionAbove ? " cap-above" : ""}` }, 0],
    },
    ...tables,
    math_display: { group: "block", atom: true, attrs: { tex: { default: "" }, env: { default: "bracket" } }, toDOM: () => ["div", { class: "v-math-block" }] },
    page_break: { group: "block", atom: true, toDOM: () => ["div", { class: "v-pagebreak" }, ["span", "Salto de página"]] },
    toc: { group: "block", atom: true, toDOM: () => ["div", { class: "v-toc" }, ["span", "Índice"], ["small", "se genera al compilar"]] },
    note: { group: "block", atom: true, attrs: { line: { default: "" } }, toDOM: () => ["aside", { class: "v-note" }] },
    raw: { group: "block", atom: true, attrs: { tex: { default: "" } }, toDOM: (n) => ["pre", { class: "v-raw" }, n.attrs.tex] },
    text: { group: "inline" },
    softbreak: { inline: true, group: "inline", attrs: { ws: { default: "\n" } }, toDOM: () => ["span", { class: "v-sb" }, " "] },
    hard_break: {
      inline: true, group: "inline", selectable: false, attrs: { ws: { default: "\n" } },
      parseDOM: [{ tag: "br" }], toDOM: () => ["br"],
    },
    math_inline: { inline: true, group: "inline", atom: true, attrs: { tex: { default: "" }, delim: { default: "$" } }, toDOM: () => ["span", { class: "v-math" }] },
    footnote: { inline: true, group: "inline", atom: true, attrs: { text: { default: "" } }, toDOM: (n) => ["sup", { class: "v-fn", title: n.attrs.text }] },
    raw_inline: { inline: true, group: "inline", atom: true, attrs: { tex: { default: "" } }, toDOM: (n) => ["code", { class: "v-rawi" }, n.attrs.tex] },
  },
  // El orden de las marcas es el de anidado al escribir LaTeX (model.ts).
  marks: Object.fromEntries(MARK_ORDER.map((m) => [m, markSpec(m)])),
});

function markSpec(m: (typeof MARK_ORDER)[number]): MarkSpec {
  switch (m) {
    case "link": return {
      attrs: { href: {} }, inclusive: false,
      parseDOM: [{ tag: "a[href]", getAttrs: (d: HTMLElement | string) => {
        // Un enlace pegado que no se podría escribir en LaTeX se queda en texto normal.
        const href = (d as HTMLElement).getAttribute("href") ?? "";
        return safeHref(href) ? { href } : false;
      } }],
      toDOM: (mk): DOMOutputSpec => ["a", { href: mk.attrs.href, title: mk.attrs.href, target: "_blank", rel: "noopener noreferrer" }, 0],
    };
    case "color": return {
      attrs: { name: {} },
      toDOM: (mk): DOMOutputSpec => ["span", { style: `color:${COLORS.find((c) => c.name === mk.attrs.name)?.css ?? mk.attrs.name}` }, 0],
    };
    case "bold": return {
      parseDOM: [{ tag: "strong" }, { tag: "b", getAttrs: (d: HTMLElement | string) => ((d as HTMLElement).style.fontWeight !== "normal" && null) }, { style: "font-weight=bold" }, { style: "font-weight=700" }],
      toDOM: (): DOMOutputSpec => ["strong", 0],
    };
    case "italic": return {
      attrs: { cmd: { default: "textit" } },
      parseDOM: [{ tag: "i" }, { tag: "em" }, { style: "font-style=italic" }],
      toDOM: (): DOMOutputSpec => ["em", 0],
    };
    case "underline": return { parseDOM: [{ tag: "u" }, { style: "text-decoration=underline" }], toDOM: (): DOMOutputSpec => ["u", 0] };
    case "code": return { parseDOM: [{ tag: "code" }], toDOM: (): DOMOutputSpec => ["code", { class: "v-tt" }, 0] };
  }
}

/** Un nodo desde el JSON del analizador. Si no encaja en el esquema, queda como bloque LaTeX. */
export function nodeFrom(json: unknown, src: string | undefined): PMNode {
  try {
    const n = schema.nodeFromJSON(json);
    n.check();
    return n;
  } catch {
    return schema.nodes.raw.create({ tex: src ?? "" });
  }
}
