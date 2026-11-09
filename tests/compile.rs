//! Pruebas de integración con Tectonic real (se omiten si no está instalado).

use std::time::Duration;

use tinta::compile::{Compiler, logparse};
use tinta::{deps, paths, projects};

#[test]
fn logparse_extracts_locations() {
    let out = "note: Running TeX ...\nerror: cap/intro.tex:3: Undefined control sequence\n\
               error: something bad happened inside XeTeX; its output follows:\n\
               warning: main.tex:10: Overfull \\hbox\nerror: the XeTeX engine had an unrecoverable error\n\
               caused by: halted on potentially-recoverable error as specified\n";
    let d = logparse::parse(out);
    assert_eq!(d.len(), 2, "{d:?}");
    assert_eq!(d[0].file.as_deref(), Some("cap/intro.tex"));
    assert_eq!(d[0].line, Some(3));
    assert_eq!(d[1].severity, logparse::Severity::Warning);
}

fn have_tectonic() -> bool {
    let ok = deps::which("tectonic").is_some();
    if !ok {
        eprintln!("tectonic no está instalado: prueba omitida");
    }
    ok
}

#[tokio::test]
async fn compiles_template_and_reports_errors() {
    if !have_tectonic() {
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    let dir = projects::create(&root, "prueba").unwrap();
    let c = Compiler::new(Duration::from_secs(180), true);

    let r = c.compile(&dir).await;
    assert!(r.ok, "{r:#?}");
    assert_eq!(r.pdf.as_deref(), Some("main.pdf"));
    assert!(dir.join(".tinta/build/main.pdf").is_file());

    std::fs::write(dir.join("main.tex"), "\\documentclass{article}\n\\begin{document}\nHola \\foo\n\\end{document}\n").unwrap();
    let r = c.compile(&dir).await;
    assert!(!r.ok);
    assert!(r.diagnostics.iter().any(|d| d.line == Some(3) && d.file.as_deref() == Some("main.tex")), "{r:#?}");
}

#[tokio::test]
async fn blocks_reading_outside_project() {
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    std::fs::write(root.join("secreto.tex"), "SECRETO").unwrap();
    let dir = projects::create(&root, "p").unwrap();
    std::fs::write(dir.join("main.tex"), "\\documentclass{article}\\begin{document}\\input{../secreto}\\end{document}").unwrap();
    let c = Compiler::new(Duration::from_secs(60), true);
    let r = c.compile(&dir).await;
    assert!(!r.ok);
    assert!(r.diagnostics.iter().any(|d| d.message.starts_with("Seguridad")), "{r:#?}");
    assert!(!dir.join(".tinta/build/main.pdf").exists());
}
