// Gráficas a partir de datos (CSV, JSON, Excel, Parquet) → figura PGFPlots en el proyecto.
import { fileUrl, putFile } from "../api";
import { h } from "../dom";
import { askConfirm } from "../ui";
import { DATA_EXT, isNumericColumn, parseTable, type Table } from "./data";
import { debounce, figureBlock, freePath, latexEscape, slug, toolModal, type ToolContext } from "./common";

type Kind = "bar" | "hbar" | "line" | "area" | "scatter" | "pie";
type Agg = "none" | "sum" | "avg" | "count";
interface Spec {
  kind: Kind; x: number; ys: number[]; agg: Agg; sort: "none" | "desc" | "asc";
  title: string; xlabel: string; ylabel: string; caption: string; name: string;
}
interface Series { name: string; values: number[] }
interface Computed { labels: string[]; xs: number[] | null; series: Series[]; note: string }

const KINDS: [Kind, string, string][] = [
  ["bar", "Barras", `<rect x="4" y="12" width="4" height="8"/><rect x="10" y="6" width="4" height="14"/><rect x="16" y="9" width="4" height="11"/>`],
  ["hbar", "Barras horiz.", `<rect x="4" y="4" width="14" height="4"/><rect x="4" y="10" width="9" height="4"/><rect x="4" y="16" width="16" height="4"/>`],
  ["line", "Líneas", `<path d="M3 18l5-6 4 3 8-9" fill="none" stroke-width="2"/>`],
  ["area", "Área", `<path d="M3 20V14l5-5 4 3 8-7v15z" opacity=".55"/><path d="M3 14l5-5 4 3 8-7" fill="none" stroke-width="2"/>`],
  ["scatter", "Dispersión", `<circle cx="6" cy="16" r="1.8"/><circle cx="10" cy="11" r="1.8"/><circle cx="13" cy="14" r="1.8"/><circle cx="17" cy="7" r="1.8"/><circle cx="19" cy="12" r="1.8"/>`],
  ["pie", "Pastel", `<path d="M12 3a9 9 0 1 1-9 9h9z"/><path d="M10 1.5A9 9 0 0 0 1.5 10H10z" opacity=".55"/>`],
];
// Paleta (Tableau 10): la misma en la vista previa y en el PDF.
const COLORS = ["4E79A7", "F28E2B", "E15759", "76B7B2", "59A14F", "EDC948", "B07AA1", "FF9DA7", "9C755F", "BAB0AC"];
const MAX_CATS = 60, MAX_PIE = 10, MAX_POINTS = 4000;

const fmt = (v: number) => {
  if (!Number.isFinite(v)) return "0";
  const s = String(Number(v.toPrecision(8)));
  return s.includes("e") ? v.toExponential(6).replace(/\.?0+e/, "e") : s;
};
const pretty = (v: number) => Math.abs(v) >= 1e4 || (Math.abs(v) < 0.01 && v !== 0)
  ? v.toLocaleString(undefined, { maximumSignificantDigits: 3, notation: "compact" })
  : v.toLocaleString(undefined, { maximumFractionDigits: 2 });

