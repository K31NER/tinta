import { renderEditor } from "./editor";
import { renderHome } from "./home";
import { renderViewer } from "./viewer";
import { applyAppearance } from "./theme";

applyAppearance();
// Otra ventana de Tinta cambió la apariencia (p. ej. Configuración en la portada).
window.addEventListener("storage", (e) => { if (e.key?.startsWith("tinta.")) applyAppearance(); });

const app = document.getElementById("app")!;
const m = location.pathname.match(/^\/p\/([^/]+)(\/vista)?\/?$/);
if (m && m[2]) {
  void renderViewer(app, decodeURIComponent(m[1]));
} else if (m) {
  void renderEditor(app, decodeURIComponent(m[1]));
} else {
  void renderHome(app);
}
