// Archivos de un proyecto en el teléfono: qué se puede mostrar, tamaños y carpetas.
// Sin DOM: se prueba con node:test.

export type FileKind = "text" | "image" | "other";

const TEXT = new Set([
  "tex", "ltx", "latex", "bib", "bst", "bbx", "cbx", "sty", "cls", "clo", "def", "cfg", "dtx", "ins", "fd",
  "txt", "md", "markdown", "rst", "csv", "tsv", "dat", "log", "json", "yaml", "yml", "toml", "xml", "ini",
  "html", "css", "js", "ts", "py", "r", "jl", "m", "lua", "sh", "bat", "ps1", "c", "h", "cpp", "rs", "java",
  "gitignore", "latexmkrc", "mk", "tikz", "pgf", "asy", "gp", "plt",
]);
const TEXT_NAMES = new Set(["makefile", "latexmkrc", "readme", "license", "licencia"]);
const IMAGE = new Set(["png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "avif", "ico"]);

const baseName = (path: string) => path.slice(path.lastIndexOf("/") + 1);

/** Cómo se muestra un archivo: texto (solo lectura), imagen o solo nombre y tamaño. */
export function fileKind(path: string): FileKind {
  const name = baseName(path).toLowerCase();
  const dot = name.lastIndexOf(".");
  const ext = dot >= 0 ? name.slice(dot + 1) : "";
  if (IMAGE.has(ext)) return "image";
  if (TEXT.has(ext) || TEXT_NAMES.has(dot > 0 ? name.slice(0, dot) : name)) return "text";
  return "other";
}

/** «1,5 KB», «2,3 MB»… (coma decimal; sin decimales si es exacto o a partir de 10). */
export function formatSize(bytes: number): string {
  const units = ["B", "KB", "MB", "GB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  const shown = i === 0 || v >= 10 || Number.isInteger(v) ? String(Math.round(v)) : (Math.round(v * 10) / 10).toString().replace(".", ",");
  return `${shown} ${units[i]}`;
}

/** Carpeta de una ruta («» si está en la raíz). */
export function parentDir(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i);
}

export interface FolderItem { name: string; path: string; count: number }
export interface FileItem { name: string; path: string; size: number }

const byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name, "es", { sensitivity: "base", numeric: true });

/** Lo que hay dentro de `dir`: subcarpetas (con cuántos archivos tienen en total) y archivos. */
export function dirEntries(files: { path: string; size: number }[], dirs: string[], dir: string): { folders: FolderItem[]; files: FileItem[] } {
  const prefix = dir ? `${dir}/` : "";
  const folders = new Map<string, FolderItem>();
  const addFolder = (name: string) => {
    if (!folders.has(name)) folders.set(name, { name, path: prefix + name, count: 0 });
    return folders.get(name)!;
  };
  for (const d of dirs) {
    if (!d.startsWith(prefix) || d === dir) continue;
    addFolder(d.slice(prefix.length).split("/")[0]);
  }
  const here: FileItem[] = [];
  for (const f of files) {
    if (!f.path.startsWith(prefix)) continue;
    const rest = f.path.slice(prefix.length);
    const slash = rest.indexOf("/");
    if (slash < 0) here.push({ name: rest, path: f.path, size: f.size });
    else addFolder(rest.slice(0, slash)).count++;
  }
  return { folders: [...folders.values()].sort(byName), files: here.sort(byName) };
}
