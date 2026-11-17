//! El traductor en sí: opus-mt-tc-big-en-es en ONNX (int8), solo CPU.
//!
//! Dos archivos: el codificador (lee la frase en inglés) y el decodificador con
//! caché en un solo grafo («merged»: la entrada `use_cache_branch` elige si usa la
//! caché del paso anterior). La búsqueda de alternativas está en [`super::beam`].

use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor};
use serde::Deserialize;
use tokenizers::Tokenizer;

use super::beam::{Live, beam_search_batch};

pub const ENCODER: &str = "encoder_model_int8.onnx";
/// Biblioteca de ONNX Runtime (1.23.2, CPU), descargada junto al modelo.
#[cfg(windows)]
pub const RUNTIME: &str = "onnxruntime.dll";
#[cfg(target_os = "macos")]
pub const RUNTIME: &str = "libonnxruntime.dylib";
#[cfg(not(any(windows, target_os = "macos")))]
pub const RUNTIME: &str = "libonnxruntime.so";
pub const DECODER: &str = "decoder_model_merged_int8.onnx";
pub const TOKENIZER: &str = "tokenizer.json";
pub const CONFIG: &str = "config.json";

/// Alternativas por frase (calidad medida en la prueba con «Attention is all you need»).
pub const BEAMS: usize = 4;
/// Frases por lote (ordenadas por longitud para rellenar poco).
pub const BATCH: usize = 8;
/// Tokens máximos de una frase (entrada y salida).
pub const MAX_TOKENS: usize = 512;

#[derive(Deserialize)]
struct Config {
    decoder_start_token_id: u32,
    eos_token_id: u32,
    pad_token_id: u32,
    decoder_layers: usize,
    decoder_attention_heads: usize,
    d_model: usize,
}

pub struct Model {
    encoder: Session,
    decoder: Session,
    tok: Tokenizer,
    cfg: Config,
}

impl Model {
    /// Carga el modelo de la carpeta `dir` (los archivos de la release del modelo).
    pub fn load(dir: &Path) -> Result<Model> {
        let cfg: Config = serde_json::from_slice(&std::fs::read(dir.join(CONFIG)).context("falta config.json")?)?;
        let tok = Tokenizer::from_file(dir.join(TOKENIZER)).map_err(|e| anyhow!("tokenizador: {e}"))?;
        // ONNX Runtime admite un solo entorno por proceso: se crea una vez y se comparte.
        static ENV: std::sync::OnceLock<ort::environment::Environment> = std::sync::OnceLock::new();
        let env = match ENV.get() {
            Some(e) => e.clone(),
            None => {
                // ONNX Runtime se carga aquí, en el proceso de traducción, desde la carpeta
                // del modelo: Tinta no depende de él para arrancar.
                let e = ort::init_from(dir.join(RUNTIME)).map_err(|e| anyhow!("no se pudo cargar ONNX Runtime: {e}"))?.with_name("tinta-traductor").build()?;
                ENV.get_or_init(|| e).clone()
            }
        };
        let threads = std::env::var("TINTA_TRANSLATOR_THREADS")
            .ok()
            .and_then(|v| v.parse().ok())
            // Núcleos físicos: con los lógicos (hyperthreading) va más del doble de lento
            // (medido: 6 hilos 108 s, 12 hilos 239 s para un paper de 15 páginas).
            .unwrap_or_else(|| num_cpus::get_physical().max(1));
        let open = |file: &str| -> Result<Session> {
            // Los errores del constructor llevan el constructor dentro (no son Send): a texto.
            let text = |e: ort::Error<ort::session::builder::SessionBuilder>| anyhow!("{e}");
            Session::builder(&env)?
                .with_intra_threads(threads)
                .map_err(text)?
                .commit_from_file(dir.join(file))
                .with_context(|| format!("no se pudo cargar {file}"))
        };
        Ok(Model { encoder: open(ENCODER)?, decoder: open(DECODER)?, tok, cfg })
    }

