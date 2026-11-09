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
];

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
