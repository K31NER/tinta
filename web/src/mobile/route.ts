// Rutas de la interfaz del teléfono. Sin DOM: se prueba con node:test.
//
//   /movil                         Proyectos
//   /movil/nube                    Nube
//   /movil/p/<nombre>              Proyecto, pestaña PDF
//   /movil/p/<nombre>/archivos     Proyecto, pestaña Archivos (?dir=carpeta&ver=archivo)

export type Route =
  | { view: "projects" }
  | { view: "cloud" }
  | { view: "project"; name: string; tab: "pdf" | "files"; dir: string; file: string | null };

/** La ruta de una dirección, o `null` si no es de /movil. Lo desconocido lleva a Proyectos. */
export function parseRoute(pathname: string, search: string): Route | null {
  if (pathname !== "/movil" && !pathname.startsWith("/movil/")) return null;
  const parts = pathname.slice("/movil".length).split("/").filter(Boolean);
  if (parts.length === 1 && parts[0] === "nube") return { view: "cloud" };
  if (parts[0] === "p" && parts.length >= 2 && parts.length <= 3) {
    let name: string;
    try { name = decodeURIComponent(parts[1]); } catch { return { view: "projects" }; }
    if (parts.length === 2) return { view: "project", name, tab: "pdf", dir: "", file: null };
    if (parts[2] === "archivos") {
      const q = new URLSearchParams(search);
      return { view: "project", name, tab: "files", dir: q.get("dir") ?? "", file: q.get("ver") };
    }
  }
  return { view: "projects" };
}

/** Dirección de una ruta (inversa de `parseRoute`). */
export function routeUrl(r: Route): string {
  if (r.view === "projects") return "/movil";
  if (r.view === "cloud") return "/movil/nube";
  const base = `/movil/p/${encodeURIComponent(r.name)}`;
  if (r.tab === "pdf") return base;
  const q = new URLSearchParams();
  if (r.dir) q.set("dir", r.dir);
  if (r.file !== null) q.set("ver", r.file);
  const s = q.toString();
  return `${base}/archivos${s ? `?${s}` : ""}`;
}
