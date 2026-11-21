// Sección «Nube» de la portada: destinos, añadir uno, cuándo respaldar y estado de
// cada proyecto. El estado se refresca cada 3 s mientras la sección está a la vista.
import {
  addDestination, backUpAgain, backupNow, downloadRemoteProject, getCloud, listRemoteProjects, removeDestination,
  setCloudExcluded, setCloudSchedule, setPrimaryDestination, testDestination,
  type CloudDestination, type CloudMode, type CloudOverview, type CloudProjectStatus, type RemoteProject,
} from "../api";
import { h } from "../dom";
import { icons } from "../icons";
import { askConfirm } from "../ui";
import { PROVIDERS, credsFrom, providerById, type Provider } from "./providers";
import { listsSignature } from "./signature";
import { ago } from "./picks";

const INTERVALS = [5, 15, 30, 60];
const POLL_MS = 3000;

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/** Logo del proveedor en su recuadro (o un icono neutro si es desconocido). */
const logoTile = (provider: string, cls = "cloud-tile") => {
  const p = providerById(provider);
  return h("span", { class: cls, "aria-hidden": "true" }, p ? p.logo() : icons.cloud());
};

/** Texto y tono del estado de un proyecto. */
function projectState(st: CloudProjectStatus | undefined, excluded: boolean): { text: string; tone: "ok" | "warn" | "error" | "muted" | "busy" } {
  if (excluded) return { text: "No se respalda en este equipo", tone: "muted" };
  if (!st) return { text: "Pendiente", tone: "muted" };
  switch (st.state) {
    case "running": return { text: "Subiendo…", tone: "busy" };
    case "up_to_date": return { text: "Al día", tone: "ok" };
    case "uploaded": return { text: typeof st.files === "number" && st.files > 0 ? `Al día · ${plural(st.files, "archivo subido", "archivos subidos")}` : "Al día", tone: "ok" };
    case "pulled": return { text: typeof st.files === "number" && st.files > 0 ? `Al día · ${plural(st.files, "archivo traído", "archivos traídos")} de la nube` : "Al día · traído de la nube", tone: "ok" };
    case "conflict": {
      const n = Array.isArray(st.files) ? st.files.length : 0;
      const base = n ? `Conflicto en ${plural(n, "archivo", "archivos")}` : "Conflicto";
      // `message`: se eligió, pero no se pudo aplicar (p. ej. al subir); el conflicto sigue.
      return { text: st.message ? `${base} · no se pudo aplicar: ${st.message}` : base, tone: "warn" };
    }
    case "deleted_elsewhere":
      return st.moved_to_trash
        ? { text: `Borrado desde ${st.by || "otro equipo"}: se movió a la papelera`, tone: "muted" }
        : { text: `Borrado desde ${st.by || "otro equipo"}, pero aquí tiene cambios sin subir: ya no se sincroniza`, tone: "warn" };
    case "error": return { text: `Error: ${st.message ?? "no se pudo respaldar"}`, tone: "error" };
  }
  return { text: "Pendiente", tone: "muted" };
}

/** Panel de la nube para la portada. `projects` da los nombres de los proyectos de aquí.
 *  `phone`: solo destinos y añadir uno (el teléfono baja solo; no hay programa ni lista de proyectos). */
