//! Lo que el editor necesita saber del proyecto para ayudar a redactar:
//! etiquetas (`\label`) para autocompletar `\ref`, entradas de los `.bib` para
//! autocompletar `\cite`, y el esquema del documento (`\section`…), en el orden
//! en que LaTeX lo lee (siguiendo `\input` e `\include` desde el archivo principal).

use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

use crate::{paths, projects};

const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_DEPTH: usize = 20;

#[derive(Debug, Serialize, PartialEq)]
pub struct Label {
    pub key: String,
    pub file: String,
    pub line: u32,
    /// Texto cercano para reconocerla (título de la sección, pie de figura…).
    pub context: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct BibEntry {
    pub key: String,
    pub kind: String,
    pub title: String,
    pub author: String,
    pub year: String,
    pub file: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Heading {
    /// 0 = \part, 1 = \chapter, 2 = \section, 3 = \subsection, 4 = \subsubsection.
    pub level: u8,
    pub title: String,
    pub file: String,
    pub line: u32,
}

#[derive(Debug, Serialize, Default)]
pub struct Symbols {
    pub labels: Vec<Label>,
    pub bib: Vec<BibEntry>,
    pub outline: Vec<Heading>,
}

static RE_LABEL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\label\s*\{([^{}]+)\}").unwrap());
static RE_HEADING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\(part|chapter|section|subsection|subsubsection)\*?\s*(?:\[[^\]]*\])?\s*\{").unwrap()
});
static RE_INCLUDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\(?:input|include)\s*\{([^{}]+)\}").unwrap());
static RE_CAPTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\caption\s*(?:\[[^\]]*\])?\s*\{").unwrap());

/// Quita el comentario de una línea (desde un `%` no escapado).
fn strip_comment(line: &str) -> &str {
    let b = line.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'%' => return &line[..i],
            _ => i += 1,
        }
    }
    line
}

