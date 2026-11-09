//! Convierte la salida de Tectonic en diagnósticos legibles.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub message: String,
}

static RE_LOC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(error|warning): (.+?):(\d+): (.*)$").unwrap());
static RE_PLAIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(error|warning): (.*)$").unwrap());

const NOISE: &[&str] = &[
    "something bad happened inside XeTeX",
    "the XeTeX engine had an unrecoverable error",
    "accessing absolute path",
    "warnings were issued by the TeX engine",
];

static RE_TEX_WARN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:LaTeX|Package [\w-]+|Class [\w-]+) Warning: (.*)$").unwrap());
static RE_INPUT_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"on input line (\d+)\.?").unwrap());
static RE_BOX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^((?:Over|Under)full \\[hv]box .*?)(?: in paragraph at lines (\d+)--\d+| detected at line (\d+))?$").unwrap());

/// Avisos del `.log` de TeX que Tectonic no muestra en su salida (referencias sin
/// definir, citas, cajas que se salen del margen…). El archivo no se sabe con
/// seguridad (el log no lo dice de forma fiable), así que va sin archivo.
pub fn parse_tex_log(log: &str) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    let lines: Vec<&str> = log.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i].trim_end();
        let found = if let Some(c) = RE_TEX_WARN.captures(l) {
            // El aviso sigue en las líneas siguientes hasta una línea vacía; las de
            // paquete empiezan con «(paquete)».
            let mut msg = c[1].to_string();
            while i + 1 < lines.len() {
                let next = lines[i + 1].trim();
                if next.is_empty() { break; }
                let next = next.strip_prefix('(').and_then(|r| r.split_once(')')).map(|(_, r)| r.trim()).unwrap_or(next);
                msg.push(' ');
                msg.push_str(next);
                i += 1;
            }
            let line = RE_INPUT_LINE.captures(&msg).and_then(|c| c[1].parse().ok());
            let msg = RE_INPUT_LINE.replace(&msg, "").split_whitespace().collect::<Vec<_>>().join(" ");
            let msg = msg.trim_end_matches('.').to_string();
            Some((msg, line))
        } else if let Some(c) = RE_BOX.captures(l) {
            let line = c.get(2).or(c.get(3)).and_then(|m| m.as_str().parse().ok());
            Some((c[1].to_string(), line))
        } else {
            None
        };
        if let Some((message, line)) = found {
            if !message.is_empty() && !out.iter().any(|d| d.message == message && d.line == line) {
                out.push(Diagnostic { severity: Severity::Warning, file: None, line, message });
            }
        }
        i += 1;
    }
    out
}

pub fn parse(output: &str) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for line in output.lines() {
        let line = line.trim_end();
        if let Some(c) = RE_LOC.captures(line) {
            let file = c[2].trim_start_matches("./").replace('\\', "/");
            out.push(Diagnostic {
                severity: if &c[1] == "error" { Severity::Error } else { Severity::Warning },
                file: Some(file),
                line: c[3].parse().ok(),
                message: c[4].to_string(),
            });
        } else if let Some(c) = RE_PLAIN.captures(line) {
            let msg = c[2].to_string();
            if NOISE.iter().any(|n| msg.contains(n)) {
                continue;
            }
            out.push(Diagnostic {
                severity: if &c[1] == "error" { Severity::Error } else { Severity::Warning },
                file: None,
                line: None,
                message: msg,
            });
        } else if let Some(rest) = line.strip_prefix("caused by: ") {
            if !rest.contains("halted on potentially-recoverable error") {
                out.push(Diagnostic { severity: Severity::Error, file: None, line: None, message: rest.into() });
            }
        }
    }
    out
}