    /// Traduce frases (en el mismo orden). Se procesan por lotes de longitud parecida.
    pub fn translate(&mut self, sents: &[String]) -> Result<Vec<String>> {
        let mut order: Vec<usize> = (0..sents.len()).collect();
        order.sort_by_key(|&i| sents[i].len());
        let mut out = vec![String::new(); sents.len()];
        for chunk in order.chunks(BATCH) {
            let batch: Vec<&str> = chunk.iter().map(|&i| sents[i].as_str()).collect();
            for (&i, t) in chunk.iter().zip(self.translate_batch(&batch)?) {
                out[i] = t;
            }
        }
        Ok(out)
    }


    fn translate_batch(&mut self, sents: &[&str]) -> Result<Vec<String>> {
        let n = sents.len();
        if n == 0 {
            return Ok(vec![]);
        }
        let unk = self.tok.token_to_id("<unk>");
        // ── Codificador ──
        // Además de los ids, el texto de cada símbolo que el modelo no conoce («=», «∗»):
        // en la traducción sale como <unk> y se repone en el mismo orden.
        let mut enc: Vec<Vec<u32>> = Vec::with_capacity(n);
        let mut unknown: Vec<Vec<String>> = Vec::with_capacity(n);
        for s in sents {
            let e = self.tok.encode(*s, true).map_err(|e| anyhow!("tokenizador: {e}"))?;
            let mut ids = e.get_ids().to_vec();
            unknown.push(
                ids.iter()
                    .zip(e.get_offsets())
                    .filter(|(id, _)| Some(**id) == unk)
                    .filter_map(|(_, &(a, b))| s.get(a..b).map(|t| t.trim().to_string()))
                    .collect(),
            );
            if ids.len() > MAX_TOKENS {
                ids.truncate(MAX_TOKENS - 1);
                ids.push(self.cfg.eos_token_id);
            }
            enc.push(ids);
        }
        let src_len = enc.iter().map(Vec::len).max().unwrap_or(1);
        let mut ids = Vec::with_capacity(n * src_len);
        let mut mask = Vec::with_capacity(n * src_len);
        for e in &enc {
            ids.extend(e.iter().map(|&t| t as i64));
            ids.extend(std::iter::repeat_n(self.cfg.pad_token_id as i64, src_len - e.len()));
            mask.extend(std::iter::repeat_n(1i64, e.len()));
            mask.extend(std::iter::repeat_n(0i64, src_len - e.len()));
        }
        let hidden: Vec<f32> = {
            let outs = self.encoder.run(vec![
                ("input_ids", SessionInputValue::from(Tensor::from_array(([n, src_len], ids))?)),
                ("attention_mask", SessionInputValue::from(Tensor::from_array(([n, src_len], mask.clone()))?)),
            ])?;
            outs["last_hidden_state"].try_extract_tensor::<f32>()?.1.to_vec()
        };
        let d = self.cfg.d_model;
        let (layers, heads) = (self.cfg.decoder_layers, self.cfg.decoder_attention_heads);
        let head_dim = d / heads;
        let names: Vec<(String, String, String, String)> = (0..layers)
            .flat_map(|l| ["key", "value"].map(move |k| (l, k)))
            .map(|(l, k)| {
                (
                    format!("past_key_values.{l}.decoder.{k}"),
                    format!("past_key_values.{l}.encoder.{k}"),
                    format!("present.{l}.decoder.{k}"),
                    format!("present.{l}.encoder.{k}"),
                )
            })
            .collect();

        // ── Decodificador con caché ──
        // - `self_kv`: claves/valores propios de cada fila viva (crecen un paso cada vez);
        //   se reordenan según el padre de cada fila nueva.
        // - `cross`: claves/valores del codificador, fijos por frase: se guardan por frase
        //   y los tensores de entrada solo se rehacen cuando cambia qué frase va en cada fila.
        let mut self_kv: Vec<Vec<f32>> = Vec::new();
        let mut cross_by_sent: Vec<Vec<Vec<f32>>> = Vec::new(); // [tensor][frase]
        let mut fixed: Option<(Vec<usize>, Vec<DynValue>)> = None; // filas → (enc_h, enc_m, cross…)
        let mut steps = 0usize;
        let decoder = &mut self.decoder;
        let cfg = &self.cfg;
        let self_row = |steps: usize| heads * steps * head_dim;
        let cross_row = heads * src_len * head_dim;

        let result = beam_search_batch(n, cfg.decoder_start_token_id, cfg.eos_token_id, cfg.pad_token_id, BEAMS, MAX_TOKENS, |live: &[Live]| {
            let rows = live.len();
            let first = live[0].parent.is_none();
            let rows_sent: Vec<usize> = live.iter().map(|l| l.sent).collect();
            // Entradas fijas (estados y máscara del codificador y su caché), por filas.
            if fixed.as_ref().is_none_or(|(r, _)| *r != rows_sent) {
                let mut enc_h = Vec::with_capacity(rows * src_len * d);
                let mut enc_m = Vec::with_capacity(rows * src_len);
                for &s in &rows_sent {
                    enc_h.extend_from_slice(&hidden[s * src_len * d..(s + 1) * src_len * d]);
                    enc_m.extend_from_slice(&mask[s * src_len..(s + 1) * src_len]);
                }
                let mut vals: Vec<DynValue> = vec![
                    Tensor::from_array(([rows, src_len, d], enc_h))?.into_dyn(),
                    Tensor::from_array(([rows, src_len], enc_m))?.into_dyn(),
                ];
                for t in 0..names.len() {
                    let v = if first {
                        Tensor::from_array(([rows, heads, 0, head_dim], Vec::<f32>::new()))?
                    } else {
                        let mut v = Vec::with_capacity(rows * cross_row);
                        for &s in &rows_sent {
                            v.extend_from_slice(&cross_by_sent[t][s]);
                        }
                        Tensor::from_array(([rows, heads, src_len, head_dim], v))?
                    };
                    vals.push(v.into_dyn());
                }
                fixed = Some((rows_sent.clone(), vals));
            }
            let (_, vals) = fixed.as_ref().unwrap();
            let last: Vec<i64> = live.iter().map(|l| *l.tokens.last().unwrap() as i64).collect();
            let mut inputs: Vec<(String, SessionInputValue)> = vec![
                ("input_ids".into(), Tensor::from_array(([rows, 1], last))?.into()),
                ("encoder_hidden_states".into(), (&vals[0]).into()),
                ("encoder_attention_mask".into(), (&vals[1]).into()),
                ("use_cache_branch".into(), Tensor::from_array(([1usize], vec![!first]))?.into()),
            ];
            // Caché propia: cada fila nueva toma la de su padre (una sola copia).
            let per = self_row(steps);
            let mut kv = std::mem::take(&mut self_kv).into_iter();
            for (t, (past_dec, past_enc, _, _)) in names.iter().enumerate() {
                let sk = if first {
                    Tensor::from_array(([rows, heads, 0, head_dim], Vec::<f32>::new()))?
                } else {
                    let old = kv.next().ok_or_else(|| anyhow!("caché incompleta"))?;
                    let mut v = Vec::with_capacity(rows * per);
                    for l in live {
                        let p = l.parent.unwrap_or(0);
                        v.extend_from_slice(&old[p * per..(p + 1) * per]);
                    }
                    Tensor::from_array(([rows, heads, steps, head_dim], v))?
                };
                inputs.push((past_dec.clone(), sk.into()));
                inputs.push((past_enc.clone(), (&vals[2 + t]).into()));
            }
            let outs = decoder.run(inputs)?;
            // Caché propia tal como sale (en el orden de estas filas); se reordena al
            // principio del paso siguiente.
            let mut next = Vec::with_capacity(names.len());
            for (_, _, present_dec, present_enc) in &names {
                next.push(outs[present_dec.as_str()].try_extract_tensor::<f32>()?.1.to_vec());
                if first {
                    let (_, data) = outs[present_enc.as_str()].try_extract_tensor::<f32>()?;
                    // Una fila por frase en el primer paso.
                    let per: Vec<Vec<f32>> = (0..rows).map(|r| data[r * cross_row..(r + 1) * cross_row].to_vec()).collect();
                    cross_by_sent.push(per);
                }
            }
            self_kv = next;
            steps += 1;
            let (shape, logits) = outs["logits"].try_extract_tensor::<f32>()?;
            let vocab = *shape.last().ok_or_else(|| anyhow!("logits sin forma"))? as usize;
            if logits.len() != rows * vocab {
                bail!("logits con forma inesperada");
            }
            let logp = logits
                .chunks(vocab)
                .map(|row| {
                    let max = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                    let lse = max + row.iter().map(|x| (x - max).exp()).sum::<f32>().ln();
                    row.iter().map(|x| x - lse).collect()
                })
                .collect();
            Ok(logp)
        })?;
        Ok(result.into_iter().zip(unknown).map(|(ids, unk_text)| self.detokenize(&ids, &unk_text)).collect())
    }

