//! Importar proyectos: archivos sueltos y .zip, con zip slip y zip bombs.

use std::io::Write;

use tinta::import::{Upload, import, import_limited};
use tinta::paths;

const MAIN: &str = r"\documentclass{article}
\begin{document}
Hola
\end{document}
";

fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in entries {
        w.start_file(*name, opts).unwrap();
        w.write_all(data).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn up(filename: &str, data: &[u8]) -> Upload {
    Upload { filename: filename.into(), data: data.to_vec() }
}

fn root() -> (tempfile::TempDir, std::path::PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let r = paths::canonical(t.path()).unwrap().join("proyectos");
    std::fs::create_dir(&r).unwrap();
    (t, r)
}

#[test]
fn imports_loose_files() {
    let (_t, r) = root();
    // Los navegadores a veces mandan rutas completas: solo vale el nombre.
    let rep = import(&r, "Artículo", vec![up(r"C:\fakepath\articulo.tex", MAIN.as_bytes()), up("fig.png", b"\x89PNG")]).unwrap();
    assert_eq!(rep.files, 2);
    assert_eq!(rep.main.as_deref(), Some("articulo.tex"));
    assert!(r.join("Artículo/fig.png").exists());
}

#[test]
fn imports_overleaf_zip_stripping_top_folder() {
    let (_t, r) = root();
    let z = zip(&[
        ("tesis/main.tex", MAIN.as_bytes()),
        ("tesis/capitulos/uno.tex", b"Uno"),
        ("tesis/figuras/a.png", b"png"),
        ("tesis/.DS_Store", b"x"),
        ("__MACOSX/tesis/._main.tex", b"x"),
    ]);
    let rep = import(&r, "Tesis", vec![up("tesis.zip", &z)]).unwrap();
    assert_eq!(rep.files, 3, "{rep:?}");
    assert_eq!(rep.main.as_deref(), Some("main.tex"));
    assert!(r.join("Tesis/capitulos/uno.tex").exists() && r.join("Tesis/figuras/a.png").exists());
    assert!(!r.join("Tesis/.DS_Store").exists() && !r.join("Tesis/__MACOSX").exists());
}

#[test]
fn zip_slip_is_blocked() {
    let (t, r) = root();
    let z = zip(&[
        ("main.tex", MAIN.as_bytes()),
        ("../fuera.tex", b"x"),
        ("../../fuera2.tex", b"x"),
        ("a/../../fuera3.tex", b"x"),
        ("/absoluto.tex", b"x"),
        ("C:/windows.tex", b"x"),
        (r"a\..\..\fuera4.tex", b"x"),
    ]);
    let rep = import(&r, "Seguro", vec![up("x.zip", &z)]).unwrap();
    assert_eq!(rep.files, 1, "{rep:?}");
    assert_eq!(rep.skipped.len(), 6, "{rep:?}");
    for f in ["fuera.tex", "fuera2.tex", "fuera3.tex", "fuera4.tex", "absoluto.tex", "windows.tex"] {
        assert!(!r.join(f).exists() && !t.path().join(f).exists(), "{f}");
    }
    let inside: Vec<_> = walk(&r.join("Seguro"));
    assert_eq!(inside, vec!["main.tex"], "{inside:?}");
}

fn walk(dir: &std::path::Path) -> Vec<String> {
    let mut v = vec![];
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            v.extend(walk(&e.path()).into_iter().map(|s| format!("{}/{s}", e.file_name().to_string_lossy())));
        } else {
            v.push(e.file_name().to_string_lossy().into_owned());
        }
    }
    v
}

#[test]
fn zip_bomb_is_limited_and_nothing_is_left_behind() {
    let (_t, r) = root();
    // 8 MB de ceros comprimen a unos pocos KB; el límite de la prueba es 1 MB.
    let zeros = vec![0u8; 8 * 1024 * 1024];
    let z = zip(&[("main.tex", MAIN.as_bytes()), ("bomba.tex", &zeros)]);
    assert!(z.len() < 100 * 1024);
    let err = import_limited(&r, "Bomba", vec![up("b.zip", &z)], 1024 * 1024).unwrap_err();
    assert!(err.to_string().contains("demasiado grande"), "{err}");
    assert!(!r.join("Bomba").exists(), "no debe quedar el proyecto a medias");
}

#[test]
fn rejects_bad_requests() {
    let (_t, r) = root();
    import(&r, "Existe", vec![up("main.tex", MAIN.as_bytes())]).unwrap();
    // Nombre repetido: no toca el existente.
    assert!(import(&r, "Existe", vec![up("otro.tex", b"x")]).is_err());
    assert!(!r.join("Existe/otro.tex").exists());
    // Sin .tex, nombre inválido, zip roto.
    assert!(import(&r, "SinTex", vec![up("foto.png", b"x")]).is_err());
    assert!(!r.join("SinTex").exists());
    assert!(import(&r, "../fuera", vec![up("main.tex", MAIN.as_bytes())]).is_err());
    assert!(import(&r, "Roto", vec![up("roto.zip", b"no soy un zip")]).is_err());
    assert!(!r.join("Roto").exists());
}
