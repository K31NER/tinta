// Empaqueta el frontend en web/dist (se incrusta en el binario de Rust).
// Las herramientas pesadas (KaTeX, Mermaid, lectores de Excel/Parquet) van en
// trozos aparte que solo se descargan al abrir su herramienta.
import * as esbuild from "esbuild";
import { cpSync, mkdirSync, rmSync } from "node:fs";

const watch = process.argv.includes("--watch");
const dist = "dist";

rmSync(dist, { recursive: true, force: true });
mkdirSync(`${dist}/assets`, { recursive: true });
cpSync("src/index.html", `${dist}/index.html`);
cpSync("src/styles.css", `${dist}/assets/styles.css`);
// Inter (variable, solo latín: incluye tildes y ñ). En macOS se usa la fuente del sistema.
mkdirSync(`${dist}/assets/fonts`, { recursive: true });
cpSync("node_modules/@fontsource-variable/inter/files/inter-latin-wght-normal.woff2", `${dist}/assets/fonts/inter-latin.woff2`);
cpSync("node_modules/pdfjs-dist/build/pdf.worker.min.mjs", `${dist}/assets/pdf.worker.js`);
// KaTeX: hoja de estilos y fuentes (solo woff2: todos los navegadores modernos).
mkdirSync(`${dist}/assets/katex/fonts`, { recursive: true });
cpSync("node_modules/katex/dist/katex.min.css", `${dist}/assets/katex/katex.min.css`);
cpSync("node_modules/katex/dist/fonts", `${dist}/assets/katex/fonts`, { recursive: true, filter: (p) => !/\.(woff|ttf)$/.test(p) });

const opts = {
  entryPoints: { app: "src/main.ts" },
  bundle: true,
  format: "esm",
  splitting: true,
  target: "es2022",
  outdir: `${dist}/assets`,
  chunkNames: "chunks/[name]-[hash]",
  minify: !watch,
  sourcemap: watch ? "inline" : false,
  logLevel: "info",
};

if (watch) {
  const ctx = await esbuild.context(opts);
  await ctx.watch();
} else {
  await esbuild.build(opts);
}
