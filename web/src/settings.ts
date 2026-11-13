// Ventana «Configuración» (desde la portada): tu nombre, la API key de OpenRouter
// y los modelos gratuitos del asistente, en orden de preferencia.
import { aiAsk, appInfo, freeModels, getSettings, saveSettings, uninstallApp, type FreeModel, type Settings } from "./api";
import { askConfirm } from "./ui";
import { saveUserName } from "./collab";
import { h } from "./dom";
import { icons } from "./icons";
import { CODE_SIZES, getCodeSize, getPdfDark, getTheme, setCodeSize, setPdfDark, setTheme, type Theme } from "./theme";

const KEYS_URL = "https://openrouter.ai/keys";

export async function openSettings(onSaved?: (s: Settings) => void): Promise<void> {
  let current: Settings;
  try { current = await getSettings(); } catch (e) { alert((e as Error).message); return; }

  let chosen = [...current.models];
  let available: FreeModel[] = [];
  let router = "openrouter/free";
  const byId = new Map<string, FreeModel>();

  const nameInput = h("input", { class: "field", value: current.name, maxlength: "40", placeholder: "Cómo te verán los demás", "aria-label": "Tu nombre" }) as HTMLInputElement;
  const keyInput = h("input", {
    class: "field mono", type: "password", autocomplete: "off", spellcheck: "false", "aria-label": "API key de OpenRouter",
    placeholder: current.has_key ? `Guardada (termina en ${current.key_hint}) · escribe otra para cambiarla` : "sk-or-v1-…",
  }) as HTMLInputElement;
  const removeKey = h("button", { class: "btn small ghost", hidden: !current.has_key, title: "Borrar la key guardada" }, "Quitar");
  let deleteKey = false;
  removeKey.addEventListener("click", () => {
    deleteKey = true;
    keyInput.value = "";
    keyInput.placeholder = "Se quitará al guardar";
    removeKey.hidden = true;
  });

  const chosenList = h("ol", { class: "model-list chosen" });
  const availList = h("ul", { class: "model-list avail" });
  const search = h("input", { class: "field small", type: "search", placeholder: "Buscar modelo…", "aria-label": "Buscar modelo" }) as HTMLInputElement;
  const modelsMsg = h("p", { class: "muted small" }, "Cargando modelos gratuitos de OpenRouter…");
  const testOut = h("p", { class: "muted small test-out" });
  const err = h("p", { class: "error-msg" });

  const label = (id: string) => byId.get(id)?.name || id;
  const meta = (m?: FreeModel) => m
    ? [m.context ? `${Math.round(m.context / 1000)}k de contexto` : "", m.vision ? "ve imágenes" : ""].filter(Boolean).join(" · ")
    : "";

  const render = () => {
    chosenList.replaceChildren(...(chosen.length === 0
      ? [h("li", { class: "empty muted small" }, `Ninguno elegido: se usará el enrutador gratuito de OpenRouter (${router}).`)]
      : chosen.map((id, i) => h("li", {},
          h("span", { class: "rank" }, String(i + 1)),
          h("div", { class: "model-name" }, h("span", {}, label(id)), h("span", { class: "muted small mono" }, id)),
          h("button", { class: "icon-btn", title: "Subir", disabled: i === 0, onclick: () => { [chosen[i - 1], chosen[i]] = [chosen[i], chosen[i - 1]]; render(); } }, icons.up()),
          h("button", { class: "icon-btn", title: "Bajar", disabled: i === chosen.length - 1, onclick: () => { [chosen[i + 1], chosen[i]] = [chosen[i], chosen[i + 1]]; render(); } }, icons.down()),
          h("button", { class: "icon-btn", title: "Quitar", onclick: () => { chosen.splice(i, 1); render(); } }, icons.x()),
        ))));
    const q = search.value.trim().toLowerCase();
    const rest = available.filter((m) => !chosen.includes(m.id) && (!q || m.id.toLowerCase().includes(q) || m.name.toLowerCase().includes(q)));
    availList.replaceChildren(...rest.map((m) => h("li", {},
      h("div", { class: "model-name" }, h("span", {}, m.name || m.id), h("span", { class: "muted small" }, [m.id, meta(m)].filter(Boolean).join(" · "))),
      h("button", { class: "btn small", disabled: chosen.length >= 12, onclick: () => { chosen.push(m.id); render(); } }, icons.plus(), "Añadir"),
    )));
  };
  search.addEventListener("input", render);

  const testBtn = h("button", { class: "btn small" }, icons.sparkle(), "Probar");
  testBtn.addEventListener("click", async () => {
    testOut.className = "muted small test-out";
    testOut.textContent = "Probando…";
    testBtn.disabled = true;
    const t0 = performance.now();
    try {
      await persist();
      const { text, model } = await aiAsk([{ role: "user", content: "Responde solo con la palabra: listo" }]);
      testOut.className = "small test-out ok";
      testOut.textContent = `Respondió ${label(model) || model} en ${((performance.now() - t0) / 1000).toFixed(1)} s: «${text.trim().slice(0, 60)}»`;
    } catch (e) {
      testOut.className = "small test-out err";
      testOut.textContent = (e as Error).message;
    } finally {
      testBtn.disabled = false;
    }
  });

  const persist = async () => {
    const patch: Parameters<typeof saveSettings>[0] = { name: nameInput.value, models: chosen };
    if (keyInput.value.trim()) patch.api_key = keyInput.value.trim();
    else if (deleteKey) patch.api_key = "";
    current = await saveSettings(patch);
    deleteKey = false;
    keyInput.value = "";
    keyInput.placeholder = current.has_key ? `Guardada (termina en ${current.key_hint}) · escribe otra para cambiarla` : "sk-or-v1-…";
    removeKey.hidden = !current.has_key;
    if (current.name) saveUserName(current.name);
    onSaved?.(current);
  };

  // Apariencia: se aplica al momento y se guarda en este navegador.
  const themeSeg = h("div", { class: "segmented", role: "group", "aria-label": "Tema" });
  const paintTheme = () => { for (const b of themeSeg.children) b.classList.toggle("on", (b as HTMLElement).dataset.t === getTheme()); };
  themeSeg.append(...([["system", "Sistema", icons.gear()], ["light", "Claro", icons.sun()], ["dark", "Oscuro", icons.moon()]] as [Theme, string, Element][])
    .map(([t, label, icon]) => h("button", { type: "button", class: "seg", "data-t": t, onclick: () => { setTheme(t); paintTheme(); } }, icon, label)));
  paintTheme();
  // Tamaño de letra: − 14 px + (a juego con el selector de tema; el desplegable nativo no se integra).
  const sizeVal = h("span", { class: "stepper-val", "aria-live": "polite" });
  const step = (d: number) => {
    const i = CODE_SIZES.indexOf(getCodeSize()) + d;
    if (i >= 0 && i < CODE_SIZES.length) { setCodeSize(CODE_SIZES[i]); paintSize(); }
  };
  const down = h("button", { type: "button", class: "seg", title: "Letra más pequeña", "aria-label": "Letra más pequeña", onclick: () => step(-1) }, icons.minus());
  const up = h("button", { type: "button", class: "seg", title: "Letra más grande", "aria-label": "Letra más grande", onclick: () => step(1) }, icons.plus());
  const paintSize = () => {
    const n = getCodeSize(), i = CODE_SIZES.indexOf(n);
    sizeVal.textContent = `${n} px`;
    (down as HTMLButtonElement).disabled = i <= 0;
    (up as HTMLButtonElement).disabled = i >= CODE_SIZES.length - 1;
  };
  paintSize();
  const sizeSel = h("div", { class: "segmented stepper", role: "group", "aria-label": "Tamaño de la letra del código" }, down, sizeVal, up);
  const pdfDark = h("input", { type: "checkbox", checked: getPdfDark() }) as HTMLInputElement;
  pdfDark.addEventListener("change", () => setPdfDark(pdfDark.checked));
  const lookSec = h("section", { class: "settings-sec" },
    h("p", { class: "section-label" }, "Apariencia"),
    h("div", { class: "look-row" }, h("span", {}, "Tema"), themeSeg),
    h("div", { class: "look-row" }, h("span", {}, "Letra del código"), sizeSel),
    h("label", { class: "look-row" }, h("span", {}, "PDF en oscuro cuando el tema es oscuro", h("span", { class: "muted small" }, " · solo cambia cómo se ve aquí, no el archivo")), pdfDark));

  const saveBtn = h("button", { class: "btn primary" }, "Guardar");
  // Aplicación: dónde están los proyectos y, en la app instalada, desinstalar.
  const appSec = h("section", { class: "settings-sec", hidden: true });
  void appInfo().then((info) => {
    appSec.hidden = false;
    appSec.append(
      h("p", { class: "section-label" }, "Aplicación"),
      h("p", { class: "muted small" }, "Tus proyectos están en ", h("code", {}, info.root), "."),
    );
    if (!info.uninstall) return;
    appSec.append(h("div", { class: "row" }, h("button", { class: "btn danger-outline", onclick: async () => {
      const ok = await askConfirm("¿Desinstalar Tinta?",
        (info.uninstall === "windows" ? "Se abrirá el desinstalador de Windows y Tinta se cerrará. " : "Tinta se moverá a la Papelera y se cerrará. ")
        + `Tus proyectos no se borran: siguen en ${info.root}.`, "Desinstalar", true);
      if (!ok) return;
      try { await uninstallApp(); } catch (ex) { err.textContent = (ex as Error).message; }
    } }, icons.trash(), "Desinstalar Tinta")));
  }).catch(() => {});
  const dlg = h("dialog", { class: "modal settings-modal" },
    h("div", { class: "modal-head" },
      h("h2", {}, "Configuración"),
      h("button", { class: "btn ghost close", "aria-label": "Cerrar", onclick: () => dlg.close() }, "✕"),
    ),
    h("section", { class: "settings-sec" },
      h("p", { class: "section-label" }, "Tu nombre"),
      nameInput,
      h("p", { class: "muted small" }, "Aparece junto a tu cursor cuando colaboras."),
    ),
    lookSec,
    h("section", { class: "settings-sec" },
      h("p", { class: "section-label" }, icons.sparkle(), " Asistente de IA"),
      h("p", { class: "muted small" },
        "Usa modelos gratuitos de OpenRouter. Necesitas una API key (gratis): ",
        h("a", { href: KEYS_URL, target: "_blank", rel: "noopener" }, "créala aquí"),
        ". Se guarda solo en este equipo y nunca se envía a los invitados."),
      h("div", { class: "row" }, keyInput, removeKey),
      h("div", { class: "settings-subhead" },
        h("span", {}, "Modelos, en orden de preferencia"),
        h("span", { class: "spacer" }), testBtn),
      h("p", { class: "muted small" }, "Si el primero falla o está saturado, se usa el siguiente. Al final siempre queda el enrutador gratuito de OpenRouter."),
      chosenList, testOut,
      h("div", { class: "settings-subhead" }, h("span", {}, "Modelos gratuitos disponibles"), h("span", { class: "spacer" }), search),
      modelsMsg, availList,
    ),
    appSec,
    err,
    h("div", { class: "modal-actions" },
      h("button", { class: "btn", onclick: () => dlg.close() }, "Cancelar"),
      saveBtn,
    ),
  );
  saveBtn.addEventListener("click", async () => {
    err.textContent = "";
    saveBtn.disabled = true;
    try { await persist(); dlg.close(); } catch (e) { err.textContent = (e as Error).message; } finally { saveBtn.disabled = false; }
  });
  dlg.addEventListener("close", () => dlg.remove());
  document.body.append(dlg);
  dlg.showModal();
  render();

  try {
    const r = await freeModels();
    available = r.models;
    router = r.router;
    for (const m of available) byId.set(m.id, m);
    modelsMsg.textContent = `${available.length} modelos gratuitos ahora mismo. La lista cambia: OpenRouter añade y retira modelos.`;
  } catch (e) {
    modelsMsg.textContent = `No se pudo cargar la lista (${(e as Error).message}). Revisa tu conexión.`;
  }
  render();
}