/** Aplica el molde a la tabla: agrupa, ordena y recorta. */
function compute(t: Table, s: Spec): Computed {
  const notes: string[] = [];
  const xNumeric = isNumericColumn(t, s.x);
  const label = (v: unknown) => (v === null || v === undefined ? "(vacío)" : typeof v === "number" ? pretty(v) : String(v));
  let labels: string[] = [];
  let xs: number[] | null = null;
  let series: Series[];
  const ys = s.kind === "pie" ? s.ys.slice(0, 1) : s.ys;

  if (s.agg !== "none") {
    const keys: string[] = [];
    const idx = new Map<string, number>();
    const acc = ys.map(() => [] as number[]);
    const cnt: number[] = [];
    const n = ys.map(() => [] as number[]);
    for (const r of t.rows) {
      const k = label(r[s.x]);
      let i = idx.get(k);
      if (i === undefined) { i = keys.length; idx.set(k, i); keys.push(k); acc.forEach((a) => a.push(0)); n.forEach((a) => a.push(0)); cnt.push(0); }
      cnt[i]++;
      ys.forEach((y, j) => { const v = r[y]; if (typeof v === "number") { acc[j][i] += v; n[j][i]++; } });
    }
    labels = keys;
    series = s.agg === "count"
      ? [{ name: "Cantidad", values: cnt }]
      : ys.map((y, j) => ({ name: t.columns[y], values: acc[j].map((v, i) => (s.agg === "avg" ? (n[j][i] ? v / n[j][i] : 0) : v)) }));
    if (xNumeric && (s.kind === "line" || s.kind === "area" || s.kind === "scatter")) {
      // Mantener el eje numérico ordenado.
      const order = keys.map((_, i) => i).sort((a, b) => Number(t.rows.find((r) => label(r[s.x]) === keys[a])?.[s.x]) - Number(t.rows.find((r) => label(r[s.x]) === keys[b])?.[s.x]));
      xs = order.map((i) => Number(t.rows.find((r) => label(r[s.x]) === keys[i])?.[s.x]));
      labels = order.map((i) => keys[i]);
      series = series.map((se) => ({ ...se, values: order.map((i) => se.values[i]) }));
    }
  } else {
    const rows = t.rows.filter((r) => r[s.x] !== null);
    labels = rows.map((r) => label(r[s.x]));
    series = ys.map((y) => ({ name: t.columns[y], values: rows.map((r) => (typeof r[y] === "number" ? (r[y] as number) : NaN)) }));
    if (xNumeric && (s.kind === "line" || s.kind === "area" || s.kind === "scatter")) {
      xs = rows.map((r) => r[s.x] as number);
      if (s.kind !== "scatter") {
        const order = xs.map((_, i) => i).sort((a, b) => xs![a] - xs![b]);
        xs = order.map((i) => xs![i]); labels = order.map((i) => labels[i]);
        series = series.map((se) => ({ ...se, values: order.map((i) => se.values[i]) }));
      }
    }
  }

  // Ordenar por el primer valor (barras y pastel).
  if (s.sort !== "none" && (s.kind === "bar" || s.kind === "hbar" || s.kind === "pie") && series.length) {
    const order = labels.map((_, i) => i).sort((a, b) => (s.sort === "desc" ? -1 : 1) * ((series[0].values[a] || 0) - (series[0].values[b] || 0)));
    labels = order.map((i) => labels[i]);
    series = series.map((se) => ({ ...se, values: order.map((i) => se.values[i]) }));
  }

  // Límites para que la figura sea legible (y el .tex no sea enorme).
  if (s.kind === "pie" && labels.length > MAX_PIE && series.length) {
    const order = labels.map((_, i) => i).sort((a, b) => series[0].values[b] - series[0].values[a]);
    const keep = order.slice(0, MAX_PIE - 1), rest = order.slice(MAX_PIE - 1);
    const otros = rest.reduce((a, i) => a + (series[0].values[i] || 0), 0);
    labels = [...keep.map((i) => labels[i]), "Otros"];
    series = [{ ...series[0], values: [...keep.map((i) => series[0].values[i]), otros] }];
    notes.push(`${rest.length} categorías pequeñas se juntaron en «Otros»`);
  } else if ((s.kind === "bar" || s.kind === "hbar") && labels.length > MAX_CATS) {
    notes.push(`Hay ${labels.length} categorías: se muestran las ${MAX_CATS} primeras (usa «Agrupar» u «Ordenar»)`);
    labels = labels.slice(0, MAX_CATS);
    series = series.map((se) => ({ ...se, values: se.values.slice(0, MAX_CATS) }));
  } else if (labels.length > MAX_POINTS) {
    const step = Math.ceil(labels.length / MAX_POINTS);
    const pick = <T,>(a: T[]) => a.filter((_, i) => i % step === 0);
    notes.push(`${labels.length} puntos: se usa 1 de cada ${step}`);
    labels = pick(labels); if (xs) xs = pick(xs);
    series = series.map((se) => ({ ...se, values: pick(se.values) }));
  }
  if (!xs && (s.kind === "scatter") ) notes.push("El eje X no es numérico: se usa el número de fila");
  return { labels, xs, series, note: notes.join(" · ") };
}

