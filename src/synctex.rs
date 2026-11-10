//! SyncTeX: correspondencia entre posiciones del PDF y líneas del código.
//!
//! Tectonic genera `<main>.synctex.gz` con `--synctex`. Coordenadas en *scaled
//! points* (sp) desde la esquina superior izquierda de la página; se convierten a
//! puntos PDF (bp) dividiendo por 65781,76 (= 65536 · 72,27 / 72).
//! Las rutas de entrada son absolutas dentro de la copia aislada (sandbox) y se
//! traducen a rutas relativas del proyecto.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use serde::Serialize;

const SP_PER_BP: f64 = 65781.76;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// Caja con dimensiones (`(` hbox, `[` vbox, `h`/`v` cajas vacías).
    Box { vertical: bool },
    /// Punto (glue `g`, kern `k`, math `$`, `x`).
    Point,
}

#[derive(Debug, Clone)]
struct Rec {
    page: u32,
    tag: u32,
    line: u32,
    kind: Kind,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    d: f64,
}

pub struct SyncTex {
    /// tag → ruta relativa con `/`.
    inputs: HashMap<u32, String>,
    recs: Vec<Rec>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct PdfRect {
    pub page: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SourcePos {
    pub file: String,
    pub line: u32,
}

fn norm(p: &str) -> String {
    let s = p.replace('\\', "/");
    if cfg!(any(windows, target_os = "macos")) { s.to_lowercase() } else { s }
}

/// Formas en que puede aparecer la carpeta aislada en el `.synctex`: tal cual y con los
/// enlaces resueltos (en macOS la carpeta temporal `/var/…` es en realidad `/private/var/…`,
/// y TeX anota la ruta real).
fn sandbox_bases(sandbox: &Path) -> Vec<String> {
    let mut out = vec![norm(&sandbox.to_string_lossy()).trim_end_matches('/').to_string()];
    if let Ok(real) = std::fs::canonicalize(sandbox) {
        let real = real.to_string_lossy();
        let real = norm(real.strip_prefix(r"\\?\").unwrap_or(&real)).trim_end_matches('/').to_string();
        if !out.contains(&real) {
            out.push(real);
        }
    }
    out
}

/// Convierte la ruta de un `Input:` en ruta relativa al proyecto.
fn relativize(input: &str, bases: &[String]) -> Option<String> {
    if input.is_empty() {
        return None;
    }
    let raw = input.replace('\\', "/");
    let lower = norm(&raw);
    let rel = if let Some(base) = bases.iter().find(|b| lower.starts_with(&format!("{b}/"))) {
        raw[base.len() + 1..].to_string()
    } else if !raw.starts_with('/') && !raw.contains(':') {
        raw.trim_start_matches("./").to_string()
    } else {
        return None; // archivo del bundle de Tectonic, no del proyecto
    };
    let rel = rel.trim_start_matches("./").to_string();
    (!rel.is_empty()).then_some(rel)
}

fn num(s: &str) -> Option<f64> {
    s.trim().parse::<i64>().ok().map(|v| v as f64 / SP_PER_BP)
}

impl SyncTex {
    pub fn load(gz: &Path, sandbox: &Path) -> std::io::Result<Self> {
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(gz)?).read_to_string(&mut text)?;
        Ok(Self::parse(&text, sandbox))
    }

    pub fn parse(text: &str, sandbox: &Path) -> Self {
        let bases = sandbox_bases(sandbox);
        let mut inputs = HashMap::new();
        let mut recs = Vec::new();
        let mut page = 0u32;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("Input:") {
                if let Some((tag, path)) = rest.split_once(':') {
                    if let (Ok(tag), Some(rel)) = (tag.parse(), relativize(path, &bases)) {
                        inputs.insert(tag, rel);
                    }
                }
                continue;
            }
            let Some(c) = line.chars().next() else { continue };
            match c {
                '{' => { page = line[1..].parse().unwrap_or(0); continue; }
                '}' => { page = 0; continue; }
                '[' | '(' | 'h' | 'v' | 'g' | 'k' | '$' | 'x' => {}
                _ => continue,
            }
            if page == 0 {
                continue;
            }
            let mut parts = line[1..].split(':');
            let (Some(tl), Some(xy)) = (parts.next(), parts.next()) else { continue };
            let mut tl = tl.split(',');
            let (Some(Ok(tag)), Some(Ok(lno))) = (tl.next().map(str::parse::<u32>), tl.next().map(str::parse::<u32>)) else { continue };
            let Some((x, y)) = xy.split_once(',') else { continue };
            let (Some(x), Some(y)) = (num(x), num(y)) else { continue };
            let dims: Vec<f64> = parts.next().map(|d| d.split(',').filter_map(num).collect()).unwrap_or_default();
            let kind = match c {
                '[' | 'v' => Kind::Box { vertical: true },
                '(' | 'h' => Kind::Box { vertical: false },
                _ => Kind::Point,
            };
            let (w, h, d) = match kind {
                Kind::Box { .. } if dims.len() >= 3 => (dims[0], dims[1], dims[2]),
                _ => (dims.first().copied().unwrap_or(0.0), 0.0, 0.0),
            };
            recs.push(Rec { page, tag, line: lno, kind, x, y, w, h, d });
        }
        Self { inputs, recs }
    }

    fn tag_of(&self, file: &str) -> Option<u32> {
        let f = norm(file);
        self.inputs.iter().find(|(_, p)| norm(p) == f || norm(p) == format!("{f}.tex")).map(|(t, _)| *t)
    }

    /// Código → PDF: rectángulo de la línea `line` de `file` (la primera aparición).
    pub fn view(&self, file: &str, line: u32) -> Option<PdfRect> {
        let tag = self.tag_of(file)?;
        let mine: Vec<&Rec> = self.recs.iter().filter(|r| r.tag == tag).collect();
        // Línea exacta, o la siguiente que aparezca en el PDF (líneas en blanco, comentarios…).
        let target = mine.iter().filter(|r| r.line >= line).map(|r| r.line).min()
            .or_else(|| mine.iter().map(|r| r.line).max())?;
        let at: Vec<&&Rec> = mine.iter().filter(|r| r.line == target).collect();
        let page = at.iter().map(|r| r.page).min()?;
        let on_page: Vec<&&&Rec> = at.iter().filter(|r| r.page == page).collect();
        // TeX etiqueta la caja de cada renglón con la línea donde *acaba* el párrafo;
        // por eso se buscan los renglones (de cualquier línea) que contienen los
        // registros de la línea pedida (palabras, espacios, sangría).
        let is_line_box = |r: &Rec| r.kind == Kind::Box { vertical: false } && r.w > 0.0;
        let mut hboxes: Vec<&Rec> = Vec::new();
        for p in &on_page {
            let host = self.recs.iter()
                .filter(|b| b.page == page && is_line_box(b) && (b.y - p.y).abs() < 0.5 && p.x >= b.x - 0.5 && p.x <= b.x + b.w + 0.5)
                .max_by(|a, b| a.w.total_cmp(&b.w));
            if let Some(b) = host {
                if !hboxes.iter().any(|h| std::ptr::eq(*h, b)) {
                    hboxes.push(b);
                }
            }
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        if hboxes.is_empty() {
            for r in &on_page {
                x0 = x0.min(r.x); x1 = x1.max(r.x + r.w.max(8.0));
                y0 = y0.min(r.y - 9.0); y1 = y1.max(r.y + 3.0);
            }
        } else {
            for r in hboxes {
                x0 = x0.min(r.x); x1 = x1.max(r.x + r.w);
                y0 = y0.min(r.y - r.h.max(7.0)); y1 = y1.max(r.y + r.d.max(2.0));
            }
        }
        Some(PdfRect { page, x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
    }

    /// PDF → código: línea correspondiente al punto (x, y) en bp de la página `page`.
    pub fn edit(&self, page: u32, x: f64, y: f64) -> Option<SourcePos> {
        let on_page: Vec<&Rec> = self.recs.iter().filter(|r| r.page == page && self.inputs.contains_key(&r.tag)).collect();
        // 1. La línea de texto (hbox) más pequeña que contiene el punto.
        let line_box = on_page
            .iter()
            .filter(|r| matches!(r.kind, Kind::Box { vertical: false }) && r.w > 0.0)
            .filter(|r| x >= r.x && x <= r.x + r.w && y >= r.y - r.h.max(1.0) && y <= r.y + r.d.max(1.0))
            .min_by(|a, b| (a.w * (a.h + a.d)).total_cmp(&(b.w * (b.h + b.d))));
        let best = match line_box {
            // 2. Dentro de esa línea, el registro más cercano a la izquierda del clic
            //    (cada palabra/espacio lleva su línea de origen exacta).
            Some(b) => on_page
                .iter()
                .filter(|r| (r.y - b.y).abs() < 0.5 && r.x <= x + 0.5 && r.x >= b.x - 0.5)
                .max_by(|p, q| p.x.total_cmp(&q.x))
                .copied()
                .unwrap_or(b),
            // 3. Si no, el registro más cercano.
            None => on_page
                .iter()
                .min_by(|a, b| {
                    let da = (a.x - x).powi(2) + ((a.y - y) * 2.0).powi(2);
                    let db = (b.x - x).powi(2) + ((b.y - y) * 2.0).powi(2);
                    da.total_cmp(&db)
                })
                .copied()?,
        };
        Some(SourcePos { file: self.inputs.get(&best.tag)?.clone(), line: best.line })
    }
}
