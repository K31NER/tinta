// Estado de la nube tal como se ve en el teléfono.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { CloudOverview, CloudProjectStatus } from "../api.ts";
import { agoLabel, isSyncing, lastSync, lastSyncLabel, filterNames, isOrphan, projectLine, projectNames } from "./status.ts";

const overview = (projects: Record<string, CloudProjectStatus>, extra: { last?: (number | null)[]; destinations?: number; running?: boolean } = {}): CloudOverview => ({
  settings: {
    destinations: Array.from({ length: extra.destinations ?? 1 }, (_, i) => ({ id: `d${i}`, provider: "b2", label: "B2", primary: i === 0, kind: "s3" as const, summary: "", hint: "" })),
    mode: "interval", interval_min: 15, sync: true, device_id: "x", device_name: "Teléfono", ignored: [], excluded: [],
  },
  error: null,
  status: {
    health: null,
    destinations: (extra.last ?? []).map((t, i) => ({ id: `d${i}`, ok: true, last_ok: t, error: null })),
    projects,
    ...(extra.running ? { running: true } : {}),
  },
  backed_up: [],
});

test("hace_cuanto", () => {
  const now = 1_000_000;
  assert.equal(agoLabel(now - 10, now), "hace un momento");
  assert.equal(agoLabel(now + 30, now), "hace un momento");
  assert.equal(agoLabel(now - 60, now), "hace 1 min");
  assert.equal(agoLabel(now - 59 * 60, now), "hace 59 min");
  assert.equal(agoLabel(now - 60 * 60, now), "hace 1 h");
  assert.equal(agoLabel(now - 23 * 3600, now), "hace 23 h");
  assert.equal(agoLabel(now - 24 * 3600, now), "ayer");
  assert.equal(agoLabel(now - 3 * 86400, now), "hace 3 días");
});

test("ultima_sincronizacion", () => {
  assert.equal(lastSync(overview({}, { last: [] })), null);
  assert.equal(lastSync(overview({}, { last: [null, 50, 70] })), 70);
  const now = 10_000;
  assert.equal(lastSyncLabel(overview({}, { last: [now - 300] }), now), "Última sincronización hace 5 min");
  assert.equal(lastSyncLabel(overview({}, { last: [] }), now), "Aún no se ha sincronizado");
  assert.equal(lastSyncLabel(null, now), "");
});

test("sincronizando", () => {
  assert.equal(isSyncing(null), false);
  assert.equal(isSyncing(overview({ a: { state: "up_to_date" } })), false);
  assert.equal(isSyncing(overview({ a: { state: "up_to_date" }, b: { state: "running" } })), true);
  assert.equal(isSyncing(overview({}, { running: true })), true);
});

test("linea_de_cada_proyecto", () => {
  assert.deepEqual(projectLine(undefined), { text: "En este teléfono", tone: "muted", notices: [] });
  assert.equal(projectLine({ state: "running" }).tone, "busy");
  assert.deepEqual(projectLine({ state: "up_to_date" }), { text: "Al día", tone: "ok", notices: [] });
  assert.equal(projectLine({ state: "pulled", files: 3 }).text, "Al día · 3 archivos traídos de la nube");
  assert.equal(projectLine({ state: "pulled", files: 1 }).text, "Al día · 1 archivo traído de la nube");
  assert.equal(projectLine({ state: "pulled", files: 0 }).text, "Al día");
  assert.deepEqual(projectLine({ state: "error", message: "sin red" }), { text: "Error: sin red", tone: "error", notices: [] });
  assert.equal(projectLine({ state: "conflict", files: ["a.tex"] }).tone, "warn");
  assert.equal(projectLine({ state: "deleted_elsewhere", by: "PC" }).text, "Borrado desde PC");
});

test("avisos_varias_cabezas_y_mensajes", () => {
  const several = projectLine({ state: "up_to_date", several_heads: true });
  assert.equal(several.tone, "ok");
  assert.equal(several.notices.length, 1);
  assert.match(several.notices[0], /versiones/);
  const msg = projectLine({ state: "pulled", files: 0, message: "Se muestra la versión del PC de casa" });
  assert.deepEqual(msg.notices, ["Se muestra la versión del PC de casa"]);
  // El mensaje de un error ya va en la línea: no se repite.
  assert.equal(projectLine({ state: "error", message: "x", several_heads: true }).notices.length, 1);
});

test("nombres_de_proyectos", () => {
  const o = overview({ "solo-nube": { state: "running" }, tesis: { state: "up_to_date" } });
  assert.deepEqual(projectNames(["tesis", "Artículo"], o), ["Artículo", "solo-nube", "tesis"]);
  assert.deepEqual(projectNames(["b", "a"], null), ["a", "b"]);
  // Borrado en la nube y ya no está aquí: no se lista.
  const del = overview({ viejo: { state: "deleted_elsewhere", moved_to_trash: true } });
  assert.deepEqual(projectNames([], del), []);
});

test("filterNames: busca sin tildes ni mayúsculas, y vacío deja todo", () => {
  const names = ["Apuntes de cálculo", "Carta", "Tesis doctoral"];
  assert.deepEqual(filterNames(names, ""), names);
  assert.deepEqual(filterNames(names, "  "), names);
  assert.deepEqual(filterNames(names, "CALC"), ["Apuntes de cálculo"]);
  assert.deepEqual(filterNames(names, "tesis doc"), ["Tesis doctoral"]);
  assert.deepEqual(filterNames(names, "xyz"), []);
});

test("isOrphan: solo cuando la nube ya no tiene el proyecto", () => {
  assert.equal(isOrphan({ state: "error", message: "Este proyecto no está en la nube" } as CloudProjectStatus), true);
  assert.equal(isOrphan({ state: "error", message: "Sin conexión" } as CloudProjectStatus), false);
  assert.equal(isOrphan({ state: "up_to_date" } as CloudProjectStatus), false);
  assert.equal(isOrphan(undefined), false);
});
