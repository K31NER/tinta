//! Texto de los papers: partir en frases, reconocer bloques que son fórmulas o
//! tablas, y comprobar que una traducción conserva los símbolos del original.
//!
//! La regla de la biblioteca es que los símbolos se dejan como están: un bloque que
//! es sobre todo símbolos no se traduce, y una frase cuya traducción pierde algún
//! símbolo, número o referencia (`[27]`) se queda en inglés.

/// Abreviaturas tras las que un punto no termina la frase.
const ABBREV: &[&str] = &["e.g.", "i.e.", "et al.", "al.", "eq.", "eqs.", "fig.", "figs.", "sec.", "tab.", "vs.", "cf.", "etc.", "no.", "ref.", "refs.", "dr.", "mr.", "ms."];

/// Parte un párrafo en frases: corta tras `.`, `!` o `?` seguido de espacio y
/// mayúscula (o comilla/paréntesis y mayúscula), salvo tras una abreviatura conocida.
pub fn split_sentences(p: &str) -> Vec<String> {
    let chars: Vec<char> = p.chars().collect();
    let mut out = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if matches!(c, '.' | '!' | '?') && chars.get(i + 1).is_some_and(|n| n.is_whitespace()) {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let next_upper = chars.get(j).is_some_and(|n| n.is_uppercase() || matches!(n, '"' | '“' | '(' | '['));
            let piece: String = chars[start..=i].iter().collect();
            let last_word = piece.split_whitespace().last().unwrap_or("").to_lowercase();
            let abbrev = c == '.' && (ABBREV.contains(&last_word.as_str()) || piece.to_lowercase().ends_with("et al."));
            if next_upper && !abbrev {
                let s = piece.trim();
                if !s.is_empty() {
                    out.push(s.to_string());
                }
                start = j;
                i = j;
                continue;
            }
        }
        i += 1;
    }
    let rest: String = chars[start.min(chars.len())..].iter().collect();
    if !rest.trim().is_empty() {
        out.push(rest.trim().to_string());
    }
    out
}

/// ¿Es el bloque sobre todo fórmula, tabla o números? Se mide qué parte de los
/// caracteres (sin espacios) pertenece a palabras de verdad: al menos 3 letras
/// seguidas y nada de dígitos ni símbolos pegados.
pub fn is_mostly_symbols(block: &str) -> bool {
    let total = block.chars().filter(|c| !c.is_whitespace()).count();
    if total == 0 {
        return true;
    }
    let mut wordy = 0;
    for tok in block.split_whitespace() {
        let core = tok.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '"' | '\'' | '“' | '”' | '(' | ')'));
        let letters = core.chars().count();
        if letters >= 3 && core.chars().all(|c| c.is_alphabetic() || c == '-') && !looks_like_formula(core) {
            wordy += letters;
        }
    }
    wordy * 2 < total
}

/// Palabras que en realidad son nombres de función en una fórmula: `softmax(`,
/// `MultiHead(`, `Concat(` llegan aquí ya sin paréntesis, pero se reconocen por
/// tener mayúsculas en medio o ir pegadas a un paréntesis en el original. Basta
/// con la mezcla de mayúsculas internas.
fn looks_like_formula(word: &str) -> bool {
    word.chars().skip(1).any(|c| c.is_uppercase()) && word.chars().any(|c| c.is_lowercase())
}

/// Símbolos que deben aparecer igual en la traducción: caracteres matemáticos o
/// griegos, números (con su signo y sus decimales) y referencias `[…]`.
fn symbols(s: &str) -> Vec<String> {
    // La raya de un rango («770–778») no cuenta como símbolo: solo sus números.
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '[' {
            if let Some(end) = chars[i..].iter().position(|&x| x == ']') {
                let inner: String = chars[i + 1..i + end].iter().collect();
                if !inner.is_empty() && inner.chars().all(|x| x.is_ascii_digit() || matches!(x, ',' | ' ' | '–' | '-')) {
                    out.push(inner.chars().filter(|x| x.is_ascii_digit() || *x == ',').collect());
                    i += end + 1;
                    continue;
                }
            }
        }
        if c.is_ascii_digit() {
            let mut j = i;
            // «28.4» y «28,4», «100,000» y «100.000» son el mismo número: se
            // comparan solo sus cifras (el español usa coma decimal y punto de miles).
            while j < chars.len() && (chars[j].is_ascii_digit() || (matches!(chars[j], '.' | ',') && chars.get(j + 1).is_some_and(|d| d.is_ascii_digit()))) {
                j += 1;
            }
            out.push(chars[i..j].iter().filter(|c| c.is_ascii_digit()).collect());
            i = j;
            continue;
        }
        if is_math(c) {
            out.push(c.to_string());
        }
        i += 1;
    }
    out.sort();
    out
}

