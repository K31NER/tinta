import { appInfo } from "./api";
import { renderEditor } from "./editor";
import { renderHome } from "./home";
import { renderViewer } from "./viewer";
import { applyAppearance } from "./theme";

applyAppearance();
// Otra ventana de Tinta cambió la apariencia (p. ej. Configuración en la portada).
window.addEventListener("storage", (e) => { if (e.key?.startsWith("tinta.")) applyAppearance(); });

const app = document.getElementById("app")!;
const path = location.pathname;
const mobile = path === "/movil" || path.startsWith("/movil/");
const m = path.match(/^\/p\/([^/]+)(\/vista)?\/?$/);
const lib = path.match(/^\/biblioteca\/([^/]+)(\/traduccion)?\/?$/);
const conflicts = path.match(/^\/nube\/conflictos\/([^/]+)\/?$/);
if (mobile) {
  // Teléfono: hasta los bordes (muesca y barra de gestos), con márgenes seguros en el CSS.
  document.querySelector('meta[name="viewport"]')?.setAttribute("content", "width=device-width, initial-scale=1, viewport-fit=cover");
  void import("./mobile/app").then(({ renderMobile }) => renderMobile(app));
} else if (conflicts) {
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

// App del teléfono: no hay editor ni portada de escritorio; cualquier otra dirección va a /movil.
if (!mobile) {
  void appInfo().then((i) => {
    if (!i.mobile) return;
    location.replace(m ? `/movil/p/${m[1]}` : path.startsWith("/nube") ? "/movil/nube" : "/movil");
  }, () => {});
}
