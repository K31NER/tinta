// Bloques de texto a partir de los ítems que da pdf.js (coordenadas PDF: y hacia arriba).
import { test } from "node:test";
import assert from "node:assert/strict";
import { blocksFromItems, isMostlySymbols, referencesStart, type TextItemLike } from "./extract.ts";

/** Ítem en (x, y) de línea base con tamaño `size`; ancho aproximado. */
function it(str: string, x: number, y: number, size = 10, fontName = "f1"): TextItemLike {
  return { str, transform: [size, 0, 0, size, x, y], width: str.length * size * 0.5, height: size, fontName };
}

test("líneas contiguas del mismo margen forman un párrafo", () => {
  const b = blocksFromItems(1, [it("Recurrent neural networks have been", 72, 700), it("firmly established as state of the art.", 72, 688)]);
  assert.equal(b.length, 1);
  assert.equal(b[0].text, "Recurrent neural networks have been firmly established as state of the art.");
  assert.equal(b[0].page, 1);
  assert.equal(b[0].translate, true);
  assert.equal(b[0].size, 10);
  // La caja cubre las dos líneas.
  assert.ok(b[0].y < 688 && b[0].y + b[0].h > 700 + 5, JSON.stringify(b[0]));
  assert.ok(b[0].x <= 72 && b[0].w > 150);
});

test("varios ítems en la misma línea se unen con espacio", () => {
  const b = blocksFromItems(1, [it("The", 72, 700), it("Transformer", 92, 700)]);
  assert.equal(b[0].text, "The Transformer");
});

test("une palabras cortadas con guion al final de línea", () => {
  const b = blocksFromItems(1, [it("dominant sequence transduc-", 72, 700), it("tion models are based", 72, 688)]);
  assert.equal(b[0].text, "dominant sequence transduction models are based");
});

test("un salto vertical grande separa párrafos", () => {
  const b = blocksFromItems(1, [it("First paragraph line one", 72, 700), it("line two.", 72, 688), it("Second paragraph.", 72, 664)]);
  assert.deepEqual(b.map((x) => x.text), ["First paragraph line one line two.", "Second paragraph."]);
});

test("dos columnas no se mezclan", () => {
  const b = blocksFromItems(1, [
    it("Left column first line", 72, 700),
    it("left column second line", 72, 688),
    it("Right column first line", 320, 700),
    it("right column second line", 320, 688),
  ]);
  assert.deepEqual(b.map((x) => x.text), ["Left column first line left column second line", "Right column first line right column second line"]);
});

test("un símbolo que llega fuera de orden no parte el párrafo (√ del paper real)", () => {
  const b = blocksFromItems(4, [
    it("We call our particular attention. The input consists of", 107.5, 414.7),
    it("queries and keys of dimension", 108, 403.8),
    it("d", 231.7, 403.8),
    it("k", 236.8, 402.3, 7),
    it(", and values of dimension", 241.7, 403.8),
    it(". We compute the dot products of the", 356.2, 403.8),
    it("√", 250, 400.6),
    it("query with all keys, divide each by", 108, 392.9),
  ]);
  assert.equal(b.length, 1, JSON.stringify(b.map((x) => x.text)));
  assert.ok(b[0].text.startsWith("We call our particular attention."));
  assert.ok(b[0].text.endsWith("divide each by"));
});

test("un cambio de tamaño separa el título del texto", () => {
  const b = blocksFromItems(1, [it("Attention Is All You Need", 150, 720, 17), it("The dominant sequence models", 72, 700)]);
  assert.equal(b.length, 2);
  assert.equal(b[0].size, 17);
});

test("las referencias y lo que sigue no se traducen", () => {
  const b = blocksFromItems(9, [
    it("We thank the reviewers.", 72, 700),
    it("References", 72, 670, 12),
    it("[1] Jimmy Lei Ba, Jamie Ryan Kiros, and Geoffrey Hinton.", 72, 650),
  ]);
  assert.equal(referencesStart(b), 1);
  assert.deepEqual(b.map((x) => x.translate), [true, false, false]);
});

test("las fórmulas no se traducen", () => {
  const b = blocksFromItems(1, [it("Attention(Q, K, V ) = softmax(QKT √dk )V (1)", 150, 500)]);
  assert.equal(b[0].translate, false);
  assert.ok(isMostlySymbols("28.4 41.8 2.3 · 1019"));
  assert.ok(!isMostlySymbols("3.2 Attention"));
  assert.ok(!isMostlySymbols("Recurrent models typically factor computation along the symbol positions."));
});

test("una página sin texto no da bloques", () => {
  assert.deepEqual(blocksFromItems(1, []), []);
  assert.deepEqual(blocksFromItems(1, [it("   ", 72, 700)]), []);
});

test("los ids son únicos y estables", () => {
  const items = [it("Uno.", 72, 700), it("Dos.", 72, 650)];
  const a = blocksFromItems(3, items).map((x) => x.id);
  assert.deepEqual(a, blocksFromItems(3, items).map((x) => x.id));
  assert.equal(new Set(a).size, 2);
  assert.ok(a.every((id) => id.startsWith("p3-")));
});

test("marca la fuente sin serifa", () => {
  const b = blocksFromItems(1, [it("Sans text here", 72, 700, 10, "fs")], new Set(["fs"]));
  assert.equal(b[0].sans, true);
});

test("trozos de fórmula sin palabras no se traducen (QKT / dk)", () => {
  const b = blocksFromItems(4, [it("QKT", 330, 300), it("dk", 335, 290)]);
  assert.ok(b.every((x) => !x.translate), JSON.stringify(b));
  assert.equal(blocksFromItems(1, [it("Abstract", 284, 394, 12)])[0].translate, true);
});
