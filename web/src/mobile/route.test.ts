// Rutas de la interfaz del teléfono (/movil…).
import { test } from "node:test";
import assert from "node:assert/strict";
import { parseRoute, routeUrl, type Route } from "./route.ts";

test("proyectos_y_nube", () => {
  assert.deepEqual(parseRoute("/movil", ""), { view: "projects" });
  assert.deepEqual(parseRoute("/movil/", ""), { view: "projects" });
  assert.deepEqual(parseRoute("/movil/nube", ""), { view: "cloud" });
  assert.deepEqual(parseRoute("/movil/nube/", ""), { view: "cloud" });
});

test("proyecto_pdf_y_archivos", () => {
  assert.deepEqual(parseRoute("/movil/p/Mi%20tesis", ""), { view: "project", name: "Mi tesis", tab: "pdf", dir: "", file: null });
  assert.deepEqual(parseRoute("/movil/p/tesis/archivos", ""), { view: "project", name: "tesis", tab: "files", dir: "", file: null });
  assert.deepEqual(parseRoute("/movil/p/tesis/archivos", "?dir=cap%C3%ADtulos&ver=cap%C3%ADtulos%2Funo.tex"),
    { view: "project", name: "tesis", tab: "files", dir: "capítulos", file: "capítulos/uno.tex" });
});

test("fuera_de_movil_o_mal_formada", () => {
  assert.equal(parseRoute("/", ""), null);
  assert.equal(parseRoute("/p/tesis", ""), null);
  assert.equal(parseRoute("/movilx", ""), null);
  assert.deepEqual(parseRoute("/movil/otra", ""), { view: "projects" });
  assert.deepEqual(parseRoute("/movil/p/%E0%A4%A", ""), { view: "projects" });
});

test("ida_y_vuelta", () => {
  const cases: Route[] = [
    { view: "projects" },
    { view: "cloud" },
    { view: "project", name: "Tesis #1 / borrador?", tab: "pdf", dir: "", file: null },
    { view: "project", name: "tesis", tab: "files", dir: "img", file: null },
    { view: "project", name: "tesis", tab: "files", dir: "", file: "a b&c.tex" },
  ];
  for (const r of cases) {
    const u = new URL(routeUrl(r), "http://x");
    assert.deepEqual(parseRoute(u.pathname, u.search), r);
  }
  assert.equal(routeUrl({ view: "projects" }), "/movil");
  assert.equal(routeUrl({ view: "project", name: "a b", tab: "pdf", dir: "", file: null }), "/movil/p/a%20b");
});