    /// Ids → texto. Cada <unk> de la traducción se sustituye por el símbolo
    /// desconocido del original en el mismo orden, si hay tantos como en el original;
    /// si no, se quitan (y la comprobación de símbolos decidirá si la frase vale).
    fn detokenize(&self, ids: &[u32], unknown: &[String]) -> String {
        let unk = self.tok.token_to_id("<unk>");
        let n_unk = ids.iter().filter(|&&i| Some(i) == unk).count();
        let mut it = unknown.iter();
        let mut s = String::new();
        for &id in ids {
            if Some(id) == unk {
                if n_unk == unknown.len() {
                    s.push_str(it.next().map(String::as_str).unwrap_or(""));
                }
            } else if let Some(p) = self.tok.id_to_token(id) {
                if !matches!(p.as_str(), "</s>" | "<pad>") {
                    s.push_str(&p);
                }
            }
        }
        s.replace('▁', " ").split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Necesita el modelo descargado: `TINTA_TRANSLATOR_DIR=<carpeta> cargo test --lib translate::model`.
    fn model() -> Option<Model> {
        let dir = std::env::var_os("TINTA_TRANSLATOR_DIR")?;
        Some(Model::load(Path::new(&dir)).expect("no se pudo cargar el modelo"))
    }

    #[test]
    fn traduce_frases_de_un_paper() {
        let Some(mut m) = model() else { return };
        let out = m
            .translate(&[
                "Recurrent neural networks have been firmly established as state of the art approaches.".into(),
                "The Transformer can be trained on eight P100 GPUs.".into(),
            ])
            .unwrap();
        assert!(out[0].contains("redes neuronales recurrentes"), "{out:?}");
        assert!(out[1].contains("GPU"), "{out:?}");
    }

    #[test]
    fn repone_los_simbolos_que_el_modelo_no_conoce() {
        let Some(mut m) = model() else { return };
        let out = m.translate(&["The dimensionality of input and output is dmodel = 512.".into()]).unwrap();
        assert!(out[0].contains("= 512"), "{out:?}");
        assert!(!out[0].contains("<unk>"), "{out:?}");
    }

    /// Medición manual: `TINTA_TRANSLATOR_BENCH=<frases.txt>` (una por línea) escribe
    /// las traducciones en `<frases.txt>.es` e imprime el tiempo.
    #[test]
    fn mide_un_paper_completo() {
        let Some(file) = std::env::var_os("TINTA_TRANSLATOR_BENCH") else { return };
        let Some(mut m) = model() else { return };
        let text = std::fs::read_to_string(&file).unwrap();
        let sents: Vec<String> = text.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect();
        let t = std::time::Instant::now();
        let out = m.translate(&sents).unwrap();
        let secs = t.elapsed().as_secs_f32();
        let words: usize = sents.iter().map(|s| s.split_whitespace().count()).sum();
        eprintln!("{} frases, {words} palabras: {secs:.0} s ({:.0} palabras/s)", sents.len(), words as f32 / secs);
        let mut dst = std::path::PathBuf::from(&file).into_os_string();
        dst.push(".es");
        std::fs::write(dst, out.join("\n")).unwrap();
    }
}
