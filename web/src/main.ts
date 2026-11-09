import { renderEditor } from "./editor";
import { renderHome } from "./home";

const app = document.getElementById("app")!;
const m = location.pathname.match(/^\/p\/([^/]+)\/?$/);
if (m) {
  void renderEditor(app, decodeURIComponent(m[1]));
} else {
  void renderHome(app);
}
