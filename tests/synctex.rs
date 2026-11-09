//! SyncTeX con Tectonic real: código → PDF → código, también en archivos incluidos.

use std::time::Duration;

use tinta::compile::{self, Compiler, sandbox};
use tinta::synctex::SyncTex;
use tinta::{deps, paths, projects};

#[tokio::test]
async fn synctex_round_trip() {
    if deps::which("tectonic").is_none() {
        eprintln!("tectonic no está instalado: prueba omitida");
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    let dir = projects::create(&root, "sync").unwrap();
    std::fs::write(
        dir.join("main.tex"),
        r"\documentclass{article}
\begin{document}

Primera linea del cuerpo.

\input{cap/uno}
\newpage
Texto en la pagina dos.
\end{document}
",
    )
    .unwrap();
    std::fs::create_dir(dir.join("cap")).unwrap();
    std::fs::write(dir.join("cap/uno.tex"), "% comentario\nCapitulo uno incluido.\n").unwrap();

    let r = Compiler::new(Duration::from_secs(180), true).compile(&dir).await;
    assert!(r.ok, "{r:#?}");
    let s = SyncTex::load(&compile::build_dir(&dir).join("main.synctex.gz"), &sandbox::sandbox_dir(&dir)).unwrap();

    // Código → PDF
    let a = s.view("main.tex", 4).expect("línea 4");
    let b = s.view("cap/uno.tex", 2).expect("archivo incluido");
    let c = s.view("main.tex", 8).expect("línea 8");
    assert_eq!((a.page, b.page, c.page), (1, 1, 2));
    assert!(b.y > a.y, "el capítulo va debajo: {a:?} {b:?}");
    // El resaltado cubre el renglón entero, no solo la sangría.
    assert!(a.w > 80.0 && a.h > 3.0 && a.x > 0.0 && a.x < 612.0, "{a:?}");
    // Una línea sin salida (comentario) cae en la siguiente con contenido.
    assert_eq!(s.view("cap/uno.tex", 1).unwrap().y, b.y);
    // Sin extensión también vale.
    assert_eq!(s.view("cap/uno", 2), Some(b));

    // PDF → código (centro de cada rectángulo)
    for (rect, file, line) in [(&a, "main.tex", 4), (&c, "main.tex", 8)] {
        let p = s.edit(rect.page, rect.x + rect.w / 2.0, rect.y + rect.h / 2.0).expect("punto");
        assert_eq!((p.file.as_str(), p.line), (file, line), "{rect:?}");
    }
    let b = s.view("cap/uno.tex", 2).unwrap();
    let p = s.edit(1, b.x + 5.0, b.y + b.h / 2.0).unwrap();
    assert_eq!((p.file.as_str(), p.line), ("cap/uno.tex", 2));
    // Nunca devuelve rutas fuera del proyecto (archivos del bundle de Tectonic).
    for y in (0..800).step_by(20) {
        if let Some(p) = s.edit(1, 300.0, y as f64) {
            assert!(!p.file.contains(':') && !p.file.starts_with('/'), "{p:?}");
        }
    }
}
