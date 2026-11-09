fn main() {
    let index = std::path::Path::new("web/dist/index.html");
    println!("cargo:rerun-if-changed=web/dist");
    if !index.exists() {
        panic!(
            "\n\nFalta el frontend compilado (web/dist).\nEjecuta primero:\n    cd web && npm ci && npm run build\n\n"
        );
    }
}
