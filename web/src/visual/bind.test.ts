// Enlace hoja ↔ Y.Text: lo que escribe la hoja no pisa lo que otros escriben a la vez.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as Y from "yjs";
import { EditorState, type Transaction } from "prosemirror-state";
import { Binding, diffRange, mapPos, type Op } from "./bind.ts";

// En Node no hay fotogramas: el análisis queda pendiente hasta llamar a pull().
const g = globalThis as unknown as Record<string, unknown>;
g.window = globalThis;
g.requestAnimationFrame = () => 1;
g.cancelAnimationFrame = () => {};

const DOC = [
  "\\documentclass{article}",
  "\\begin{document}",
  "",
  "Primer párrafo.",
  "",
  "Segundo párrafo.",
  "",
  "Tercer párrafo.",
  "",
  "\\end{document}",
  "",
].join("\n");

/** Dos réplicas sincronizadas: `a` con la hoja, `b` como otro usuario en modo Código. */
function setup(text = DOC) {
  const da = new Y.Doc(), db = new Y.Doc();
  da.on("update", (u: Uint8Array, origin: unknown) => { if (origin !== "net") Y.applyUpdate(db, u, "net"); });
  db.on("update", (u: Uint8Array, origin: unknown) => { if (origin !== "net") Y.applyUpdate(da, u, "net"); });
  da.getText("t").insert(0, text);
  const bind = new Binding(da.getText("t"));
  const view = {
    state: EditorState.create({ doc: bind.initialDoc() }),
    composing: false,
    dispatch(tr: Transaction) { this.state = this.state.apply(tr); },
  };
  bind.attach(view);
  /** La hoja escribe `s` al final del párrafo que empieza por `start`. */
  const typeSheet = (start: string, s: string) => {
    let at = -1;
    view.state.doc.forEach((c, off) => { if (at < 0 && c.textContent.startsWith(start)) at = off + c.nodeSize - 1; });
    view.dispatch(view.state.tr.insertText(s, at));
    bind.write(view.state.doc);
  };
  /** El otro usuario escribe `s` justo detrás de `after`. */
  const typeRemote = (after: string, s: string) => {
    const t = db.getText("t");
    t.insert(t.toString().indexOf(after) + after.length, s);
  };
  return { a: da.getText("t"), b: db.getText("t"), bind, view, typeSheet, typeRemote };
}

test("mapPos y diffRange", () => {
  const ins: Op = { pos: 5, del: 0, ins: 3 };
  assert.equal(mapPos(ins, 4, true), 4);
  assert.equal(mapPos(ins, 5, false), 5);
  assert.equal(mapPos(ins, 5, true), 8);
  assert.equal(mapPos(ins, 9, false), 12);
  const del: Op = { pos: 5, del: 4, ins: 0 };
  assert.equal(mapPos(del, 7, false), 5);
  assert.equal(mapPos(del, 9, true), 5);
  assert.equal(mapPos(del, 10, true), 6);
  assert.deepEqual(diffRange("hola mundo", "hola gran mundo"), { pos: 5, del: 0, ins: 5 });
  assert.deepEqual(diffRange("a😀b", "a😃b"), { pos: 1, del: 2, ins: 2 });
});

test("la hoja escribe mientras llega un cambio ajeno aún sin analizar", () => {
  const { a, b, bind, typeSheet, typeRemote } = setup();
  typeRemote("Segundo párrafo.", " B1");
  typeSheet("Primer", " A1");
  typeRemote("Segundo párrafo. B1", " B2");
  typeSheet("Primer", " A2");
  assert.equal(a.toString(), b.toString());
  assert.ok(a.toString().includes("Primer párrafo. A1 A2\n"), a.toString());
  assert.ok(a.toString().includes("Segundo párrafo. B1 B2\n"), a.toString());
  bind.pull();
  typeSheet("Segundo", " A3");
  assert.ok(a.toString().includes("Segundo párrafo. B1 B2 A3\n"), a.toString());
});

test("espacio final de la hoja: no se pierde cuando llega un cambio ajeno", () => {
  const { a, bind, view, typeSheet, typeRemote } = setup();
  typeSheet("Primer", " a0 ");
  typeRemote("Tercer párrafo.", " B");
  bind.pull();
  typeSheet("Primer", "a1");
  assert.ok(a.toString().includes("Primer párrafo. a0 a1"), a.toString());
  let first = "";
  view.state.doc.forEach((c) => { if (!first && c.textContent.startsWith("Primer")) first = c.textContent; });
  assert.equal(first, "Primer párrafo. a0 a1");
});

