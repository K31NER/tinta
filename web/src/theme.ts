// Apariencia: tema (claro, oscuro o el del sistema), tamaño de letra del código
// y PDF en oscuro. Se guarda por navegador y se aplica antes de pintar nada.

export type Theme = "system" | "light" | "dark";

const recall = (k: string) => { try { return localStorage.getItem(k); } catch { return null; } };
const remember = (k: string, v: string) => { try { localStorage.setItem(k, v); } catch { /* sin almacenamiento */ } };

export function getTheme(): Theme {
  const t = recall("tinta.theme");
  return t === "light" || t === "dark" ? t : "system";
}

/** ¿Se está viendo en oscuro ahora mismo? */
export function isDark(): boolean {
  const t = getTheme();
  return t === "dark" || (t === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
}

export const CODE_SIZES = [12, 13, 14, 15, 16, 18];

export function getCodeSize(): number {
  const n = Number(recall("tinta.codeSize"));
  return CODE_SIZES.includes(n) ? n : 14;
}

export const getPdfDark = () => recall("tinta.pdfDark") === "1";

/** Aplica al documento lo guardado (tema, tamaño del código, PDF en oscuro). */
export function applyAppearance(): void {
  const root = document.documentElement;
  const t = getTheme();
  if (t === "system") delete root.dataset.theme; else root.dataset.theme = t;
  root.style.setProperty("--code-size", `${getCodeSize()}px`);
  root.classList.toggle("pdf-dark", getPdfDark());
  window.dispatchEvent(new Event("tinta-theme"));
}

export function setTheme(t: Theme): void { remember("tinta.theme", t); applyAppearance(); }
export function setCodeSize(n: number): void { remember("tinta.codeSize", String(n)); applyAppearance(); }
export function setPdfDark(on: boolean): void { remember("tinta.pdfDark", on ? "1" : "0"); applyAppearance(); }

/** Avisa cuando cambia el tema (por el ajuste o porque cambió el del sistema). */
export function onThemeChange(fn: () => void): void {
  window.addEventListener("tinta-theme", fn);
  window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", fn);
}
