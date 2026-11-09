// Ventana "Invitar": crea enlaces temporales (túnel de Cloudflare), los lista y revoca.
import { createInvite, listInvites, revokeInvite, setInviteRole, stopTunnel, type Access, type InviteInfo } from "./api";
import { h } from "./dom";
import { askConfirm } from "./ui";

export const ROLES: { id: Access; label: string; desc: string }[] = [
  { id: "view", label: "Solo ver", desc: "Ve el código y el PDF; no puede cambiar nada." },
  { id: "edit", label: "Editor", desc: "Ve, edita, sube imágenes y compila." },
  { id: "full", label: "Completo", desc: "Como editor y además puede clonar (descargar el proyecto en .zip)." },
];

export function openInviteDialog(project: string): void {
  let role: Access = "edit";
  const roleDesc = h("p", { class: "muted small role-desc" });
  const rolePick = h("div", { class: "segmented", role: "radiogroup", "aria-label": "Permisos del enlace" });
  const renderRoles = () => {
    rolePick.replaceChildren(...ROLES.map((r) => h("button", {
      class: `seg${r.id === role ? " on" : ""}`, role: "radio", "aria-checked": String(r.id === role), title: r.desc,
      onclick: () => { role = r.id; renderRoles(); },
    }, r.label)));
    roleDesc.textContent = ROLES.find((r) => r.id === role)!.desc;
  };
  renderRoles();
  const linkBox = h("div", { class: "invite-link" });
  const list = h("ul", { class: "invite-list" });
  const err = h("p", { class: "error-msg" });
  const tunnelLine = h("span", { class: "muted" }, "Túnel cerrado");
  const createBtn = h("button", { class: "btn primary invite-create" }, "Crear enlace de invitación");
  const stopBtn = h("button", { class: "btn danger", hidden: true }, "Cerrar túnel");
  const dlg = h("dialog", { class: "modal" },
    h("div", { class: "modal-head" },
      h("h2", {}, "Invitar a colaborar"),
      h("button", { class: "btn ghost close", "aria-label": "Cerrar", onclick: () => dlg.close() }, "✕"),
    ),
    h("p", { class: "muted" },
      "Se abre un túnel seguro de Cloudflare. Quien tenga el enlace entrará solo a ",
      h("strong", {}, project), " (y nada más) hasta que lo revoques, cierres el túnel o cierres Tinta."),
    h("p", { class: "section-label" }, "Permisos del enlace"),
    rolePick, roleDesc,
    createBtn, linkBox, err,
    h("p", { class: "section-label" }, "Enlaces activos"),
    list,
    h("div", { class: "modal-foot" }, tunnelLine, stopBtn),
  );

  const fmt = (s: number) => new Date(s * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

  /** Cambiar los permisos de un enlace ya creado (afecta al instante a quien ya entró). */
  const roleSelect = (i: InviteInfo) => {
    const sel = h("select", { class: "field role-select", "aria-label": "Permisos", title: "Cambiar permisos (se aplica al instante)" },
      ...ROLES.map((r) => h("option", { value: r.id, selected: r.id === i.role }, r.label))) as HTMLSelectElement;
    sel.addEventListener("focus", () => { editingRole = true; });
    sel.addEventListener("blur", () => { editingRole = false; });
    sel.addEventListener("change", async () => {
      try { await setInviteRole(i.id, sel.value as Access); } catch (e) { err.textContent = (e as Error).message; }
      editingRole = false;
      void refresh();
    });
    return sel;
  };
  let editingRole = false;

  const refresh = async () => {
    if (editingRole) return; // no rehacer la lista mientras se elige un rol
    try {
      const { invites, tunnel } = await listInvites(project);
      tunnelLine.textContent = tunnel ? `Túnel abierto · ${new URL(tunnel).host}` : "Túnel cerrado";
      stopBtn.hidden = !tunnel;
      list.replaceChildren(...(invites.length === 0
        ? [h("li", { class: "muted" }, "Ninguno")]
        : invites.map((i: InviteInfo) => h("li", {},
            h("div", { class: "invite-info" },
              h("span", {}, `Enlace creado a las ${fmt(i.created)}`),
              i.people.length === 0
                ? h("span", { class: "muted small" }, "Nadie ha entrado todavía")
                : h("div", { class: "people" }, ...i.people.map((n) =>
                    h("span", { class: `person${n ? "" : " anon"}`, title: n ? `${n} entró con este enlace` : "Aún no ha escrito su nombre" },
                      h("span", { class: "person-dot" }), n || "Sin nombre todavía"))),
            ),
            roleSelect(i),
            h("button", { class: "btn small", onclick: async () => { await revokeInvite(i.id); linkBox.replaceChildren(); void refresh(); } }, "Revocar"),
          ))));
    } catch (e) {
      err.textContent = (e as Error).message;
    }
  };

  createBtn.addEventListener("click", async () => {
    err.textContent = "";
    createBtn.disabled = true;
    createBtn.replaceChildren(h("span", { class: "spinner" }), "Abriendo túnel…");
    try {
      const { url } = await createInvite(project, role);
      const input = h("input", { class: "field", readonly: true, value: url, "aria-label": "Enlace de invitación" });
      const copy = h("button", { class: "btn primary" }, "Copiar");
      copy.addEventListener("click", async () => {
        try { await navigator.clipboard.writeText(url); } catch { input.select(); document.execCommand("copy"); }
        copy.textContent = "¡Copiado!";
        setTimeout(() => (copy.textContent = "Copiar"), 1500);
      });
      linkBox.replaceChildren(h("div", { class: "row" }, input, copy),
        h("p", { class: "muted small" }, "Envíaselo a tu compañero. Cada enlace nuevo es distinto; al cerrar Tinta todos dejan de funcionar."));
      input.select();
    } catch (e) {
      err.textContent = (e as Error).message;
    } finally {
      createBtn.disabled = false;
      createBtn.textContent = "Crear otro enlace";
      void refresh();
    }
  });

  stopBtn.addEventListener("click", async () => {
    if (!(await askConfirm("¿Cerrar el túnel?", "Todos los invitados se desconectarán y los enlaces dejarán de funcionar.", "Cerrar túnel", true))) return;
    await stopTunnel();
    linkBox.replaceChildren();
    void refresh();
  });

  // Mientras la ventana está abierta, la lista se actualiza sola (quién entra, con qué nombre).
  const timer = window.setInterval(() => void refresh(), 3000);
  dlg.addEventListener("close", () => { clearInterval(timer); dlg.remove(); });
  document.body.append(dlg);
  dlg.showModal();
  void refresh();
}
