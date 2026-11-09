import { renderEditor } from "./editor";
import { renderHome } from "./home";
import { renderViewer } from "./viewer";

const app = document.getElementById("app")!;
const m = location.pathname.match(/^\/p\/([^/]+)(\/vista)?\/?$/);
if (m && m[2]) {
  void renderViewer(app, decodeURIComponent(m[1]));
} else if (m) {
  void renderEditor(app, decodeURIComponent(m[1]));
} else {
  void renderHome(app);
}
