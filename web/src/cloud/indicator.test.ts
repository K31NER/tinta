// Indicador de la nube en el editor: qué estado se muestra para un proyecto.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { CloudOverview, CloudProjectStatus } from "../api.ts";
import { indicatorFor } from "./indicator.ts";

const overview = (projects: Record<string, CloudProjectStatus>, extra: { pending?: string[]; destinations?: number; excluded?: string[]; mode?: "save" | "interval" | "manual" } = {}): CloudOverview => ({
  settings: {
    destinations: Array.from({ length: extra.destinations ?? 1 }, (_, i) => ({ id: `d${i}`, provider: "b2", label: "B2", primary: i === 0, kind: "s3" as const, summary: "", hint: "" })),
    mode: extra.mode ?? "save", interval_min: 15, sync: true, device_id: "x", device_name: "PC", ignored: [], excluded: extra.excluded ?? [],
  },
  error: null,
  status: { health: null, destinations: [], projects, pending: extra.pending ?? [] },
  backed_up: [],
});

test("sin_destinos_o_excluido_no_hay_indicador", () => {
  assert.equal(indicatorFor(overview({}, { destinations: 0 }), "tesis"), null);
  assert.equal(indicatorFor(overview({}, { excluded: ["tesis"] }), "tesis"), null);
});

test("cada_estado_del_proyecto", () => {
  const s = (st: CloudProjectStatus, extra = {}) => indicatorFor(overview({ tesis: st }, extra), "tesis")?.state;
  assert.equal(s({ state: "up_to_date" }), "ok");
  assert.equal(s({ state: "uploaded", files: 2 }), "ok");
  assert.equal(s({ state: "pulled", files: 1 }), "ok");
  assert.equal(s({ state: "running" }), "busy");
  assert.equal(s({ state: "error", message: "sin red" }), "error");
  assert.equal(s({ state: "deleted_elsewhere", moved_to_trash: false, by: "Celular" }), "error");
  assert.equal(s({ state: "conflict", files: ["main.tex"] }), "conflict");
  // Guardado que espera la pausa para subir.
  assert.equal(s({ state: "up_to_date" }, { pending: ["tesis"] }), "pending");
  // El conflicto manda sobre todo lo demás.
  assert.equal(s({ state: "conflict", files: ["main.tex"] }, { pending: ["tesis"] }), "conflict");
  // Sin estado todavía: pendiente.
  assert.equal(indicatorFor(overview({}), "tesis")?.state, "pending");
});

test("la_etiqueta_lleva_el_mensaje_de_error", () => {
  const i = indicatorFor(overview({ tesis: { state: "error", message: "sin red" } }), "tesis");
  assert.match(i!.label, /sin red/);
});

test("conflicto_con_error_al_aplicar_sigue_siendo_conflicto", () => {
  const i = indicatorFor(overview({ tesis: { state: "conflict", files: ["main.tex"], message: "sin red" } }), "tesis");
  assert.equal(i?.state, "conflict");
  assert.match(i!.label, /sin red/);
});
