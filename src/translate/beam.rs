//! Búsqueda de alternativas («beam search») para generar una traducción.
//!
//! Es independiente del modelo: `step` recibe las alternativas vivas de todas las
//! frases del lote y devuelve, para cada una, las log-probabilidades del siguiente
//! token. Así se prueba sin ONNX.

use anyhow::{Result, bail};

/// Una alternativa viva en un paso de la búsqueda.
pub struct Live<'a> {
    /// Frase del lote a la que pertenece.
    pub sent: usize,
    /// Tokens hasta ahora, empezando por el inicial.
    pub tokens: &'a [u32],
    /// Posición, en la llamada anterior a `step`, de la alternativa de la que viene
    /// (el modelo la usa para reordenar su caché). `None` en el primer paso.
    pub parent: Option<usize>,
}

/// Genera la traducción de `n` frases a la vez (sin el token inicial ni el de fin).
///
/// - `beams`: alternativas que se mantienen por frase (1 = voraz).
/// - `banned`: token que nunca se elige (el de relleno, en Marian).
/// - Puntuación final normalizada por longitud (suma de log-probs / longitud), como
///   Marian con `length_penalty = 1.0`.
pub fn beam_search_batch(
    n: usize,
    start: u32,
    eos: u32,
    banned: u32,
    beams: usize,
    max_len: usize,
    mut step: impl FnMut(&[Live]) -> Result<Vec<Vec<f32>>>,
) -> Result<Vec<Vec<u32>>> {
    let beams = beams.max(1);
    // Por frase: alternativas vivas (tokens, suma, índice en la última llamada) y terminadas.
    let mut live: Vec<Vec<(Vec<u32>, f32, Option<usize>)>> = (0..n).map(|_| vec![(vec![start], 0.0, None)]).collect();
    let mut done: Vec<Vec<(Vec<u32>, f32)>> = vec![Vec::new(); n];
    for _ in 0..max_len {
        let order: Vec<(usize, usize)> = (0..n)
            .filter(|&s| done[s].len() < beams)
            .flat_map(|s| (0..live[s].len()).map(move |b| (s, b)))
            .collect();
        if order.is_empty() {
            break;
        }
        let batch: Vec<Live> = order
            .iter()
            .map(|&(s, b)| Live { sent: s, tokens: &live[s][b].0, parent: live[s][b].2 })
            .collect();
        let logp = step(&batch)?;
        if logp.len() != order.len() {
            bail!("el modelo devolvió {} filas para {} alternativas", logp.len(), order.len());
        }
        let mut next: Vec<Vec<(Vec<u32>, f32, Option<usize>)>> = vec![Vec::new(); n];
        let mut by_sent: Vec<Vec<(f32, usize, u32)>> = vec![Vec::new(); n];
        for (row, &(s, b)) in order.iter().enumerate() {
            let base = live[s][b].1;
            // Las 2·beams mejores continuaciones de esta alternativa.
            let mut best: Vec<(f32, u32)> = logp[row]
                .iter()
                .enumerate()
                .filter(|&(t, lp)| t as u32 != banned && lp.is_finite())
                .map(|(t, &lp)| (base + lp, t as u32))
                .collect();
            // Solo hacen falta las mejores: selección parcial, no ordenar todo el vocabulario.
            let k = (2 * beams).min(best.len());
            if k > 0 && k < best.len() {
                best.select_nth_unstable_by(k - 1, |a, b| b.0.total_cmp(&a.0));
                best.truncate(k);
            }
            best.sort_by(|a, b| b.0.total_cmp(&a.0));
            by_sent[s].extend(best.into_iter().map(|(sc, t)| (sc, row, t)));
        }
        for s in 0..n {
            let mut cands = std::mem::take(&mut by_sent[s]);
            cands.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (score, row, tok) in cands {
                if done[s].len() >= beams || next[s].len() >= beams {
                    break;
                }
                let (src, b) = order[row];
                let mut toks = live[src][b].0.clone();
                if tok == eos {
                    let len = toks.len() as f32; // tokens generados + el de fin
                    done[s].push((toks[1..].to_vec(), score / len));
                } else {
                    toks.push(tok);
                    next[s].push((toks, score, Some(row)));
                }
            }
        }
        for s in 0..n {
            if done[s].len() < beams {
                live[s] = std::mem::take(&mut next[s]);
                if live[s].is_empty() && done[s].is_empty() {
                    bail!("la búsqueda se quedó sin alternativas");
                }
                if live[s].is_empty() {
                    done[s].resize(beams, (Vec::new(), f32::NEG_INFINITY));
                }
            }
        }
    }
    Ok((0..n)
        .map(|s| {
            let fin = done[s].iter().filter(|d| d.1.is_finite()).max_by(|a, b| a.1.total_cmp(&b.1));
            match fin {
                Some((t, _)) => t.clone(),
                // Sin terminar (longitud máxima): la mejor viva.
                None => live[s]
                    .iter()
                    .max_by(|a, b| (a.1 / a.0.len() as f32).total_cmp(&(b.1 / b.0.len() as f32)))
                    .map(|l| l.0[1..].to_vec())
                    .unwrap_or_default(),
            }
        })
        .collect())
}

