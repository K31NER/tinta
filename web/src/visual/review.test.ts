// Hallazgos de la revisión final: LaTeX generado que cambiaría el PDF o no compilaría.
import { test } from "node:test";
import assert from "node:assert/strict";
import { analizar, parseBlock } from "./parse.ts";
import { genBlock } from "./serialize.ts";
import { safeHref } from "./model.ts";
import type { JNode } from "./model.ts";

const B = "\\";
const t = (text: string, marks?: JNode["marks"]): JNode => (marks ? { type: "text", text, marks } : { type: "text", text });
const p = (...content: JNode[]): JNode => ({ type: "paragraph", attrs: { align: "justify" }, content });
/** Vuelve a generar un bloque como si se hubiera editado (sin su texto original). */
const regen = (src: string) => genBlock(parseBlock(src));

test("tras un comando con nombre, el espacio no se lo come TeX", () => {
  assert.equal(regen(`${B}LaTeX{} es genial`), `${B}LaTeX{} es genial`);
  assert.equal(regen(`Hola ${B}today{} amigos`), `Hola ${B}today{} amigos`);
});

test("un texto que empieza por [ o * no se toma como argumento opcional", () => {
  const list: JNode = { type: "bullet_list", content: [{ type: "list_item", content: [p(t("[1] Pérez"))] }] };
  assert.ok(genBlock(list).includes(`${B}item {}[1] Pérez`), genBlock(list));
  const cell = (s: string): JNode => ({ type: "table_cell", attrs: {}, content: [t(s)] });
  const table: JNode = { type: "tablefig", attrs: { cols: "ll", placement: "h", centered: true, label: "", captionAbove: false }, content: [
    { type: "table", content: [{ type: "table_row", content: [cell("[a]"), cell("b")] }, { type: "table_row", content: [cell("*c"), cell("d")] }] },
    { type: "caption", content: [] },
  ] };
  const g = genBlock(table);
  assert.ok(g.includes("    {}[a] & b"), g);
  assert.ok(g.includes("    {}*c & d"), g);
  const hb = genBlock(p(t("a"), { type: "hard_break", attrs: { ws: "\n" } }, t("[b]")));
  assert.equal(hb, `a${B}${B}\n{}[b]`);
  // Y se leen igual que antes.
  assert.equal(parseBlock(hb).content?.at(-1)?.text, "[b]");
});

test("un \\maketitle suelto (título en el preámbulo) no se toma como bloque de título", () => {
  const doc = analizar(`${B}documentclass{article}\n${B}title{X}\n${B}author{Ana}\n${B}begin{document}\n\n${B}maketitle\n\nHola.\n\n${B}end{document}\n`);
  assert.equal(doc.blocks.find((b) => b.src === `${B}maketitle`)?.node.type, "raw");
});

test("enlaces: % y # se escapan, y lo que la validación rechazaría no se acepta", () => {
  const g = genBlock(p(t("España", [{ type: "link", attrs: { href: "https://es.wikipedia.org/wiki/Espa%C3%B1a#Historia" } }])));
  assert.equal(g, `${B}href{https://es.wikipedia.org/wiki/Espa${B}%C3${B}%B1a${B}#Historia}{España}`);
  const back = parseBlock(g).content?.[0];
  assert.equal(back?.marks?.[0]?.attrs?.href, "https://es.wikipedia.org/wiki/Espa%C3%B1a#Historia");
  assert.equal(safeHref("https://a.b/?next=/home"), false);
  assert.equal(safeHref("https://a.b/x/../y"), false);
  assert.equal(safeHref("javascript:alert(1)"), false);
  assert.equal(safeHref("https://ejemplo.org/a_b?x=1"), true);
  assert.equal(safeHref("mailto:ana@ejemplo.org"), true);
  // Un \href con esquema raro queda como LaTeX, no como enlace.
  assert.equal(parseBlock(`${B}href{javascript:x}{y}`).content?.[0]?.type, "raw_inline");
});
