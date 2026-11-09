// Diálogos propios (en lugar de prompt/confirm del navegador: no todos los
// WebView de las apps de escritorio los muestran, y así encajan con el diseño).
import { h } from "./dom";

function modal(build: (close: (v: unknown) => void) => HTMLElement[]): Promise<unknown> {
  return new Promise((resolve) => {
    let done = false;
    const close = (v: unknown) => {
      if (done) return;
      done = true;
      dlg.close();
      dlg.remove();
      resolve(v);
    };
    const dlg = h("dialog", { class: "modal small-modal" }, ...build(close));
    dlg.addEventListener("cancel", (e) => { e.preventDefault(); close(null); });
    document.body.append(dlg);
    dlg.showModal();
  });
}

/** Pide un texto. Devuelve null si se cancela. */
export async function askText(title: string, opts: { label?: string; value?: string; ok?: string; required?: boolean } = {}): Promise<string | null> {
  const input = h("input", { class: "field", value: opts.value ?? "", "aria-label": title, autocomplete: "off", spellcheck: false });
  const v = await modal((close) => {
    const submit = (e: Event) => {
      e.preventDefault();
      const t = input.value.trim();
      if (t) close(t); else input.focus();
    };
    queueMicrotask(() => { input.focus(); input.select(); });
    return [
      h("form", { onsubmit: submit },
        h("h2", {}, title),
        opts.label ? h("p", { class: "muted" }, opts.label) : null,
        input,
        h("div", { class: "modal-actions" },
          opts.required ? null : h("button", { type: "button", class: "btn", onclick: () => close(null) }, "Cancelar"),
          h("button", { type: "submit", class: "btn primary" }, opts.ok ?? "Aceptar"),
        ),
      ),
    ];
  });
  return typeof v === "string" ? v : null;
}

/** Pide confirmación. */
export async function askConfirm(title: string, message: string, ok = "Aceptar", danger = false): Promise<boolean> {
  const v = await modal((close) => {
    const okBtn = h("button", { class: `btn ${danger ? "danger" : "primary"}`, onclick: () => close(true) }, ok);
    queueMicrotask(() => okBtn.focus());
    return [
      h("h2", {}, title),
      h("p", { class: "muted" }, message),
      h("div", { class: "modal-actions" }, h("button", { class: "btn", onclick: () => close(false) }, "Cancelar"), okBtn),
    ];
  });
  return v === true;
}
