// PDF traducido: el texto en español va en la caja de cada bloque; el inglés se borra.
import { test } from "node:test";
import assert from "node:assert/strict";
import { PDFDocument, StandardFonts } from "pdf-lib";
import { composeTranslated, fitText, stripTextIn } from "./compose.ts";
import type { Block } from "./extract.ts";

const measure = (s: string, size: number) => s.length * size * 0.5;

test("fitText parte en líneas que caben en el ancho", () => {
  const r = fitText("uno dos tres cuatro cinco seis", 50, 100, 10, measure)!;
  assert.equal(r.size, 10);
  assert.ok(r.lines.length > 1);
  assert.ok(r.lines.every((l) => measure(l, r.size) <= 50), JSON.stringify(r));
  assert.equal(r.lines.join(" "), "uno dos tres cuatro cinco seis");
});

test("fitText baja el tamaño de medio en medio punto si no cabe", () => {
  const r = fitText("uno dos tres cuatro cinco seis", 50, 30, 10, measure)!;
  assert.ok(r.size < 10 && r.size >= 5);
  assert.equal(r.size * 2, Math.round(r.size * 2));
  assert.equal(fitText("uno dos tres cuatro cinco seis", 50, 30, r.size + 0.5, measure)?.size, r.size);
});

test("fitText devuelve null si ni a 5 pt cabe", () => {
  assert.equal(fitText("palabra ".repeat(200), 50, 12, 10, measure), null);
});

const enc = (s: string) => new TextEncoder().encode(s);
const dec = (b: Uint8Array) => new TextDecoder().decode(b);

test("stripTextIn borra solo el texto que cae en las cajas", () => {
  const src = "BT /F1 12 Tf 72 700 Td (Hello world) Tj ET\nq 1 0 0 1 0 -100 cm BT 72 700 Td [(Kee) 20 (p)] TJ ET Q\nBT 72 650 Td (Bye) Tj ET";
  const out = dec(stripTextIn(enc(src), [{ x: 70, y: 645, w: 100, h: 70 }]));
  assert.ok(!out.includes("Hello") && !out.includes("Bye"), out);
  // «Keep» está en y = 600 por el cm: fuera de la caja.
  assert.ok(out.includes("(Kee) 20 (p)"), out);
  assert.ok(out.includes("Td") && out.includes("BT") && out.includes("ET"));
});

test("stripTextIn respeta cadenas con paréntesis, Tm, T* y comillas", () => {
  const src = "BT 12 TL 1 0 0 1 72 700 Tm (a \\) b (c)) Tj T* (second) Tj (third) ' ET";
  const out = dec(stripTextIn(enc(src), [{ x: 70, y: 670, w: 100, h: 40 }]));
  assert.ok(!out.includes("second") && !out.includes("third") && !out.includes("c)"), out);
  // La comilla también baja de línea: se cambia por T*.
  assert.equal((out.match(/T\*/g) ?? []).length, 2, out);
});

async function onePage(text: string): Promise<ArrayBuffer> {
  const doc = await PDFDocument.create();
  const page = doc.addPage([612, 792]);
  const font = await doc.embedFont(StandardFonts.TimesRoman);
  page.drawText(text, { x: 72, y: 700, size: 12, font });
  page.drawText("Untouched footer", { x: 72, y: 100, size: 12, font });
  const bytes = await doc.save();
  return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
}

function block(id: string, text: string, y = 697): Block {
  return { id, page: 1, x: 72, y, w: 300, h: 16, size: 12, text, translate: true, sans: false };
}

async function textOf(pdf: Uint8Array): Promise<{ pages: number; text: string }> {
  const pdfjs = await import("pdfjs-dist/legacy/build/pdf.mjs");
  const doc = await pdfjs.getDocument({ data: pdf.slice(), verbosity: 0 }).promise;
  const page = await doc.getPage(1);
  const c = await page.getTextContent();
  return { pages: doc.numPages, text: c.items.map((i) => ("str" in i ? i.str : "")).join(" ") };
}

test("composeTranslated escribe la traducción y quita el inglés", async () => {
  const out = await composeTranslated(await onePage("The cat sat on the mat."), [block("b1", "The cat sat on the mat.")], { b1: "Hola mundo" });
  const r = await textOf(out);
  assert.equal(r.pages, 1);
  assert.ok(r.text.includes("Hola mundo"), r.text);
  assert.ok(!r.text.includes("cat"), r.text);
  assert.ok(r.text.includes("Untouched footer"), r.text);
});

test("un bloque sin traducción conserva el original", async () => {
  const out = await composeTranslated(await onePage("The cat sat on the mat."), [block("b1", "The cat sat on the mat.")], { b1: null });
  assert.ok((await textOf(out)).text.includes("The cat sat on the mat."));
});

test("un carácter que la fuente no tiene deja el bloque como el original", async () => {
  const out = await composeTranslated(await onePage("Sum of all terms."), [block("b1", "Sum of all terms.")], { b1: "Suma ∑ de términos" });
  const t = (await textOf(out)).text;
  assert.ok(t.includes("Sum of all terms.") && !t.includes("Suma"), t);
});

test("si dos cajas se pisan, la segunda se queda como el original", async () => {
  const doc = await PDFDocument.create();
  const page = doc.addPage([612, 792]);
  const font = await doc.embedFont(StandardFonts.TimesRoman);
  page.drawText("First block text.", { x: 72, y: 700, size: 12, font });
  page.drawText("Second block text.", { x: 72, y: 690, size: 12, font });
  const bytes = await doc.save();
  const a = { ...block("a", "First block text.", 697) };
  const b = { ...block("b", "Second block text.", 687) };
  const out = await composeTranslated(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer, [a, b], { a: "Primer bloque.", b: "Segundo bloque." });
  const t = (await textOf(out)).text;
  assert.ok(t.includes("Primer bloque."), t);
  assert.ok(!t.includes("Segundo bloque."), t);
});
