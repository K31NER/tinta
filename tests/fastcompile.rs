//! Recompilación rápida: PNG convertidos a PDF y .aux reaprovechados.

use std::io::Write;
use std::time::Duration;

use tinta::compile::{Compiler, pngpdf::png_to_pdf};
use tinta::{deps, paths, projects};

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// PNG mínimo (filtro «Sub» en todas las filas, para probar el desfiltrado).
fn make_png(w: u32, h: u32, color: u8, interlace: u8, extra: &[(&[u8; 4], Vec<u8>)]) -> (Vec<u8>, Vec<u8>) {
    let ch = match color { 0 => 1, 2 => 3, 4 => 2, 6 => 4, _ => unreachable!() };
    let mut pixels = Vec::new();
    let mut raw = Vec::new();
    for y in 0..h {
        raw.push(1u8); // Sub
        let mut prev = vec![0u8; ch];
        for x in 0..w {
            for c in 0..ch {
                let v = ((x * 37 + y * 11 + c as u32 * 70) % 256) as u8;
                pixels.push(v);
                raw.push(v.wrapping_sub(prev[c]));
                prev[c] = v;
            }
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&raw).unwrap();
    let idat = z.finish().unwrap();
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |t: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut c = t.to_vec();
        c.extend_from_slice(body);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, color, 0, 0, interlace]);
    chunk(b"IHDR", &ihdr);
    for (t, b) in extra {
        chunk(t, b);
    }
    chunk(b"IDAT", &idat);
    chunk(b"IEND", &[]);
    (out, pixels)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Extrae y descomprime el flujo del objeto `n` del PDF generado.
fn stream_of(pdf: &[u8], n: usize) -> Vec<u8> {
    let start = find(pdf, format!("{n} 0 obj").as_bytes()).unwrap();
    let s = start + find(&pdf[start..], b"stream\n").unwrap() + 7;
    let e = s + find(&pdf[s..], b"\nendstream").unwrap();
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&pdf[s..e]), &mut out).unwrap();
    out
}

#[test]
fn png_rgb_passthrough_and_rgba_split() {
    // RGB: los datos comprimidos del PNG van tal cual, con el predictor PNG.
    let (png, _) = make_png(40, 30, 2, 0, &[(b"pHYs", [0, 0, 0x0b, 0x13, 0, 0, 0x0b, 0x13, 1].to_vec())]);
    let pdf = png_to_pdf(&png).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/Predictor 15 /Colors 3 /BitsPerComponent 8 /Columns 40"), "{text}");
    // pHYs de 2835 px/m ≈ 72 dpi: 40 px ≈ 40 pt.
    assert!(text.contains("/MediaBox [0 0 39.99"), "{text}");
    // RGBA: color y alfa separados; los píxeles coinciden exactamente.
    let (png, px) = make_png(33, 17, 6, 0, &[]);
    let pdf = png_to_pdf(&png).unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("/SMask 6 0 R"));
    let color = stream_of(&pdf, 5);
    let alpha = stream_of(&pdf, 6);
    let (mut c2, mut a2) = (Vec::new(), Vec::new());
    for p in px.chunks(4) {
        c2.extend_from_slice(&p[..3]);
        a2.push(p[3]);
    }
    assert_eq!(color, c2);
    assert_eq!(alpha, a2);
    // Gris + alfa también.
    let (png, _) = make_png(9, 9, 4, 0, &[]);
    assert!(png_to_pdf(&png).is_some());
    // Casos que van por el camino normal: entrelazado, tRNS, basura.
    assert!(png_to_pdf(&make_png(8, 8, 2, 1, &[]).0).is_none());
    assert!(png_to_pdf(&make_png(8, 8, 2, 0, &[(b"tRNS", vec![0, 0, 0, 0, 0, 0])]).0).is_none());
    assert!(png_to_pdf(b"no es un png").is_none());
    let (mut cut, _) = make_png(8, 8, 2, 0, &[]);
    cut.truncate(40);
    assert!(png_to_pdf(&cut).is_none());
}

fn have_tectonic() -> bool {
    let ok = deps::which("tectonic").is_some();
    if !ok {
        eprintln!("tectonic no está instalado: prueba omitida");
    }
    ok
}