/// Como [`beam_search_batch`], para una sola frase.
pub fn beam_search(
    start: u32,
    eos: u32,
    banned: u32,
    beams: usize,
    max_len: usize,
    step: impl FnMut(&[Live]) -> Result<Vec<Vec<f32>>>,
) -> Result<Vec<u32>> {
    Ok(beam_search_batch(1, start, eos, banned, beams, max_len, step)?.remove(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u32 = 0;
    const EOS: u32 = 1;
    const PAD: u32 = 2;

    /// Modelo de juguete: una tabla de «prefijo (sin el inicial) → probabilidades».
    fn toy(table: Vec<(Vec<u32>, Vec<(u32, f32)>)>, vocab: usize) -> impl FnMut(&[Live]) -> Result<Vec<Vec<f32>>> {
        move |prefixes| {
            Ok(prefixes
                .iter()
                .map(|p| {
                    let key = &p.tokens[1..];
                    let mut lp = vec![f32::NEG_INFINITY; vocab];
                    match table.iter().find(|(k, _)| k.as_slice() == key) {
                        Some((_, probs)) => {
                            for &(t, pr) in probs {
                                lp[t as usize] = pr.ln();
                            }
                        }
                        None => lp[EOS as usize] = 0.0,
                    }
                    lp
                })
                .collect())
        }
    }

    #[test]
    fn voraz_sigue_siempre_el_maximo() {
        let step = toy(vec![(vec![], vec![(3, 0.6), (4, 0.4)]), (vec![3], vec![(5, 0.9), (EOS, 0.1)]), (vec![3, 5], vec![(EOS, 1.0)])], 8);
        assert_eq!(beam_search(START, EOS, PAD, 1, 10, step).unwrap(), vec![3, 5]);
    }

    #[test]
    fn con_alternativas_encuentra_la_mejor_aunque_empiece_peor() {
        // Voraz: 3 (0,6) y luego 5 o 6 (0,5 cada uno) → 0,3. Mejor: 4 (0,4) y luego 7 (1,0) → 0,4.
        let table = vec![
            (vec![], vec![(3, 0.6), (4, 0.4)]),
            (vec![3], vec![(5, 0.5), (6, 0.5)]),
            (vec![4], vec![(7, 1.0)]),
            (vec![3, 5], vec![(EOS, 1.0)]),
            (vec![3, 6], vec![(EOS, 1.0)]),
            (vec![4, 7], vec![(EOS, 1.0)]),
        ];
        assert_eq!(beam_search(START, EOS, PAD, 1, 10, toy(table.clone(), 8)).unwrap()[0], 3);
        assert_eq!(beam_search(START, EOS, PAD, 4, 10, toy(table, 8)).unwrap(), vec![4, 7]);
    }

    #[test]
    fn nunca_elige_el_token_prohibido() {
        let step = toy(vec![(vec![], vec![(PAD, 0.9), (3, 0.1)]), (vec![3], vec![(EOS, 1.0)])], 8);
        assert_eq!(beam_search(START, EOS, PAD, 4, 10, step).unwrap(), vec![3]);
    }

    #[test]
    fn lote_de_frases_con_padres_correctos() {
        // La frase 0 prefiere 3→EOS y la 1 prefiere 4→5→EOS (la tabla depende de la frase).
        let mut prev: Vec<Vec<u32>> = Vec::new();
        let step = |live: &[Live]| -> Result<Vec<Vec<f32>>> {
            for l in live {
                if let Some(p) = l.parent {
                    assert_eq!(prev[p].as_slice(), &l.tokens[..l.tokens.len() - 1], "el padre no es el prefijo");
                } else {
                    assert_eq!(l.tokens, &[START]);
                }
            }
            prev = live.iter().map(|l| l.tokens.to_vec()).collect();
            Ok(live
                .iter()
                .map(|l| {
                    let mut v = vec![f32::NEG_INFINITY; 8];
                    let want: &[u32] = if l.sent == 0 { &[3] } else { &[4, 5] };
                    let k = l.tokens.len() - 1;
                    match want.get(k) {
                        Some(&t) if l.tokens[1..] == want[..k] => { v[t as usize] = 0.9f32.ln(); v[6] = 0.1f32.ln(); }
                        _ => v[EOS as usize] = 0.0,
                    }
                    v
                })
                .collect())
        };
        assert_eq!(beam_search_batch(2, START, EOS, PAD, 3, 10, step).unwrap(), vec![vec![3], vec![4, 5]]);
    }

    #[test]
    fn se_detiene_en_la_longitud_maxima() {
        // Siempre 3, nunca fin: corta en max_len.
        let step = |p: &[Live]| -> Result<Vec<Vec<f32>>> {
            Ok(p.iter().map(|_| { let mut v = vec![f32::NEG_INFINITY; 8]; v[3] = 0.0; v }).collect())
        };
        assert_eq!(beam_search(START, EOS, PAD, 2, 5, step).unwrap(), vec![3, 3, 3, 3, 3]);
    }
}
