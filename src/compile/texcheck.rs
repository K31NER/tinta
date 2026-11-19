//! Validación estática del código TeX antes de compilar.
//!
//! Tectonic (incluso con `--untrusted`) permite que un documento lea cualquier
//! archivo accesible para el usuario, con rutas absolutas o con `..`. Para evitar
//! que un colaborador remoto exfiltre archivos (p. ej. `\input{/etc/passwd}` o
//! `\input{../../secreto}`) aplicamos dos capas:
//!
//! 1. Se compila sobre una **copia aislada** del proyecto (ver `sandbox.rs`), sin
//!    enlaces simbólicos.
//! 2. Este filtro rechaza:
//!    - primitivas que permiten leer archivos o fabricar nombres de comandos
//!      ocultando la intención (`\openin`, `\read`, `\csname`, `\catcode`,
//!      `\scantokens`, `\lccode`, `^^`, ...);
//!    - comandos de lectura de archivos (`\input`, `\include`, `\includegraphics`,
//!      `\usepackage`, `\bibliography`, ...) cuyo argumento no sea una ruta
//!      relativa literal sin `..`;
//!    - cualquier texto con aspecto de ruta absoluta o con `..` en cualquier parte.
//!
//! LIMITACIÓN: TeX es Turing-completo; un filtro estático reduce mucho el riesgo
//! pero no es un sandbox. Está documentado en el README.

use serde::Serialize;
use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Violation {
    pub file: String,
    pub line: usize,
    pub message: String,
}

/// Primitivas y macros prohibidas en cualquier lugar.
const FORBIDDEN: &[&str] = &[
    // Lectura de archivos a bajo nivel
    "openin", "read", "readline", "@@input", "@input", "@iinput", "@input@", "input@path",
    "filedump", "pdffiledump", "mdfivesum", "pdfmdfivesum", "filesize", "pdffilesize",
    "filemoddate", "pdffilemoddate", "XeTeXpicfile", "XeTeXpdffile",
    // Escritura y ejecución
    "openout", "write18", "directlua", "latelua",
    // Fabricar comandos o caracteres ocultando la intención
    "csname", "catcode", "lccode", "uccode", "scantokens", "scantextokens", "Uchar", "Ucharcat",
    // expl3 (cambia catcodes y da acceso a \ior_..., \file_...)
    "ExplSyntaxOn", "ProvidesExplPackage", "ProvidesExplClass", "ProvidesExplFile",
];

/// Comandos que reciben rutas de archivo. El número indica cuántos argumentos
/// `{...}` obligatorios son rutas.
const PATH_CMDS: &[(&str, usize)] = &[
    ("input", 1), ("include", 1), ("includeonly", 1), ("InputIfFileExists", 1), ("IfFileExists", 1),
    ("includegraphics", 1), ("includepdf", 1), ("includesvg", 1), ("includestandalone", 1),
    ("lstinputlisting", 1), ("verbatiminput", 1), ("VerbatimInput", 1), ("inputminted", 2),
    ("usepackage", 1), ("RequirePackage", 1), ("RequirePackageWithOptions", 1),
    ("documentclass", 1), ("LoadClass", 1), ("LoadClassWithOptions", 1),
    ("bibliography", 1), ("bibliographystyle", 1), ("addbibresource", 1), ("addglobalbib", 1),
    ("import", 2), ("subimport", 2), ("inputfrom", 2), ("subinputfrom", 2),
    ("includefrom", 2), ("subincludefrom", 2), ("externaldocument", 1),
    ("graphicspath", 1), ("DTLloaddb", 2), ("csvreader", 1), ("csvautotabular", 1),
    ("csvautobooktabular", 1), ("pgfplotstableread", 1), ("pgfimage", 1),
];

