// Ventana "Invitar": crea enlaces temporales (túnel de Cloudflare), los lista y revoca.
import { createInvite, listInvites, revokeInvite, stopTunnel, type InviteInfo } from "./api";
import { h } from "./dom";
import { askConfirm } from "./ui";

export function openInviteDialog(project: string): void {
  const linkBox = h("div", { class: "invite-link" });
  const list = h("ul", { class: "invite-list" });
  const err = h("p", { class: "error-msg" });
  const tunnelLine = h("span", { class: "muted" }, "Túnel cerrado");
  const createBtn = h("button", { class: "btn primary" }, "Crear enlace de invitación");
  const stopBtn = h("button", { class: "btn danger", hidden: true }, "Cerrar túnel");
  const dlg = h("dialog", { class: "modal" },
    h("div", { class: "modal-head" },
      h("h2", {}, "Invitar a colaborar"),
      h("button", { class: "btn ghost close", "aria-label": "Cerrar", onclick: () => dlg.close() }, "✕"),
    ),
    h("p", { class: "muted" },
      "Se abre un túnel seguro de Cloudflare. Quien tenga el enlace podrá ver y editar ",
      h("strong", {}, project), " (y nada más) hasta que lo revoques, cierres el túnel o cierres Tinta."),
    createBtn, linkBox, err,
    h("p", { class: "section-label" }, "Enlaces activos"),
    list,
    h("div", { class: "modal-foot" }, tunnelLine, stopBtn),
  );

  const fmt = (s: number) => new Date(s * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

  const refresh = async () => {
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
      const { url } = await createInvite(project);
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