fn is_math(c: char) -> bool {
    matches!(c, '−' | '√' | '∑' | '∏' | '∫' | '×' | '·' | '≤' | '≥' | '≠' | '≈' | '∞' | '→' | '←' | '↔' | '⊕' | '⊗' | '∈' | '∉' | '⊂' | '∀' | '∃' | '∂' | '∇' | '±' | '=' | '<' | '>' | '^' | '_' | '|')
        || ('\u{0391}'..='\u{03C9}').contains(&c)
}

/// ¿Conserva la traducción todos los símbolos, números y referencias del original?
/// (La traducción puede tener más, p. ej. un número escrito con cifras.)
pub fn keeps_symbols(src: &str, out: &str) -> bool {
    // Una pregunta que el original no tenía: el modelo se lo inventó (pasa con nombres
    // propios que no conoce, como «Łukasz Kaiser» → «¿Qué es Google?»).
    if out.contains('?') && !src.contains('?') {
        return false;
    }
    let mut have = symbols(out);
    for s in symbols(src) {
        match have.iter().position(|x| *x == s) {
            Some(k) => {
                have.remove(k);
            }
            None => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parte_frases_sin_romper_abreviaturas_ni_numeros() {
        assert_eq!(
            split_sentences("We use Eq. 3. The model is fast, e.g. 2.5 times. Fig. 1 shows it."),
            vec!["We use Eq. 3.", "The model is fast, e.g. 2.5 times.", "Fig. 1 shows it."]
        );
        assert_eq!(split_sentences("Vaswani et al. proposed it. It works!"), vec!["Vaswani et al. proposed it.", "It works!"]);
        assert_eq!(split_sentences("  Una sola frase sin punto  "), vec!["Una sola frase sin punto"]);
        assert!(split_sentences("   ").is_empty());
    }

    #[test]
    fn bloques_de_simbolos() {
        assert!(is_mostly_symbols("Attention(Q, K, V ) = softmax(QKT √dk )V (1)"));
        assert!(is_mostly_symbols("28.4 41.8 2.3 · 1019"));
        assert!(is_mostly_symbols("MultiHead(Q, K, V ) = Concat(head1, ..., headh)WO"));
        assert!(!is_mostly_symbols("Recurrent models typically factor computation along the symbol positions."));
        assert!(!is_mostly_symbols("3.2 Attention"));
    }

    #[test]
    fn conserva_simbolos() {
        let src = "the previous hidden state ht−1 and the input [27] with 8 GPUs";
        assert!(keeps_symbols(src, "el estado oculto anterior ht−1 y la entrada [27] con 8 GPU"));
        assert!(!keeps_symbols(src, "el estado oculto anterior ht1 y la entrada [27] con 8 GPU"));
        assert!(!keeps_symbols(src, "el estado oculto anterior ht−1 y la entrada con 8 GPU"));
        assert!(!keeps_symbols(src, "el estado oculto anterior ht−1 y la entrada [27] con GPU"));
        assert!(keeps_symbols("pages 770–778", "páginas 770-778")); // guion y raya cuentan igual
        assert!(keeps_symbols("dimension dk = 64 and √dk", "dimensión dk = 64 y √dk"));
        assert!(!keeps_symbols("scaled by 1/√dk", "escalado por 1/dk"));
        assert!(keeps_symbols("No symbols here.", "Aquí no hay símbolos."));
    }

    #[test]
    fn acepta_la_coma_decimal_y_el_punto_de_miles() {
        assert!(keeps_symbols("achieves 28.4 BLEU", "alcanza 28,4 BLEU"));
        assert!(keeps_symbols("for 100,000 steps", "durante 100.000 pasos"));
        assert!(keeps_symbols("α = 0.6 [38]", "α = 0,6 [38]"));
        assert!(!keeps_symbols("achieves 28.4 BLEU", "alcanza 28 BLEU"));
        // Una pregunta que el original no tenía es una invención del modelo.
        assert!(!keeps_symbols("Łukasz Kaiser", "¿Qué es Google?"));
        assert!(keeps_symbols("Why self-attention?", "¿Por qué la autoatención?"));
        // Una lista con comas y espacio sigue siendo varios números.
        assert!(keeps_symbols("layers 1, 2 and 3", "capas 1, 2 y 3"));
    }
}
