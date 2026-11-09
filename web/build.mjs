// Empaqueta el frontend en web/dist (se incrusta en el binario de Rust).
import * as esbuild from "esbuild";
import { cpSync, mkdirSync, rmSync } from "node:fs";

const watch = process.argv.includes("--watch");
const dist = "dist";

rmSync(dist, { recursive: true, force: true });
mkdirSync(`${dist}/assets`, { recursive: true });
cpSync("src/index.html", `${dist}/index.html`);
cpSync("src/styles.css", `${dist}/assets/styles.css`);
cpSync("node_modules/pdfjs-dist/build/pdf.worker.min.mjs", `${dist}/assets/pdf.worker.js`);

const opts = {
  entryPoints: ["src/main.ts"],
  bundle: true,
  format: "esm",
  target: "es2022",
  outfile: `${dist}/assets/app.js`,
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