/// Comandos que leen el archivo como texto TeX (o lo vuelcan como texto). No
/// pueden apuntar a binarios: estos no se analizan, así que un PNG con texto TeX
/// escondido (p. ej. en sus metadatos) colaría un `\input{/ruta/absoluta}`.
const READS_AS_TEXT: &[&str] = &[
    "input", "include", "InputIfFileExists", "lstinputlisting", "verbatiminput", "VerbatimInput",
    "inputminted", "import", "subimport", "inputfrom", "subinputfrom", "includefrom", "subincludefrom",
    "DTLloaddb", "csvreader", "csvautotabular", "csvautobooktabular", "pgfplotstableread",
    "bibliography", "addbibresource", "addglobalbib",
];

/// Extensiones que no se analizan (binarios).
const BINARY_EXT: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "tif", "tiff", "webp", "pdf", "eps", "ps", "svg", "otf",
    "ttf", "woff", "woff2", "zip", "gz", "ico",
];

pub fn is_binary_ext(path: &str) -> bool {
    path.rsplit_once('.')
        .map(|(_, e)| BINARY_EXT.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

static RE_DOTDOT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)(?:^|[^\w.])\.\.(?:[/\\]|$)|[/\\]\.\.(?:[/\\\s}\],]|$)").unwrap());
static RE_ABS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)(?:^|[{\[\s,="(])(?:/[\w.~-]|~/|[A-Za-z]:[/\\])"#).unwrap());

/// Número de línea de un byte. Acepta finales LF, CRLF y CR solo (algunas clases
/// de editoriales, como `sn-jnl.cls`, usan CR de Mac antiguo).
fn line_of(text: &str, byte: usize) -> usize {
    let b = text[..byte.min(text.len())].as_bytes();
    let cr_alone = b.iter().enumerate().filter(|&(i, &c)| c == b'\r' && b.get(i + 1) != Some(&b'\n')).count();
    b.iter().filter(|&&c| c == b'\n').count() + cr_alone + 1
}

/// Valida una ruta literal de un argumento. Devuelve el motivo si no es válida.
fn bad_path(p: &str) -> Option<&'static str> {
    let p = p.trim();
    if p.is_empty() {
        return None;
    }
    if p.contains('\\') || p.contains('#') || p.contains('^') {
        return Some("el argumento debe ser una ruta literal (sin macros)");
    }
    if p.starts_with('/') || p.starts_with('~') || p.contains(':') {
        return Some("no se permiten rutas absolutas ni URLs");
    }
    if p.split('/').any(|c| c.trim() == "..") {
        return Some("no se permite .. en las rutas");
    }
    None
}

/// Lee un grupo balanceado que empieza en `chars[i] == open`. Devuelve
/// (contenido, índice siguiente) o `None` si no está cerrado.
fn read_group(chars: &[(usize, char)], mut i: usize, open: char, close: char) -> Option<(String, usize)> {
    debug_assert_eq!(chars[i].1, open);
    let mut depth = 0usize;
    let mut s = String::new();
    while i < chars.len() {
        let c = chars[i].1;
        if c == '\\' && i + 1 < chars.len() {
            if depth >= 1 {
                s.push(c);
                s.push(chars[i + 1].1);
            }
            i += 2;
            continue;
        }
        if c == open {
            depth += 1;
            if depth > 1 {
                s.push(c);
            }
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some((s, i + 1));
            }
            s.push(c);
        } else {
            s.push(c);
        }
        i += 1;
    }
    None
}

fn skip_ws(chars: &[(usize, char)], mut i: usize) -> usize {
    while i < chars.len() && chars[i].1.is_whitespace() {
        i += 1;
    }
    i
}

/// Analiza el texto de un archivo y devuelve las infracciones encontradas.
pub fn check_source(file: &str, text: &str) -> Vec<Violation> {
    let mut out = Vec::new();
    let mut push = |byte: usize, message: String| {
        out.push(Violation { file: file.to_string(), line: line_of(text, byte), message });
    };

    if let Some(pos) = text.find("^^") {
        push(pos, "la notación ^^ no está permitida".into());
    }
    if let Some(m) = RE_DOTDOT.find(text) {
        push(m.start(), "no se permiten rutas con .. (fuera del proyecto)".into());
    }
    if let Some(m) = RE_ABS.find(text) {
        push(m.start(), format!("parece una ruta absoluta: «{}»", m.as_str().trim()));
    }

    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].1 != '\\' {
            i += 1;
            continue;
        }
        let start = chars[i].0;
        let mut j = i + 1;
        while j < chars.len() && (chars[j].1.is_ascii_alphabetic() || chars[j].1 == '@') {
            j += 1;
        }
        if j == i + 1 {
            // Comando de un solo carácter (\\, \%, \{...): saltarlo entero.
            i += 2;
            continue;
        }
        let name: String = chars[i + 1..j].iter().map(|c| c.1).collect();

        if FORBIDDEN.contains(&name.as_str()) {
            push(start, format!("el comando \\{name} no está permitido por seguridad"));
        } else if name == "write" {
            let k = skip_ws(&chars, j);
            let rest: String = chars[k..chars.len().min(k + 2)].iter().map(|c| c.1).collect();
            if rest == "18" {
                push(start, "\\write18 (ejecución de comandos) no está permitido".into());
            }
        } else if name == "string" {
            // \string\foo es inofensivo; \string/ o \string. fabrica rutas.
            if let Some(&(_, c)) = chars.get(j) {
                if c != '\\' && !c.is_whitespace() {
                    push(start, "\\string seguido de un carácter no está permitido".into());
                }
            }
        } else if let Some(&(_, nargs)) = PATH_CMDS.iter().find(|(n, _)| *n == name) {
            check_path_cmd(&name, nargs, &chars, j, start, &mut push);
        }
        i = j;
    }
    out
}