export function cloudPane(opts: { projects: () => string[]; onChange: () => void; phone?: boolean }) {
  let data: CloudOverview | null = null;
  let remotes: RemoteProject[] = [];
  let remotesError = "";
  let poll: number | undefined;
  let visible = false;
  let chosen: Provider | null = null;
  /** Resultado de «Probar» por destino; se ve unos segundos y vuelve el estado normal. */
  const tested = new Map<string, { ok: boolean; text: string; at: number }>();
  const TESTED_MS = 15000;

  const err = h("div", { class: "error-msg", role: "alert" });
  const alert = h("div", { class: "cloud-alert", role: "alert", hidden: true });
  const destList = h("div", { class: "cloud-dests" });
  const projList = h("div", { class: "cloud-projs" });

  const fail = (e: unknown) => { err.textContent = (e as Error).message; };
  /** Acciones en curso sobre las listas: mientras haya alguna, el refresco no las reconstruye. */
  let inFlight = 0;
  /** Firma de lo último pintado en las listas. */
  let lastSig = "";
  /** Ejecuta una acción de una fila: desactiva su control, y al terminar repinta. */
  const act = async (el: HTMLButtonElement | HTMLInputElement, run: () => Promise<void>) => {
    el.disabled = true;
    inFlight++;
    err.textContent = "";
    try { await run(); } catch (e) { fail(e); } finally { inFlight--; }
    el.disabled = false;
    // Tras una acción se repinta siempre: su control pudo quedar con otro texto («Probando…»).
    lastSig = "";
    paint();
  };
  const settings = () => data?.settings;
  const dests = () => settings()?.destinations ?? [];

  const reload = async () => {
    data = await getCloud();
  };
  const reloadRemotes = async () => {
    if (opts.phone || !dests().length) { remotes = []; remotesError = ""; return; }
    try { remotes = await listRemoteProjects(); remotesError = ""; } catch (e) { remotesError = (e as Error).message; }
  };
  /** Vuelve a leer el estado y repinta (y la barra lateral, por el número de destinos). */
  const refresh = async () => {
    try { await reload(); paint(); opts.onChange(); } catch (e) { fail(e); }
  };

  // ── Tus destinos ──
  const destRow = (d: CloudDestination) => {
    const p = providerById(d.provider);
    const st = data?.status.destinations.find((x) => x.id === d.id);
    const t = tested.get(d.id);
    let line: HTMLElement;
    if (t) line = h("span", { class: `cloud-state ${t.ok ? "ok" : "error"}` }, t.text);
    else if (st?.error) line = h("span", { class: "cloud-state error" }, `Error: ${st.error}`);
    else if (st?.last_ok) line = h("span", { class: "cloud-state ok" }, `${opts.phone ? "Última sincronización" : "Último respaldo"} ${ago(st.last_ok)}`);
    else line = h("span", { class: "cloud-state muted" }, opts.phone ? "Pendiente: aún no se ha sincronizado" : "Pendiente: aún no se ha respaldado nada aquí");
    const busy = (b: HTMLButtonElement, run: () => Promise<void>) => () => void act(b, run);
    const key = (k: string) => `d:${d.id}:${k}`;
    const probar = h("button", { class: "btn small", "data-key": key("probar") }, "Probar") as HTMLButtonElement;
    probar.addEventListener("click", busy(probar, async () => {
      probar.textContent = "Probando…";
      try {
        await testDestination(d.id);
        tested.set(d.id, { ok: true, text: "Conexión correcta: se pudo escribir, leer y borrar", at: Date.now() });
      } catch (e) {
        tested.set(d.id, { ok: false, text: (e as Error).message, at: Date.now() });
      }
    }));
    const principal = h("button", { class: "btn small", "data-key": key("principal"), title: "Del destino principal se traen los cambios de otros equipos" }, "Principal") as HTMLButtonElement;
    principal.addEventListener("click", busy(principal, async () => { await setPrimaryDestination(d.id); await refresh(); }));
    const quitar = h("button", { class: "btn small danger", "data-key": key("quitar") }, "Quitar") as HTMLButtonElement;
    quitar.addEventListener("click", busy(quitar, async () => {
      const ok = await askConfirm(`¿Quitar «${d.label}»?`,
        "Tinta dejará de respaldar en este destino y olvidará sus claves. Lo que ya está en la nube no se borra.", "Quitar", true);
      if (!ok) return;
      await removeDestination(d.id);
      tested.delete(d.id);
      await refresh();
    }));
    return h("div", { class: "cloud-dest" },
      logoTile(d.provider),
      h("div", { class: "cloud-dest-info" },
        h("div", { class: "cloud-dest-name" },
          h("strong", {}, d.label),
          d.primary && dests().length > 1 ? h("span", { class: "cloud-badge" }, "Principal") : null,
          h("span", { class: "muted" }, ` · ${d.kind === "s3" ? "bucket" : "usuario"} `, h("code", {}, d.summary)),
          p && p.name !== d.label ? h("span", { class: "muted" }, ` · ${p.name}`) : null),
        line),
      h("div", { class: "cloud-dest-actions" }, probar, d.primary ? null : principal, quitar));
  };

  // ── Añadir un destino ──
  const provGrid = h("div", { class: "cloud-providers", role: "radiogroup", "aria-label": "Servicio" });
  const form = h("form", { class: "cloud-form", hidden: true });
  const paintGrid = () => {
    for (const b of provGrid.children) {
      const on = (b as HTMLElement).dataset.id === chosen?.id;
      b.classList.toggle("on", on);
      b.setAttribute("aria-checked", String(on));
    }
  };
  provGrid.append(...PROVIDERS.map((p) => h("button", {
    type: "button", class: "cloud-provider", role: "radio", "data-id": p.id, "aria-checked": "false",
    onclick: () => choose(chosen?.id === p.id ? null : p),
  }, logoTile(p.id, "cloud-tile big"), h("strong", {}, p.name), h("span", {}, p.tag))));

  const choose = (p: Provider | null) => {
    chosen = p;
    paintGrid();
    form.hidden = !p;
    if (!p) { form.replaceChildren(); return; }
    const inputs = new Map<string, HTMLInputElement>();
    const msg = h("p", { class: "error-msg", role: "alert" });
    const fields = p.fields.map((f) => {
      const input = h("input", {
        class: `field${f.secret || f.key === "access_key" ? " mono" : ""}`, name: f.key, placeholder: f.placeholder,
        type: f.secret ? "password" : "text", autocomplete: f.secret ? "new-password" : "off", spellcheck: "false",
        "aria-label": f.label,
      }) as HTMLInputElement;
      inputs.set(f.key, input);
      return h("label", { class: "field-label" },
        h("span", {}, f.label, f.optional ? h("span", { class: "muted" }, " (opcional)") : null),
        input,
        f.hint ? h("span", { class: "cloud-hint" }, f.hint) : null);
    });
    const save = h("button", { type: "submit", class: "btn primary" }, "Probar y guardar") as HTMLButtonElement;
    form.onsubmit = async (e: Event) => {
      e.preventDefault();
      const values: Record<string, string> = {};
      for (const f of p.fields) {
        const v = inputs.get(f.key)!.value.trim();
        if (!v && !f.optional) { msg.textContent = `Falta «${f.label}».`; inputs.get(f.key)!.focus(); return; }
        values[f.key] = v;
      }
      save.disabled = true;
      save.textContent = "Probando…";
      msg.textContent = "";
      try {
        await addDestination(p.id, p.name, credsFrom(p, values));
        choose(null);
        await refresh();
        void reloadRemotes().then(paint);
      } catch (ex) {
        msg.textContent = (ex as Error).message;
      }
      save.disabled = false;
      save.textContent = "Probar y guardar";
    };
    form.replaceChildren(
      h("div", { class: "cloud-form-head" },
        logoTile(p.id),
        h("strong", {}, p.name),
        p.help ? h("a", { class: "cloud-help", href: p.help, target: "_blank", rel: "noopener noreferrer" }, "¿Dónde consigo las claves?", icons.external()) : null),
      h("div", { class: "cloud-fields" }, ...fields),
      h("p", { class: "cloud-hint" }, "Antes de guardar, Tinta escribe, lee y borra un archivo de prueba. Las claves se quedan en este equipo y nunca se muestran enteras."),
      msg,
      h("div", { class: "cloud-form-actions" },
        h("button", { type: "button", class: "btn", onclick: () => choose(null) }, "Cancelar"),
        save));
    inputs.get(p.fields[0].key)?.focus();
  };

  // ── Cuándo respaldar ──
  const modeSeg = h("div", { class: "segmented", role: "group", "aria-label": "Cuándo respaldar" });
  const intervalSel = h("select", { class: "field cloud-interval", "aria-label": "Cada cuántos minutos" },
    ...INTERVALS.map((n) => h("option", { value: String(n) }, n === 60 ? "1 hora" : `${n} min`))) as HTMLSelectElement;
  const syncBox = h("input", { type: "checkbox" }) as HTMLInputElement;
  const deviceLine = h("p", { class: "cloud-hint" });
  const backupBtn = h("button", { class: "btn primary" }, icons.upload(), "Respaldar ahora") as HTMLButtonElement;
  const MODES: [CloudMode, string][] = [["save", "Al guardar"], ["interval", "Cada…"], ["manual", "Solo manual"]];
  modeSeg.append(...MODES.map(([m, label]) => h("button", { type: "button", class: "seg", "data-m": m, onclick: () => void schedule({ mode: m }) }, label)));
  const schedule = async (patch: { mode?: CloudMode; interval_min?: number; sync?: boolean }) => {
    const s = settings();
    if (!s) return;
    err.textContent = "";
    try {
      await setCloudSchedule(patch.mode ?? s.mode, patch.interval_min ?? s.interval_min, patch.sync ?? s.sync);
      await refresh();
    } catch (e) { fail(e); paint(); }
  };
  intervalSel.addEventListener("change", () => void schedule({ mode: "interval", interval_min: Number(intervalSel.value) }));
  syncBox.addEventListener("change", () => void schedule({ sync: syncBox.checked }));
  backupBtn.addEventListener("click", async () => {
    backupBtn.disabled = true;
    err.textContent = "";
    try { await backupNow(); } catch (e) { fail(e); }
    // Enseguida se ve «Subiendo…» en los proyectos.
    window.setTimeout(() => { void refresh().then(() => { backupBtn.disabled = !dests().length; }); void reloadRemotes().then(paint); }, 400);
  });
  const paintSchedule = () => {
    const s = settings();
    if (!s) return;
    for (const b of modeSeg.children) {
      const m = (b as HTMLElement).dataset.m as CloudMode;
      b.classList.toggle("on", m === s.mode);
      b.setAttribute("aria-pressed", String(m === s.mode));
    }
    intervalSel.hidden = s.mode !== "interval";
    if (document.activeElement !== intervalSel) intervalSel.value = String(INTERVALS.includes(s.interval_min) ? s.interval_min : 30);
    syncBox.checked = s.sync;
    backupBtn.disabled = !s.destinations.length;
    deviceLine.textContent = s.mode === "save"
      ? "Se sube un minuto después de dejar de guardar, como mucho una vez por minuto y proyecto."
      : s.mode === "interval" ? `Cada ${s.interval_min} minutos se suben los proyectos que cambiaron.`
      : "Solo se respalda cuando pulsas «Respaldar ahora».";
  };

  // ── Proyectos ──
  const projRow = (name: string) => {
    const s = settings()!;
    const st = data?.status.projects[name];
    const excluded = s.excluded.includes(name);
    const { text, tone } = projectState(st, excluded);
    const box = h("input", { type: "checkbox", checked: excluded, "data-key": `p:${name}:excluir` }) as HTMLInputElement;
    box.addEventListener("change", () => void act(box, async () => {
      try { await setCloudExcluded(name, box.checked); await refresh(); } catch (e) { box.checked = !box.checked; throw e; }
    }));
    const skipped = !excluded ? st?.skipped ?? [] : [];
    const actions: HTMLElement[] = [];
    if (!excluded && st?.state === "conflict") {
      actions.push(h("a", { class: "btn small", href: `/nube/conflictos/${encodeURIComponent(name)}` }, "Ver conflictos"));
    }
    if (!excluded && st?.state === "deleted_elsewhere" && !st.moved_to_trash) {
      const again = h("button", { class: "btn small", "data-key": `p:${name}:otra-vez`, title: "Se respalda otra vez como un proyecto nuevo en la nube" }, "Volver a respaldar") as HTMLButtonElement;
      again.addEventListener("click", () => void act(again, async () => { await backUpAgain(name); await refresh(); }));
      actions.push(again);
    }
    return h("div", { class: "cloud-proj" },
      h("div", { class: "cloud-proj-info" },
        h("a", { class: "cloud-proj-name", href: `/p/${encodeURIComponent(name)}` }, name),
        h("span", { class: `cloud-state ${tone}` }, text),
        skipped.length ? h("span", { class: "cloud-state warn" },
          `${plural(skipped.length, "archivo no se respalda", "archivos no se respaldan")} por su nombre: ${skipped.slice(0, 5).join(", ")}${skipped.length > 5 ? "…" : ""}`) : null),
      h("div", { class: "cloud-proj-actions" },
        ...actions,
        h("label", { class: "cloud-check small" }, box, h("span", {}, "No respaldar este proyecto"))));
  };
  const remoteRow = (r: RemoteProject) => {
    const btn = h("button", { class: "btn small", "data-key": `r:${r.id}:descargar` }, icons.download(), "Descargar") as HTMLButtonElement;
    btn.addEventListener("click", () => void act(btn, async () => {
      const name = await downloadRemoteProject(r.id);
      location.href = `/p/${encodeURIComponent(name)}`;
    }));
    return h("div", { class: "cloud-proj" },
      h("div", { class: "cloud-proj-info" },
        h("span", { class: "cloud-proj-name" }, r.name),
        h("span", { class: "cloud-state muted" }, `Solo en la nube · desde ${r.device_name || "otro equipo"}, ${ago(r.time)}`)),
      h("div", { class: "cloud-proj-actions" }, btn));
  };

  const section = (title: string, ...body: (Node | null)[]) => h("section", { class: "cloud-section" }, h("h2", { class: "cloud-title" }, title), ...body);

  // Las secciones se construyen una vez: el refresco periódico no toca el formulario.
  const root = h("div", { class: "cloud" },
    err, alert,
    section("Tus destinos", destList),
    section("Añadir un destino", provGrid, form),
    opts.phone ? null : section("Cuándo respaldar",
      h("div", { class: "cloud-row" }, modeSeg, intervalSel),
      deviceLine,
      h("div", { class: "cloud-row" },
        h("label", { class: "cloud-check" }, syncBox, h("span", {}, "Sincronizar: traer también los cambios hechos en otros equipos")),
        h("span", { class: "spacer" }),
        backupBtn)),
    opts.phone ? null : section("Proyectos", projList));

  function paint() {
    if (!data) return;
    const health = data.error ?? data.status.health;
    alert.hidden = !health;
    alert.textContent = health ? `${health}` : "";
    paintSchedule();
    // Durante una acción de una fila no se tocan las listas (su botón sigue desactivado).
    if (inFlight > 0) return;
    const ds = dests();
    const now = Date.now();
    for (const [id, t] of [...tested]) if (!ds.some((d) => d.id === id) || now - t.at > TESTED_MS) tested.delete(id);
    const names = opts.projects();
    const sig = listsSignature({
      data, remotes, remotesError, names, now,
      tested: [...tested],
    });
    if (sig === lastSig) return;
    lastSig = sig;
    // Se reconstruyen: el foco vuelve al mismo control (por su `data-key`) si sigue ahí.
    const focused = (document.activeElement as HTMLElement | null)?.dataset?.key;
    paintLists(ds, names);
    if (focused) root.querySelector<HTMLElement>(`[data-key="${CSS.escape(focused)}"]`)?.focus();
  }

  function paintLists(ds: CloudDestination[], names: string[]) {
    if (!data) return;
    destList.replaceChildren(...(ds.length ? ds.map(destRow)
      : [h("p", { class: "cloud-empty" }, "Aún no hay ningún destino. Elige un servicio abajo y pega sus claves: los proyectos se guardarán en tu propio almacenamiento.")]));
    if (!ds.length) {
      projList.replaceChildren(h("p", { class: "cloud-empty" }, "Añade un destino para empezar a respaldar tus proyectos."));
      return;
    }
    const localIds = new Set(data.backed_up.map((b) => b.id));
    const onlyRemote = remotes.filter((r) => !r.deleted && !localIds.has(r.id));
    projList.replaceChildren(
      ...(names.length || onlyRemote.length ? [] : [h("p", { class: "cloud-empty" }, "Aún no hay proyectos.")]),
      ...names.map(projRow),
      ...onlyRemote.map(remoteRow),
      ...(remotesError ? [h("p", { class: "cloud-state error" }, `No se pudo ver qué hay en la nube: ${remotesError}`)] : []),
    );
  }

  const tick = () => {
    window.clearTimeout(poll);
    if (!visible) return;
    poll = window.setTimeout(async () => {
      if (visible && document.visibilityState === "visible" && !document.querySelector("dialog[open]")) {
        try { await reload(); paint(); } catch { /* se reintenta en el siguiente */ }
      }
      tick();
    }, POLL_MS);
  };

  const draw = (content: HTMLElement) => {
    const entering = !visible || !content.contains(root);
    visible = true;
    if (!content.contains(root)) content.replaceChildren(root);
    paint();
    if (entering) {
      void refresh();
      void reloadRemotes().then(paint);
    }
    tick();
  };

  return {
    reload,
    draw,
    /** Número de destinos (para la barra lateral). */
    count: () => dests().length,
    /** ¿Ofrecer «Borrarlo también de la nube»? Solo con destinos y si el proyecto tiene respaldo. */
    offersCloudDelete: (name: string) => dests().length > 0 && (data?.backed_up.some((b) => b.name === name) ?? false),
    stop: () => { visible = false; window.clearTimeout(poll); },
  };
}
