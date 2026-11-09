// Lectura de tablas: CSV/TSV, JSON, Excel (.xlsx) y Parquet → { columnas, filas }.
export type Cell = string | number | null;
export interface Table { columns: string[]; rows: Cell[][] }

export const DATA_EXT = /\.(csv|tsv|txt|json|xlsx|parquet)$/i;
export const MAX_ROWS = 100_000;

/** Convierte un texto a número si lo parece (acepta coma decimal si `commaDecimal`). */
function toNumber(s: string, commaDecimal: boolean): number | null {
  let t = s.trim();
  if (!t) return null;
  if (commaDecimal) t = t.replace(/\./g, "").replace(",", ".");
  else t = t.replace(/(?<=\d),(?=\d{3}(\D|$))/g, ""); // 1,234.5 → 1234.5
  if (!/^[-+]?(\d+\.?\d*|\.\d+)(e[-+]?\d+)?%?$/i.test(t)) return null;
  const n = Number(t.replace("%", ""));
  return Number.isFinite(n) ? n : null;
}

function normalizeCell(v: unknown): Cell {
  if (v === null || v === undefined || v === "") return null;
  if (typeof v === "number") return Number.isFinite(v) ? v : null;
  if (typeof v === "bigint") return Number(v);
  if (typeof v === "boolean") return v ? 1 : 0;
  if (v instanceof Date) return v.toISOString().slice(0, v.getUTCHours() || v.getUTCMinutes() ? 16 : 10).replace("T", " ");
  if (typeof v === "object") return JSON.stringify(v);
  return String(v);
}

/** Tras leer como texto, convierte a número las columnas que lo son casi siempre. */
function typeColumns(columns: string[], raw: string[][], commaDecimal: boolean): Table {
  const rows: Cell[][] = raw.map((r) => columns.map((_, j) => (r[j] ?? "").trim() || null));
  columns.forEach((_, j) => {
    let filled = 0, numeric = 0;
    for (const r of rows) {
      const v = r[j];
      if (v === null) continue;
      filled++;
      if (toNumber(String(v), commaDecimal) !== null) numeric++;
    }
    if (filled > 0 && numeric / filled >= 0.9) {
      for (const r of rows) r[j] = r[j] === null ? null : toNumber(String(r[j]), commaDecimal);
    }
  });
  return { columns, rows };
}

/** CSV con comillas («a,b», "x ""y"""), separador , ; o tabulador detectado. */
export function parseCsv(text: string): Table {
  text = text.replace(/^﻿/, "");
  const firstLine = text.slice(0, text.indexOf("\n") >>> 0 || text.length);
  const counts = [",", ";", "\t", "|"].map((d) => [d, firstLine.split(d).length - 1] as const);
  const delim = counts.sort((a, b) => b[1] - a[1])[0][1] > 0 ? counts[0][0] : ",";
  const out: string[][] = [];
  let row: string[] = [], field = "", quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '"') {
        if (text[i + 1] === '"') { field += '"'; i++; } else quoted = false;
      } else field += c;
    } else if (c === '"' && field === "") quoted = true;
    else if (c === delim) { row.push(field); field = ""; }
    else if (c === "\n" || c === "\r") {
      if (c === "\r" && text[i + 1] === "\n") i++;
      row.push(field); field = "";
      if (row.some((f) => f !== "")) out.push(row);
      row = [];
      if (out.length > MAX_ROWS) break;
    } else field += c;
  }
  if (field !== "" || row.length) { row.push(field); if (row.some((f) => f !== "")) out.push(row); }
  if (out.length === 0) throw new Error("El archivo está vacío");
  const header = out[0].map((c, i) => c.trim() || `Columna ${i + 1}`);
  // Con «;» como separador lo habitual es la coma decimal (Excel en español).
  return typeColumns(header, out.slice(1), delim === ";");
}

export function parseJson(text: string): Table {
  let data: unknown = JSON.parse(text);
  // { "data": [...] } u otra envoltura con un único array dentro.
  if (data && !Array.isArray(data) && typeof data === "object") {
    const arrays = Object.values(data as object).filter(Array.isArray);
    if (arrays.length >= 1) data = arrays[0];
    else data = Object.entries(data as object).map(([k, v]) => ({ clave: k, valor: v })); // {"a":1,"b":2}
  }
  if (!Array.isArray(data) || data.length === 0) throw new Error("El JSON debe ser una lista de objetos, p. ej. [{\"mes\":\"ene\",\"ventas\":10}, …]");
  if (Array.isArray(data[0])) {
    const [head, ...rest] = data as unknown[][];
    return { columns: head.map((c, i) => String(c ?? `Columna ${i + 1}`)), rows: rest.slice(0, MAX_ROWS).map((r) => head.map((_, j) => normalizeCell(r[j]))) };
  }
  const columns: string[] = [];
  for (const o of data.slice(0, 1000)) if (o && typeof o === "object") for (const k of Object.keys(o)) if (!columns.includes(k)) columns.push(k);
  const rows = data.slice(0, MAX_ROWS).map((o) => columns.map((c) => normalizeCell((o as Record<string, unknown>)?.[c])));
  return { columns, rows };
}

export async function parseXlsx(buf: ArrayBuffer): Promise<Table> {
  const { default: readXlsx } = await import("read-excel-file/browser");
  const sheets = await readXlsx(buf);
  const sheet = sheets.find((s) => s.data.length > 0);
  if (!sheet) throw new Error("La hoja de cálculo está vacía");
  const [head, ...rest] = sheet.data;
  const columns = head.map((c, i) => (c === null || c === undefined || c === "" ? `Columna ${i + 1}` : String(c)));
  return { columns, rows: rest.slice(0, MAX_ROWS).map((r) => columns.map((_, j) => normalizeCell(r[j]))) };
}

export async function parseParquet(buf: ArrayBuffer): Promise<Table> {
  const [{ parquetReadObjects, parquetMetadata }, { compressors }] = await Promise.all([import("hyparquet"), import("hyparquet-compressors")]);
  const meta = parquetMetadata(buf);
  const rowEnd = Math.min(Number(meta.num_rows), MAX_ROWS);
  const objs = await parquetReadObjects({ file: buf, compressors, rowEnd });
  if (objs.length === 0) throw new Error("El archivo Parquet no tiene filas");
  const columns = Object.keys(objs[0]);
  return { columns, rows: objs.map((o) => columns.map((c) => normalizeCell(o[c]))) };
}

/** Lee un archivo por su extensión. */
export async function parseTable(name: string, buf: ArrayBuffer): Promise<Table> {
  const ext = name.toLowerCase().split(".").pop();
  const text = () => new TextDecoder().decode(buf);
  const t = ext === "json" ? parseJson(text())
    : ext === "xlsx" ? await parseXlsx(buf)
    : ext === "parquet" ? await parseParquet(buf)
    : parseCsv(text());
  if (t.columns.length === 0) throw new Error("No se encontraron columnas");
  return t;
}

export const isNumericColumn = (t: Table, j: number) => {
  let n = 0, filled = 0;
  for (const r of t.rows) { if (r[j] === null) continue; filled++; if (typeof r[j] === "number") n++; }
  return filled > 0 && n === filled;
};