// ───────── Código PGFPlots ─────────
function toPgf(c: Computed, s: Spec, source: string): string {
  const L: string[] = [
    `% Gráfica generada por Tinta a partir de ${source}`,
    `% Necesita \\usepackage{pgfplots} en el preámbulo.`,
    `% tinta-grafica: ${JSON.stringify({ ...s, source })}`,
    "\\begin{tikzpicture}",
    ...COLORS.map((hex, i) => `\\definecolor{tinta${i}}{HTML}{${hex}}`),
  ];
  const col = (i: number) => `tinta${i % COLORS.length}`;
  const ticks = (n: number) => (n === 1 ? "{0}" : `{0,...,${n - 1}}`);
  const tickLabels = `{${c.labels.map((l) => `{${latexEscape(l)}}`).join(",")}}`;

  if (s.kind === "pie") {
    const vals = c.series[0]?.values.map((v) => Math.max(0, v || 0)) ?? [];
    const total = vals.reduce((a, b) => a + b, 0) || 1;
    let a = 90;
    vals.forEach((v, i) => {
      const sweep = (v / total) * 360;
      if (sweep <= 0) return;
      const b = a - sweep, mid = (a + b) / 2;
      L.push(`\\fill[${col(i)}, draw=white, line width=0.8pt] (0,0) -- (${fmt(a)}:2.4) arc[start angle=${fmt(a)}, end angle=${fmt(b)}, radius=2.4] -- cycle;`);
      if (sweep >= 12) L.push(`\\node[white, font=\\small\\bfseries] at (${fmt(mid)}:1.6) {${(v / total * 100).toFixed(0)}\\%};`);
      a = b;
    });
    vals.forEach((v, i) => L.push(`\\fill[${col(i)}] (3.0,${fmt(2.1 - i * 0.48)}) rectangle ++(0.3,0.3); \\node[anchor=west, font=\\small] at (3.4,${fmt(2.25 - i * 0.48)}) {${latexEscape(c.labels[i])} (${(v / total * 100).toFixed(1)}\\%)};`));
    if (s.title) L.push(`\\node[font=\\bfseries] at (0,2.9) {${latexEscape(s.title)}};`);
    L.push("\\end{tikzpicture}", "");
    return L.join("\n");
  }

  const horiz = s.kind === "hbar";
  const bars = s.kind === "bar" || horiz;
  const numericX = !!c.xs && !bars;
  const n = c.labels.length;
  const longLabels = c.labels.some((l) => l.length > 6) || n > 8;
  const opts: string[] = [
    // «scale only axis»: el ancho es el del área de dibujo; se deja sitio a los
    // rótulos para que la figura no se salga del margen.
    "scale only axis",
    horiz ? `width=${c.labels.some((l) => l.length > 12) || c.series.length > 1 ? "0.56" : "0.72"}\\linewidth` : `width=${c.series.length > 1 ? "0.66" : "0.84"}\\linewidth`,
    horiz ? `height=${Math.max(3.5, Math.min(16, n * 0.55 + 1)).toFixed(1)}cm` : "height=0.48\\linewidth",
    s.title && `title={${latexEscape(s.title)}}`,
    (horiz ? s.ylabel : s.xlabel) && `xlabel={${latexEscape(horiz ? s.ylabel : s.xlabel)}}`,
    (horiz ? s.xlabel : s.ylabel) && `ylabel={${latexEscape(horiz ? s.xlabel : s.ylabel)}}`,
    horiz ? "xmajorgrids" : "ymajorgrids", "grid style={line width=.2pt, draw=gray!30}",
    "axis lines*=left", "tick align=outside",
    `${horiz ? "x" : "y"}ticklabel={\\pgfmathprintnumber[fixed, 1000 sep={\\,}]{\\tick}}`,
    `scaled ${horiz ? "x" : "y"} ticks=false`,
  ].filter(Boolean) as string[];
  if (bars) {
    const k = c.series.length;
    opts.push(horiz ? "xbar" : "ybar", `bar width=${Math.max(2, Math.min(18, 220 / (n * k))).toFixed(1)}pt`, horiz ? "xmin=0" : "ymin=0",
      horiz ? "enlarge y limits=0.06" : `enlarge x limits=${n <= 2 ? 0.4 : 0.06}`,
      horiz ? `ytick=${ticks(n)}` : `xtick=${ticks(n)}`, horiz ? `yticklabels=${tickLabels}` : `xticklabels=${tickLabels}`,
      horiz ? "y dir=reverse" : "", horiz ? "major y tick style={draw=none}" : "major x tick style={draw=none}");
    if (!horiz && longLabels) opts.push("x tick label style={rotate=45, anchor=east, font=\\small}");
    if (k > 1) opts.push("legend pos=outer north east", "legend style={draw=none, font=\\small}");
  } else {
    if (!numericX) {
      // Categorías en X: se ponen como etiquetas (como mucho ~20 visibles).
      const every = Math.ceil(n / 20);
      const idx = c.labels.map((_, i) => i).filter((i) => i % every === 0);
      opts.push(`xtick={${idx.join(",")}}`, `xticklabels={${idx.map((i) => `{${latexEscape(c.labels[i])}}`).join(",")}}`);
      if (longLabels) opts.push("x tick label style={rotate=45, anchor=east, font=\\small}");
    } else {
      opts.push("xticklabel={\\pgfmathprintnumber[fixed, 1000 sep={}]{\\tick}}", "scaled x ticks=false");
    }
    if (s.kind === "area") opts.push("ymin=0");
    if (c.series.length > 1) opts.push("legend pos=outer north east", "legend style={draw=none, font=\\small}");
  }
  L.push("\\begin{axis}[", ...opts.filter(Boolean).map((o) => `  ${o},`), "]");
  const many = n > 40;
  c.series.forEach((se, i) => {
    const pts = se.values.map((v, j) => {
      if (!Number.isFinite(v)) return null;
      const x = numericX ? c.xs![j] : j;
      return horiz ? `(${fmt(v)},${j})` : `(${fmt(x)},${fmt(v)})`;
    }).filter(Boolean);
    const style = bars ? `draw=${col(i)}, fill=${col(i)}!85`
      : s.kind === "scatter" ? `only marks, mark=*, mark size=1.6pt, color=${col(i)}, fill opacity=0.8, draw opacity=0.9`
      : s.kind === "area" ? `color=${col(i)}, fill=${col(i)}, fill opacity=0.25, thick, no markers`
      : `color=${col(i)}, thick, ${many ? "no markers" : "mark=*, mark size=1.4pt"}`;
    // Las coordenadas en bloques de 8 por línea para que el .tex sea legible.
    const chunks: string[] = [];
    for (let k = 0; k < pts.length; k += 8) chunks.push("  " + pts.slice(k, k + 8).join(" "));
    L.push(`\\addplot[${style}] coordinates {`, ...chunks, `}${s.kind === "area" ? " \\closedcycle" : ""};`);
    if (c.series.length > 1) L.push(`\\addlegendentry{${latexEscape(se.name)}}`);
  });
  L.push("\\end{axis}", "\\end{tikzpicture}", "");
  return L.join("\n");
}

