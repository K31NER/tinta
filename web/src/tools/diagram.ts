// Diagramas con sintaxis Mermaid: se escriben como texto, se ven al momento y se
// guardan como figuras/<nombre>.mmd (fuente, se puede volver a editar) + .png (para LaTeX).
import { fileUrl, putFile } from "../api";
import { h } from "../dom";
import { askConfirm } from "../ui";
import { aiRow, debounce, figureBlock, freePath, latexEscape, slug, toolModal, type ToolContext } from "./common";

const DIAGRAM_AI = `Escribe un diagrama en sintaxis Mermaid a partir de la descripción del usuario.
Responde SOLO con el código Mermaid, sin bloques de código ni explicación. Elige el tipo adecuado: flowchart TD o LR, sequenceDiagram, stateDiagram-v2, classDiagram, erDiagram, gantt, pie, mindmap o timeline.
Escribe los textos en el idioma del usuario y pon entre comillas las etiquetas con tildes, paréntesis u otros signos, por ejemplo A["Decisión (sí/no)"].
Si hay un código actual y piden cambios, devuelve el diagrama completo ya modificado.`;

const TEMPLATES: [string, string][] = [
  ["Flujo", `flowchart TD
    A[Usuario abre la app] --> B{¿Tiene sesión?}
    B -- Sí --> C[Panel principal]
    B -- No --> D[Pantalla de login]
    D --> E[(Base de datos)]
    E --> C`],
  ["Flujo horizontal", `flowchart LR
    Entrada --> Proceso --> Salida
    Proceso -.-> Registro[(Log)]`],
  ["Secuencia", `sequenceDiagram
    actor U as Usuario
    participant F as Frontend
    participant A as API
    participant D as Base de datos
    U->>F: Pulsa «Guardar»
    F->>A: POST /documentos
    A->>D: INSERT
    D-->>A: ok
    A-->>F: 201 Creado
    F-->>U: «Guardado»`],
  ["Estados", `stateDiagram-v2
    [*] --> Borrador
    Borrador --> Revisión: enviar
    Revisión --> Borrador: cambios
    Revisión --> Publicado: aprobar
    Publicado --> [*]`],
  ["Clases", `classDiagram
    class Usuario {
      +String nombre
      +String correo
      +iniciarSesion()
    }
    class Pedido {
      +int id
      +Date fecha
      +total() float
    }
    Usuario "1" --> "*" Pedido : realiza`],
  ["Entidad-relación", `erDiagram
    CLIENTE ||--o{ PEDIDO : hace
    PEDIDO ||--|{ LINEA : contiene
    PRODUCTO ||--o{ LINEA : aparece_en
    CLIENTE {
      int id
      string nombre
    }`],
  ["Gantt", `gantt
    title Plan de la tesis
    dateFormat YYYY-MM-DD
    section Investigación
    Revisión bibliográfica :a1, 2025-01-06, 30d
    Diseño del estudio     :after a1, 20d
    section Escritura
    Borrador               :2025-03-01, 45d
    Correcciones           :15d`],
  ["Mapa mental", `mindmap
  root((Proyecto))
    Objetivos
      Generales
      Específicos
    Método
      Encuestas
      Entrevistas
    Resultados`],
  ["Línea de tiempo", `timeline
    title Historia del proyecto
    2023 : Idea inicial
    2024 : Prototipo : Primeros usuarios
    2025 : Versión 1.0`],
  ["Pastel", `pie title Uso del tiempo
    "Escribir" : 45
    "Leer" : 30
    "Reuniones" : 25`],
];

let mermaidP: Promise<typeof import("mermaid").default> | null = null;
function loadMermaid() {
  mermaidP ??= import("mermaid").then(({ default: m }) => {
    m.initialize({
      startOnLoad: false,
      securityLevel: "strict",
      theme: "neutral",
      fontFamily: "Inter, 'Segoe UI', system-ui, sans-serif",
      // Etiquetas como texto SVG (no HTML): así el PNG se puede generar en un canvas.
      htmlLabels: false,
      flowchart: { htmlLabels: false, curve: "basis" },
      themeVariables: { fontSize: "15px" },
    });
    return m;
  });
  return mermaidP;
}

