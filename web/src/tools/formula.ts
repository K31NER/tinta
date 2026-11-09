// Editor de fórmulas: paleta de plantillas y símbolos + vista previa en vivo (KaTeX).
import { h } from "../dom";
import { aiRow, debounce, loadCss, toolModal, type ToolContext } from "./common";

const FORMULA_AI = String.raw`Convierte la descripción del usuario en una fórmula LaTeX (con amsmath).
Responde SOLO con el código de la fórmula: sin $, sin \[ \], sin \begin{equation}, sin explicación ni bloques de código.
Si hay un código actual y piden cambiarlo, devuelve la fórmula completa ya modificada.
Ejemplos: "integral de 0 a infinito de e a la menos x cuadrado" → \int_0^\infty e^{-x^2}\,dx ; "matriz identidad 2x2" → \begin{pmatrix} 1 & 0 \\ 0 & 1 \end{pmatrix}`;

/** Quita los delimitadores que a veces añaden los modelos ($…$, \[…\], equation). */
const unwrapMath = (s: string) => s.trim()
  .replace(/^\$+|\$+$/g, "")
  .replace(/^\\\[|\\\]$/g, "")
  .replace(/^\\begin\{(equation|align)\*?\}|\\end\{(equation|align)\*?\}$/g, "")
  .trim();

// «‸» marca dónde queda el cursor tras insertar; «□» es un hueco a rellenar.
type Item = [label: string, tex: string, title?: string];
const GROUPS: [string, Item[]][] = [
  ["Estructuras", [
    ["a/b", "\\frac{‸}{□}", "Fracción"],
    ["√x", "\\sqrt{‸}", "Raíz cuadrada"],
    ["ⁿ√x", "\\sqrt[□]{‸}", "Raíz n-ésima"],
    ["xⁿ", "^{‸}", "Exponente"],
    ["xᵢ", "_{‸}", "Subíndice"],
    ["Σ", "\\sum_{i=1}^{n} ‸", "Sumatoria"],
    ["Π", "\\prod_{i=1}^{n} ‸", "Productoria"],
    ["∫", "\\int_{a}^{b} ‸ \\, dx", "Integral definida"],
    ["∬", "\\iint_{D} ‸ \\, dA", "Integral doble"],
    ["lím", "\\lim_{x \\to ‸} ", "Límite"],
    ["d/dx", "\\frac{d‸}{dx}", "Derivada"],
    ["∂/∂x", "\\frac{\\partial ‸}{\\partial x}", "Derivada parcial"],
    ["( )", "\\left( ‸ \\right)", "Paréntesis que se ajustan"],
    ["[ ]", "\\left[ ‸ \\right]", "Corchetes que se ajustan"],
    ["|x|", "\\left| ‸ \\right|", "Valor absoluto"],
    ["‖x‖", "\\left\\| ‸ \\right\\|", "Norma"],
    ["v⃗", "\\vec{‸}", "Vector"],
    ["x̂", "\\hat{‸}", "Sombrero"],
    ["x̄", "\\bar{‸}", "Barra (media)"],
    ["(ⁿₖ)", "\\binom{‸}{□}", "Coeficiente binomial"],
    ["matriz", "\\begin{pmatrix}\n  ‸ & □ \\\\\n  □ & □\n\\end{pmatrix}", "Matriz 2×2"],
    ["det", "\\begin{vmatrix}\n  ‸ & □ \\\\\n  □ & □\n\\end{vmatrix}", "Determinante"],
    ["casos", "\\begin{cases}\n  ‸ & \\text{si } □ \\\\\n  □ & \\text{si no}\n\\end{cases}", "Función por partes"],
    ["texto", "\\text{‸}", "Texto normal dentro de la fórmula"],
  ]],
  ["Griego", [
    ...["alpha", "beta", "gamma", "delta", "epsilon", "theta", "lambda", "mu", "pi", "rho", "sigma", "tau", "phi", "omega"].map((g): Item => [
      String.fromCodePoint(({ alpha: 0x3b1, beta: 0x3b2, gamma: 0x3b3, delta: 0x3b4, epsilon: 0x3b5, theta: 0x3b8, lambda: 0x3bb, mu: 0x3bc, pi: 0x3c0, rho: 0x3c1, sigma: 0x3c3, tau: 0x3c4, phi: 0x3c6, omega: 0x3c9 } as Record<string, number>)[g]),
      `\\${g} `, `\\${g}`]),
    ["Γ", "\\Gamma ", "\\Gamma"], ["Δ", "\\Delta ", "\\Delta"], ["Θ", "\\Theta ", "\\Theta"], ["Λ", "\\Lambda ", "\\Lambda"],
    ["Σ", "\\Sigma ", "\\Sigma"], ["Φ", "\\Phi ", "\\Phi"], ["Ω", "\\Omega ", "\\Omega"],
  ]],
  ["Relaciones y operadores", [
    ["≤", "\\leq "], ["≥", "\\geq "], ["≠", "\\neq "], ["≈", "\\approx "], ["≡", "\\equiv "], ["∝", "\\propto "],
    ["±", "\\pm "], ["×", "\\times "], ["·", "\\cdot "], ["÷", "\\div "], ["∞", "\\infty "], ["∇", "\\nabla "], ["∂", "\\partial "],
    ["→", "\\to "], ["⇒", "\\Rightarrow "], ["⇔", "\\Leftrightarrow "], ["↦", "\\mapsto "],
    ["∀", "\\forall "], ["∃", "\\exists "], ["¬", "\\neg "], ["∧", "\\land "], ["∨", "\\lor "],
    ["…", "\\ldots "], ["⋯", "\\cdots "],
  ]],
  ["Conjuntos", [
    ["∈", "\\in "], ["∉", "\\notin "], ["⊂", "\\subset "], ["⊆", "\\subseteq "], ["∪", "\\cup "], ["∩", "\\cap "],
    ["∖", "\\setminus "], ["∅", "\\emptyset "],
    ["ℕ", "\\mathbb{N}"], ["ℤ", "\\mathbb{Z}"], ["ℚ", "\\mathbb{Q}"], ["ℝ", "\\mathbb{R}"], ["ℂ", "\\mathbb{C}"],
    ["{ }", "\\{ ‸ \\}", "Llaves"],
  ]],
  ["Ejemplos", [
    ["Cuadrática", "x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}"],
    ["Media", "\\bar{x} = \\frac{1}{n} \\sum_{i=1}^{n} x_i"],
    ["Desv. estándar", "s = \\sqrt{\\frac{1}{n-1} \\sum_{i=1}^{n} (x_i - \\bar{x})^2}"],
    ["Normal", "f(x) = \\frac{1}{\\sigma\\sqrt{2\\pi}} e^{-\\frac{(x-\\mu)^2}{2\\sigma^2}}"],
    ["Bayes", "P(A \\mid B) = \\frac{P(B \\mid A)\\, P(A)}{P(B)}"],
    ["Euler", "e^{i\\pi} + 1 = 0"],
    ["Regresión", "y = \\beta_0 + \\beta_1 x + \\varepsilon"],
    ["Taylor", "f(x) = \\sum_{n=0}^{\\infty} \\frac{f^{(n)}(a)}{n!} (x-a)^n"],
  ]],
];