// ───────── Vista previa SVG ─────────
const NS = "http://www.w3.org/2000/svg";
function el(tag: string, attrs: Record<string, string | number>, text?: string): SVGElement {
  const e = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  if (text !== undefined) e.textContent = text;
  return e;
}
function niceTicks(min: number, max: number, count = 5): number[] {
  if (min === max) { max = min + 1; }
  const span = max - min, step0 = span / count, mag = 10 ** Math.floor(Math.log10(step0));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => span / s <= count + 1) ?? mag * 10;
  const out: number[] = [];
  for (let v = Math.ceil(min / step) * step; v <= max + step * 1e-9; v += step) out.push(Number(v.toPrecision(12)));
  return out;
}

function drawPreview(svg: SVGSVGElement, c: Computed, s: Spec): void {
  const W = 640, H = 380;
  svg.setAttribute("viewBox", `0 0 ${W} ${H}`);
  svg.replaceChildren();
  const color = (i: number) => `#${COLORS[i % COLORS.length]}`;
  const add = (e: SVGElement) => { svg.append(e); return e; };
  if (!c.series.length || !c.labels.length) {
    add(el("text", { x: W / 2, y: H / 2, "text-anchor": "middle", class: "pv-muted" }, "Elige qué columnas usar"));
    return;
  }
  if (s.title) add(el("text", { x: W / 2, y: 22, "text-anchor": "middle", class: "pv-title" }, s.title));

  if (s.kind === "pie") {
    const vals = c.series[0].values.map((v) => Math.max(0, v || 0));
    const total = vals.reduce((a, b) => a + b, 0) || 1;
    const cx = 200, cy = H / 2 + 10, r = 140;
    let a = -Math.PI / 2;
    vals.forEach((v, i) => {
      const sweep = (v / total) * Math.PI * 2;
      if (sweep <= 0) return;
      const b = a + sweep;
      const p = (t: number, rr = r) => `${cx + rr * Math.cos(t)},${cy + rr * Math.sin(t)}`;
      add(el("path", { d: sweep >= Math.PI * 2 - 1e-6 ? `M${cx - r},${cy}a${r},${r} 0 1,0 ${2 * r},0a${r},${r} 0 1,0 ${-2 * r},0` : `M${cx},${cy}L${p(a)}A${r},${r} 0 ${sweep > Math.PI ? 1 : 0},1 ${p(b)}Z`, fill: color(i), stroke: "#fff", "stroke-width": 1.5 }));
      if (sweep >= 0.2) { const m = (a + b) / 2; add(el("text", { x: cx + r * 0.66 * Math.cos(m), y: cy + r * 0.66 * Math.sin(m) + 4, "text-anchor": "middle", class: "pv-pie" }, `${Math.round(v / total * 100)}%`)); }
      a = b;
    });
    vals.forEach((v, i) => {
      add(el("rect", { x: 380, y: 60 + i * 26, width: 12, height: 12, rx: 2, fill: color(i) }));
      add(el("text", { x: 398, y: 70 + i * 26, class: "pv-label" }, `${c.labels[i].slice(0, 28)} (${(v / total * 100).toFixed(1)}%)`));
    });
    return;
  }

  const horiz = s.kind === "hbar", bars = s.kind === "bar" || horiz;
  const numericX = !!c.xs && !bars;
  const all = c.series.flatMap((se) => se.values).filter(Number.isFinite);
  let vmin = Math.min(...all, bars || s.kind === "area" ? 0 : Infinity), vmax = Math.max(...all, bars ? 0 : -Infinity);
  if (!Number.isFinite(vmin)) vmin = 0; if (!Number.isFinite(vmax)) vmax = 1;
  const vt = niceTicks(vmin, vmax);
  const vstep = vt.length > 1 ? vt[1] - vt[0] : 1;
  if (vt[vt.length - 1] < vmax) vt.push(Number((vt[vt.length - 1] + vstep).toPrecision(12)));
  vmin = Math.min(vmin, vt[0]); vmax = Math.max(vmax, vt[vt.length - 1]);
  const n = c.labels.length;
  const legend = c.series.length > 1;
  const m = { l: horiz ? 110 : 56, r: legend ? 130 : 16, t: s.title ? 40 : 18, b: (bars && !horiz) || !numericX ? 70 : 44 };
  const pw = W - m.l - m.r, ph = H - m.t - m.b;
  let xmin = 0, xmax = Math.max(1, n - 1);
  if (numericX) { xmin = Math.min(...c.xs!); xmax = Math.max(...c.xs!); if (xmin === xmax) xmax = xmin + 1; }
  const band = (bars ? (horiz ? ph : pw) / n : 0);
  const V = (v: number) => horiz ? m.l + ((v - vmin) / (vmax - vmin)) * pw : m.t + ph - ((v - vmin) / (vmax - vmin)) * ph;
  const X = (j: number) => bars ? (horiz ? m.t + band * (j + 0.5) : m.l + band * (j + 0.5)) : m.l + (((numericX ? c.xs![j] : j) - xmin) / (xmax - xmin)) * pw;

  // Rejilla y ejes de valores.
  for (const t of vt) {
    const p = V(t);
    add(horiz ? el("line", { x1: p, x2: p, y1: m.t, y2: m.t + ph, class: "pv-grid" }) : el("line", { x1: m.l, x2: m.l + pw, y1: p, y2: p, class: "pv-grid" }));
    add(horiz ? el("text", { x: p, y: m.t + ph + 16, "text-anchor": "middle", class: "pv-tick" }, pretty(t)) : el("text", { x: m.l - 6, y: p + 4, "text-anchor": "end", class: "pv-tick" }, pretty(t)));
  }
  add(el("line", { x1: m.l, x2: m.l, y1: m.t, y2: m.t + ph, class: "pv-axis" }));
  add(el("line", { x1: m.l, x2: m.l + pw, y1: m.t + ph, y2: m.t + ph, class: "pv-axis" }));

  // Etiquetas de categorías / eje X.
  if (numericX) {
    for (const t of niceTicks(xmin, xmax, 6)) {
      const x = m.l + ((t - xmin) / (xmax - xmin)) * pw;
      add(el("text", { x, y: m.t + ph + 16, "text-anchor": "middle", class: "pv-tick" }, pretty(t)));
    }
  } else {
    const every = Math.ceil(n / (horiz ? 30 : 20));
    const rotate = n > 8 || c.labels.some((l) => l.length > 6);
    c.labels.forEach((l, j) => {
      if (j % every) return;
      const text = l.length > 16 ? l.slice(0, 15) + "…" : l;
      if (horiz) add(el("text", { x: m.l - 6, y: X(j) + 4, "text-anchor": "end", class: "pv-tick" }, text));
      else {
        const t = el("text", { x: X(j), y: m.t + ph + 14, "text-anchor": rotate ? "end" : "middle", class: "pv-tick" }, text);
        if (rotate) t.setAttribute("transform", `rotate(-40 ${X(j)} ${m.t + ph + 14})`);
        add(t);
      }
    });
  }
  const [xl, yl] = horiz ? [s.ylabel, s.xlabel] : [s.xlabel, s.ylabel];
  if (xl) add(el("text", { x: m.l + pw / 2, y: H - 6, "text-anchor": "middle", class: "pv-label" }, xl));
  if (yl) { const t = el("text", { x: 14, y: m.t + ph / 2, "text-anchor": "middle", class: "pv-label", transform: `rotate(-90 14 ${m.t + ph / 2})` }, yl); add(t); }

  // Datos.
  const k = c.series.length;
  c.series.forEach((se, i) => {
    if (bars) {
      const bw = (band * 0.8) / k;
      se.values.forEach((v, j) => {
        if (!Number.isFinite(v)) return;
        const off = X(j) - (band * 0.8) / 2 + i * bw;
        const a = V(0), b = V(v);
        add(horiz ? el("rect", { x: Math.min(a, b), y: off, width: Math.abs(b - a), height: Math.max(1, bw - 1), fill: color(i) })
          : el("rect", { x: off, y: Math.min(a, b), width: Math.max(1, bw - 1), height: Math.abs(b - a), fill: color(i) }));
      });
    } else {
      const pts = se.values.map((v, j) => (Number.isFinite(v) ? [X(j), V(v)] : null)).filter(Boolean) as number[][];
      if (s.kind === "scatter") {
        for (const [x, y] of pts) add(el("circle", { cx: x, cy: y, r: 3, fill: color(i), "fill-opacity": 0.75 }));
      } else {
        const d = pts.map(([x, y], q) => `${q ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)}`).join("");
        if (s.kind === "area" && pts.length) add(el("path", { d: `${d}L${pts[pts.length - 1][0]},${V(Math.max(vmin, 0))}L${pts[0][0]},${V(Math.max(vmin, 0))}Z`, fill: color(i), "fill-opacity": 0.25 }));
        add(el("path", { d, fill: "none", stroke: color(i), "stroke-width": 2 }));
        if (pts.length <= 40) for (const [x, y] of pts) add(el("circle", { cx: x, cy: y, r: 2.6, fill: color(i) }));
      }
    }
  });

  if (legend) {
    c.series.forEach((se, i) => {
      const [x, y] = [W - m.r + 12, m.t + 8 + i * 20];
      add(el("rect", { x, y: y - 9, width: 11, height: 11, rx: 2, fill: color(i) }));
      add(el("text", { x: x + 16, y, class: "pv-label" }, se.name.slice(0, 16)));
    });
  }
}