test("dos personas teclean espacio y letra al final del mismo párrafo: no se pierde ningún espacio", () => {
  const { a, b, bind, view, typeSheet } = setup();
  typeSheet("Primer", " ");
  const t = b;
  t.insert(t.toString().indexOf("Primer párrafo. ") + "Primer párrafo. ".length, " ");
  bind.pull();
  let first = "";
  view.state.doc.forEach((c) => { if (!first && c.textContent.startsWith("Primer")) first = c.textContent; });
  assert.equal(first, "Primer párrafo.  ");
  typeSheet("Primer", "A");
  t.insert(t.toString().indexOf("Primer párrafo.") + "Primer párrafo.  A".length, "B");
  bind.pull();
  assert.equal(a.toString(), b.toString());
  assert.ok(/Primer párrafo\. {2}(AB|BA)\n/.test(a.toString()), JSON.stringify(a.toString().split("\n")[3]));
});

test("al azar: hoja y otro usuario a la vez, sin análisis entre medias, nada se pierde", () => {
  let seed = 7;
  const rnd = (n: number) => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed % n; };
  for (let round = 0; round < 200; round++) {
    const { a, b, bind, typeSheet, typeRemote } = setup();
    const mine: string[] = [], theirs: string[] = [];
    const paras = ["Primer", "Segundo", "Tercer"];
    const tails: Record<string, string> = { Primer: "Primer párrafo.", Segundo: "Segundo párrafo.", Tercer: "Tercer párrafo." };
    for (let step = 0; step < 12; step++) {
      const p = paras[rnd(3)];
      if (rnd(2)) {
        const w = ` a${round}x${step}`;
        typeSheet(p, w);
        mine.push(w);
        tails[p] += w;
      } else {
        const w = ` b${round}x${step}`;
        typeRemote(tails[p], w);
        theirs.push(w);
        tails[p] += w;
      }
      if (rnd(4) === 0) bind.pull();
    }
    assert.equal(a.toString(), b.toString());
    for (const w of [...mine, ...theirs]) assert.ok(a.toString().includes(w + " ") || a.toString().includes(w + "\n"), `ronda ${round}: falta ${w}\n${a.toString()}`);
    bind.pull();
    bind.destroy();
  }
});

test("editar un bloque conserva su separador original (párrafo pegado a una fórmula)", () => {
  const B = String.fromCharCode(92);
  const text = [`${B}documentclass{article}`, `${B}begin{document}`, "", "Texto antes.", `${B}[`, "x^2", `${B}]`, "donde x es algo.", "", `${B}end{document}`, ""].join("\n");
  const { a, typeSheet } = setup(text);
  typeSheet("Texto", " Más.");
  assert.ok(a.toString().includes(`Texto antes. Más.\n${B}[\nx^2\n${B}]\ndonde`), JSON.stringify(a.toString()));
});

test("un párrafo que empieza por espacio no se reemplaza bajo el cursor al llegar un cambio ajeno", () => {
  const { a, bind, view, typeRemote } = setup();
  let at = -1;
  view.state.doc.forEach((c, off) => { if (at < 0 && c.textContent.startsWith("Segundo")) at = off + 1; });
  view.dispatch(view.state.tr.insertText(" ", at));
  bind.write(view.state.doc);
  const before = view.state.doc.childCount;
  let node = null as unknown;
  view.state.doc.forEach((c) => { if (c.textContent === " Segundo párrafo.") node = c; });
  typeRemote("Tercer párrafo.", " B");
  bind.pull();
  let kept = false;
  view.state.doc.forEach((c) => { if (c === node) kept = true; });
  assert.ok(kept, "el párrafo con espacio inicial se reemplazó");
  assert.equal(view.state.doc.childCount, before);
  assert.ok(a.toString().includes("\n Segundo párrafo.\n"), JSON.stringify(a.toString()));
});

test("restaurar una versión desde la hoja se deshace con su propio Ctrl+Z", () => {
  const { a, bind, view, typeSheet } = setup();
  typeSheet("Primer", " escrito");
  const old = a.toString().replace(" escrito", "").replace("Tercer párrafo.", "Tercero cambiado.");
  const before = a.toString();
  bind.replaceAll(old);
  assert.equal(a.toString(), old);
  let seen = false;
  view.state.doc.forEach((c) => { if (c.textContent === "Tercero cambiado.") seen = true; });
  assert.ok(seen, "la hoja no muestra la versión restaurada");
  bind.undo.undo();
  assert.equal(a.toString(), before);
});