fn setup(main: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let root = paths::canonical(t.path()).unwrap();
    let dir = projects::create(&root, "rapido").unwrap();
    std::fs::create_dir_all(dir.join("figuras")).unwrap();
    std::fs::write(dir.join("figuras/foto.png"), make_png(120, 80, 2, 0, &[]).0).unwrap();
    std::fs::write(dir.join("logo.png"), make_png(50, 50, 6, 0, &[]).0).unwrap();
    std::fs::write(dir.join("main.tex"), main).unwrap();
    (t, dir)
}

const DOC: &str = r"\documentclass{article}
\usepackage{graphicx}
\usepackage{hyperref}
\begin{document}
\tableofcontents
\section{Uno}\label{s:uno}
Ver la sección~\ref{s:dos}.
\includegraphics[width=4cm]{figuras/foto.png}
\includegraphics[width=2cm]{logo}
\section{Dos}\label{s:dos}
\end{document}
";

#[tokio::test]
async fn second_compile_skips_rerun_and_refs_stay_right() {
    if !have_tectonic() {
        return;
    }
    let (_t, dir) = setup(DOC);
    let c = Compiler::new(Duration::from_secs(180), true);
    let r1 = c.compile(&dir).await;
    assert!(r1.ok, "{r1:#?}");
    // Las imágenes llegaron al PDF (con la máscara de transparencia del logo).
    let pdf = std::fs::read(dir.join(".tinta/build/main.pdf")).unwrap();
    assert!(find(&pdf, b"/SMask").is_some());
    assert_eq!(pdf.windows(13).filter(|w| w == b"/Subtype/Imag" || w == b"/Subtype /Ima").count(), 3, "foto + logo + máscara");

    // Segunda compilación sin cambios: una sola pasada de TeX.
    let r2 = c.compile(&dir).await;
    assert!(r2.ok, "{r2:#?}");
    assert!(!r2.log.contains("Rerunning"), "{}", r2.log);

    // Insertar una sección antes: la referencia cambia de 2 a 3 y debe quedar bien.
    let doc = DOC.replace(r"\section{Dos}", r"\section{Nueva}\section{Dos}");
    std::fs::write(dir.join("main.tex"), doc).unwrap();
    let r3 = c.compile(&dir).await;
    assert!(r3.ok, "{r3:#?}");
    let aux = std::fs::read_to_string(dir.join(".tinta/build/main.aux")).unwrap();
    assert!(aux.contains(r"\newlabel{s:dos}{{3}"), "{aux}");
    assert!(!r3.diagnostics.iter().any(|d| d.message.contains("undefined")), "{:#?}", r3.diagnostics);
}

#[tokio::test]
async fn stale_aux_falls_back_to_clean_compile() {
    if !have_tectonic() {
        return;
    }
    // El .aux llama a una macro que la versión siguiente del documento ya no define.
    let v1 = r"\documentclass{article}
\newcommand\marca[1]{}
\makeatletter\AtBeginDocument{\immediate\write\@auxout{\string\marca{x}}}\makeatother
\begin{document}Hola\end{document}
";
    let (_t, dir) = setup(v1);
    let c = Compiler::new(Duration::from_secs(180), true);
    assert!(c.compile(&dir).await.ok);
    std::fs::write(dir.join("main.tex"), "\\documentclass{article}\n\\begin{document}Adiós\\end{document}\n").unwrap();
    let r = c.compile(&dir).await;
    assert!(r.ok, "con el .aux viejo fallaría; debe repetirse sin él: {r:#?}");
}

#[tokio::test]
async fn unconvertible_png_uses_originals() {
    if !have_tectonic() {
        return;
    }
    // Un PNG entrelazado no se convierte: entonces ninguno se convierte y compila igual.
    let (_t, dir) = setup(DOC);
    std::fs::write(dir.join("logo.png"), make_png(50, 50, 6, 0, &[]).0).unwrap();
    std::fs::write(dir.join("raro.png"), make_png(8, 8, 2, 1, &[]).0).unwrap();
    let c = Compiler::new(Duration::from_secs(180), true);
    let r = c.compile(&dir).await;
    assert!(r.ok, "{r:#?}");
}

#[tokio::test]
async fn project_graphics_cfg_disables_png_trick() {
    if !have_tectonic() {
        return;
    }
    let (_t, dir) = setup(DOC);
    // Un graphics.cfg propio del proyecto se respeta (y los PNG se usan tal cual).
    std::fs::write(dir.join("graphics.cfg"), "\\def\\Gin@driver{xetex.def}\\ExecuteOptions{xetex}\n").unwrap();
    let c = Compiler::new(Duration::from_secs(180), true);
    let r = c.compile(&dir).await;
    assert!(r.ok, "{r:#?}");
}