/// Contenido entre llaves equilibradas a partir de `start` (justo después de `{`).
fn balanced(s: &str, start: usize) -> Option<&str> {
    let mut depth = 1;
    let mut esc = false;
    for (i, c) in s[start..].char_indices() {
        if esc {
            esc = false;
            continue;
        }
        match c {
            '\\' => esc = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&s[start..start + i]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Texto legible a partir de código LaTeX sencillo (títulos, pies de figura).
fn plain(s: &str) -> String {
    static RE_CMD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\[a-zA-Z]+\*?\s*").unwrap());
    let s = s.replace("\\\\", " ").replace("~", " ");
    let s = RE_CMD.replace_all(&s, "");
    let s: String = s.chars().filter(|c| !matches!(c, '{' | '}' | '$')).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > 80 { format!("{}…", s.chars().take(79).collect::<String>()) } else { s }
}

fn read_small(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// Analiza un archivo .tex: etiquetas, títulos y archivos incluidos (en orden).
fn scan_tex(rel: &str, text: &str, labels: &mut Vec<Label>, outline: Option<&mut Vec<Heading>>, includes: &mut Vec<(usize, String)>) {
    let lines: Vec<&str> = text.lines().map(strip_comment).collect();
    let mut outline = outline;
    let mut last_context = String::new();
    for (i, line) in lines.iter().enumerate() {
        let lno = (i + 1) as u32;
        // Títulos (pueden seguir en las líneas siguientes: se junta un poco de texto).
        for m in RE_HEADING.captures_iter(line) {
            let whole = m.get(0).unwrap();
            let rest: String = std::iter::once(&line[whole.end()..]).chain(lines.iter().skip(i + 1).take(3).copied()).collect::<Vec<_>>().join(" ");
            let title = balanced(&rest, 0).map(plain).unwrap_or_default();
            let level = match &m[1] { "part" => 0, "chapter" => 1, "section" => 2, "subsection" => 3, _ => 4 };
            last_context = title.clone();
            if let Some(o) = outline.as_deref_mut() {
                o.push(Heading { level, title, file: rel.into(), line: lno });
            }
        }
        if let Some(m) = RE_CAPTION.find(line) {
            if let Some(c) = balanced(line, m.end()) {
                last_context = plain(c);
            }
        }
        for m in RE_LABEL.captures_iter(line) {
            // Contexto: el pie de figura/título más reciente, o la propia línea.
            let own = plain(&RE_LABEL.replace_all(line, ""));
            let context = if !last_context.is_empty() { last_context.clone() } else { own };
            labels.push(Label { key: m[1].trim().to_string(), file: rel.into(), line: lno, context });
        }
        for m in RE_INCLUDE.captures_iter(line) {
            includes.push((i, m[1].trim().to_string()));
        }
    }
}

/// Resuelve `\input{x}` a una ruta del proyecto (con `.tex` si no la lleva).
fn resolve_include(dir: &Path, target: &str) -> Option<String> {
    let t = target.trim().trim_start_matches("./");
    let candidates = if t.to_ascii_lowercase().ends_with(".tex") { vec![t.to_string()] } else { vec![format!("{t}.tex"), t.to_string()] };
    candidates.into_iter().find(|c| paths::resolve_existing(dir, c).is_ok_and(|p| p.is_file()))
}

/// Recorre el documento desde `rel` en el orden de lectura de LaTeX.
fn walk(dir: &Path, rel: &str, depth: usize, seen: &mut HashSet<String>, labels: &mut Vec<Label>, outline: &mut Vec<Heading>) {
    if depth > MAX_DEPTH || !seen.insert(rel.to_string()) {
        return;
    }
    let Ok(full) = paths::resolve_existing(dir, rel) else { return };
    let Some(text) = read_small(&full) else { return };
    // Primero se analiza el archivo entero; luego se insertan los incluidos en su sitio.
    let (mut own_labels, mut own_outline, mut includes) = (Vec::new(), Vec::new(), Vec::new());
    scan_tex(rel, &text, &mut own_labels, Some(&mut own_outline), &mut includes);
    let mut heads = own_outline.into_iter().peekable();
    let mut labs = own_labels.into_iter().peekable();
    for (line_idx, target) in includes {
        let before = (line_idx + 1) as u32;
        while heads.peek().is_some_and(|h| h.line <= before) {
            outline.push(heads.next().unwrap());
        }
        while labs.peek().is_some_and(|l| l.line <= before) {
            labels.push(labs.next().unwrap());
        }
        if let Some(child) = resolve_include(dir, &target) {
            walk(dir, &child, depth + 1, seen, labels, outline);
        }
    }
    outline.extend(heads);
    labels.extend(labs);
}

/// Campos de una entrada .bib (`campo = {valor}` / `"valor"` / `valor`).
fn bib_fields(body: &str) -> Vec<(String, String)> {
    static RE_FIELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)([A-Za-z]+)\s*=\s*").unwrap());
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(m) = RE_FIELD.captures_at(body, pos) {
        let name = m[1].to_ascii_lowercase();
        let start = m.get(0).unwrap().end();
        let rest = &body[start..];
        let (value, used) = if let Some(r) = rest.strip_prefix('{') {
            match balanced(r, 0) { Some(v) => (v.to_string(), v.len() + 2), None => break }
        } else if let Some(r) = rest.strip_prefix('"') {
            match r.find('"') { Some(e) => (r[..e].to_string(), e + 2), None => break }
        } else {
            let e = rest.find([',', '}', '\n']).unwrap_or(rest.len());
            (rest[..e].trim().to_string(), e)
        };
        out.push((name, value));
        pos = start + used;
    }
    out
}

pub fn parse_bib(rel: &str, text: &str) -> Vec<BibEntry> {
    static RE_ENTRY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"@([A-Za-z]+)\s*(\{)\s*([^,\s{}]+)\s*,").unwrap());
    let mut out = Vec::new();
    for m in RE_ENTRY.captures_iter(text) {
        let kind = m[1].to_ascii_lowercase();
        if matches!(kind.as_str(), "string" | "comment" | "preamble") {
            continue;
        }
        // Cuerpo completo de la entrada: desde la llave de apertura hasta su pareja.
        let open = m.get(2).unwrap().end();
        let body = balanced(text, open).unwrap_or(&text[open..]);
        let fields = bib_fields(body);
        let get = |k: &str| fields.iter().find(|(n, _)| n == k).map(|(_, v)| plain(v)).unwrap_or_default();
        let year = { let y = get("year"); if y.is_empty() { get("date").chars().take(4).collect() } else { y } };
        out.push(BibEntry { key: m[3].to_string(), kind, title: get("title"), author: get("author"), year, file: rel.into() });
    }
    out
}

/// Analiza el proyecto entero.
pub fn collect(dir: &Path) -> Symbols {
    let files = projects::list_files(dir).unwrap_or_default();
    let mut s = Symbols::default();
    let mut seen = HashSet::new();
    if let Some(main) = projects::main_file(dir) {
        walk(dir, &main, 0, &mut seen, &mut s.labels, &mut s.outline);
    }
    // Etiquetas de los .tex que no cuelgan del principal (sin entrar en el esquema).
    for f in files.iter().filter(|f| f.path.to_ascii_lowercase().ends_with(".tex") && !seen.contains(&f.path)) {
        if let Some(text) = paths::resolve_existing(dir, &f.path).ok().and_then(|p| read_small(&p)) {
            scan_tex(&f.path, &text, &mut s.labels, None, &mut Vec::new());
        }
    }
    for f in files.iter().filter(|f| f.path.to_ascii_lowercase().ends_with(".bib")) {
        if let Some(text) = paths::resolve_existing(dir, &f.path).ok().and_then(|p| read_small(&p)) {
            s.bib.extend(parse_bib(&f.path, &text));
        }
    }
    s
}
