import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULT_FORMAT, FONTS, managedPreamble, readFormat, sheetVars, writeFormat } from "./preamble.ts";
import type { Formato } from "./preamble.ts";

const COLA = "\\usepackage{tikz}\n\n\\begin{document}\nHola\n\\end{document}\n";

test("ida y vuelta para todas las combinaciones", () => {
  const base = managedPreamble(DEFAULT_FORMAT) + COLA;
  for (const size of [10, 11, 12] as const)
    for (const font of FONTS.map((x) => x.id))
      for (const margin of ["normal", "estrecho", "ancho"] as const)
        for (const spacing of ["1", "1.5", "2"] as const)
          for (const paper of ["a4", "carta"] as const) {
            const f: Formato = { size, font, margin, spacing, paper };
            assert.deepEqual(readFormat(writeFormat(base, f)), f);
            assert.deepEqual(readFormat(managedPreamble(f)), f);
          }
});

test("writeFormat conserva lo que sigue a «% !TINTA fin»", () => {
  const base = managedPreamble(DEFAULT_FORMAT) + COLA;
  const out = writeFormat(base, { ...DEFAULT_FORMAT, font: "termes", spacing: "2" });
  assert.ok(out.endsWith(COLA));
  assert.ok(out.includes("\\setmainfont{texgyretermes}"));
  assert.ok(out.includes("\\doublespacing"));
});

test("sin marcas devuelve null y writeFormat no cambia nada", () => {
  const sin = "\\documentclass{article}\n\\usepackage{tikz}\n\\begin{document}\n\\end{document}\n";
  assert.equal(readFormat(sin), null);
  assert.equal(writeFormat(sin, DEFAULT_FORMAT), sin);
  assert.equal(readFormat("% !TINTA preámbulo\n\\documentclass{article}\n% !TINTA fin\n"), null);
});

test("managedPreamble por defecto", () => {
  const p = managedPreamble(DEFAULT_FORMAT);
  assert.ok(p.startsWith("% !TINTA modo=visual\n"));
  assert.ok(p.endsWith("% !TINTA fin\n"));
  assert.ok(!p.includes("fontspec"));
});

test("sheetVars", () => {
  const v = sheetVars({ ...DEFAULT_FORMAT, paper: "carta", margin: "ancho", spacing: "2", size: 12 });
  assert.equal(v["--sheet-width"], "816px");
  assert.equal(v["--sheet-pad"], "113px");
  assert.equal(v["--sheet-size"], "16.00px");
  assert.equal(v["--sheet-leading"], "2.0");
});
