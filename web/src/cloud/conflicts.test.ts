// Vista de conflictos: cuándo se puede aplicar, números de línea de cada bloque y qué se manda.
import { test } from "node:test";
import assert from "node:assert/strict";
import { blockLines, readyToApply, resolutionsOf, shownLine, type FileConflict, type Pick } from "./picks.ts";

const texto = (path: string, bloques: number): FileConflict => ({
  kind: "text", path, remote_device: "Celular", remote_time: 0,
  chunks: [
    { Same: ["a\n"] },
    ...Array.from({ length: bloques }, (_, i) => [
      { Conflict: { local: [`L${i}\n`], remote: [`R${i}\n`], base: [`B${i}\n`] } },
      { Same: ["x\n"] },
    ]).flat(),
  ],
});
const ref = { sha256: "a".repeat(64), size: 10 };
const binario = (path: string): FileConflict =>
  ({ kind: "binary", path, local: ref, remote: { ...ref, sha256: "b".repeat(64) }, remote_device: "Celular", remote_time: 0 });

test("readyToApply_exige_todos_los_bloques", () => {
  const cs = [texto("main.tex", 2), texto("cap.tex", 1)];
  const picks = new Map<string, (Pick | null)[]>([["main.tex", ["local", null]], ["cap.tex", ["both"]]]);
  assert.equal(readyToApply(cs, picks, new Map()), false);
  picks.set("main.tex", ["local", "remote"]);
  assert.equal(readyToApply(cs, picks, new Map()), true);
  // Un archivo sin elección ninguna, o con menos elecciones que bloques.
  picks.delete("cap.tex");
  assert.equal(readyToApply(cs, picks, new Map()), false);
  picks.set("cap.tex", []);
  assert.equal(readyToApply(cs, picks, new Map()), false);
});

test("readyToApply_binario_sin_elegir_es_false", () => {
  const cs = [texto("main.tex", 1), binario("figura1.png")];
  const picks = new Map<string, (Pick | null)[]>([["main.tex", ["remote"]]]);
  const bins = new Map<string, Pick | null>();
  assert.equal(readyToApply(cs, picks, bins), false);
  bins.set("figura1.png", null);
  assert.equal(readyToApply(cs, picks, bins), false);
  bins.set("figura1.png", "remote");
  assert.equal(readyToApply(cs, picks, bins), true);
});

test("readyToApply_sin_conflictos_es_true", () => {
  assert.equal(readyToApply([], new Map(), new Map()), true);
});

test("lineas_de_cada_bloque_en_el_archivo_de_este_equipo", () => {
  const c: FileConflict = {
    kind: "text", path: "main.tex", remote_device: "", remote_time: 0,
    chunks: [
      { Same: ["1\n", "2\n"] },
      { Conflict: { local: ["3\n", "4\n", "5\n"], remote: ["R\n"], base: [] } },
      { Same: ["6\n"] },
      { Conflict: { local: [], remote: ["nueva\n"], base: [] } },
      { Same: ["7\n"] },
      { Conflict: { local: ["8\n"], remote: [], base: [] } },
    ],
  };
  assert.deepEqual(blockLines(c.kind === "text" ? c.chunks : []), [
    { start: 3, end: 5 },
    { start: 7, end: 6 }, // vacío aquí: va entre la 6 y la 7
    { start: 8, end: 8 },
  ]);
});

test("se_manda_solo_la_eleccion_nunca_el_texto", () => {
  const cs = [texto("main.tex", 2), binario("figura1.png")];
  const picks = new Map<string, (Pick | null)[]>([["main.tex", ["both", "local"]]]);
  const bins = new Map<string, Pick | null>([["figura1.png", "remote"]]);
  assert.deepEqual(resolutionsOf(cs, picks, bins), [
    { path: "main.tex", picks: ["both", "local"] },
    { path: "figura1.png", binary: "remote" },
  ]);
});

test("las_lineas_se_muestran_sin_su_terminador", () => {
  assert.equal(shownLine("hola\r\n"), "hola");
  assert.equal(shownLine("hola\n"), "hola");
  assert.equal(shownLine("sin salto"), "sin salto");
  assert.equal(shownLine("\n"), "");
});