fn check_path_cmd(
    name: &str,
    nargs: usize,
    chars: &[(usize, char)],
    mut k: usize,
    start: usize,
    push: &mut impl FnMut(usize, String),
) {
    k = skip_ws(chars, k);
    if chars.get(k).map(|c| c.1) == Some('*') {
        k = skip_ws(chars, k + 1);
    }
    // Opciones [..] (pueden ser varias)
    while chars.get(k).map(|c| c.1) == Some('[') {
        match read_group(chars, k, '[', ']') {
            Some((_, next)) => k = skip_ws(chars, next),
            None => {
                push(start, format!("\\{name}: corchete sin cerrar"));
                return;
            }
        }
    }
    for n in 0..nargs {
        if chars.get(k).map(|c| c.1) != Some('{') {
            // \input admite la sintaxis primitiva `\input archivo`.
            if name == "input" && n == 0 {
                let mut e = k;
                while e < chars.len() && !chars[e].1.is_whitespace() && !matches!(chars[e].1, '{' | '}' | '\\') {
                    e += 1;
                }
                let tok: String = chars[k..e].iter().map(|c| c.1).collect();
                if tok.is_empty() {
                    push(start, "\\input debe ir seguido de una ruta literal".into());
                } else if let Some(why) = bad_path(&tok) {
                    push(start, format!("\\input: {why}"));
                } else if is_binary_ext(&tok) {
                    push(start, format!("\\input no puede leer archivos binarios («{tok}»)"));
                }
                return;
            }
            push(start, format!("\\{name} debe ir seguido de una ruta literal entre llaves"));
            return;
        }
        let Some((arg, next)) = read_group(chars, k, '{', '}') else {
            push(start, format!("\\{name}: llave sin cerrar"));
            return;
        };
        let parts: Vec<String> = if name == "graphicspath" {
            arg.split(['{', '}']).map(str::to_string).collect()
        } else {
            arg.split(',').map(str::to_string).collect()
        };
        for p in parts {
            if let Some(why) = bad_path(&p) {
                push(start, format!("\\{name}: {why}"));
                return;
            }
            if READS_AS_TEXT.contains(&name) && is_binary_ext(p.trim()) {
                push(start, format!("\\{name} no puede leer archivos binarios («{}»)", p.trim()));
                return;
            }
        }
        k = skip_ws(chars, next);
    }
}