/** SVG → PNG con fondo blanco a `scale`× (nítido al imprimir). */
async function svgToPng(svgText: string, scale = 3): Promise<Blob> {
  const doc = new DOMParser().parseFromString(svgText, "image/svg+xml");
  const svg = doc.documentElement;
  const vb = (svg.getAttribute("viewBox") ?? "0 0 800 600").split(/[\s,]+/).map(Number);
  const [w, hgt] = [vb[2], vb[3]];
  svg.setAttribute("width", String(w));
  svg.setAttribute("height", String(hgt));
  svg.removeAttribute("style");
  const url = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(svg)], { type: "image/svg+xml" }));
  try {
    const img = new Image();
    img.src = url;
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = Math.ceil(w * scale);
    canvas.height = Math.ceil(hgt * scale);
    const g = canvas.getContext("2d")!;
    g.fillStyle = "#fff";
    g.fillRect(0, 0, canvas.width, canvas.height);
    g.drawImage(img, 0, 0, canvas.width, canvas.height);
    return await new Promise<Blob>((res, rej) => canvas.toBlob((b) => (b ? res(b) : rej(new Error("No se pudo generar la imagen"))), "image/png"));
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** Abre el editor de diagramas. Con `path` (un .mmd del proyecto) lo edita; sin él, crea uno nuevo. */
export async function openDiagramTool(ctx: ToolContext, path?: string): Promise<void> {
  const editing = !!path;
  const { body, foot, close } = toolModal(editing ? `Diagrama · ${path}` : "Diagrama", "diagram-modal");
  const files = new Set(await ctx.files());

  const src = h("textarea", { class: "field diagram-src", spellcheck: false });
  const preview = h("div", { class: "diagram-preview" });
  const err = h("pre", { class: "diagram-err", hidden: true });
  const nameIn = h("input", { class: "field", placeholder: "nombre", spellcheck: false, value: editing ? path!.replace(/^.*\//, "").replace(/\.mmd$/, "") : "diagrama" });
  const caption = h("input", { class: "field", placeholder: "Pie de figura (\\caption, opcional)" });
  const width = h("select", { class: "field" },
    h("option", { value: "\\linewidth" }, "Ancho completo"),
    h("option", { value: "0.8\\linewidth" }, "80 %"),
    h("option", { value: "0.6\\linewidth" }, "60 %"),
    h("option", { value: "0.4\\linewidth" }, "40 %"));
  const saveBtn = h("button", { class: "btn primary" }, editing ? "Guardar cambios" : "Insertar diagrama");
  let lastSvg = "";
  let original = "";

  if (editing) {
    try { src.value = original = await (await fetch(fileUrl(ctx.project, path!))).text(); } catch { /* vacío */ }
    nameIn.disabled = true;
  } else {
    src.value = original = TEMPLATES[0][1];
  }

  let seq = 0;
  const render = debounce(async () => {
    const id = ++seq;
    const m = await loadMermaid();
    const text = src.value.trim();
    if (!text) { preview.replaceChildren(h("p", { class: "muted" }, "Escribe un diagrama o elige una plantilla.")); lastSvg = ""; return; }
    try {
      await m.parse(text);
      const { svg } = await m.render(`tinta-mmd-${id}`, text);
      if (id !== seq) return;
      lastSvg = svg;
      preview.innerHTML = svg; // SVG generado por Mermaid con securityLevel «strict» (saneado con DOMPurify)
      err.hidden = true;
    } catch (e) {
      if (id !== seq) return;
      err.hidden = false;
      err.textContent = String((e as Error).message ?? e).split("\n").slice(0, 6).join("\n");
      document.querySelectorAll(`[id^="dtinta-mmd-"]`).forEach((n) => n.remove()); // restos que deja Mermaid al fallar
    }
  }, 250);
  src.addEventListener("input", render);
  src.addEventListener("keydown", (e) => {
    if (e.key === "Tab") { e.preventDefault(); src.setRangeText("    ", src.selectionStart, src.selectionEnd, "end"); render(); }
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); saveBtn.click(); }
  });

  const tpl = h("div", { class: "palette-tabs tpl-tabs" }, ...TEMPLATES.map(([name, text]) => h("button", {
    type: "button",
    onclick: async () => {
      if (src.value.trim() !== original.trim() && src.value.trim() && !(await askConfirm("Cambiar de plantilla", "Se reemplazará lo que has escrito en el diagrama.", "Reemplazar"))) return;
      src.value = original = text;
      render();
    },
  }, name)));

  saveBtn.addEventListener("click", async () => {
    if (!lastSvg || !err.hidden) { ctx.status("Corrige el diagrama antes de guardarlo", "err"); return; }
    saveBtn.disabled = true;
    try {
      const png = await svgToPng(lastSvg);
      if (editing) {
        const pngPath = path!.replace(/\.mmd$/, ".png");
        await putFile(ctx.project, path!, src.value, true);
        await putFile(ctx.project, pngPath, png, true);
        close();
        ctx.status(`Diagrama actualizado (${pngPath}) · se verá al compilar`, "ok");
      } else {
        const base = `figuras/${slug(nameIn.value, "diagrama")}`;
        // Mismo nombre libre para el .mmd y el .png.
        let mmd = freePath(files, base, "mmd");
        while (files.has(mmd.replace(/\.mmd$/, ".png"))) mmd = freePath(new Set([...files, mmd]), base, "mmd");
        const pngPath = mmd.replace(/\.mmd$/, ".png");
        await putFile(ctx.project, mmd, src.value);
        await putFile(ctx.project, pngPath, png);
        const labelKey = `fig:${pngPath.replace(/^figuras\//, "").replace(/\.png$/, "")}`;
        ctx.insert(figureBlock(`\\includegraphics[width=${width.value}]{${pngPath}}`, latexEscape(caption.value.trim()), labelKey));
        close();
        const added = await ctx.ensurePreamble([{ test: /\\usepackage(\[[^\]]*\])?\{[^}]*\bgraphicx\b/, line: "\\usepackage{graphicx}" }]).catch(() => []);
        ctx.status(`Diagrama guardado en ${mmd} (+ .png)${added.length ? " · añadido graphicx" : ""} · para editarlo, ábrelo desde Archivos`, "ok");
      }
      void ctx.refreshFiles();
    } catch (e) {
      ctx.status((e as Error).message, "err");
    } finally {
      saveBtn.disabled = false;
    }
  });

  body.append(
    ...(ctx.ai ? [aiRow({
      placeholder: "Descríbelo, p. ej. «proceso de compra: carrito, pago y envío, con decisión si hay stock»",
      system: DIAGRAM_AI,
      current: () => src.value,
      apply: (code) => { src.value = code; src.dispatchEvent(new Event("input")); },
      validate: async (code) => {
        try { await (await loadMermaid()).parse(code); return null; } catch (e) { return (e as Error).message; }
      },
    })] : []),
    ...(editing ? [] : [tpl]),
    h("div", { class: "diagram-layout" },
      h("div", { class: "diagram-left" }, src,
        h("p", { class: "muted small" }, "Sintaxis Mermaid: «A --> B» une nodos, [texto] caja, {texto} decisión, (texto) redondeado. Ctrl+Enter guarda.")),
      h("div", { class: "diagram-right" }, preview, err)),
  );
  foot.append(
    editing ? h("span", { class: "muted small" }, "Se sobrescriben el .mmd y su .png; el documento no cambia.")
      : h("div", { class: "foot-left" }, h("label", { class: "lbl inline" }, "Nombre", nameIn), h("label", { class: "lbl inline" }, "Ancho", width), caption),
    h("div", { class: "foot-right" }, h("button", { class: "btn", onclick: close }, "Cancelar"), saveBtn),
  );
  render();
  src.focus();
}
