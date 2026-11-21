import { renderEditor } from "./editor";
import { renderHome } from "./home";
import { renderViewer } from "./viewer";
import { applyAppearance } from "./theme";

applyAppearance();
// Otra ventana de Tinta cambió la apariencia (p. ej. Configuración en la portada).
window.addEventListener("storage", (e) => { if (e.key?.startsWith("tinta.")) applyAppearance(); });

const app = document.getElementById("app")!;
const m = location.pathname.match(/^\/p\/([^/]+)(\/vista)?\/?$/);
const lib = location.pathname.match(/^\/biblioteca\/([^/]+)(\/traduccion)?\/?$/);
const conflicts = location.pathname.match(/^\/nube\/conflictos\/([^/]+)\/?$/);
if (conflicts) {
  void import("./cloud/conflicts").then(({ renderConflicts }) => renderConflicts(app, decodeURIComponent(conflicts[1])));
} else if (lib) {
  void import("./library/paper").then(({ renderPaper }) => renderPaper(app, decodeURIComponent(lib[1]), Boolean(lib[2])));
} else if (m && m[2]) {
  void renderViewer(app, decodeURIComponent(m[1]));
} else if (m) {
  void renderEditor(app, decodeURIComponent(m[1]));
} else {
  // Portada; `/biblioteca` y `/nube` (o `?biblioteca`, `?nube`) abren esa sección.
  void renderHome(app);
}