// ───────── Diálogo ─────────
export async function openChartTool(ctx: ToolContext, preselect?: string): Promise<void> {
  const { body, foot, close } = toolModal("Gráfica a partir de datos", "chart-modal");
  const files = new Set(await ctx.files());
  let table: Table | null = null;
  let source = "";

  const fileSel = h("select", { class: "field" });
  const uploadInput = h("input", { type: "file", accept: ".csv,.tsv,.txt,.json,.xlsx,.parquet", hidden: true });
  const info = h("p", { class: "muted small chart-info" });
  const kinds = h("div", { class: "kind-grid" });
  const xSel = h("select", { class: "field" });
  const yBox = h("div", { class: "y-list" });
  const aggSel = h("select", { class: "field" },
    h("option", { value: "none" }, "Sin agrupar (una barra/punto por fila)"),
    h("option", { value: "sum" }, "Sumar por cada X"),
    h("option", { value: "avg" }, "Promedio por cada X"),
    h("option", { value: "count" }, "Contar filas por cada X"));
  const sortSel = h("select", { class: "field" },
    h("option", { value: "none" }, "Orden de los datos"),
    h("option", { value: "desc" }, "De mayor a menor"),
    h("option", { value: "asc" }, "De menor a mayor"));
  const title = h("input", { class: "field", placeholder: "Título (opcional)" });
  const xlabel = h("input", { class: "field", placeholder: "Nombre del eje X" });
  const ylabel = h("input", { class: "field", placeholder: "Nombre del eje Y" });
  const caption = h("input", { class: "field", placeholder: "Pie de figura (\\caption)" });
  const nameIn = h("input", { class: "field", placeholder: "nombre-del-archivo", spellcheck: false });
  let nameTouched = false;
  nameIn.addEventListener("input", () => { nameTouched = true; });
  const svg = document.createElementNS(NS, "svg") as SVGSVGElement;
  svg.classList.add("chart-svg");
  const note = h("p", { class: "muted small chart-note" });
  const insertBtn = h("button", { class: "btn primary", disabled: true }, "Insertar gráfica");

  let kind: Kind = "bar";
  for (const [k, label, icon] of KINDS) {
    const b = h("button", { type: "button", class: "kind", "data-kind": k, title: label, onclick: () => { kind = k; sync(); } }, label);
    b.insertAdjacentHTML("afterbegin", `<svg viewBox="0 0 24 24" class="kind-ico" fill="currentColor" stroke="currentColor">${icon}</svg>`);
    kinds.append(b);
  }

  const spec = (): Spec => ({
    kind, x: Number(xSel.value), agg: aggSel.value as Agg, sort: sortSel.value as Spec["sort"],
    ys: [...yBox.querySelectorAll<HTMLInputElement>("input:checked")].map((i) => Number(i.value)),
    title: title.value.trim(), xlabel: xlabel.value.trim(), ylabel: ylabel.value.trim(), caption: caption.value.trim(), name: nameIn.value.trim(),
  });

  const sync = debounce(() => {
    for (const b of kinds.querySelectorAll<HTMLElement>(".kind")) b.classList.toggle("on", b.dataset.kind === kind);
    if (!table) { drawPreview(svg, { labels: [], xs: null, series: [], note: "" }, spec()); insertBtn.disabled = true; return; }
    // En pastel solo vale una serie: dejar marcada solo la primera.
    if (kind === "pie") { let seen = false; for (const i of yBox.querySelectorAll<HTMLInputElement>("input")) { if (i.checked && seen) i.checked = false; if (i.checked) seen = true; } }
    const s = spec();
    const okY = s.agg === "count" || s.ys.length > 0;
    const c = okY ? compute(table, s) : { labels: [], xs: null, series: [], note: "" };
    drawPreview(svg, c, s);
    note.textContent = c.note || (okY ? "" : "Marca al menos una columna de valores (o elige «Contar filas»).");
    insertBtn.disabled = !okY || c.labels.length === 0;
  }, 60);

  const fillColumns = () => {
    if (!table) return;
    const t = table;
    const numeric = t.columns.map((_, j) => isNumericColumn(t, j));
    const firstText = numeric.findIndex((n) => !n);
    xSel.replaceChildren(...t.columns.map((c, j) => h("option", { value: String(j) }, `${c}${numeric[j] ? " (número)" : ""}`)));
    xSel.value = String(firstText >= 0 ? firstText : 0);
    const firstNum = numeric.findIndex((n, j) => n && j !== Number(xSel.value));
    yBox.replaceChildren(...t.columns.map((c, j) => numeric[j]
      ? h("label", { class: "y-item" }, h("input", { type: "checkbox", value: String(j), ...(j === firstNum ? { checked: true } : {}), onchange: () => sync() }), c)
      : null).filter(Boolean) as HTMLElement[]);
    if (!yBox.children.length) yBox.append(h("p", { class: "muted small" }, "No hay columnas numéricas: usa «Contar filas por cada X»."));
    // Si la X se repite, sumar por defecto.
    const xv = t.rows.map((r) => r[Number(xSel.value)]);
    aggSel.value = new Set(xv).size < xv.length ? "sum" : "none";
    if (!yBox.querySelector("input")) aggSel.value = "count";
    if (!xlabel.value) xlabel.value = t.columns[Number(xSel.value)] ?? "";
    if (!ylabel.value) ylabel.value = t.columns[firstNum] ?? "";
  };

  const load = async (path: string) => {
    info.textContent = "Leyendo…";
    table = null;
    try {
      const res = await fetch(fileUrl(ctx.project, path));
      if (!res.ok) throw new Error(`No se pudo leer ${path}`);
      table = await parseTable(path, await res.arrayBuffer());
      source = path;
      info.textContent = `${table.rows.length.toLocaleString()} filas · ${table.columns.length} columnas`;
      if (!nameTouched) nameIn.value = slug(path.split("/").pop()!.replace(/\.[^.]+$/, ""), "grafica");
      xlabel.value = ""; ylabel.value = "";
      fillColumns();
    } catch (e) {
      info.textContent = (e as Error).message;
      info.classList.add("err");
    }
    sync();
  };

  const listData = (select?: string) => {
    const data = [...files].filter((f) => DATA_EXT.test(f) && !/\.txt$/i.test(f)).sort();
    fileSel.replaceChildren(
      h("option", { value: "" }, data.length ? "Elige un archivo de datos…" : "No hay datos en el proyecto: súbelos →"),
      ...data.map((f) => h("option", { value: f }, f)));
    if (select) fileSel.value = select;
    else if (data.length === 1) fileSel.value = data[0];
    if (fileSel.value) void load(fileSel.value);
  };
  fileSel.addEventListener("change", () => { if (fileSel.value) void load(fileSel.value); });

  uploadInput.addEventListener("change", async () => {
    const f = uploadInput.files?.[0];
    uploadInput.value = "";
    if (!f) return;
    const name = f.name.normalize("NFC").replace(/[^\p{L}\p{N}._-]+/gu, "-");
    const path = `datos/${name}`;
    const exists = files.has(path);
    if (exists && !(await askConfirm("Reemplazar datos", `Ya existe «${path}». ¿Reemplazarlo?`, "Reemplazar", true))) return;
    try {
      info.textContent = "Subiendo…";
      await putFile(ctx.project, path, f, exists);
      files.add(path);
      void ctx.refreshFiles();
      listData(path);
    } catch (e) { info.textContent = (e as Error).message; }
  });

  for (const i of [title, xlabel, ylabel]) i.addEventListener("input", () => sync());
  for (const s of [xSel, aggSel, sortSel]) s.addEventListener("change", () => sync());
  xSel.addEventListener("change", () => {
    if (!table) return;
    const x = Number(xSel.value);
    xlabel.value = table.columns[x];
    // La columna del eje X no puede ser también un valor; si no queda ninguno, marcar otro.
    const boxes = [...yBox.querySelectorAll<HTMLInputElement>("input")];
    for (const b of boxes) if (Number(b.value) === x) b.checked = false;
    if (!boxes.some((b) => b.checked)) {
      const other = boxes.find((b) => Number(b.value) !== x);
      if (other) { other.checked = true; ylabel.value = table.columns[Number(other.value)]; }
    }
  });

  insertBtn.addEventListener("click", async () => {
    if (!table) return;
    const s = spec();
    const c = compute(table, s);
    const base = `figuras/${slug(s.name || s.title, "grafica")}`;
    const path = freePath(files, base, "tex");
    insertBtn.disabled = true;
    try {
      await putFile(ctx.project, path, toPgf(c, s, source));
      const labelKey = `fig:${path.replace(/^figuras\//, "").replace(/\.tex$/, "")}`;
      ctx.insert(figureBlock(`\\input{${path}}`, latexEscape(s.caption || s.title), labelKey));
      close();
      void ctx.refreshFiles();
      const added = await ctx.ensurePreamble([
        { test: /\\usepackage(\[[^\]]*\])?\{[^}]*\bpgfplots\b/, line: "\\usepackage{pgfplots}" },
        { test: /\\pgfplotsset\{[^}]*compat/, line: "\\pgfplotsset{compat=1.18}" },
      ]).catch(() => []);
      ctx.status(`Gráfica guardada en ${path}${added.length ? " · añadido pgfplots al preámbulo" : ""} · cítala con \\ref{${labelKey}}`, "ok");
    } catch (e) {
      insertBtn.disabled = false;
      ctx.status((e as Error).message, "err");
    }
  });

  body.append(
    h("div", { class: "chart-layout" },
      h("div", { class: "chart-controls" },
        h("p", { class: "section-label" }, "1 · Datos"),
        h("div", { class: "row" }, fileSel, h("button", { class: "btn", type: "button", title: "Subir CSV, JSON, Excel o Parquet (se guarda en datos/)", onclick: () => uploadInput.click() }, "Subir…")),
        uploadInput, info,
        h("p", { class: "section-label" }, "2 · Tipo"),
        kinds,
        h("p", { class: "section-label" }, "3 · Columnas"),
        h("label", { class: "lbl" }, "Eje X / categorías", xSel),
        h("div", { class: "lbl" }, "Valores", yBox),
        h("div", { class: "row" }, h("label", { class: "lbl" }, "Agrupar", aggSel), h("label", { class: "lbl" }, "Ordenar", sortSel)),
        h("p", { class: "section-label" }, "4 · Textos"),
        title, h("div", { class: "row" }, xlabel, ylabel), caption,
        h("label", { class: "lbl" }, "Archivo (en figuras/)", nameIn),
      ),
      h("div", { class: "chart-preview" }, svg, note,
        h("p", { class: "muted small" }, "Se guarda como código PGFPlots (vectorial, con la tipografía del documento) en figuras/ y se inserta en el cursor dentro de una figura."))),
  );
  foot.append(h("span", { class: "muted small" }, "CSV · TSV · JSON · Excel (.xlsx) · Parquet"),
    h("div", { class: "foot-right" }, h("button", { class: "btn", onclick: close }, "Cancelar"), insertBtn));
  listData(preselect);
  sync();
}
