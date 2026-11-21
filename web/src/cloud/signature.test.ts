// Firma de lo que pintan las listas de la nube: solo se repintan si cambia.
import { test } from "node:test";
import assert from "node:assert/strict";
import { listsSignature, type ListsInput } from "./signature.ts";

const base = (): ListsInput => ({
  data: {
    settings: {
      destinations: [{ id: "d1", provider: "b2", label: "Backblaze B2", primary: true, kind: "s3", summary: "b", hint: "1234" }],
      mode: "manual", interval_min: 30, sync: false, device_id: "x", device_name: "PC", ignored: [], excluded: [],
    },
    error: null,
    status: { health: null, destinations: [{ id: "d1", ok: true, last_ok: 100, error: null }], projects: { tesis: { state: "up_to_date", skipped: [] } } },
    backed_up: [{ name: "tesis", id: "p1" }],
  },
  remotes: [],
  remotesError: "",
  names: ["tesis"],
  tested: [],
  now: 1_000_000,
});

test("misma_entrada_misma_firma", () => {
  assert.equal(listsSignature(base()), listsSignature(base()));
});

test("el_horario_no_cambia_la_firma_de_las_listas", () => {
  const a = base(), b = base();
  b.data.settings.mode = "save";
  b.data.settings.interval_min = 5;
  b.data.settings.sync = true;
  assert.equal(listsSignature(a), listsSignature(b));
});

test("cambia_con_el_estado_de_un_proyecto_o_un_destino", () => {
  const a = base();
  const b = base();
  b.data.status.projects.tesis = { state: "running", skipped: [] };
  assert.notEqual(listsSignature(a), listsSignature(b));
  const c = base();
  c.data.status.destinations[0].error = "No se pudo conectar";
  assert.notEqual(listsSignature(a), listsSignature(c));
  const d = base();
  d.data.settings.excluded = ["tesis"];
  assert.notEqual(listsSignature(a), listsSignature(d));
});

test("cambia_cada_minuto_por_los_textos_hace_N_min", () => {
  const a = base(), b = base(), c = base();
  b.now = a.now + 5_000;
  c.now = a.now + 61_000;
  assert.equal(listsSignature(a), listsSignature(b));
  assert.notEqual(listsSignature(a), listsSignature(c));
});

test("cambia_con_un_resultado_de_probar", () => {
  const a = base(), b = base();
  b.tested = [["d1", { ok: true, text: "Conexión correcta", at: 1 }]];
  assert.notEqual(listsSignature(a), listsSignature(b));
});

test("cambia_al_repetir_probar_con_el_mismo_resultado", () => {
  const a = base(), b = base();
  a.tested = [["d1", { ok: true, text: "Conexión correcta", at: 1_000_000 }]];
  b.tested = [["d1", { ok: true, text: "Conexión correcta", at: 1_004_000 }]];
  assert.notEqual(listsSignature(a), listsSignature(b));
});
