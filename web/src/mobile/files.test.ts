// Archivos de un proyecto en el teléfono: tipo, tamaño y carpetas.
import { test } from "node:test";
import assert from "node:assert/strict";
import { dirEntries, fileKind, formatSize, parentDir } from "./files.ts";

test("tipo_de_archivo", () => {
  for (const p of ["main.tex", "refs.BIB", "a/estilo.sty", "clase.cls", "notas.txt", "LEEME.md", "datos.csv", "x.bst", "latexmkrc", ".latexmkrc", "Makefile"]) {
    assert.equal(fileKind(p), "text", p);
  }
  for (const p of ["fig.png", "f/foto.JPG", "a.jpeg", "b.gif", "c.svg", "d.webp"]) assert.equal(fileKind(p), "image", p);
  for (const p of ["paper.pdf", "datos.xlsx", "x.zip", "fuente.ttf", "sin-extension.bin"]) assert.equal(fileKind(p), "other", p);
});

test("tamano_legible", () => {
  assert.equal(formatSize(0), "0 B");
  assert.equal(formatSize(999), "999 B");
  assert.equal(formatSize(1024), "1 KB");
  assert.equal(formatSize(1536), "1,5 KB");
  assert.equal(formatSize(1024 * 1024 * 2.25), "2,3 MB");
  assert.equal(formatSize(1024 * 1024 * 1024 * 3), "3 GB");
});

test("contenido_de_una_carpeta", () => {
  const files = [
    { path: "main.tex", size: 10 },
    { path: "capitulos/uno.tex", size: 5 },
    { path: "capitulos/dos.tex", size: 6 },
    { path: "capitulos/anexos/a.tex", size: 1 },
    { path: "Abstract.tex", size: 2 },
    { path: "img/fig.png", size: 300 },
  ];
  const dirs = ["capitulos", "capitulos/anexos", "img", "vacia"];
  const root = dirEntries(files, dirs, "");
  assert.deepEqual(root.folders.map((f) => [f.name, f.path, f.count]), [["capitulos", "capitulos", 3], ["img", "img", 1], ["vacia", "vacia", 0]]);
  assert.deepEqual(root.files.map((f) => f.name), ["Abstract.tex", "main.tex"]);
  const cap = dirEntries(files, dirs, "capitulos");
  assert.deepEqual(cap.folders.map((f) => f.path), ["capitulos/anexos"]);
  assert.deepEqual(cap.files.map((f) => [f.name, f.path, f.size]), [["dos.tex", "capitulos/dos.tex", 6], ["uno.tex", "capitulos/uno.tex", 5]]);
  // Carpetas que solo se deducen de las rutas de los archivos.
  const sinDirs = dirEntries(files, [], "");
  assert.deepEqual(sinDirs.folders.map((f) => f.name), ["capitulos", "img"]);
});

test("carpeta_padre", () => {
  assert.equal(parentDir("a/b/c.tex"), "a/b");
  assert.equal(parentDir("c.tex"), "");
  assert.equal(parentDir("a"), "");
});