type Mode = "inline" | "display" | "equation";

/** Quita los delimitadores si se abrió con una fórmula seleccionada ($…$, \[…\], equation). */
function unwrap(sel: string): { tex: string; mode: Mode | null } {
  const s = sel.trim();
  let m: RegExpMatchArray | null;
  if ((m = s.match(/^\$\$([\s\S]*)\$\$$/)) || (m = s.match(/^\\\[([\s\S]*)\\\]$/))) return { tex: m[1].trim(), mode: "display" };
  if ((m = s.match(/^\$([\s\S]*)\$$/)) || (m = s.match(/^\\\(([\s\S]*)\\\)$/))) return { tex: m[1].trim(), mode: "inline" };
  if ((m = s.match(/^\\begin\{equation\*?\}([\s\S]*)\\end\{equation\*?\}$/))) return { tex: m[1].replace(/\\label\{[^}]*\}/, "").trim(), mode: "equation" };
  return { tex: s, mode: null };
}

export async function openFormulaTool(ctx: ToolContext): Promise<void> {
  loadCss("/assets/katex/katex.min.css");
  const katexP = import("katex").then((m) => m.default);
  const { body, foot, close } = toolModal("Fórmula", "formula-modal");

  const initial = unwrap(ctx.selection());
  const src = h("textarea", { class: "field formula-src", spellcheck: false, placeholder: "Escribe LaTeX, p. ej. \\frac{a}{b}, o usa la paleta…", rows: "4" });
  src.value = initial.tex;
  const preview = h("div", { class: "formula-preview" });
  const err = h("p", { class: "formula-err" });

  // Inserta en la caja de texto: el cursor va a «‸» y se selecciona el primer «□».
  const put = (tex: string) => {
    const a = src.selectionStart, b = src.selectionEnd;
    const selected = src.value.slice(a, b);
    let snippet = tex.replace("‸", selected || "‸");
    const caretAt = snippet.indexOf("‸");
    snippet = snippet.replace("‸", "");
    src.setRangeText(snippet, a, b, "end");
    if (caretAt >= 0 && !selected) src.setSelectionRange(a + caretAt, a + caretAt);
    const hole = src.value.indexOf("□");
    if (!(caretAt >= 0 && !selected) && hole >= 0) src.setSelectionRange(hole, hole + 1);
    src.focus();
    render();
  };

  const palette = h("div", { class: "palette" });
  const tabs = h("div", { class: "palette-tabs" });
  const showGroup = (i: number) => {
    for (const [j, t] of [...tabs.children].entries()) t.classList.toggle("on", i === j);
    palette.replaceChildren(...GROUPS[i][1].map(([label, tex, title]) =>
      h("button", { class: `pal-btn${GROUPS[i][0] === "Ejemplos" ? " wide" : ""}`, type: "button", title: title ?? tex.replace(/[‸□]/g, ""), onclick: () => put(tex) }, label)));
  };
  GROUPS.forEach(([name], i) => tabs.append(h("button", { type: "button", onclick: () => showGroup(i) }, name)));
  showGroup(0);

  const modeSel = h("div", { class: "seg" });
  let mode: Mode = initial.mode ?? "display";
  const modes: [Mode, string, string][] = [
    ["inline", "En línea", "Dentro del párrafo: $…$"],
    ["display", "Centrada", "En su propia línea, sin número: \\[ … \\]"],
    ["equation", "Numerada", "Con número para citarla: equation + \\label"],
  ];
  const labelInput = h("input", { class: "field label-field", placeholder: "eq:nombre (opcional)", spellcheck: false });
  const setMode = (m: Mode) => {
    mode = m;
    for (const b of modeSel.querySelectorAll<HTMLElement>("button")) b.classList.toggle("on", b.dataset.mode === m);
    labelInput.hidden = m !== "equation";
    render();
  };
  for (const [m, label, title] of modes) modeSel.append(h("button", { type: "button", "data-mode": m, title, onclick: () => setMode(m) }, label));

  const render = debounce(async () => {
    const katex = await katexP;
    const tex = src.value.replace(/□/g, "\\square ");
    if (!tex.trim()) { preview.replaceChildren(h("span", { class: "muted" }, "Vista previa")); err.textContent = ""; return; }
    try {
      katex.render(tex, preview, { displayMode: mode !== "inline", throwOnError: true, strict: "ignore" });
      err.textContent = "";
    } catch (e) {
      err.textContent = String((e as Error).message).replace(/^KaTeX parse error: /, "");
      katex.render(tex, preview, { displayMode: mode !== "inline", throwOnError: false, strict: "ignore" });
    }
  }, 120);
  src.addEventListener("input", render);

  const insert = async () => {
    const tex = src.value.trim();
    if (!tex) { src.focus(); return; }
    if (tex.includes("□")) { ctx.status("Quedan huecos □ por rellenar en la fórmula", "err"); src.setSelectionRange(src.value.indexOf("□"), src.value.indexOf("□") + 1); src.focus(); return; }
    const label = labelInput.value.trim();
    const out = mode === "inline" ? `$${tex}$`
      : mode === "display" ? `\\[\n  ${tex.replace(/\n/g, "\n  ")}\n\\]\n`
      : `\\begin{equation}\n  ${tex.replace(/\n/g, "\n  ")}${label ? `\n  \\label{${label}}` : ""}\n\\end{equation}\n`;
    ctx.insert(out);
    close();
    // amsmath para matrices/casos/\text; amssymb para \mathbb y compañía.
    const added = await ctx.ensurePreamble([
      { test: /\\usepackage(\[[^\]]*\])?\{[^}]*\bamsmath\b/, line: "\\usepackage{amsmath}" },
      ...(/\\mathbb|\\square|\\varnothing/.test(tex) ? [{ test: /\\usepackage(\[[^\]]*\])?\{[^}]*\bamssymb\b/, line: "\\usepackage{amssymb}" }] : []),
    ]).catch(() => []);
    ctx.status(added.length ? `Fórmula insertada · añadido al preámbulo: ${added.join(" ")}` : "Fórmula insertada", "ok");
  };
  src.addEventListener("keydown", (e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); void insert(); } });

  body.append(
    ...(ctx.ai ? [aiRow({
      placeholder: "Descríbela con palabras, p. ej. «fórmula general de la ecuación cuadrática»",
      system: FORMULA_AI,
      current: () => src.value,
      apply: (code) => { src.value = unwrapMath(code); src.dispatchEvent(new Event("input")); src.focus(); },
      validate: async (code) => {
        const katex = await katexP;
        try { katex.renderToString(unwrapMath(code), { displayMode: true, throwOnError: true }); return null; } catch (e) { return (e as Error).message; }
      },
    })] : []),
    tabs, palette,
    h("div", { class: "formula-edit" }, src, h("div", { class: "formula-out" }, preview, err)),
  );
  foot.append(
    h("div", { class: "foot-left" }, modeSel, labelInput),
    h("div", { class: "foot-right" },
      h("span", { class: "muted small" }, "Ctrl+Enter"),
      h("button", { class: "btn", onclick: close }, "Cancelar"),
      h("button", { class: "btn primary", onclick: () => void insert() }, "Insertar")),
  );
  setMode(mode);
  src.focus();
}
